//! Opens anything shared from Spotify: web links, `spotify:` URIs, embed codes and short links.

use super::blend::BlendInvitation;
use super::jam::Jam;
use super::{
    fetch_episodes_batch, fetch_shows_batch, meta_playlist_to_summary, meta_track_to_item,
    LocalAudioEngine,
};
use crate::spotify::{PlaylistSummary, PodcastShow, TrackItem};
use librespot_core::SpotifyUri;
use librespot_metadata::{Metadata, Playlist as MetaPlaylist, Track as MetaTrack};
use serde::Serialize;
use std::time::Duration;

/// Playlists of a library can come with their owner in the address, as Spotify wrote it long ago.
/// Its friend activity passes that on, and nobody finds the name of the list with it.
pub(super) fn playlist_address(uri: &str) -> String {
    match uri.strip_prefix("spotify:user:").and_then(|rest| rest.split_once(":playlist:")) {
        Some((_, id)) => format!("spotify:playlist:{id}"),
        None => uri.to_string(),
    }
}

const SHORT_LINK_HOSTS: [&str; 2] = ["spotify.link", "spotify.app.link"];
const SHORT_LINK_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    Track,
    Album,
    Artist,
    Playlist,
    User,
    Show,
    Episode,
    /// An invitation to a Blend.
    Blend,
    /// An invitation to a Jam.
    Jam,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyLink {
    pub kind: LinkKind,
    pub id: String,
}

/// What a link points to, with enough to show it and act on it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkTarget {
    kind: LinkKind,
    id: String,
    uri: String,
    name: String,
    subtitle: String,
    image_url: Option<String>,
    playlist: Option<PlaylistSummary>,
    track: Option<TrackItem>,
    show: Option<PodcastShow>,
    blend: Option<BlendInvitation>,
    jam: Option<Jam>,
}

impl LinkKind {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "track" => Self::Track,
            "album" => Self::Album,
            "artist" => Self::Artist,
            "playlist" => Self::Playlist,
            "user" => Self::User,
            "show" => Self::Show,
            "episode" => Self::Episode,
            "blend" => Self::Blend,
            "socialsession" => Self::Jam,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Album => "album",
            Self::Artist => "artist",
            Self::Playlist => "playlist",
            Self::User => "user",
            Self::Show => "show",
            Self::Episode => "episode",
            Self::Blend => "blend",
            Self::Jam => "socialsession",
        }
    }
}

impl SpotifyLink {
    fn uri(&self) -> String {
        format!("spotify:{}:{}", self.kind.name(), self.id)
    }

    fn from_segments<'a>(segments: impl Iterator<Item = &'a str>) -> Option<Self> {
        let mut segments = segments
            .filter(|s| !s.is_empty() && !s.starts_with("intl-") && !s.starts_with("embed"));
        let kind = LinkKind::from_name(segments.next()?)?;
        let id = segments.next()?;
        if kind == LinkKind::User {
            // Old playlist links name the owner first: user/{name}/playlist/{id}.
            if segments.next() == Some("playlist") {
                return Self::from_segments(["playlist", segments.next()?].into_iter());
            }
            return Some(Self { kind, id: id.to_string() });
        }
        if matches!(kind, LinkKind::Blend | LinkKind::Jam) {
            // socialsession/{id}, blend/taste-match/{id}, or blend/invitation/{id} in older ones.
            let id = if kind == LinkKind::Blend { segments.next()? } else { id };
            let valid = id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
            return valid.then(|| Self { kind, id: id.to_string() });
        }
        let valid = id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric());
        valid.then(|| Self { kind, id: id.to_string() })
    }
}

/// Finds the first Spotify link in a text, which may be a whole message or an embed code.
pub fn parse_link(text: &str) -> Option<SpotifyLink> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '(' | ')'))
        .find_map(|word| {
            let lower = word.to_ascii_lowercase();
            if let Some(at) = lower.find("spotify:") {
                let rest = word[at + "spotify:".len()..].split(['?', '#']).next()?;
                return SpotifyLink::from_segments(rest.split(':'));
            }
            let host = ["open.spotify.com/", "play.spotify.com/"]
                .into_iter()
                .find_map(|host| lower.find(host).map(|at| at + host.len()))?;
            let path = word[host..].split(['?', '#']).next()?;
            SpotifyLink::from_segments(path.split('/'))
        })
}

/// The address of a `spotify.link` short link in a text.
fn short_link(text: &str) -> Option<url::Url> {
    text.split_whitespace().find_map(|word| {
        let full = if word.contains("://") { word.to_string() } else { format!("https://{word}") };
        let url = url::Url::parse(&full).ok()?;
        let known = url.host_str().is_some_and(|host| SHORT_LINK_HOSTS.contains(&host));
        (known && url.scheme() == "https").then_some(url)
    })
}

pub fn is_link(text: &str) -> bool {
    parse_link(text).is_some() || short_link(text).is_some()
}

impl LocalAudioEngine {
    /// What to play for a link. People have nothing to play.
    pub async fn playable_uri(&self, text: &str) -> Result<String, String> {
        let link = match (parse_link(text), short_link(text)) {
            (Some(link), _) => link,
            (None, Some(url)) => self.follow_short_link(url).await?,
            (None, None) => return Err("Bu bir Spotify bağlantısına benzemiyor.".to_string()),
        };
        if link.kind == LinkKind::User {
            return Err("Bir profil çalınamaz.".to_string());
        }
        if link.kind == LinkKind::Blend {
            return Err("Bir Blend daveti çalınamaz.".to_string());
        }
        if link.kind == LinkKind::Jam {
            return Err("Bir Jam daveti çalınamaz.".to_string());
        }
        Ok(link.uri())
    }

    async fn follow_short_link(&self, url: url::Url) -> Result<SpotifyLink, String> {
        let failed = "Kısa bağlantı açılamadı. Uzun Spotify bağlantısını yapıştırmayı dene.";
        let response = self
            .http
            .get(url)
            .timeout(SHORT_LINK_TIMEOUT)
            .send()
            .await
            .map_err(|_| failed.to_string())?;
        if let Some(link) = parse_link(response.url().as_str()) {
            return Ok(link);
        }
        // Some of them lead to a page that sends the browser on.
        let page = response.text().await.map_err(|_| failed.to_string())?;
        parse_link(&page).ok_or_else(|| failed.to_string())
    }

    pub async fn resolve_link(&self, text: &str) -> Result<LinkTarget, String> {
        let link = match (parse_link(text), short_link(text)) {
            (Some(link), _) => link,
            (None, Some(url)) => self.follow_short_link(url).await?,
            (None, None) => return Err("Bu bir Spotify bağlantısına benzemiyor.".to_string()),
        };
        self.describe_link(link).await
    }

    async fn describe_link(&self, link: SpotifyLink) -> Result<LinkTarget, String> {
        let session = self
            .session()
            .await
            .ok_or("Spotify bağlantısı henüz hazır değil. Birazdan yeniden dene.")?;
        let uri = link.uri();
        let missing = || "Bu bağlantıdaki içerik bulunamadı. Gizli veya silinmiş olabilir.".to_string();
        let mut target = LinkTarget {
            kind: link.kind,
            id: link.id.clone(),
            uri: uri.clone(),
            name: String::new(),
            subtitle: String::new(),
            image_url: None,
            playlist: None,
            track: None,
            show: None,
            blend: None,
            jam: None,
        };
        if link.kind == LinkKind::User {
            let profile = self
                .fetch_spclient_profile_for(Some(&link.id))
                .await
                .map_err(|_| missing())?;
            target.name = profile.name;
            target.subtitle = crate::i18n::tr_with("{0} takipçi", &[&profile.followers_count]);
            target.image_url = profile.image_url;
            return Ok(target);
        }
        if link.kind == LinkKind::Blend {
            let invitation = self.blend_invitation(&link.id).await?;
            target.name = invitation.title.clone();
            target.subtitle = invitation.subtitle.clone();
            target.image_url = invitation.inviter.as_ref().and_then(|p| p.image_url.clone());
            target.blend = Some(invitation);
            return Ok(target);
        }
        if link.kind == LinkKind::Jam {
            target.name = "Jam".to_string();
            target.jam = Some(self.jam_invitation(&link.id).await?);
            return Ok(target);
        }

        let parsed = SpotifyUri::from_uri(&uri).map_err(|_| missing())?;
        match link.kind {
            LinkKind::Playlist => {
                let playlist =
                    MetaPlaylist::get(&session, &parsed).await.map_err(|_| missing())?;
                let mut summary = meta_playlist_to_summary(playlist);
                let owner = self
                    .display_name(&session, &summary.owner_name)
                    .await
                    .unwrap_or_else(|| summary.owner_name.clone());
                target.name = summary.name.clone();
                target.subtitle = crate::i18n::tr_with("{0} • {1} parça", &[&owner, &summary.track_count]);
                target.image_url = summary.image_url.clone();
                if session.username() != summary.owner_name {
                    summary.owner_name = owner;
                }
                target.playlist = Some(summary);
            }
            LinkKind::Track => {
                let track = MetaTrack::get(&session, &parsed).await.map_err(|_| missing())?;
                let track = meta_track_to_item(track);
                target.name = track.name.clone();
                target.subtitle = track.artists.join(", ");
                target.image_url = track.album_image_url.clone();
                target.track = Some(track);
            }
            LinkKind::Album => {
                let album = self.fetch_spclient_album(&uri).await.map_err(|_| missing())?;
                let artists: Vec<String> = album.artists.into_iter().map(|a| a.name).collect();
                target.subtitle = format!("{} • {}", artists.join(", "), album.release_date);
                target.name = album.name;
                target.image_url = album.image_url;
            }
            LinkKind::Artist => {
                let artist = self.fetch_spclient_artist(&uri).await.map_err(|_| missing())?;
                target.name = artist.name;
                target.image_url = artist.image_url;
            }
            LinkKind::Show => {
                let show = fetch_shows_batch(&session, vec![parsed]).await.pop().ok_or_else(missing)?;
                target.name = show.name.clone();
                target.subtitle = show.publisher.clone();
                target.image_url = show.image_url.clone();
                target.show = Some(show);
            }
            LinkKind::Episode => {
                let episode =
                    fetch_episodes_batch(&session, vec![parsed]).await.pop().ok_or_else(missing)?;
                target.name = episode.name.clone();
                target.subtitle = episode.release_date.clone();
                target.image_url = episode.image_url.clone();
                target.track = Some(episode.into());
            }
            LinkKind::User | LinkKind::Blend | LinkKind::Jam => unreachable!("handled above"),
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "37i9dQZF1DXcBWIGoYBM5M";

    fn link(kind: LinkKind, id: &str) -> Option<SpotifyLink> {
        Some(SpotifyLink { kind, id: id.to_string() })
    }

    #[test]
    fn a_playlist_has_one_address() {
        assert_eq!(playlist_address("spotify:user:me:playlist:x"), "spotify:playlist:x");
        for uri in ["spotify:playlist:x", "spotify:user:me:collection", "spotify:album:x"] {
            assert_eq!(playlist_address(uri), uri);
        }
    }

    #[test]
    fn reads_web_links_in_all_their_forms() {
        for text in [
            format!("https://open.spotify.com/playlist/{ID}"),
            format!("open.spotify.com/playlist/{ID}?si=abc123"),
            format!("https://open.spotify.com/intl-tr/playlist/{ID}?si=1&pt=2"),
            format!("https://open.spotify.com/embed/playlist/{ID}?utm_source=generator"),
            format!("https://open.spotify.com/user/someone/playlist/{ID}"),
            format!("spotify:playlist:{ID}"),
            format!("spotify:user:someone:playlist:{ID}"),
            format!("Şunu dinle: https://open.spotify.com/playlist/{ID} çok iyi"),
            format!("<iframe src=\"https://open.spotify.com/embed/playlist/{ID}?theme=0\" width=\"100%\"></iframe>"),
        ] {
            assert_eq!(parse_link(&text), link(LinkKind::Playlist, ID), "{text}");
        }
    }

    #[test]
    fn reads_every_kind() {
        for (name, kind) in [
            ("track", LinkKind::Track),
            ("album", LinkKind::Album),
            ("artist", LinkKind::Artist),
            ("show", LinkKind::Show),
            ("episode", LinkKind::Episode),
        ] {
            assert_eq!(parse_link(&format!("spotify:{name}:{ID}")), link(kind, ID));
            assert_eq!(parse_link(&format!("https://open.spotify.com/{name}/{ID}")), link(kind, ID));
        }
        assert_eq!(
            parse_link("https://open.spotify.com/user/melih.42?si=x"),
            link(LinkKind::User, "melih.42")
        );
    }

    #[test]
    fn reads_an_invitation_to_a_blend() {
        for text in [
            "https://open.spotify.com/blend/taste-match/4f0a9be2c1?si=x",
            "https://open.spotify.com/intl-tr/blend/invitation/4f0a9be2c1",
        ] {
            assert_eq!(parse_link(text), link(LinkKind::Blend, "4f0a9be2c1"), "{text}");
        }
        assert_eq!(parse_link("https://open.spotify.com/blend/taste-match/"), None);
    }

    #[test]
    fn reads_an_invitation_to_a_jam() {
        for text in [
            "https://open.spotify.com/socialsession/6aUOeCRYpNipAG6Lf3wNiF?si=x",
            "https://open.spotify.com/intl-tr/socialsession/6aUOeCRYpNipAG6Lf3wNiF",
            "spotify:socialsession:6aUOeCRYpNipAG6Lf3wNiF",
        ] {
            assert_eq!(parse_link(text), link(LinkKind::Jam, "6aUOeCRYpNipAG6Lf3wNiF"), "{text}");
        }
    }

    #[test]
    fn ignores_everything_else() {
        for text in [
            "",
            "tarkan",
            "spotify:",
            "spotify:playlist:short",
            "https://open.spotify.com/",
            "https://open.spotify.com/playlist/../../etc",
            "https://example.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
        ] {
            assert_eq!(parse_link(text), None, "{text}");
        }
    }

    #[test]
    fn follows_only_spotifys_own_short_links() {
        assert!(short_link("https://spotify.link/AbCdEf").is_some());
        assert!(short_link("spotify.link/AbCdEf").is_some());
        assert!(short_link("http://spotify.link/AbCdEf").is_none());
        assert!(short_link("https://spotify.link.example.com/AbCdEf").is_none());
        assert!(short_link("https://example.com/spotify.link").is_none());
    }
}
