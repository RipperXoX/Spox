//! Puts the card into OBS over its own remote connection (obs-websocket, part of OBS since 28).
//!
//! The connection stays on this computer. OBS asks for a password that it keeps in a file of the
//! same user. It is read when the user presses the button, used once and not stored.

use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

const DEFAULT_PORT: u16 = 4455;
const WITHIN: Duration = Duration::from_secs(8);
const NAME: &str = "Spox";
/// The answer of OBS when there already is a source with that name.
const ALREADY_EXISTS: u64 = 601;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    Added,
    /// It was there already and got the right size and place.
    Adjusted,
    /// OBS is not open.
    Closed,
    /// OBS does not take connections. The user has to allow that in OBS.
    Off,
    /// OBS wants another password than the one in its file.
    Password,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkResult {
    pub state: LinkState,
    pub scene: String,
    /// Further Spox cards in the scene that were hidden, or there would be two on top of each other.
    pub hidden: usize,
    pub detail: String,
}

impl From<LinkState> for LinkResult {
    fn from(state: LinkState) -> Self {
        Self { state, scene: String::new(), hidden: 0, detail: String::new() }
    }
}

enum Problem {
    Unreachable,
    Password,
    /// The number and the words of OBS.
    Refused(u64, String),
    Other(String),
}

impl From<tokio_tungstenite::tungstenite::Error> for Problem {
    fn from(error: tokio_tungstenite::tungstenite::Error) -> Self {
        Self::Other(error.to_string())
    }
}

#[derive(Default)]
struct Config {
    port: Option<u16>,
    password: Option<String>,
    enabled: Option<bool>,
}

fn config_file() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(not(windows))]
    let base = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support");
    Some(base.join("obs-studio/plugin_config/obs-websocket/config.json"))
}

fn read_config(text: &str) -> Config {
    let config: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    Config {
        port: config["server_port"].as_u64().and_then(|port| u16::try_from(port).ok()),
        password: config["server_password"].as_str().map(str::to_owned),
        enabled: config["server_enabled"].as_bool(),
    }
}

pub async fn put_card_into_obs(link: &str) -> LinkResult {
    let config = config_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| read_config(&text))
        .unwrap_or_default();
    let port = config.port.unwrap_or(DEFAULT_PORT);
    let work = put_card(port, config.password.as_deref().unwrap_or(""), link);
    match tokio::time::timeout(WITHIN, work).await {
        Ok(Ok(result)) => result,
        Ok(Err(Problem::Unreachable)) if config.enabled == Some(true) => LinkState::Closed.into(),
        Ok(Err(Problem::Unreachable)) => LinkState::Off.into(),
        Ok(Err(Problem::Password)) => LinkState::Password.into(),
        Ok(Err(Problem::Refused(_, detail) | Problem::Other(detail))) => {
            LinkResult { detail, ..LinkState::Failed.into() }
        }
        Err(_) => LinkState::Failed.into(),
    }
}

fn digest(first: &str, second: &str) -> String {
    STANDARD.encode(Sha256::new().chain_update(first).chain_update(second).finalize())
}

struct Obs {
    socket: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    asked: u64,
}

impl Obs {
    async fn connect(port: u16, password: &str) -> Result<Self, Problem> {
        let (socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}"))
            .await
            .map_err(|_| Problem::Unreachable)?;
        let mut obs = Self { socket, asked: 0 };
        let hello = obs.next(0).await?;
        let mut identify = json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
        let wanted = &hello["authentication"];
        if let (Some(salt), Some(challenge)) = (wanted["salt"].as_str(), wanted["challenge"].as_str()) {
            identify["authentication"] = digest(&digest(password, salt), challenge).into();
        }
        obs.send(1, identify).await?;
        obs.next(2).await?;
        Ok(obs)
    }

    async fn send(&mut self, op: u8, data: Value) -> Result<(), Problem> {
        Ok(self.socket.send(Message::text(json!({ "op": op, "d": data }).to_string())).await?)
    }

    /// The next message of this kind.
    async fn next(&mut self, op: u8) -> Result<Value, Problem> {
        while let Some(message) = self.socket.next().await {
            match message? {
                Message::Text(text) => {
                    let mut message: Value = serde_json::from_str(&text).unwrap_or_default();
                    if message["op"] == op {
                        return Ok(message["d"].take());
                    }
                }
                // 4009: the password was wrong.
                Message::Close(Some(frame)) if u16::from(frame.code) == 4009 => return Err(Problem::Password),
                Message::Close(_) => break,
                _ => {}
            }
        }
        Err(Problem::Other("connection closed".to_string()))
    }

    async fn ask(&mut self, request: &str, data: Value) -> Result<Value, Problem> {
        self.asked += 1;
        let id = self.asked.to_string();
        self.send(6, json!({ "requestType": request, "requestId": id, "requestData": data })).await?;
        loop {
            let mut answer = self.next(7).await?;
            if answer["requestId"] != id.as_str() {
                continue;
            }
            let status = &answer["requestStatus"];
            if status["result"] == true {
                return Ok(answer["responseData"].take());
            }
            let words = status["comment"].as_str().unwrap_or(request).to_string();
            return Err(Problem::Refused(status["code"].as_u64().unwrap_or(0), words));
        }
    }
}

fn is_our_link(url: &str) -> bool {
    let port = super::obs::DEFAULT_OBS_PORT;
    ["127.0.0.1", "localhost"].iter().any(|host| {
        url.strip_prefix(&format!("http://{host}:{port}")).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

struct Placed {
    id: u64,
    name: String,
    shown: bool,
}

/// The card fills the canvas and is invisible where it is empty, so size and place are up to Spox.
async fn put_card(port: u16, password: &str, link: &str) -> Result<LinkResult, Problem> {
    let mut obs = Obs::connect(port, password).await?;
    let canvas = obs.ask("GetVideoSettings", json!({})).await?;
    let (width, height) = (&canvas["baseWidth"], &canvas["baseHeight"]);
    let settings = json!({ "url": link, "width": width, "height": height });
    let current = obs.ask("GetCurrentProgramScene", json!({})).await?;
    let scene = current["sceneName"]
        .as_str()
        .or_else(|| current["currentProgramSceneName"].as_str())
        .unwrap_or_default()
        .to_string();

    let mut ours = Vec::new();
    let inputs = obs.ask("GetInputList", json!({ "inputKind": "browser_source" })).await?;
    for input in inputs["inputs"].as_array().into_iter().flatten() {
        let Some(name) = input["inputName"].as_str() else { continue };
        let found = obs.ask("GetInputSettings", json!({ "inputName": name })).await?;
        if found["inputSettings"]["url"].as_str().is_some_and(is_our_link) {
            ours.push(name.to_string());
        }
    }

    let Some(first) = ours.first().cloned() else {
        // The name may belong to a source of another kind.
        for number in 1..20 {
            let name = if number == 1 { NAME.to_string() } else { format!("{NAME} {number}") };
            let create = json!({
                "sceneName": scene, "inputName": name, "inputKind": "browser_source",
                "inputSettings": settings, "sceneItemEnabled": true,
            });
            match obs.ask("CreateInput", create).await {
                Err(Problem::Refused(ALREADY_EXISTS, _)) => {}
                Err(problem) => return Err(problem),
                Ok(_) => return Ok(LinkResult { scene, ..LinkState::Added.into() }),
            }
        }
        return Err(Problem::Other(format!("the name {NAME} is taken")));
    };

    let items = obs.ask("GetSceneItemList", json!({ "sceneName": scene })).await?;
    let mut placed: Vec<Placed> = items["sceneItems"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let name = item["sourceName"].as_str().filter(|name| ours.iter().any(|our| our == name))?;
            Some(Placed {
                id: item["sceneItemId"].as_u64()?,
                name: name.to_string(),
                shown: item["sceneItemEnabled"].as_bool().unwrap_or(true),
            })
        })
        .collect();
    // One that is seen now comes first.
    placed.sort_by_key(|item| !item.shown);
    let (id, name) = match placed.first() {
        Some(item) => (item.id, item.name.clone()),
        None => {
            let made = json!({ "sceneName": scene, "sourceName": first, "sceneItemEnabled": true });
            let made = obs.ask("CreateSceneItem", made).await?;
            (made["sceneItemId"].as_u64().unwrap_or(0), first)
        }
    };

    obs.ask("SetInputSettings", json!({ "inputName": name, "inputSettings": settings, "overlay": true })).await?;
    let transform = json!({
        "positionX": 0, "positionY": 0, "rotation": 0, "scaleX": 1, "scaleY": 1, "alignment": 5,
        "boundsType": "OBS_BOUNDS_NONE", "cropLeft": 0, "cropRight": 0, "cropTop": 0, "cropBottom": 0,
    });
    let item = json!({ "sceneName": scene, "sceneItemId": id, "sceneItemTransform": transform });
    obs.ask("SetSceneItemTransform", item).await?;
    obs.ask("SetSceneItemEnabled", json!({ "sceneName": scene, "sceneItemId": id, "sceneItemEnabled": true })).await?;
    // A page from before an update does not know of it. The card is right without this too.
    let _ = obs
        .ask("PressInputPropertiesButton", json!({ "inputName": name, "propertyName": "refreshnocache" }))
        .await;

    let mut hidden = 0;
    for other in placed.iter().skip(1).filter(|item| item.shown) {
        let off = json!({ "sceneName": scene, "sceneItemId": other.id, "sceneItemEnabled": false });
        obs.ask("SetSceneItemEnabled", off).await?;
        hidden += 1;
    }
    Ok(LinkResult { scene, hidden, ..LinkState::Adjusted.into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};

    const LINK: &str = "http://127.0.0.1:17492/obs";
    type Asked = Arc<Mutex<Vec<(String, Value)>>>;

    /// An OBS with the password "secret". `answer` gives what a request returns, or a code.
    async fn fake_obs(answer: fn(&str, &Value) -> Result<Value, u64>) -> (u16, Asked) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Asked::default();
        let log = Arc::clone(&asked);
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let hello = json!({ "op": 0, "d": { "rpcVersion": 1, "authentication": { "challenge": "c", "salt": "s" } } });
            socket.send(Message::text(hello.to_string())).await.unwrap();
            while let Some(Ok(Message::Text(text))) = socket.next().await {
                let message: Value = serde_json::from_str(&text).unwrap();
                let data = &message["d"];
                if message["op"] == 1 {
                    if data["authentication"] != digest(&digest("secret", "s"), "c") {
                        let frame = CloseFrame { code: CloseCode::from(4009), reason: "".into() };
                        let _ = socket.close(Some(frame)).await;
                        return;
                    }
                    let ready = json!({ "op": 2, "d": { "negotiatedRpcVersion": 1 } });
                    socket.send(Message::text(ready.to_string())).await.unwrap();
                    continue;
                }
                let request = data["requestType"].as_str().unwrap();
                log.lock().unwrap().push((request.to_string(), data["requestData"].clone()));
                let (status, given) = match answer(request, &data["requestData"]) {
                    Ok(given) => (json!({ "result": true, "code": 100 }), given),
                    Err(code) => (json!({ "result": false, "code": code, "comment": "no" }), Value::Null),
                };
                let reply = json!({ "op": 7, "d": { "requestType": request, "requestId": data["requestId"], "requestStatus": status, "responseData": given } });
                socket.send(Message::text(reply.to_string())).await.unwrap();
            }
        });
        (port, asked)
    }

    fn basics(request: &str) -> Value {
        match request {
            "GetVideoSettings" => json!({ "baseWidth": 2560, "baseHeight": 1440 }),
            "GetCurrentProgramScene" => json!({ "currentProgramSceneName": "Oyun" }),
            _ => json!({}),
        }
    }

    fn requests(asked: &Asked, name: &str) -> Vec<Value> {
        asked.lock().unwrap().iter().filter(|(request, _)| request == name).map(|(_, data)| data.clone()).collect()
    }

    #[tokio::test]
    async fn adds_the_card_as_big_as_the_canvas() {
        let (port, asked) = fake_obs(|request, data| match request {
            "GetInputList" => Ok(json!({ "inputs": [{ "inputName": "Sohbet" }] })),
            "GetInputSettings" => Ok(json!({ "inputSettings": { "url": "https://example.com/obs" } })),
            "CreateInput" if data["inputName"] == "Spox" => Err(ALREADY_EXISTS),
            _ => Ok(basics(request)),
        })
        .await;
        let done = put_card(port, "secret", LINK).await.ok().unwrap();
        assert_eq!((done.state, done.scene.as_str(), done.hidden), (LinkState::Added, "Oyun", 0));
        let created = requests(&asked, "CreateInput");
        assert_eq!(created[1]["inputName"], "Spox 2");
        assert_eq!(created[1]["inputSettings"], json!({ "url": LINK, "width": 2560, "height": 1440 }));
        assert!(requests(&asked, "SetInputSettings").is_empty());
    }

    #[tokio::test]
    async fn puts_an_old_card_right_and_hides_a_second_one() {
        let (port, asked) = fake_obs(|request, data| match request {
            "GetInputList" => Ok(json!({ "inputs": [
                { "inputName": "Sohbet" }, { "inputName": "Tarayıcı" }, { "inputName": "Tarayıcı 3" }, { "inputName": "Gizli" }
            ] })),
            "GetInputSettings" if data["inputName"] == "Sohbet" => {
                Ok(json!({ "inputSettings": { "url": "https://example.com" } }))
            }
            "GetInputSettings" => Ok(json!({ "inputSettings": { "url": format!("{LINK}?style=card") } })),
            "GetSceneItemList" => Ok(json!({ "sceneItems": [
                { "sceneItemId": 1, "sourceName": "Sohbet", "sceneItemEnabled": true },
                { "sceneItemId": 2, "sourceName": "Gizli", "sceneItemEnabled": false },
                { "sceneItemId": 3, "sourceName": "Tarayıcı", "sceneItemEnabled": true },
                { "sceneItemId": 4, "sourceName": "Tarayıcı 3", "sceneItemEnabled": true },
            ] })),
            "PressInputPropertiesButton" => Err(600),
            _ => Ok(basics(request)),
        })
        .await;
        let done = put_card(port, "secret", LINK).await.ok().unwrap();
        assert_eq!((done.state, done.hidden), (LinkState::Adjusted, 1));
        assert!(requests(&asked, "CreateInput").is_empty());
        let set = &requests(&asked, "SetInputSettings")[0];
        assert_eq!((&set["inputName"], &set["inputSettings"]["url"]), (&json!("Tarayıcı"), &json!(LINK)));
        assert_eq!(requests(&asked, "SetSceneItemTransform")[0]["sceneItemId"], 3);
        let shown: Vec<_> = requests(&asked, "SetSceneItemEnabled")
            .iter()
            .map(|data| (data["sceneItemId"].as_u64().unwrap(), data["sceneItemEnabled"] == true))
            .collect();
        assert_eq!(shown, [(3, true), (4, false)]);
    }

    #[tokio::test]
    async fn brings_a_card_from_another_scene() {
        let (port, asked) = fake_obs(|request, _| match request {
            "GetInputList" => Ok(json!({ "inputs": [{ "inputName": "Spox" }] })),
            "GetInputSettings" => Ok(json!({ "inputSettings": { "url": LINK } })),
            "GetSceneItemList" => Ok(json!({ "sceneItems": [] })),
            "CreateSceneItem" => Ok(json!({ "sceneItemId": 9 })),
            _ => Ok(basics(request)),
        })
        .await;
        assert_eq!(put_card(port, "secret", LINK).await.ok().unwrap().state, LinkState::Adjusted);
        assert_eq!(requests(&asked, "CreateSceneItem")[0]["sourceName"], "Spox");
        assert_eq!(requests(&asked, "SetSceneItemTransform")[0]["sceneItemId"], 9);
    }

    #[tokio::test]
    async fn tells_a_wrong_password_from_a_closed_door() {
        let (port, _) = fake_obs(|request, _| Ok(basics(request))).await;
        assert!(matches!(put_card(port, "wrong", LINK).await, Err(Problem::Password)));
        let free = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
        assert!(matches!(put_card(free, "", LINK).await, Err(Problem::Unreachable)));
    }

    #[test]
    fn reads_the_file_of_obs() {
        let config = read_config("\u{feff}{\"server_enabled\":false,\"server_port\":4460,\"server_password\":\"x\"}");
        assert_eq!((config.enabled, config.port, config.password.as_deref()), (Some(false), Some(4460), Some("x")));
        assert!(read_config("broken").port.is_none());
    }

    #[test]
    fn knows_its_own_link() {
        assert!(is_our_link(LINK));
        assert!(is_our_link("http://localhost:17492/obs?style=card"));
        assert!(!is_our_link("http://127.0.0.1:174920/obs"));
        assert!(!is_our_link("https://example.com/?u=http://127.0.0.1:17492/obs"));
    }
}
