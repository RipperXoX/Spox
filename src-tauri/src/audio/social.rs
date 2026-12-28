//! What other people have to do with the user's playlists: who fills a shared one, and who added
//! songs, saved a list or started to follow the user. Spotify sends such news only to its phone
//! app. Additions are read from the playlists themselves. Savers and followers have no date, so
//! they are compared with the last look, and the first look reports nothing.

use super::LocalAudioEngine;
use crate::spotify::ProfilePerson;
use futures_util::StreamExt;
use librespot_core::Session;
use librespot_protocol::playlist4_external::SelectedListContent;
use librespot_protocol::playlist_permission::{GetMemberPermissionsResponse, PermissionLevel};
use protobuf::Message;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

const PAGE: usize = 500;
const LIST_TTL: i64 = 30 * 24 * 60 * 60;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const NEWS_DAYS: i64 = 60;
const MAX_NEWS: usize = 60;
const MAX_LISTS: usize = 100;
const MAX_PEOPLE: usize = 30;
const AT_ONCE: usize = 4;
const FOLLOWERS_BEHIND: u64 = 5;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedList {
    pub id: String,
    pub name: String,
    /// Only the owner hears who saved a list.
    pub owned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NewsKind {
    Added,
    Saved,
    Followed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonNews {
    pub id: String,
    pub kind: NewsKind,
    /// The account id, or none when Spotify only tells how many people saved a list.
    pub username: Option<String>,
    pub name: Option<String>,
    pub image_url: Option<String>,
    pub playlist_id: Option<String>,
    pub playlist_name: Option<String>,
    /// Songs added, or people who saved.
    pub count: u64,
    pub at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Addition {
    by: String,
    at_ms: i64,
}

/// A playlist as it was at one revision.
#[derive(Clone, Default, Serialize, Deserialize)]
struct ListPeople {
    revision: Vec<u8>,
    owner: String,
    additions: Vec<Addition>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Savers {
    count: u64,
    usernames: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Followers {
    count: u64,
    usernames: Vec<String>,
}

/// What the last look found.
#[derive(Default, Serialize, Deserialize)]
struct LastLook {
    savers: HashMap<String, Savers>,
    followers: Option<Followers>,
    news: Vec<PersonNews>,
}

fn account_id(user: &str) -> &str {
    user.strip_prefix("spotify:user:").unwrap_or(user).trim()
}

/// Songs one person added to a list on one day are one piece of news.
fn addition_news(list: &WatchedList, people: &ListPeople, me: &str, now_ms: i64) -> Vec<PersonNews> {
    let mut days: BTreeMap<(&str, i64), (u64, i64)> = BTreeMap::new();
    for added in &people.additions {
        let fresh = added.at_ms > now_ms - NEWS_DAYS * DAY_MS;
        if fresh && !added.by.is_empty() && added.by != me {
            let day = days.entry((&added.by, added.at_ms / DAY_MS)).or_default();
            day.0 += 1;
            day.1 = day.1.max(added.at_ms);
        }
    }
    days.into_iter()
        .map(|((by, _), (count, at_ms))| PersonNews {
            id: format!("added:{}:{by}:{at_ms}", list.id),
            kind: NewsKind::Added,
            username: Some(by.to_string()),
            name: None,
            image_url: None,
            playlist_id: Some(list.id.clone()),
            playlist_name: Some(list.name.clone()),
            count,
            at_ms,
        })
        .collect()
}

/// Numbers come as text in these answers.
fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn parse_savers(answer: &Value) -> Option<Savers> {
    let usernames = ["user", "userid"].iter().find_map(|key| {
        let names: Vec<String> = answer
            .get(key)?
            .as_array()?
            .iter()
            .filter_map(|user| Some(account_id(user.as_str()?).to_string()))
            .filter(|user| !user.is_empty())
            .collect();
        (!names.is_empty()).then_some(names)
    });
    Some(Savers { count: number(answer.get("count")?)?, usernames: usernames.unwrap_or_default() })
}

fn saver_news(list: &WatchedList, before: &Savers, now: &Savers, me: &str, now_ms: i64) -> Vec<PersonNews> {
    let more = now.count.saturating_sub(before.count);
    if more == 0 {
        return Vec::new();
    }
    let news = |username: Option<String>, count: u64| PersonNews {
        id: format!("saved:{}:{}:{now_ms}", list.id, username.as_deref().unwrap_or("")),
        kind: NewsKind::Saved,
        username,
        name: None,
        image_url: None,
        playlist_id: Some(list.id.clone()),
        playlist_name: Some(list.name.clone()),
        count,
        at_ms: now_ms,
    };
    // Spotify may name only some of them.
    let named: Vec<&String> = now
        .usernames
        .iter()
        .filter(|user| user.as_str() != me && !before.usernames.contains(user))
        .take(more as usize)
        .collect();
    let unnamed = more - named.len() as u64;
    named
        .into_iter()
        .map(|user| news(Some(user.clone()), 1))
        .chain((unnamed > 0).then(|| news(None, unnamed)))
        .collect()
}

impl Followers {
    /// Spotify counts a new follower a while before it lists them, so a few may be missing.
    fn is_whole(&self) -> bool {
        self.usernames.len() as u64 + FOLLOWERS_BEHIND >= self.count
    }
}

fn follower_news(before: &Followers, now: &Followers, now_ms: i64) -> Vec<PersonNews> {
    // A long list comes in part, and then another part of it is not news.
    let whole = now.is_whole() && before.is_whole();
    if !whole && now.count <= before.count {
        return Vec::new();
    }
    let new = now.usernames.iter().filter(|user| !before.usernames.contains(user));
    let limit = if whole { usize::MAX } else { (now.count - before.count) as usize };
    new.take(limit)
        .map(|user| PersonNews {
            id: format!("followed:{user}:{now_ms}"),
            kind: NewsKind::Followed,
            username: Some(user.clone()),
            name: None,
            image_url: None,
            playlist_id: None,
            playlist_name: None,
            count: 1,
            at_ms: now_ms,
        })
        .collect()
}

fn newest_first(mut news: Vec<PersonNews>, now_ms: i64) -> Vec<PersonNews> {
    news.retain(|n| n.at_ms > now_ms - NEWS_DAYS * DAY_MS);
    news.sort_by_key(|n| std::cmp::Reverse(n.at_ms));
    news.truncate(MAX_NEWS);
    news
}

/// The owner first, then everyone else once.
fn everyone(people: &ListPeople, members: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    std::iter::once(people.owner.clone())
        .chain(members)
        .chain(people.additions.iter().map(|a| a.by.clone()))
        .filter(|user| !user.is_empty() && seen.insert(user.clone()))
        .take(MAX_PEOPLE)
        .collect()
}

impl LocalAudioEngine {
    async fn list_people(&self, session: &Session, playlist_id: &str) -> Result<ListPeople, String> {
        let read = |from: usize, length: usize| async move {
            let path = format!("/playlist/v2/playlist/{playlist_id}?from={from}&length={length}");
            let bytes = session
                .spclient()
                .request(&http::Method::GET, &path, None, None)
                .await
                .map_err(|e| e.to_string())?;
            SelectedListContent::parse_from_bytes(&bytes).map_err(|e| e.to_string())
        };
        // A list that has not changed costs one small request.
        let key = format!("list_people_v1:{playlist_id}");
        let head = read(0, 1).await?;
        if let Some(Ok(Some(known))) = self.cache.as_ref().map(|c| c.get_cached_json::<ListPeople>(&key)) {
            if known.revision == head.revision() {
                return Ok(known);
            }
        }
        let mut people = ListPeople {
            revision: head.revision().to_vec(),
            owner: account_id(head.owner_username()).to_string(),
            additions: Vec::new(),
        };
        let mut from = 0;
        loop {
            let page = read(from, PAGE).await?;
            let count = page.contents.items.len();
            people.additions.extend(page.contents.items.iter().map(|item| Addition {
                by: account_id(item.attributes.added_by()).to_string(),
                at_ms: item.attributes.timestamp(),
            }));
            from += count;
            if count == 0 || from >= page.length().max(0) as usize {
                break;
            }
        }
        if let Some(cache) = &self.cache {
            let _ = cache.set_cached_json(&key, &people, LIST_TTL);
        }
        Ok(people)
    }

    /// Those who accepted an invitation, also when they have not added a song yet.
    async fn invited(&self, session: &Session, playlist_id: &str) -> Result<Vec<String>, String> {
        let path = format!("/playlist-permission/v1/playlist/{playlist_id}/permission/members");
        let bytes = session
            .spclient()
            .request(&http::Method::GET, &path, None, None)
            .await
            .map_err(|e| e.to_string())?;
        let answer = GetMemberPermissionsResponse::parse_from_bytes(&bytes).map_err(|e| e.to_string())?;
        let mut users: Vec<String> = answer
            .member_permissions
            .iter()
            .filter(|(_, p)| p.permission_level() == PermissionLevel::CONTRIBUTOR)
            .map(|(user, _)| account_id(user).to_string())
            .collect();
        users.sort();
        Ok(users)
    }

    async fn savers(&self, session: &Session, playlist_id: &str) -> Result<Savers, String> {
        let path = format!("/popcount/v2/playlist/{playlist_id}/count");
        let bytes = session
            .spclient()
            .request_as_json(&http::Method::GET, &path, None, None)
            .await
            .map_err(|e| e.to_string())?;
        let answer: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        parse_savers(&answer).ok_or_else(|| "sayı yok".to_string())
    }

    async fn followers(&self) -> Result<Followers, String> {
        let profile = self.fetch_spclient_user_profile().await?;
        if profile.followers.is_empty() && profile.followers_count > 0 {
            return Err("liste yok".to_string());
        }
        Ok(Followers {
            count: profile.followers_count,
            usernames: profile
                .followers
                .iter()
                .filter(|p| !p.is_artist)
                .map(|p| account_id(&p.uri).to_string())
                .collect(),
        })
    }

    /// The owner and everyone who can add or has added songs.
    pub async fn playlist_people(&self, playlist_id: &str) -> Result<Vec<ProfilePerson>, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let (people, invited) =
            tokio::join!(self.list_people(&session, playlist_id), self.invited(&session, playlist_id));
        let people = people?;
        let invited = invited.unwrap_or_else(|e| {
            // Only the owner can count on an answer.
            if people.owner == session.username() {
                log::warn!("playlist members: {e}");
            }
            Vec::new()
        });
        let session = &session;
        Ok(futures_util::stream::iter(everyone(&people, invited))
            .map(|user| async move {
                let known = self.person(session, &user).await;
                ProfilePerson {
                    uri: format!("spotify:user:{user}"),
                    image_url: known.as_ref().and_then(|p| p.image_url.clone()),
                    name: known.map_or(user, |p| p.name),
                    is_artist: false,
                }
            })
            .buffered(AT_ONCE)
            .collect()
            .await)
    }

    pub async fn people_news(&self, lists: Vec<WatchedList>) -> Result<Vec<PersonNews>, String> {
        let session = self.session().await.ok_or("Yerel oturum aktif değil")?;
        let me = session.username();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let key = format!("people_last_look:{me}");
        let mut last: LastLook = self
            .cache
            .as_ref()
            .and_then(|c| c.get_setting(&key).ok().flatten())
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let session = &session;
        let looks: Vec<_> = futures_util::stream::iter(lists.into_iter().take(MAX_LISTS))
            .map(|list| async move {
                let savers = async {
                    if list.owned { self.savers(session, &list.id).await.map(Some) } else { Ok(None) }
                };
                let (people, savers) = tokio::join!(self.list_people(session, &list.id), savers);
                (list, people, savers)
            })
            .buffer_unordered(AT_ONCE)
            .collect()
            .await;

        let mut news = Vec::new();
        // One of each kind is enough for the log.
        let mut failures: BTreeMap<&str, String> = BTreeMap::new();
        for (list, people, savers) in looks {
            match people {
                Ok(people) => news.extend(addition_news(&list, &people, &me, now_ms)),
                Err(e) => drop(failures.insert("songs", e)),
            }
            match savers {
                Ok(Some(savers)) => {
                    if let Some(before) = last.savers.get(&list.id) {
                        last.news.extend(saver_news(&list, before, &savers, &me, now_ms));
                    }
                    last.savers.insert(list.id, savers);
                }
                Ok(None) => {}
                Err(e) => drop(failures.insert("savers", e)),
            }
        }
        match self.followers().await {
            Ok(followers) => {
                if let Some(before) = &last.followers {
                    last.news.extend(follower_news(before, &followers, now_ms));
                }
                last.followers = Some(followers);
            }
            Err(e) => drop(failures.insert("followers", e)),
        }
        if !failures.is_empty() {
            log::warn!("people news: {failures:?}");
        }

        last.news = newest_first(std::mem::take(&mut last.news), now_ms);
        if let (Some(cache), Ok(raw)) = (&self.cache, serde_json::to_string(&last)) {
            let _ = cache.set_setting(&key, &raw);
        }
        news.extend(last.news);
        let news = newest_first(news, now_ms);
        Ok(futures_util::stream::iter(news)
            .map(|mut item| async move {
                if let Some(user) = &item.username {
                    let known = self.person(session, user).await;
                    item.image_url = known.as_ref().and_then(|p| p.image_url.clone());
                    item.name = known.map(|p| p.name);
                }
                item
            })
            .buffered(AT_ONCE)
            .collect()
            .await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list() -> WatchedList {
        WatchedList { id: "l".into(), name: "Liste".into(), owned: true }
    }

    fn savers(count: u64, users: &[&str]) -> Savers {
        Savers { count, usernames: users.iter().map(ToString::to_string).collect() }
    }

    fn followers(count: u64, users: &[&str]) -> Followers {
        Followers { count, usernames: users.iter().map(ToString::to_string).collect() }
    }

    fn names(news: &[PersonNews]) -> Vec<(Option<&str>, u64)> {
        news.iter().map(|n| (n.username.as_deref(), n.count)).collect()
    }

    #[test]
    fn songs_of_one_day_are_one_piece_of_news() {
        let now = 1000 * DAY_MS;
        let add = |by: &str, at_ms: i64| Addition { by: by.into(), at_ms };
        let people = ListPeople {
            additions: vec![
                add("friend", now - 10),
                add("friend", now - 5),
                add("me", now - 5),
                add("", now - 5),
                add("friend", now - 3 * DAY_MS),
                add("friend", now - 100 * DAY_MS),
            ],
            ..Default::default()
        };
        let news = newest_first(addition_news(&list(), &people, "me", now), now);
        assert_eq!(names(&news), [(Some("friend"), 2), (Some("friend"), 1)]);
        assert_eq!(news[0].at_ms, now - 5);
    }

    #[test]
    fn savers_are_named_as_far_as_spotify_names_them() {
        let news = |a: Savers, b: Savers| saver_news(&list(), &a, &b, "me", 1);
        assert!(news(savers(3, &[]), savers(3, &["a"])).is_empty());
        assert!(news(savers(3, &[]), savers(2, &[])).is_empty());
        assert_eq!(names(&news(savers(1, &[]), savers(3, &[]))), [(None, 2)]);
        let both = news(savers(1, &["a"]), savers(3, &["a", "b"]));
        assert_eq!(names(&both), [(Some("b"), 1), (None, 1)]);
    }

    #[test]
    fn another_part_of_a_long_follower_list_is_not_news() {
        let news = |a: Followers, b: Followers| follower_news(&a, &b, 1);
        assert!(news(followers(500, &["a"]), followers(500, &["b"])).is_empty());
        assert_eq!(names(&news(followers(500, &["a"]), followers(501, &["b", "c"]))), [(Some("b"), 1)]);
        assert_eq!(names(&news(followers(1, &["a"]), followers(1, &["b"]))), [(Some("b"), 1)]);
    }

    #[test]
    fn a_follower_who_is_counted_before_being_listed_is_news() {
        let before = followers(2, &["a", "b"]);
        let counted = followers(3, &["a", "b"]);
        let listed = followers(3, &["a", "b", "c"]);
        assert!(follower_news(&before, &counted, 1).is_empty());
        assert_eq!(names(&follower_news(&counted, &listed, 1)), [(Some("c"), 1)]);
        assert!(follower_news(&listed, &listed, 1).is_empty());
    }

    #[test]
    fn reads_the_saver_count() {
        assert_eq!(parse_savers(&json!({ "count": "12" })), Some(savers(12, &[])));
        let named = json!({ "count": 1, "user": ["spotify:user:a"] });
        assert_eq!(parse_savers(&named), Some(savers(1, &["a"])));
        assert_eq!(parse_savers(&json!({})), None);
    }

    #[test]
    fn the_owner_comes_first_and_nobody_twice() {
        let people = ListPeople {
            owner: "me".into(),
            additions: vec![
                Addition { by: "b".into(), at_ms: 1 },
                Addition { by: "me".into(), at_ms: 1 },
            ],
            ..Default::default()
        };
        assert_eq!(everyone(&people, vec!["a".into(), "b".into()]), ["me", "a", "b"]);
    }
}
