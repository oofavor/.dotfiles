use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::env;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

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
        "dev.shuv.rex-rune" | "rex-rune" => return "Rex Rune".into(),
        "com.mitchellh.ghostty" | "ghostty" => return "Ghostty".into(),
        "zen-twilight" | "zen" | "zen browser" | "zen-browser" | "zen twilight" => {
            return "Zen".into();
        }
        "org.telegram.desktop" | "telegramdesktop" => return "Telegram".into(),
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
            "rex rune" => return "Rex Rune".into(),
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
    #[cfg(test)]
    pub(crate) fn disconnected() -> Self {
        Self { state: Default::default(), socket_path: None }
    }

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

    // Acknowledges dispatch, not the lifetime or exit code of the launched app.
    pub fn spawn(&self, command: &[String], detached: bool) -> bool {
        let Some(bin) = command.first() else { return false };
        if !detached && self.socket_path.is_some() {
            let payload = json!({ "Action": { "Spawn": { "command": command } } });
            return self.request_json(&payload.to_string()).is_some_and(|r| r.get("Ok").is_some());
        }
        use std::process::{Command, Stdio};
        let mut cmd = Command::new(bin);
        cmd.args(&command[1..]);
        if detached { cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()); }
        match cmd.spawn() {
            Ok(mut child) => { thread::spawn(move || { let _ = child.wait(); }); true }
            Err(_) => false,
        }
    }

    pub fn request_json(&self, payload: &str) -> Option<Value> {
        let path = self.socket_path.clone()?;
        let deadline = Instant::now() + Duration::from_millis(400);
        // UnixStream has no connect_timeout. Bound the worker wait even if
        // Niri stops accepting connections, without accumulating blocked threads.
        static CONNECTING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        thread::Builder::new().spawn(move || {
            let Ok(guard) = CONNECTING.try_lock() else { return };
            let socket = UnixStream::connect(path);
            drop(guard);
            let _ = tx.send(socket);
        }).ok()?;
        let stream = rx.recv_timeout(deadline.checked_duration_since(Instant::now())?).ok()?.ok()?;
        exchange_json(stream, payload, deadline)
    }

    pub fn probe_display(&self, preferred_output: &str, prev_choice: i32) -> Option<DisplayInfo> {
        let val = self.request_json("\"Outputs\"")?;
        let outputs = val.get("Ok")?.get("Outputs")?;
        parse_niri_outputs(outputs, preferred_output, prev_choice, is_on_battery())
    }

    pub fn set_refresh_rate(&self, info: &DisplayInfo, rate: i32) -> bool {
        let Some(target) = refresh_target(info, rate, rate == 0 && is_on_battery()) else {
            return false;
        };
        // A connector may have disappeared or changed modes since the menu
        // opened. Never apply to the probe's fallback output.
        let Some(live) = self.probe_display(&info.output, rate) else {
            return false;
        };
        if live.output != info.output || live.width != info.width || live.height != info.height
            || !live.rates.contains(&target)
        {
            return false;
        }
        let request = json!({
            "Output": {
                "output": info.output,
                "action": {
                    "Mode": {
                        "mode": {
                            "Specific": {
                                "width": info.width,
                                "height": info.height,
                                "refresh": f64::from(target) / 1000.0,
                            }
                        }
                    }
                }
            }
        });
        self.request_json(&request.to_string()).is_some_and(|reply| output_applied(&reply))
    }
}

fn exchange_json(mut stream: UnixStream, payload: &str, deadline: Instant) -> Option<Value> {
    let line = format!("{}\n", payload.trim_end_matches('\n'));
    let mut pending = line.as_bytes();
    while !pending.is_empty() {
        stream.set_write_timeout(Some(deadline.checked_duration_since(Instant::now())?)).ok()?;
        let n = stream.write(pending).ok()?;
        if n == 0 {
            return None;
        }
        pending = &pending[n..];
    }
    let mut reply = Vec::new();
    let mut buf = [0; 8192];
    loop {
        stream.set_read_timeout(Some(deadline.checked_duration_since(Instant::now())?)).ok()?;
        let n = stream.read(&mut buf).ok()?;
        if n == 0 || reply.len() + n > 1024 * 1024 {
            return None;
        }
        if let Some(end) = buf[..n].iter().position(|&b| b == b'\n') {
            reply.extend_from_slice(&buf[..end]);
            return serde_json::from_slice(&reply).ok();
        }
        reply.extend_from_slice(&buf[..n]);
    }
}

fn output_applied(reply: &Value) -> bool {
    // OutputWasMissing is also an Ok response, but only queues a future change.
    *reply == json!({"Ok": {"OutputConfigChanged": "Applied"}})
}

fn refresh_target(info: &DisplayInfo, rate: i32, on_battery: bool) -> Option<i32> {
    if info.output.trim().is_empty() || info.output.chars().any(char::is_control)
        || info.width == 0 || info.height == 0 || info.rates.iter().any(|&r| r <= 0)
    {
        return None;
    }
    match rate {
        0 if on_battery => info.rates.iter().copied().min(),
        0 => info.rates.iter().copied().max(),
        r => info.rates.contains(&r).then_some(r),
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
    // Disabled outputs and invalid current-mode indexes are not writable targets.
    let current_rate = out.modes.get(out.current_mode?)?.refresh_rate;
    if out.name.trim().is_empty() || current_rate <= 0 {
        return None;
    }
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
    if native.width == 0 || native.height == 0 || rates.is_empty() {
        return None;
    }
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
    fn refresh_requires_exact_supported_millihertz() {
        let mut info = DisplayInfo {
            output: "eDP-1".into(), width: 1920, height: 1080,
            rates: vec![119_998, 60_002], choice: 0,
        };
        assert_eq!(refresh_target(&info, 0, true), Some(60_002));
        assert_eq!(refresh_target(&info, 0, false), Some(119_998));
        assert_eq!(refresh_target(&info, 60_002, false), Some(60_002));
        assert_eq!(refresh_target(&info, 60_000, false), None);
        assert_eq!(refresh_target(&info, -1, false), None);
        info.output = " ".into();
        assert_eq!(refresh_target(&info, 0, false), None);
        info.output = "DP-1".into();
        info.rates.clear();
        assert_eq!(refresh_target(&info, 0, true), None);
    }

    #[test]
    fn requires_explicit_output_applied_reply() {
        assert!(output_applied(&json!({"Ok": {"OutputConfigChanged": "Applied"}})));
        for reply in [
            json!({"Ok": {"OutputConfigChanged": "OutputWasMissing"}}),
            json!({"Err": "bad mode"}), json!({"Ok": "Handled"}), Value::Null,
        ] {
            assert!(!output_applied(&reply));
        }
    }

    #[test]
    fn incomplete_ipc_reply_times_out() {
        let (client, mut server) = UnixStream::pair().unwrap();
        server.write_all(b"{\"Ok\":").unwrap();
        assert!(exchange_json(client, "null", Instant::now() + Duration::from_millis(10)).is_none());
    }

    #[test]
    fn disabled_and_stale_outputs_are_not_targets() {
        for index in [None, Some(1)] {
            let raw = json!({"DP-1": {
                "name": "DP-1", "current_mode": index,
                "modes": [{"width": 1920, "height": 1080, "refresh_rate": 60000}]
            }});
            assert_eq!(parse_niri_outputs(&raw, "DP-1", 0, false), None);
        }
    }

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
