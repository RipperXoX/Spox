//! Blends: playlists that Spotify makes every day from what two or more people listen to. An
//! invitation is a link. The playlist exists once someone else has joined with it.

use super::{encode_path_segment, LocalAudioEngine, normalize_spotify_image_url};
use super::ask::Refusal;
use crate::commands::AppState;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;

const INVITATIONS: &str = "https://spclient.wg.spotify.com/blend-invitation";
const WRITER: &str = "https://spclient.wg.spotify.com/blend-writer";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlendMember {
    uri: String,
    name: String,
    pub(super) image_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InvitationState {
    /// The user's own invitation, which nobody has taken yet.
    Waiting,
    Open,
    Joined,
    Full,
    Gone,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlendInvitation {
    state: InvitationState,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) inviter: Option<BlendMember>,
    members: Vec<BlendMember>,
    playlist_uri: Option<String>,
}

/// How well the tastes of the members fit, in the words of Spotify.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TasteMatch {
    title: String,
    detail: String,
    /// Short previews that Spotify plays with the story.
    intro_audio: Option<String>,
    song_audio: Option<String>,
    song_image: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blend {
    members: Vec<BlendMember>,
    /// Adds another person.
    invite_link: Option<String>,
    taste: Option<TasteMatch>,
}

fn text(value: &Value, path: &str) -> Option<String> {
    let text = value.pointer(path)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn parse_member(value: &Value) -> Option<BlendMember> {
    let username = text(value, "/username")?;
    Some(BlendMember {
        name: text(value, "/name").unwrap_or_else(|| username.clone()),
        uri: format!("spotify:user:{username}"),
        image_url: text(value, "/image_url").as_deref().and_then(normalize_spotify_image_url),
    })
}

fn parse_members(root: &Value) -> Vec<BlendMember> {
    let members = root.get("members").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    members.iter().filter_map(parse_member).collect()
}

fn parse_invitation(root: &Value) -> Option<BlendInvitation> {
    let state = match root.get("page_type")?.as_str()? {
        "PENDING_INVITATION" => InvitationState::Waiting,
        "READY_TO_JOIN_EMPTY_BLEND" | "READY_TO_JOIN_ALREADY_CREATED_BLEND" => InvitationState::Open,
        "ALREADY_JOINED" => InvitationState::Joined,
        "MAX_MEMBERS" => InvitationState::Full,
        "DELETED" => InvitationState::Gone,
        other => {
            log::warn!("blend: unknown invitation page {other}");
            return None;
        }
    };
    Some(BlendInvitation {
        state,
        title: text(root, "/title").unwrap_or_else(|| "Blend".to_string()),
        subtitle: text(root, "/subtitle").unwrap_or_default(),
        inviter: root.get("recipient").and_then(parse_member),
        members: parse_members(root),
        playlist_uri: text(root, "/playlist_uri"),
    })
}

fn parse_taste(root: &Value) -> Option<TasteMatch> {
    let title = text(root, "/intro_story/title1/text").or_else(|| text(root, "/stories/0/subtitle/text"))?;
    let detail = text(root, "/stories/0/body/text").or_else(|| text(root, "/intro_story/subtitle1/text"));
    let preview = |path| text(root, path).filter(|url| url.starts_with("https://p.scdn.co/"));
    Some(TasteMatch {
        title,
        detail: detail.unwrap_or_default(),
        intro_audio: preview("/intro_story/audio_uri"),
        song_audio: preview("/stories/0/audio_uri"),
        song_image: text(root, "/stories/0/image").as_deref().and_then(normalize_spotify_image_url),
    })
}

/// The part of an answer that Spox needs was not there.
fn unreadable() -> String {
    "Spotify'dan beklenmeyen bir yanıt geldi.".to_string()
}

fn refused(refusal: Refusal) -> String {
    match refusal.status {
        0 => "Spotify'a ulaşılamadı. Bağlantını kontrol et.",
        404 | 410 => "Bu Blend artık yok ya da bağlantısı geçersiz.",
        _ => "Spotify bu Blend isteğini kabul etmedi.",
    }
    .to_string()
}

impl LocalAudioEngine {
    pub(super) async fn blend_invitation(&self, id: &str) -> Result<BlendInvitation, String> {
        let url = format!("{INVITATIONS}/v3/view-invitation/{}", encode_path_segment(id));
        let answer = self.ask("blend invitation", reqwest::Method::GET, url, None).await.map_err(refused)?;
        parse_invitation(&answer).ok_or_else(unreadable)
    }

    async fn new_blend_link(&self) -> Result<String, String> {
        let url = format!("{INVITATIONS}/v1/generate");
        // The front of this service refuses a request to write that has no body.
        let answer = self.ask("blend new", reqwest::Method::POST, url, Some(json!({}))).await.map_err(refused)?;
        text(&answer, "/invite").ok_or_else(unreadable)
    }

    async fn join_blend(&self, id: &str) -> Result<String, String> {
        let url = format!("{INVITATIONS}/v2/join/{}", encode_path_segment(id));
        let answer = self.ask("blend join", reqwest::Method::PUT, url, Some(json!({}))).await.map_err(refused)?;
        text(&answer, "/playlist_uri").ok_or_else(unreadable)
    }

    /// `None` for a playlist that is not a Blend.
    async fn blend(&self, playlist_id: &str) -> Result<Option<Blend>, String> {
        let id = encode_path_segment(playlist_id);
        let get = |what, page: &str| {
            self.ask(what, reqwest::Method::GET, format!("{INVITATIONS}/v3/{page}/{id}"), None)
        };
        let group = match get("blend members", "get-invitation").await {
            Ok(group) => group,
            // These say nothing about the playlist: signed out, too slow and too many requests.
            Err(refusal @ Refusal { status: 401 | 408 | 429 }) => return Err(refused(refusal)),
            Err(Refusal { status: 400..=499 }) => return Ok(None),
            Err(refusal) => return Err(refused(refusal)),
        };
        let members = parse_members(&group);
        if members.is_empty() {
            return Ok(None);
        }
        let taste = get("blend taste", "data-stories").await.ok().as_ref().and_then(parse_taste);
        Ok(Some(Blend { members, invite_link: text(&group, "/invitation_link"), taste }))
    }
}

/// The lists in the library and among the mixes are not what they were.
fn forget_lists(state: &AppState) {
    for prefix in ["playlists_v2:", "playlists:", "mixes_v1"] {
        let _ = state.cache.delete_by_prefix(prefix);
    }
}

/// Makes an invitation and gives its link.
#[tauri::command]
pub async fn create_blend(state: State<'_, AppState>) -> Result<String, String> {
    state.audio.new_blend_link().await
}

/// Gives the address of the playlist.
#[tauri::command]
pub async fn join_blend(state: State<'_, AppState>, invitation_id: String) -> Result<String, String> {
    let playlist = state.audio.join_blend(&invitation_id).await?;
    forget_lists(&state);
    Ok(playlist)
}

#[tauri::command]
pub async fn get_blend(state: State<'_, AppState>, playlist_id: String) -> Result<Option<Blend>, String> {
    state.audio.blend(&playlist_id).await
}

#[tauri::command]
pub async fn rename_blend(state: State<'_, AppState>, playlist_id: String, name: String) -> Result<(), String> {
    let url = format!("{WRITER}/v1/rename/{}", encode_path_segment(&playlist_id));
    let body = json!({ "name": name.trim() });
    state.audio.ask("blend rename", reqwest::Method::PUT, url, Some(body)).await.map_err(refused)?;
    forget_lists(&state);
    Ok(())
}

#[tauri::command]
pub async fn leave_blend(state: State<'_, AppState>, playlist_id: String) -> Result<(), String> {
    let url = format!("{INVITATIONS}/v1/leave");
    let body = json!({ "playlist_uri": format!("spotify:playlist:{playlist_id}") });
    state.audio.ask("blend leave", reqwest::Method::PUT, url, Some(body)).await.map_err(refused)?;
    forget_lists(&state);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_invitation() {
        let invitation = parse_invitation(&json!({
            "page_type": "READY_TO_JOIN_EMPTY_BLEND",
            "title": "İpek + ?",
            "recipient": { "username": "ipek", "name": "İpek", "image_url": "" },
            "members": [{ "username": "ipek", "name": "İpek" }, { "name": "no account" }],
            "playlist_uri": "",
        }))
        .unwrap();
        assert_eq!(invitation.state, InvitationState::Open);
        assert_eq!(invitation.inviter.unwrap().uri, "spotify:user:ipek");
        assert_eq!(invitation.members.len(), 1);
        assert!(invitation.members[0].image_url.is_none());
        assert!(invitation.playlist_uri.is_none());
    }

    #[test]
    fn an_unknown_page_is_not_an_invitation() {
        assert!(parse_invitation(&json!({ "page_type": "SOMETHING_NEW" })).is_none());
        assert!(parse_invitation(&Value::Null).is_none());
    }

    #[test]
    fn reads_how_well_the_tastes_fit() {
        let taste = parse_taste(&json!({
            "intro_story": {
                "title1": { "text": "%87 uyum" }, "subtitle1": { "text": "Harika" },
                "audio_uri": "https://p.scdn.co/mp3-preview/a",
            },
            "stories": [{ "audio_uri": "https://example.com/a", "body": { "text": "Sizi buluşturan şarkı: Gitsem Diyorum" } }],
        }))
        .unwrap();
        assert_eq!(taste.title, "%87 uyum");
        assert_eq!(taste.detail, "Sizi buluşturan şarkı: Gitsem Diyorum");
        assert_eq!(taste.intro_audio.as_deref(), Some("https://p.scdn.co/mp3-preview/a"));
        assert_eq!(taste.song_audio, None);
        assert_eq!(parse_taste(&json!({ "stories": [] })), None);
    }
}
