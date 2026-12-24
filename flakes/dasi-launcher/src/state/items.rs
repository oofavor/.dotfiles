use super::{Connector, section};
use crate::apps::DesktopApp;
use crate::config::{Rgba, ThemeSwatch};
use crate::levels::LevelKind;
use crate::qs_ipc::QsNotice;
use crate::sources::{RexEntry, RexHost, SshEntry, TmuxEntry};
use crate::system::SystemAction;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Search,
    Windows,
    Calc,
    Run,
    Note,
    Emoji,
    Clip,
    Files,
    Controls,
}

impl Mode {
    pub fn from_prefix(p: &str) -> Self {
        match p {
            "=" => Mode::Calc,
            ">" => Mode::Run,
            "+" => Mode::Note,
            ":" => Mode::Emoji,
            ";" => Mode::Clip,
            "?" => Mode::Files,
            "@" => Mode::Controls,
            "windows" => Mode::Windows,
            _ => Mode::Search,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
    App,
    Window,
    Command,
    Setting,
    Scheme,
    Sum,
    Clip,
    File,
    Run,
    Note,
    Emoji,
    Tmux,
    Project,
    Rex,
    RexHost,
    Ssh,
    Tailnet,
    Mode,
    Notice,
    Hint,
}

#[derive(PartialEq, Clone, Debug)]
pub enum ItemAction {
    None,
    EnterPrefix(String),
    FocusWindow {
        win_id: u64,
        app: Option<DesktopApp>,
    },
    LaunchApp(DesktopApp),
    QsCall {
        target: &'static str,
        func: &'static str,
        args: Vec<String>,
    },
    System {
        action: SystemAction,
    },
    SetTheme(String),
    CopyValue(String),
    Snippet(String),
    ClipEntry {
        line: String,
    },
    OpenFile {
        path: String,
        rel_path: String,
        is_dir: bool,
        is_text: bool,
        use_viewer: bool,
    },
    RunShell(String),
    AppendNote(String),
    OpenProject(TmuxEntry),
    RexStartNew {
        name: String,
    },
    RexSession(RexEntry),
    RexCreate {
        name: String,
        host_label: String,
        endpoint: Option<String>,
    },
    SshConnect {
        host: String,
        copy_value: String,
    },
    WebSearch(String),
    ExecDetached(Vec<String>),
    WifiConnect {
        name: String,
        needs_psk: bool,
    },
    NoticeOp {
        notice: QsNotice,
        op: NoticeOp,
    },
    AdjustLevel {
        kind: LevelKind,
        value: u8,
        dimmed: bool,
    },
    SetLevel {
        kind: LevelKind,
        value: u8,
    },
    AudioToggleMute,
    AudioToggleMicMute,
    AudioSelectOutput {
        id: u32,
    },
    DisplaySetRefresh {
        rate: i32,
    },
}

#[derive(PartialEq, Clone, Debug)]
pub enum NoticeOp {
    Open,
    Copy,
    Dismiss,
    Invoke(String),
}

#[derive(Clone, Debug)]
pub struct LauncherItem {
    pub kind: ItemKind,
    pub key: String,
    pub verb: String,
    pub name: String,
    pub body: String,
    pub detail: String,
    pub badge: String,
    pub icon: String,
    pub app_icon: String,
    pub emoji: String,
    pub swatch: Option<ThemeSwatch>,
    pub color_clip: Option<Rgba>,
    pub clip_id: String,
    pub clip_format: String,
    pub is_code: bool,
    pub active: bool,
    pub confirm: bool,
    pub prefix: String,
    pub action: ItemAction,
}

// Discovery vocabulary only: these phrases never complete a path or authorize
// a direct shortcut. Keep each phrase separate so e.g. “off” alone does not
// promote every switch. Registry keywords remain searchable individually.
fn intent_phrases(section: &str) -> &'static [&'static str] {
    match section {
        "wifi" => &[
            "wi fi", "wi fi on", "wi fi off", "wlan", "network settings", "wifi settings", "wifi on", "wifi off",
            "wi-fi on", "wi-fi off", "turn on wifi", "turn off wifi", "toggle wifi",
            "connect to network", "copy ip", "ip address", "local ip", "ipv4", "my ip",
            "enable wifi", "disable wifi", "turn off wi-fi", "turn on wi-fi",
            "connect wifi", "disconnect wifi", "disconnect network", "wireless settings",
            "wifi networks", "wifi connection", "network connection", "wireless network",
            "copy ip address", "local ip address", "copy local ip", "copy my ip", "show ip address",
            "network address", "ipv4 address", "copy ipv4 address", "internet settings",
        ],
        "bluetooth" => &[
            "blue tooth", "bluetooth on", "bluetooth off", "bt on", "bt off",
            "turn on bluetooth", "turn off bluetooth", "toggle bluetooth", "pair device",
            "pair new device", "add device", "paired devices", "scan for devices",
            "enable bluetooth", "disable bluetooth", "bluetooth settings",
            "connect bluetooth", "disconnect bluetooth", "pair bluetooth", "bluetooth devices",
            "pair bluetooth device", "add bluetooth device", "connect bluetooth device",
            "disconnect bluetooth device", "connect headphones", "pair headphones",
            "disconnect headphones", "bluetooth headphones", "scan bluetooth", "pair bt device",
        ],
        "power" => &[
            "lock", "lock screen", "suspend", "sleep", "restart", "reboot", "shutdown", "shut down",
            "power off", "poweroff", "logout", "log out", "sign out", "signout",
            "end session", "battery saver", "power saver", "power profile", "balanced", "power settings",
            "power mode", "performance mode", "battery status", "battery level", "battery life",
            "power saving", "battery saving mode", "energy saver", "lock computer", "lock session",
            "restart computer", "reboot computer", "shutdown computer", "shut down computer",
            "restart system", "shut down system", "sleep computer", "suspend system",
        ],
        "display" => &[
            "refresh rate", "hertz", "night light", "nightlight", "night shift",
            "blue light", "blue light filter", "color temperature", "colour temperature", "screen brightness",
            "display settings", "monitor settings", "screen settings", "screen refresh rate",
            "display refresh rate", "monitor refresh rate", "change refresh rate", "display brightness",
            "adjust brightness", "change brightness", "night light on", "night light off", "warm screen",
        ],
        "audio" => &[
            "mic", "mute mic", "unmute mic", "mute microphone", "unmute microphone",
            "mic off", "mute speakers", "unmute", "audio input", "sound settings",
            "mixer", "volume mixer", "output device", "switch output", "headset", "earphones",
            "audio settings", "audio output", "audio mixer", "sound output", "sound input",
            "sound mixer", "input device", "audio output device", "sound output device",
            "switch audio output", "change audio output", "switch speakers", "speaker volume",
            "mute speaker", "mute sound", "mute audio", "unmute speakers", "unmute audio",
            "microphone off", "microphone on", "microphone settings", "adjust volume", "change volume",
        ],
        "theme" => &[
            "dark mode", "light mode", "dark theme", "light theme", "color scheme",
            "colour scheme", "colours", "change theme", "switch theme", "theme settings",
            "color palette", "colour palette", "change color scheme", "change colour scheme",
            "dark appearance", "light appearance", "switch dark mode", "switch light mode",
        ],
        "notifications" => &[
            "alerts", "unread", "notification center", "notification centre", "notification history",
            "unread notifications", "recent notifications", "notification inbox", "show notifications",
            "read notifications", "unread alerts", "notification list",
        ],
        "tmux" => &["tmux sessions", "project folders", "tmux projects", "open project", "switch session"],
        "rex" => &["rex rune", "rex sessions", "new rex session", "remote sessions"],
        "ssh" => &["remote login", "remote hosts", "servers", "ssh hosts", "ssh login", "ssh server", "tailscale peers"],
        _ => &[],
    }
}

impl LauncherItem {
    pub fn level_bar(&self) -> Option<(LevelKind, u8, bool)> {
        match &self.action {
            ItemAction::AdjustLevel { kind, value, dimmed } => Some((*kind, *value, *dimmed)),
            ItemAction::SetLevel { kind, value } => Some((*kind, *value, false)),
            _ => None,
        }
    }

    pub(crate) fn destination(&self) -> Option<&'static Connector> {
        let ItemAction::EnterPrefix(path) = &self.action else { return None };
        section(path.strip_prefix('@')?.trim())
    }

    pub fn connector(&self) -> Option<&'static str> {
        match &self.action {
            ItemAction::EnterPrefix(_) => self.destination().map(|c| c.key),
            ItemAction::QsCall { target: "toggles", func: "nightLight", .. } => Some("display"),
            // Focus and DND are standalone commands, not inbox entries.
            ItemAction::System { action, .. } => match action {
                SystemAction::WifiToggle
                | SystemAction::WifiEnable
                | SystemAction::WifiScan(_)
                | SystemAction::WifiConnect { .. }
                | SystemAction::WifiDisconnect
                | SystemAction::CopyIp => Some("wifi"),
                SystemAction::BtToggle
                | SystemAction::BtEnable
                | SystemAction::BtDiscover(_)
                | SystemAction::BtConnect { .. }
                | SystemAction::BtDisconnect { .. }
                | SystemAction::BtPair { .. } => Some("bluetooth"),
                SystemAction::PowerSet(_) => Some("power"),
                SystemAction::MediaPrevious | SystemAction::MediaTogglePlaying | SystemAction::MediaNext => None,
            },
            ItemAction::AdjustLevel { kind: LevelKind::Brightness, .. }
            | ItemAction::SetLevel { kind: LevelKind::Brightness, .. }
            | ItemAction::DisplaySetRefresh { .. } => Some("display"),
            ItemAction::AdjustLevel { kind: LevelKind::Volume, .. }
            | ItemAction::SetLevel { kind: LevelKind::Volume, .. }
            | ItemAction::AudioToggleMute
            | ItemAction::AudioToggleMicMute
            | ItemAction::AudioSelectOutput { .. } => Some("audio"),
            ItemAction::ExecDetached(cmd)
                if cmd.first().map(String::as_str) == Some("pwvucontrol") =>
            {
                Some("audio")
            }
            ItemAction::SetTheme(_) => Some("theme"),
            _ => None,
        }
    }

    // Only explicit level/rate syntax can bypass a connector during discovery.
    // Never use fuzzy scores to opt a device action into top-level search.
    pub(super) fn direct_shortcut(&self, q: &str) -> bool {
        match self.action {
            ItemAction::AdjustLevel { kind, .. } => !matches!(q, "audio" | "sound")
                && crate::levels::level_keyword(q) == Some(kind),
            ItemAction::DisplaySetRefresh { rate } => {
                let value = q.strip_suffix("hz").unwrap_or(q).trim();
                rate != 0 && value.parse::<i32>().ok() == Some((rate + 500) / 1000)
            }
            _ => false,
        }
    }

    // Below connector prefixes and direct levels/rates, above incidental
    // title matches. Only promote whole registry keywords, not substrings.
    fn intent_score(&self, pq: &crate::fuzzy::PreparedQuery<'_>) -> Option<f64> {
        let mut keywords = "";
        let phrases: &[&str] = match self.action {
            ItemAction::EnterPrefix(_) => {
                let dest = self.destination()?;
                keywords = dest.keywords;
                intent_phrases(dest.key)
            }
            ItemAction::QsCall { target: "notifications", func: "toggleDnd", .. } => &[
                "dnd", "do not disturb", "quiet mode", "silent mode", "mute notifications",
                "silence notifications",
            ],
            ItemAction::QsCall { target: "notifications", func: "toggleFocus", .. } => &[
                "focus", "focus mode", "focus timer", "pomodoro", "work timer",
            ],
            _ => return None,
        };
        // Typo recovery can open a destination, never a standalone switch.
        let destination = !keywords.is_empty();
        phrases.iter().copied().chain(keywords.split_ascii_whitespace())
            .filter_map(|phrase| pq.intent_phrase(phrase, destination))
            .min().map(f64::from)
    }

    pub(super) fn command_score(&self, pq: &crate::fuzzy::PreparedQuery<'_>, words: &str) -> Option<f64> {
        let q = pq.raw();
        if let ItemAction::AdjustLevel { kind, .. } = self.action
            && !matches!(q, "audio" | "sound") && crate::levels::level_keyword(q) == Some(kind)
        {
            return Some(-40.);
        }
        if matches!(q, "mute mic" | "mute microphone" | "unmute mic" | "unmute microphone")
            && matches!(self.action, ItemAction::AudioToggleMicMute) {
            return self.name.to_lowercase().starts_with(q).then_some(-40.);
        }
        // Keep the main destinations ahead of incidental app and window matches.
        if matches!((self.key.as_str(), q), ("mode:@", "controls" | "connectors" | "commands")
            | ("mode:dashboard", "dashboard" | "dash"))
        {
            return Some(-50.);
        }
        // Connector prefixes beat app usage and open windows, but never an explicit alias.
        if q.len() >= 2 && matches!(self.action, ItemAction::EnterPrefix(_))
            && let Some(section) = self.connector()
            && (section.starts_with(q)
                || self.name.len() >= q.len()
                    && self.name.is_char_boundary(q.len())
                    && self.name[..q.len()].eq_ignore_ascii_case(q)
                || self.destination().is_some_and(|dest| dest.alias == q)
                || (section == "tmux" && "tms".starts_with(q)))
        {
            return Some(-50.);
        }
        if matches!(self.action, ItemAction::DisplaySetRefresh { .. }) {
            let rate = q.strip_suffix("hz").unwrap_or(q).trim_end();
            if !rate.is_empty() && rate.bytes().all(|c| c.is_ascii_digit())
                && words.split_whitespace().any(|w| w == rate)
            {
                return Some(-25.);
            }
            if matches!(q, "display" | "refresh" | "refresh rate" | "hz") {
                return Some(0.);
            }
        }
        if let Some(score) = self.intent_score(pq) {
            return Some(score);
        }
        // Status strings (SSID, battery, device, song, etc.) are not search terms.
        if self.kind == ItemKind::Command {
            pq.score_raw(&[&self.display_title(), &self.name, &self.verb, words])
        } else {
            pq.score_raw(&[&self.name, &self.verb, words])
        }
    }

    pub fn display_title(&self) -> String {
        let mut s = if self.kind == ItemKind::Command && !self.verb.is_empty() {
            format!("{} {}", self.verb, self.name)
        } else {
            self.name.clone()
        };
        if s.contains('\n') || s.contains('\t') {
            s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        s
    }

    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            ItemKind::App => "Application",
            ItemKind::Window => "Window",
            ItemKind::Command => "Command",
            ItemKind::Setting => "Setting",
            ItemKind::Scheme => "Theme",
            ItemKind::Sum => "Calculator",
            ItemKind::Clip => "Clipboard",
            ItemKind::File if matches!(self.action, ItemAction::OpenFile { is_dir: true, .. }) => "Folder",
            ItemKind::File => "File",
            ItemKind::Run => "Command",
            ItemKind::Note => "Quick Note",
            ItemKind::Emoji => "Emoji",
            ItemKind::Tmux => "Tmux",
            ItemKind::Project => "Project",
            ItemKind::Rex => "Rex",
            ItemKind::RexHost => "Host",
            ItemKind::Ssh => "SSH",
            ItemKind::Tailnet => "Tailscale",
            ItemKind::Mode => "Control",
            ItemKind::Notice => "Notification",
            ItemKind::Hint => "",
        }
    }

    pub fn fallback_icon(&self) -> &str {
        if !self.icon.is_empty() {
            return &self.icon;
        }
        match self.kind {
            ItemKind::App => "apps",
            ItemKind::Window => "web_asset",
            ItemKind::Command => "bolt",
            ItemKind::Setting => "tune",
            ItemKind::Scheme => "palette",
            ItemKind::Sum => "calculate",
            ItemKind::Clip => "content_paste",
            ItemKind::File => "description",
            ItemKind::Run => "terminal",
            ItemKind::Note => "edit_note",
            ItemKind::Emoji => "mood",
            ItemKind::Tmux => "terminal",
            ItemKind::Project => "folder",
            ItemKind::Rex => "terminal",
            ItemKind::RexHost => "dns",
            ItemKind::Ssh => "dns",
            ItemKind::Tailnet => "lan",
            ItemKind::Mode => "chevron_right",
            ItemKind::Notice => "notifications",
            ItemKind::Hint => "more_horiz",
        }
    }
}

pub(super) fn simple_setting(
    name: &str,
    detail: &str,
    badge: &str,
    icon: &str,
    confirm: bool,
    action: ItemAction,
) -> LauncherItem {
    LauncherItem {
        kind: ItemKind::Setting,
        key: String::new(),
        verb: String::new(),
        name: name.into(),
        body: String::new(),
        detail: detail.into(),
        badge: badge.into(),
        icon: icon.into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: false,
        confirm,
        prefix: String::new(),
        action,
    }
}

pub(super) fn cmd_item(
    verb: &str,
    name: &str,
    badge: &str,
    detail: &str,
    icon: &str,
    confirm: bool,
    action: ItemAction,
) -> LauncherItem {
    LauncherItem {
        kind: ItemKind::Command,
        key: String::new(),
        verb: verb.into(),
        name: name.into(),
        body: String::new(),
        detail: detail.into(),
        badge: badge.into(),
        icon: icon.into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: false,
        confirm,
        prefix: String::new(),
        action,
    }
}

pub(super) fn ctrl_mode(
    key: &str,
    alias: &str,
    title: &str,
    detail: &str,
    icon: &str,
    prefix: &str,
) -> LauncherItem {
    LauncherItem {
        kind: ItemKind::Mode,
        key: key.into(),
        verb: String::new(),
        name: title.into(),
        body: String::new(),
        detail: detail.into(),
        badge: alias.into(),
        icon: icon.into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: false,
        confirm: false,
        prefix: prefix.into(),
        action: ItemAction::EnterPrefix(prefix.into()),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ctrl_action(
    key: &str,
    alias: &str,
    title: &str,
    detail: &str,
    icon: &str,
    confirm: bool,
    prefix: &str,
    action: ItemAction,
) -> LauncherItem {
    LauncherItem {
        kind: ItemKind::Setting,
        key: key.into(),
        verb: title.into(),
        name: title.into(),
        body: String::new(),
        detail: detail.into(),
        badge: alias.into(),
        icon: icon.into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: false,
        confirm,
        prefix: prefix.into(),
        action,
    }
}

pub(super) fn tmux_to_item(e: &TmuxEntry) -> LauncherItem {
    LauncherItem {
        kind: if e.is_session {
            ItemKind::Tmux
        } else {
            ItemKind::Project
        },
        key: format!("project:{}", e.session_name),
        verb: if e.is_session { "Switch to" } else { "Open" }.into(),
        name: e.name.clone(),
        body: String::new(),
        detail: e.detail.clone(),
        badge: if e.is_session { "Tmux" } else { "Project" }.into(),
        icon: if e.is_session { "terminal" } else { "folder" }.into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: e.is_session,
        confirm: false,
        prefix: String::new(),
        action: ItemAction::OpenProject(e.clone()),
    }
}

pub(super) fn ssh_to_item(e: &SshEntry) -> LauncherItem {
    LauncherItem {
        kind: if e.is_tailnet {
            ItemKind::Tailnet
        } else {
            ItemKind::Ssh
        },
        key: format!("ssh:{}", e.host),
        verb: "SSH".into(),
        name: e.name.clone(),
        body: String::new(),
        detail: e.detail.clone(),
        badge: if e.is_tailnet {
            if e.online { "Online" } else { "Offline" }
        } else {
            "SSH"
        }
        .into(),
        icon: if e.is_tailnet { "lan" } else { "dns" }.into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: e.online,
        confirm: false,
        prefix: String::new(),
        action: ItemAction::SshConnect {
            host: e.host.clone(),
            copy_value: e.copy_value.clone(),
        },
    }
}

pub(super) fn rex_new_item(name: &str) -> LauncherItem {
    let trimmed = name.trim();
    LauncherItem {
        kind: ItemKind::Rex,
        key: String::new(),
        verb: String::new(),
        name: if trimmed.is_empty() {
            "New session…".into()
        } else {
            format!("New session \"{trimmed}\"…")
        },
        body: String::new(),
        detail: if trimmed.is_empty() {
            String::new()
        } else {
            "Choose a host".into()
        },
        badge: if trimmed.is_empty() {
            String::new()
        } else {
            "New".into()
        },
        icon: "add".into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: false,
        confirm: false,
        prefix: String::new(),
        action: ItemAction::RexStartNew {
            name: trimmed.to_string(),
        },
    }
}

pub(super) fn rex_to_item(e: &RexEntry) -> LauncherItem {
    let key = if e.is_local {
        format!("rex:local:{}", e.label)
    } else {
        format!("rex:remote:{}:{}", e.host_label, e.label)
    };
    LauncherItem {
        kind: ItemKind::Rex,
        key,
        verb: "Open".into(),
        name: e.label.clone(),
        body: String::new(),
        detail: e.host_label.clone(),
        badge: String::new(),
        icon: "terminal".into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: true,
        confirm: false,
        prefix: String::new(),
        action: ItemAction::RexSession(e.clone()),
    }
}

pub(super) fn rex_host_to_item(h: &RexHost, name: &str) -> LauncherItem {
    let detail = if h.is_local {
        "this machine".to_string()
    } else {
        h.endpoint
            .as_deref()
            .map(|ep| ep.strip_prefix("https://").or_else(|| ep.strip_prefix("http://")).unwrap_or(ep))
            .unwrap_or("")
            .to_string()
    };
    let badge = match h.reachable {
        Some(true) => "Online",
        Some(false) => "Offline",
        None => "Checking…",
    };
    LauncherItem {
        kind: ItemKind::RexHost,
        key: String::new(),
        verb: if name.is_empty() { "Open" } else { "Create" }.into(),
        name: h.label.clone(),
        body: String::new(),
        detail,
        badge: badge.into(),
        icon: if h.is_local { "terminal" } else { "dns" }.into(),
        app_icon: String::new(),
        emoji: String::new(),
        swatch: None,
        color_clip: None,
        clip_id: String::new(),
        clip_format: String::new(),
        is_code: false,
        active: h.reachable == Some(true),
        confirm: false,
        prefix: String::new(),
        action: ItemAction::RexCreate {
            name: name.to_string(),
            host_label: h.label.clone(),
            endpoint: h.endpoint.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzzy::PreparedQuery;

    fn destination(key: &str) -> LauncherItem {
        let dest = section(key).unwrap();
        ctrl_mode(dest.id, dest.alias, dest.title, "private status", "", &format!("@{key} "))
    }

    #[test]
    fn root_intents_promote_destinations_not_operations() {
        for (q, key) in [
            ("wi-fi off", "wifi"), ("local ip", "wifi"), ("pair new device", "bluetooth"),
            ("sign out", "power"), ("night shift", "display"), ("mic mute", "audio"),
            ("dark mode", "theme"), ("notification history", "notifications"),
            ("disconnect", "wifi"), ("disconnect", "bluetooth"),
        ] {
            let row = destination(key);
            let words = row.destination().unwrap().keywords;
            assert!(row.command_score(&PreparedQuery::new(q), words).unwrap() < 0., "{q}");
            assert!(!row.direct_shortcut(q));
            assert_eq!(row.command_score(&PreparedQuery::new("private status"), words), None);
        }
        assert_eq!(destination("display").intent_score(&PreparedQuery::new("blue")), None);
        assert!(destination("display").intent_score(&PreparedQuery::new("blue li")).is_some());
        assert_eq!(destination("wifi").intent_score(&PreparedQuery::new("off")), None);
    }

    #[test]
    fn notification_switches_stay_standalone() {
        for (q, func) in [("quiet mode", "toggleDnd"), ("focus timer", "toggleFocus")] {
            let action = ItemAction::QsCall {
                target: "notifications", func, args: vec![],
            };
            let row = simple_setting("", "", "", "", false, action);
            assert_eq!(row.connector(), None);
            assert!(row.command_score(&PreparedQuery::new(q), "").is_some());
            assert_eq!(destination("notifications").intent_score(&PreparedQuery::new(q)), None);
        }
    }
}
