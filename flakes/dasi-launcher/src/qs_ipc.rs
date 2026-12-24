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

/// Shell-owned state fetched from Quickshell (bar, notifications, privacy, shell toggles).
/// Hardware/system state (Wi-Fi, Bluetooth, Power, Battery, Media, Display, Audio, Backlight)
/// is probed natively in `system.rs`, `levels.rs`, and `niri.rs`.
#[derive(PartialEq, Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QsState {
    #[serde(default)]
    pub bar_hidden: bool,
    #[serde(default)]
    pub colour: bool,
    #[serde(default)]
    pub privacy: bool,
    #[serde(default)]
    pub toggles: QsToggles,
    #[serde(default)]
    pub notifications: QsNotifications,
}

#[derive(PartialEq, Clone, Debug, Default, Deserialize)]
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

#[derive(PartialEq, Clone, Debug, Default, Deserialize)]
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
    stream.set_read_timeout(timeout).map_err(|e| e.to_string())?;
    stream.set_write_timeout(timeout).map_err(|e| e.to_string())?;

    let req = QsRequest { target, func, args };
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply).map_err(|e| e.to_string())?;
    parse_reply(&reply)
}

fn parse_reply(reply: &str) -> Result<String, String> {
    if !reply.ends_with('\n') || reply.trim().is_empty() {
        return Err("Incomplete Quickshell reply".into());
    }
    let reply = reply.trim().to_owned();
    if reply.starts_with("err:") { return Err(reply); }
    Ok(reply)
}

pub fn fetch_state(sock_path: &Path) -> Option<QsState> {
    let raw = call_qs(sock_path, "state", "", &[]).ok()?;
    serde_json::from_str(&raw).ok()
}

#[test]
fn requires_complete_successful_shell_reply() {
    for invalid in ["", "\n", "ok", "err:unknown-target\n"] {
        assert!(parse_reply(invalid).is_err());
    }
    assert_eq!(parse_reply("ok\n").unwrap(), "ok");
    assert_eq!(parse_reply("{}\n").unwrap(), "{}");
}
