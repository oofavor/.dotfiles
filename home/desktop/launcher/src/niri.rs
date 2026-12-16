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
    pub state: Arc<RwLock<Arc<NiriState>>>,
    socket_path: Option<String>,
}

impl NiriClient {
    pub fn start(on_change: Option<calloop::ping::Ping>) -> Self {
        let socket_path = env::var("NIRI_SOCKET").ok().filter(|s| !s.is_empty());
        let state = Arc::new(RwLock::new(Arc::new(NiriState::default())));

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
                                    Arc::make_mut(&mut *guard).apply_event(&val);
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

    pub fn snapshot(&self) -> Arc<NiriState> {
        self.state
            .read()
            .map(|g| Arc::clone(&*g))
            .unwrap_or_else(|_| Arc::new(NiriState::default()))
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

    pub fn request_json(&self, payload: &str) -> Option<Value> {
        let path = self.socket_path.as_deref()?;
        let mut stream = UnixStream::connect(path).ok()?;
        let timeout = Some(Duration::from_millis(200));
        let _ = stream.set_write_timeout(timeout);
        let _ = stream.set_read_timeout(timeout);
        let mut line = payload.to_string();
        if !line.ends_with('\n') {
            line.push('\n');
        }
        stream.write_all(line.as_bytes()).ok()?;
        stream.flush().ok()?;
        let mut reader = BufReader::new(stream);
        let mut reply = String::new();
        reader.read_line(&mut reply).ok()?;
        serde_json::from_str(&reply).ok()
    }

    pub fn probe_display(&self, preferred_output: &str, prev_choice: i32) -> Option<DisplayInfo> {
        let val = self.request_json("\"Outputs\"")?;
        let outputs = val.get("Ok")?.get("Outputs")?;
        parse_niri_outputs(outputs, preferred_output, prev_choice, is_on_battery())
    }

    pub fn set_refresh_rate(&self, info: &DisplayInfo, rate: i32) {
        if info.output.is_empty() || info.width == 0 || info.height == 0 || info.rates.is_empty() {
            return;
        }
        let target = if rate == 0 {
            if is_on_battery() {
                info.rates[0]
            } else {
                *info.rates.last().unwrap_or(&info.rates[0])
            }
        } else {
            rate
        };
        if target <= 0 {
            return;
        }
        self.send_request(json!({
            "Output": {
                "output": info.output,
                "action": {
                    "Mode": {
                        "mode": {
                            "Specific": {
                                "width": info.width,
                                "height": info.height,
                                "refresh": target as f64 / 1000.0,
                            }
                        }
                    }
                }
            }
        }));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplayInfo {
    pub output: String,
    pub width: u16,
    pub height: u16,
    pub rates: Vec<i32>,
    pub choice: i32,
}

impl DisplayInfo {
    pub fn available(&self) -> bool {
        self.rates.len() > 1
    }
}

#[derive(Deserialize)]
struct NiriOutputMode {
    width: u16,
    height: u16,
    refresh_rate: i32,
    #[serde(default)]
    is_preferred: bool,
}

#[derive(Deserialize)]
struct NiriOutput {
    name: String,
    #[serde(default)]
    modes: Vec<NiriOutputMode>,
    current_mode: Option<usize>,
}

/// Checks AC/battery state directly from `/sys/class/power_supply/*` (zero subprocesses).
pub fn is_on_battery() -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    let mut discharging = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = std::fs::read_to_string(path.join("type")) else {
            continue;
        };
        match kind.trim() {
            "Mains" => {
                if let Ok(online) = std::fs::read_to_string(path.join("online"))
                    && online.trim() == "1"
                {
                    return false;
                }
            }
            "Battery" => {
                if let Ok(status) = std::fs::read_to_string(path.join("status"))
                    && status.trim() == "Discharging"
                {
                    discharging = true;
                }
            }
            _ => {}
        }
    }
    discharging
}

fn extract_display(out: &NiriOutput, prev_choice: i32, on_battery: bool) -> Option<DisplayInfo> {
    let native = out
        .modes
        .iter()
        .find(|m| m.is_preferred)
        .or_else(|| out.modes.first())?;
    let mut rates: Vec<i32> = out
        .modes
        .iter()
        .filter(|m| m.width == native.width && m.height == native.height && m.refresh_rate > 0)
        .map(|m| m.refresh_rate)
        .collect();
    rates.sort_unstable();
    rates.dedup();
    let current_rate = out
        .current_mode
        .and_then(|idx| out.modes.get(idx))
        .map(|m| m.refresh_rate)
        .unwrap_or(0);
    let choice = if prev_choice == 0 && rates.len() > 1 {
        let auto_rate = if on_battery {
            rates[0]
        } else {
            *rates.last().unwrap_or(&rates[0])
        };
        if current_rate == auto_rate {
            0
        } else {
            current_rate
        }
    } else {
        current_rate
    };
    Some(DisplayInfo {
        output: out.name.clone(),
        width: native.width,
        height: native.height,
        rates,
        choice,
    })
}

fn parse_niri_outputs(
    outputs_val: &Value,
    preferred_output: &str,
    prev_choice: i32,
    on_battery: bool,
) -> Option<DisplayInfo> {
    let map = outputs_val.as_object()?;
    let mut parsed: Vec<NiriOutput> = map
        .values()
        .filter_map(|v| serde_json::from_value::<NiriOutput>(v.clone()).ok())
        .collect();
    parsed.sort_by(|a, b| a.name.cmp(&b.name));

    if !preferred_output.is_empty()
        && let Some(out) = parsed.iter().find(|o| o.name == preferred_output)
    {
        return extract_display(out, prev_choice, on_battery);
    }
    if let Some(out) = parsed.iter().find(|o| {
        o.name.starts_with("eDP-") || o.name.starts_with("LVDS-") || o.name.starts_with("DSI-")
    }) {
        return extract_display(out, prev_choice, on_battery);
    }
    parsed
        .iter()
        .filter_map(|o| extract_display(o, prev_choice, on_battery))
        .find(|d| d.available())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_niri_outputs_for_internal_panel() {
        let raw = json!({
            "DP-1": {
                "name": "DP-1",
                "modes": [{"width": 1920, "height": 1080, "refresh_rate": 60000, "is_preferred": true}],
                "current_mode": 0
            },
            "eDP-1": {
                "name": "eDP-1",
                "modes": [
                    {"width": 2560, "height": 1600, "refresh_rate": 120000, "is_preferred": true},
                    {"width": 2560, "height": 1600, "refresh_rate": 90000, "is_preferred": false},
                    {"width": 2560, "height": 1600, "refresh_rate": 60002, "is_preferred": false},
                    {"width": 1920, "height": 1200, "refresh_rate": 120000, "is_preferred": false}
                ],
                "current_mode": 2
            }
        });
        let info = parse_niri_outputs(&raw, "", -1, true).unwrap();
        assert_eq!(info.output, "eDP-1");
        assert_eq!((info.width, info.height), (2560, 1600));
        assert_eq!(info.rates, vec![60002, 90000, 120000]);
        assert_eq!(info.choice, 60002);

        // Keeps Auto active when current mode matches the battery/AC target.
        let auto_bat = parse_niri_outputs(&raw, "", 0, true).unwrap();
        assert_eq!(auto_bat.choice, 0);
        let auto_ac_mismatch = parse_niri_outputs(&raw, "", 0, false).unwrap();
        assert_eq!(auto_ac_mismatch.choice, 60002);
    }
}
