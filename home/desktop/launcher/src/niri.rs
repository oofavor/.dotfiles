use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::env;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, Deserialize)]
pub struct NiriWorkspace {
    pub id: u64,
    pub idx: u32,
    pub name: Option<String>,
    pub output: Option<String>,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub is_focused: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FocusTimestamp {
    pub secs: u64,
    pub nanos: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NiriWindow {
    pub id: u64,
    pub title: Option<String>,
    pub app_id: Option<String>,
    pub pid: Option<i32>,
    pub workspace_id: Option<u64>,
    #[serde(default)]
    pub is_focused: bool,
    pub focus_timestamp: Option<FocusTimestamp>,
}

#[derive(Clone, Debug, Default)]
pub struct NiriState {
    pub workspaces: Vec<NiriWorkspace>,
    pub windows: HashMap<u64, NiriWindow>,
    pub focused_window_id: Option<u64>,
    pub focus_order: HashMap<u64, u64>,
    focus_seq: u64,
}

impl NiriState {
    pub fn focused_window(&self) -> Option<&NiriWindow> {
        let id = self.focused_window_id?;
        self.windows.get(&id)
    }

    pub fn slot_label_for_workspace(&self, ws_id: Option<u64>) -> String {
        let Some(id) = ws_id else {
            return String::new();
        };
        let Some(ws) = self.workspaces.iter().find(|w| w.id == id) else {
            return String::new();
        };
        if let Some(name) = ws.name.as_deref()
            && let Some((key, label)) = named_slot(name)
        {
            return format!("{label} · {key}");
        }
        format!("Desk {}", ws.idx)
    }

    fn apply_event(&mut self, ev: &Value) {
        if let Some(obj) = ev.get("WorkspacesChanged") {
            if let Ok(mut list) =
                serde_json::from_value::<Vec<NiriWorkspace>>(obj["workspaces"].clone())
            {
                list.sort_by(|a, b| a.output.cmp(&b.output).then(a.idx.cmp(&b.idx)));
                self.workspaces = list;
            }
        } else if let Some(obj) = ev.get("WorkspaceActivated") {
            let id = obj["id"].as_u64().unwrap_or(0);
            let focused = obj["focused"].as_bool().unwrap_or(false);
            let output = self
                .workspaces
                .iter()
                .find(|w| w.id == id)
                .and_then(|w| w.output.clone());
            for w in &mut self.workspaces {
                if w.output == output {
                    w.is_active = w.id == id;
                }
                if focused {
                    w.is_focused = w.id == id;
                }
            }
        } else if let Some(obj) = ev.get("WindowsChanged") {
            if let Ok(mut list) =
                serde_json::from_value::<Vec<NiriWindow>>(obj["windows"].clone())
            {
                list.sort_by(|a, b| {
                    let ta = a
                        .focus_timestamp
                        .as_ref()
                        .map(|t| (t.secs, t.nanos))
                        .unwrap_or((0, 0));
                    let tb = b
                        .focus_timestamp
                        .as_ref()
                        .map(|t| (t.secs, t.nanos))
                        .unwrap_or((0, 0));
                    ta.cmp(&tb)
                });
                self.windows.clear();
                self.focus_order.clear();
                self.focused_window_id = None;
                for w in list {
                    if w.focus_timestamp.is_some() {
                        self.focus_seq += 1;
                        self.focus_order.insert(w.id, self.focus_seq);
                    }
                    if w.is_focused {
                        self.focused_window_id = Some(w.id);
                    }
                    self.windows.insert(w.id, w);
                }
            }
        } else if let Some(obj) = ev.get("WindowOpenedOrChanged") {
            if let Ok(w) = serde_json::from_value::<NiriWindow>(obj["window"].clone()) {
                if w.is_focused {
                    self.focused_window_id = Some(w.id);
                    self.focus_seq += 1;
                    self.focus_order.insert(w.id, self.focus_seq);
                }
                self.windows.insert(w.id, w);
            }
        } else if let Some(obj) = ev.get("WindowClosed") {
            if let Some(id) = obj["id"].as_u64() {
                self.windows.remove(&id);
                self.focus_order.remove(&id);
                if self.focused_window_id == Some(id) {
                    self.focused_window_id = None;
                }
            }
        } else if let Some(obj) = ev.get("WindowFocusChanged") {
            let fid = obj["id"].as_u64();
            self.focused_window_id = fid;
            if let Some(id) = fid {
                self.focus_seq += 1;
                self.focus_order.insert(id, self.focus_seq);
            }
            for w in self.windows.values_mut() {
                w.is_focused = fid == Some(w.id);
            }
        }
    }
}

pub fn named_slot(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "code" => Some(("1", "Code")),
        "web" => Some(("2", "Web")),
        "chat" => Some(("3", "Chat")),
        "notes" => Some(("4", "Notes")),
        "misc" => Some(("5", "Misc")),
        _ => None,
    }
}

pub fn proper_app_name(app: &str) -> String {
    let key = app.trim().to_lowercase();
    match key.as_str() {
        "com.t3tools.t3code" | "t3code" => return "T3 Code".into(),
        "com.mitchellh.ghostty" | "ghostty" => return "Ghostty".into(),
        "zen-twilight" | "zen" | "zen browser" | "zen-browser" | "zen twilight" => {
            return "Zen".into();
        }
        "org.telegram.desktop" | "telegramdesktop" => return "Telegram".into(),
        "vesktop" | "discord" => return "Discord".into(),
        "throne" => return "Throne".into(),
        "md.obsidian.obsidian" | "obsidian" => return "Obsidian".into(),
        "chromium-browser" | "chromium" => return "Chromium".into(),
        "firefox" => return "Firefox".into(),
        "kitty" => return "Kitty".into(),
        _ => {}
    }
    let clean = strip_parens(app);
    let clean = clean.trim();
    if clean.is_empty() {
        return "Window".into();
    }
    let stem = clean
        .rsplit(['.', '/'])
        .next()
        .unwrap_or(clean)
        .replace(['-', '_'], " ");
    let stem = stem.trim();
    if stem.is_empty() {
        return "Window".into();
    }
    let lower = stem.to_lowercase();
    if lower != key {
        match lower.as_str() {
            "t3code" => return "T3 Code".into(),
            "ghostty" => return "Ghostty".into(),
            "zen" | "zen twilight" | "zen browser" => return "Zen".into(),
            "telegram" | "telegramdesktop" => return "Telegram".into(),
            "obsidian" => return "Obsidian".into(),
            _ => {}
        }
    }
    let mut chars = stem.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().to_string() + chars.as_str(),
        None => "Window".into(),
    }
}

fn strip_parens(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn in_focus(app: &str, title: &str) -> (String, String) {
    let name = proper_app_name(app);
    let mut showing = title.trim().to_string();
    let bare = |s: &str| -> String {
        strip_parens(s)
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect()
    };
    let bare_title = bare(&showing);
    let bare_name = bare(&name);
    let bare_app = bare(app);
    if bare_title.is_empty() || bare_title == bare_name || bare_title == bare_app {
        showing.clear();
    } else if showing.to_lowercase().starts_with(&name.to_lowercase()) {
        let rest = showing[name.len()..].trim_start();
        if let Some(first) = rest.chars().next()
            && matches!(first, '-' | '—' | '·' | '|' | ':')
        {
            showing = rest[first.len_utf8()..].trim().to_string();
        }
    }
    (name, showing)
}

#[derive(Clone)]
pub struct NiriClient {
    pub state: Arc<RwLock<NiriState>>,
    socket_path: Option<String>,
}

impl NiriClient {
    pub fn start(on_change: Option<calloop::ping::Ping>) -> Self {
        let socket_path = env::var("NIRI_SOCKET").ok().filter(|s| !s.is_empty());
        let state = Arc::new(RwLock::new(NiriState::default()));

        if let Some(path) = socket_path.clone() {
            let state_bg = state.clone();
            thread::spawn(move || loop {
                if let Ok(mut stream) = UnixStream::connect(&path) {
                    if stream.write_all(b"\"EventStream\"\n").is_ok()
                        && stream.flush().is_ok()
                    {
                        let reader = BufReader::new(stream);
                        for line in reader.lines().map_while(Result::ok) {
                            if let Ok(val) = serde_json::from_str::<Value>(&line) {
                                if let Ok(mut guard) = state_bg.write() {
                                    guard.apply_event(&val);
                                }
                                if let Some(ref ping) = on_change {
                                    ping.ping();
                                }
                            }
                        }
                    }
                }
                thread::sleep(Duration::from_millis(800));
            });
        }

        Self { state, socket_path }
    }

    pub fn snapshot(&self) -> NiriState {
        self.state.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn send_request(&self, payload: Value) {
        let Some(path) = self.socket_path.as_deref() else {
            return;
        };
        if let Ok(mut stream) = UnixStream::connect(path) {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(150)));
            let mut s = payload.to_string();
            s.push('\n');
            let _ = stream.write_all(s.as_bytes());
            let _ = stream.flush();
        }
    }

    pub fn focus_window(&self, id: u64) {
        self.send_request(json!({ "Action": { "FocusWindow": { "id": id } } }));
    }

    pub fn focus_workspace(&self, id: u64) {
        self.send_request(json!({
            "Action": { "FocusWorkspace": { "reference": { "Id": id } } }
        }));
    }

    pub fn move_window_to_workspace(&self, window_id: u64, ws_id: u64) {
        self.send_request(json!({
            "Action": {
                "MoveWindowToWorkspace": {
                    "window_id": window_id,
                    "reference": { "Id": ws_id },
                    "focus": false
                }
            }
        }));
    }

    pub fn spawn(&self, command: &[String]) {
        if command.is_empty() {
            return;
        }
        if self.socket_path.is_some() {
            self.send_request(json!({ "Action": { "Spawn": { "command": command } } }));
        } else {
            let _ = std::process::Command::new(&command[0])
                .args(&command[1..])
                .spawn();
        }
    }
}
