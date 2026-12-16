use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

#[derive(Serialize)]
struct QsRequest<'a> {
    target: &'a str,
    #[serde(rename = "fn")]
    func: &'a str,
    args: &'a [&'a str],
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct QsState {
    #[serde(default)]
    pub bar_hidden: bool,
    #[serde(default)]
    pub view: String,
    #[serde(default)]
    pub theme_id: String,
    #[serde(default)]
    pub theme_name: String,
    #[serde(default)]
    pub colour: bool,
    #[serde(default)]
    pub privacy: bool,
    #[serde(default)]
    pub battery: String,
    #[serde(default)]
    pub wifi: QsWifi,
    #[serde(default)]
    pub bluetooth: QsBluetooth,
    #[serde(default)]
    pub power: QsPower,
    #[serde(default)]
    pub display: QsDisplay,
    #[serde(default)]
    pub audio: QsAudio,
    #[serde(default)]
    pub media: QsMedia,
    #[serde(default)]
    pub toggles: QsToggles,
    #[serde(default)]
    pub notifications: QsNotifications,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct QsWifi {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub active: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub vpn_name: String,
    #[serde(default)]
    pub networks: Vec<QsWifiNet>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct QsWifiNet {
    pub name: String,
    pub signal: i32,
    pub connected: bool,
    pub known: bool,
    pub secure: bool,
    pub changing: bool,
    pub icon: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct QsBluetooth {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub starting: bool,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub power_error: String,
    #[serde(default)]
    pub devices: Vec<QsBtDevice>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct QsBtDevice {
    pub name: String,
    #[serde(default)]
    pub label: String,
    pub address: String,
    pub paired: bool,
    pub connected: bool,
    pub pairing: bool,
    pub connecting: bool,
    pub icon: String,
}

impl QsBtDevice {
    pub fn display_name(&self) -> &str {
        if self.label.is_empty() { &self.name } else { &self.label }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QsPower {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub active_name: String,
    #[serde(default)]
    pub active_icon: String,
    #[serde(default)]
    pub modes: Vec<QsPowerMode>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[allow(dead_code)]
pub struct QsPowerMode {
    pub id: i32,
    pub key: String,
    pub name: String,
    pub detail: String,
    pub icon: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct QsDisplay {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub choice: i32,
    #[serde(default)]
    pub rates: Vec<i32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QsAudio {
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub mic_muted: bool,
    #[serde(default)]
    pub volume: i32,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub outputs: Vec<QsOutput>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct QsOutput {
    pub name: String,
    pub label: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct QsMedia {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QsToggles {
    #[serde(default)]
    pub night_light: bool,
    #[serde(default)]
    pub caffeine: bool,
    #[serde(default)]
    pub dnd: bool,
    #[serde(default)]
    pub focus_seconds: i32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QsNotifications {
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub unread_count: usize,
    #[serde(default)]
    pub items: Vec<QsNotice>,
}

#[derive(PartialEq, Clone, Debug, Default, Deserialize)]
pub struct QsNotice {
    pub id: i64,
    pub sender: String,
    pub summary: String,
    pub body: String,
    pub unread: bool,
    pub ago: String,
    #[serde(default)]
    pub actions: Vec<QsNoticeAction>,
}

#[derive(PartialEq, Clone, Debug, Default, Deserialize)]
pub struct QsNoticeAction {
    pub id: String,
    pub text: String,
}

/// Sub-millisecond Unix socket call to Quickshell's FastIpc SocketServer.
pub fn call_qs(sock_path: &Path, target: &str, func: &str, args: &[&str]) -> Result<String, String> {
    let mut stream = UnixStream::connect(sock_path).map_err(|e| e.to_string())?;
    let timeout = Some(Duration::from_millis(200));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);

    let req = QsRequest { target, func, args };
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    let _ = reader.read_line(&mut reply);
    Ok(reply.trim().to_string())
}

pub fn fetch_state(sock_path: &Path) -> Option<QsState> {
    let raw = call_qs(sock_path, "state", "", &[]).ok()?;
    serde_json::from_str(&raw).ok()
}
