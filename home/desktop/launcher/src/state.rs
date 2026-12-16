use crate::apps::{AppStore, DecodedImage, DesktopApp};
use crate::config::{AppConfig, Rgba, Theme, ThemeSwatch, swatch_for, theme_swatches};
use crate::fuzzy::fuzzy_score;
use crate::math;
use crate::niri::{NiriClient, NiriState, in_focus};
use crate::qs_ipc::{self, QsNotice, QsState};
use crate::sources::{EmojiEntry, FileEntry, FilePreviewContent, SshEntry, TmuxEntry};
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Search,
    Windows,
    Actions,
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
            "actions" => Mode::Actions,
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
        keep_open: bool,
    },
    SetTheme(String),
    CopyValue(String),
    ClipEntry {
        line: String,
    },
    OpenFile {
        path: String,
        rel_path: String,
        is_dir: bool,
        is_text: bool,
    },
    RunShell(String),
    AppendNote(String),
    OpenProject(TmuxEntry),
    SshConnect {
        host: String,
        copy_value: String,
    },
    ExecDetached(Vec<String>),
    WifiConnect {
        name: String,
        needs_psk: bool,
    },
    NoticeOp {
        notice: QsNotice,
        op: NoticeOp,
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

impl LauncherItem {
    pub fn connector(&self) -> Option<&'static str> {
        match &self.action {
            ItemAction::EnterPrefix(p) => match_section(p.strip_prefix('@')?),
            ItemAction::QsCall { target: "toggles", func: "nightLight", .. } => Some("display"),
            ItemAction::QsCall { target, .. } if matches!(*target,
                "display" | "audio" | "bluetooth" | "power" | "wifi" | "notifications"
            ) => Some(*target),
            ItemAction::SetTheme(_) => Some("theme"),
            _ => None,
        }
    }

    fn command_score(&self, q: &str, words: &str) -> Option<f64> {
        // Connector prefixes beat app usage and open windows, but never an explicit alias.
        if q.len() >= 2 && matches!(self.action, ItemAction::EnterPrefix(_))
            && let Some(section) = self.connector()
            && (section.starts_with(q) || self.name.to_lowercase().starts_with(q)
                || self.badge.strip_prefix('@') == Some(q)
                || (section == "tms" && "tmux".starts_with(q)))
        {
            return Some(-50.);
        }
        if let ItemAction::QsCall { target: "display", .. } = &self.action {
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
        fuzzy_score(q, &[&self.name, &self.verb, words, &self.detail])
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
            ItemKind::Ssh => "dns",
            ItemKind::Tailnet => "lan",
            ItemKind::Mode => "chevron_right",
            ItemKind::Notice => "notifications",
            ItemKind::Hint => "more_horiz",
        }
    }
}

#[derive(Clone, Debug)]
pub enum AsyncRequest {
    Qalc(String),
    Cliphist,
    ClipThumb { clip_id: String, format: String },
    Files,
    FilePreview { path: String },
    Tmux,
    Ssh,
    QsState,
    RefreshApps,
    ReadNotices(String),
    SavePreferences(Box<crate::preferences::Preferences>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavEntry {
    pub prefix_sig: String,
    pub input: String,
    pub selected: usize,
}

pub struct LauncherState {
    pub prefs: crate::preferences::Preferences,
    pub show_help: bool,
    pub preview_override: Option<bool>,
    pub nav_history: Vec<NavEntry>,
    pub cfg: AppConfig,
    pub theme: Theme,
    pub apps: AppStore,
    pub niri: NiriClient,
    pub qs: QsState,
    pub emojis: Vec<EmojiEntry>,
    pub clip_entries: Vec<String>,
    pub clip_thumbs: HashMap<String, DecodedImage>,
    pub clip_thumb_requested: HashSet<String>,
    pub file_entries: Vec<FileEntry>,
    pub file_previews: HashMap<String, FilePreviewContent>,
    pub file_preview_requested: HashSet<String>,
    pub files_loaded_at: Option<Instant>,
    pub tmux_entries: Vec<TmuxEntry>,
    pub ssh_entries: Vec<SshEntry>,

    pub open: bool,
    pub active_prefix: String,
    pub locked_section: String,
    pub locked_action: String,
    pub input: String,
    pub cursor: usize,
    pub password: String,
    pub show_password: bool,
    pub pending_network: Option<String>,
    pub action_notice: Option<QsNotice>,
    pub notice_index: usize,
    pub armed: String,
    pub panel: Option<crate::actions::ActionPanel>,

    pub items: Vec<LauncherItem>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub hovered_row: Option<usize>,
    pub hovered_back: bool,
    pub hovered_clear: bool,
    pub hovered_eye: bool,

    pub calc_for: String,
    pub calc_result: String,
    pub loading_clip: bool,
    pub loading_files: bool,
    pub loading_tmux: bool,
    pub loading_ssh: bool,
    pub scanning_wifi: bool,
    pub discovering_bt: bool,

    pub pending_requests: Vec<AsyncRequest>,
}

const SECTIONS: &[(&str, &str, &str)] = &[
    ("wifi", "w", "Wi-Fi"),
    ("bluetooth", "bt", "Bluetooth"),
    ("power", "p", "Power"),
    ("display", "d", "Display"),
    ("audio", "a", "Audio"),
    ("theme", "t", "Themes"),
    ("notifications", "n", "Notifications"),
    ("tms", "tms", "Projects & tmux"),
    ("ssh", "ssh", "SSH & Tailscale"),
];

impl LauncherState {
    pub fn new(
        cfg: AppConfig,
        apps: AppStore,
        niri: NiriClient,
        emojis: Vec<EmojiEntry>,
    ) -> Self {
        let theme = Theme::load(&cfg.theme_file);
        let qs = qs_ipc::fetch_state(&cfg.qs_sock).unwrap_or_default();
        let mut s = Self {
            prefs: crate::preferences::Preferences::load(&cfg.usage_file, &cfg.search_file),
            cfg,
            theme,
            apps,
            niri,
            qs,
            emojis,
            clip_entries: Vec::new(),
            clip_thumbs: HashMap::new(),
            clip_thumb_requested: HashSet::new(),
            file_entries: Vec::new(),
            file_previews: HashMap::new(),
            file_preview_requested: HashSet::new(),
            files_loaded_at: None,
            tmux_entries: Vec::new(),
            ssh_entries: Vec::new(),
            show_help: false,
            preview_override: None,
            nav_history: Vec::new(),
            open: false,
            active_prefix: String::new(),
            locked_section: String::new(),
            locked_action: String::new(),
            input: String::new(),
            cursor: 0,
            password: String::new(),
            show_password: false,
            pending_network: None,
            action_notice: None,
            notice_index: 0,
            armed: String::new(),
            panel: None,
            items: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            hovered_row: None,
            hovered_back: false,
            hovered_clear: false,
            hovered_eye: false,
            calc_for: String::new(),
            calc_result: String::new(),
            loading_clip: false,
            loading_files: false,
            loading_tmux: false,
            loading_ssh: false,
            scanning_wifi: false,
            discovering_bt: false,
            pending_requests: Vec::new(),
        };
        s.rebuild_items();
        s
    }

    pub fn mode(&self) -> Mode {
        Mode::from_prefix(&self.active_prefix)
    }

    pub fn arg(&self) -> &str {
        self.input.trim()
    }

    pub fn controls_root(&self) -> bool {
        self.mode() == Mode::Controls && self.locked_section.is_empty()
    }

    pub fn inbox(&self) -> bool {
        self.mode() == Mode::Controls && self.locked_section == "notifications"
    }

    pub fn directory_mode(&self) -> bool {
        self.mode() == Mode::Controls
            && (self.locked_section == "tms" || self.locked_section == "ssh")
    }

    pub fn auto_preview_mode(&self) -> bool {
        matches!(self.mode(), Mode::Clip | Mode::Calc | Mode::Files)
            || (self.inbox() && self.action_notice.is_none())
            || (self.mode() == Mode::Controls && self.locked_section == "theme")
    }

    pub fn preview_visible(&self) -> bool {
        if self.pending_network.is_some()
            || self.items.is_empty()
            || self
                .items
                .get(self.selected)
                .is_some_and(|i| i.kind == ItemKind::Hint)
        {
            return false;
        }
        self.preview_override
            .unwrap_or_else(|| self.auto_preview_mode())
    }

    pub fn active_row_height(&self) -> i32 {
        if self.inbox() && self.action_notice.is_none() {
            50
        } else if self.controls_root() {
            33
        } else {
            34
        }
    }

    pub fn bar_offset(&self) -> i32 {
        if self.qs.bar_hidden {
            0
        } else {
            self.cfg.bar_total
        }
    }

    pub fn looks_like_math(&self) -> bool {
        self.mode() == Mode::Search && math::looks_like_math(self.arg())
    }

    pub fn calc_active(&self) -> bool {
        self.mode() == Mode::Calc || self.looks_like_math()
    }

    pub fn calc_ready(&self) -> bool {
        let arg = self.arg();
        self.calc_active()
            && !arg.is_empty()
            && self.calc_for == arg
            && !self.calc_result.is_empty()
            && !(self.mode() == Mode::Search && self.calc_result.eq_ignore_ascii_case(arg))
    }

    pub fn can_step_back(&self) -> bool {
        self.pending_network.is_some()
            || self.action_notice.is_some()
            || !self.active_prefix.is_empty()
    }

    pub fn current_prefix_sig(&self) -> String {
        if self.active_prefix.is_empty() {
            return String::new();
        }
        if self.active_prefix == "@" {
            let mut s = String::from("@");
            if !self.locked_section.is_empty() {
                s.push_str(&self.locked_section);
                s.push(' ');
            }
            if !self.locked_action.is_empty() {
                s.push_str(&self.locked_action);
                s.push(' ');
            }
            return s;
        }
        self.active_prefix.clone()
    }

    pub fn parent_controls_query(&self) -> String {
        if !self.locked_action.is_empty() {
            format!("@{} ", self.locked_section)
        } else if !self.locked_section.is_empty() {
            "@".to_string()
        } else {
            String::new()
        }
    }

    pub fn mode_icon(&self) -> String {
        if self.pending_network.is_some() {
            return "lock".into();
        }
        if self.calc_active() {
            return "calculate".into();
        }
        if self.inbox() {
            return "notifications".into();
        }
        match self.locked_section.as_str() {
            "wifi" => {
                if !self.qs.wifi.icon.is_empty() {
                    return self.qs.wifi.icon.clone();
                }
                return "wifi".into();
            }
            "bluetooth" => {
                if !self.qs.bluetooth.icon.is_empty() {
                    return self.qs.bluetooth.icon.clone();
                }
                return "bluetooth".into();
            }
            "power" => return "bolt".into(),
            "display" => return "monitor".into(),
            "audio" => return "graphic_eq".into(),
            "theme" => return "palette".into(),
            "tms" => return "terminal".into(),
            "ssh" => return "dns".into(),
            _ => {}
        }
        match self.mode() {
            Mode::Search => "search",
            Mode::Windows => "web_asset",
            Mode::Actions => "bolt",
            Mode::Calc => "calculate",
            Mode::Run => "terminal",
            Mode::Note => "edit_note",
            Mode::Emoji => "mood",
            Mode::Clip => "content_paste",
            Mode::Files => "description",
            Mode::Controls => "tune",
        }
        .into()
    }

    pub fn heading(&self) -> String {
        if self.pending_network.is_some() {
            return "Wi-Fi Authentication".into();
        }
        match self.mode() {
            Mode::Search => {
                if self.calc_ready() && self.items.len() == 1 {
                    "Calculator".into()
                } else if !self.arg().is_empty() {
                    "Results".into()
                } else {
                    "Home".into()
                }
            }
            Mode::Windows => "Open Windows".into(),
            Mode::Actions => "Commands".into(),
            Mode::Calc => "Calculator".into(),
            Mode::Run => "Run Command".into(),
            Mode::Note => "Quick Note".into(),
            Mode::Emoji => "Symbols & Emoji".into(),
            Mode::Clip => "Clipboard".into(),
            Mode::Files => "Files".into(),
            Mode::Controls => {
                if self.inbox() {
                    if self.action_notice.is_some() {
                        "Notification Actions".into()
                    } else {
                        "Notifications".into()
                    }
                } else if self.locked_section == "tms" {
                    "Projects & tmux".into()
                } else if self.locked_section == "ssh" {
                    "SSH & Tailscale".into()
                } else if !self.locked_action.is_empty() {
                    match self.locked_section.as_str() {
                        "wifi" => "Networks",
                        "bluetooth" => "Devices",
                        "power" => "Power Profiles",
                        _ => "Options",
                    }
                    .into()
                } else if !self.locked_section.is_empty() {
                    match self.locked_section.as_str() {
                        "wifi" | "bluetooth" => "Actions",
                        "power" => "Power & Session",
                        "theme" => "Palettes",
                        other => section_title(other),
                    }.into()
                } else {
                    "Connectors".into()
                }
            }
        }
    }

    pub fn primary_action_label(&self) -> String {
        if self.pending_network.is_some() {
            return "Connect".into();
        }
        if !self.armed.is_empty() {
            return format!("Confirm {}", self.armed);
        }
        if self.inbox() && self.action_notice.is_some() {
            return "Run Action".into();
        }
        let Some(item) = self.items.get(self.selected) else {
            return String::new();
        };
        match item.kind {
            ItemKind::App => "Open Application".into(),
            ItemKind::Window => "Focus Window".into(),
            ItemKind::Command => "Open Command".into(),
            ItemKind::Setting if !item.verb.is_empty() => item.verb.clone(),
            ItemKind::Setting => match self.locked_action.as_str() {
                "connect" => "Connect".into(),
                "pair" => "Pair Device".into(),
                "disconnect" => "Disconnect".into(),
                "profile" => "Set Profile".into(),
                _ => "Run Command".into(),
            },
            ItemKind::Scheme => "Switch Theme".into(),
            ItemKind::Sum => "Copy Result".into(),
            ItemKind::Clip => "Copy Entry".into(),
            ItemKind::File => match &item.action {
                ItemAction::OpenFile { is_dir: true, .. } => "Open in Terminal".into(),
                ItemAction::OpenFile { is_text: true, .. } => "Open in Neovim".into(),
                _ => "Open File".into(),
            },
            ItemKind::Run => "Run Command".into(),
            ItemKind::Note => "Save Note".into(),
            ItemKind::Emoji => "Copy Emoji".into(),
            ItemKind::Tmux => "Attach Session".into(),
            ItemKind::Project => "Open Project".into(),
            ItemKind::Ssh | ItemKind::Tailnet => "Open SSH".into(),
            ItemKind::Mode if self.controls_root() => format!("Open {}", item.name),
            ItemKind::Mode if self.mode() == Mode::Controls => match item.key.as_str() {
                "profile" => "Choose Profile".into(),
                "connect" if self.locked_section == "wifi" => "Browse Networks".into(),
                "connect" | "disconnect" | "pair" => "Choose Device".into(),
                _ => "Open".into(),
            },
            ItemKind::Mode => "Open Control".into(),
            ItemKind::Notice => "Open Notification".into(),
            ItemKind::Hint => String::new(),
        }
    }

    pub fn placeholder(&self) -> String {
        if self.action_notice.is_some() {
            return "Choose an action…".into();
        }
        if self.inbox() {
            return "Filter notifications…".into();
        }
        if !self.locked_action.is_empty() {
            return format!("Filter {}…", self.heading().to_lowercase());
        }
        match self.locked_section.as_str() {
            "tms" => return "Filter projects & tmux sessions…".into(),
            "ssh" => return "Filter SSH hosts & Tailscale peers…".into(),
            "theme" => return "Search themes…".into(),
            sec if !sec.is_empty() => return "Search actions…".into(),
            _ => {}
        }
        match self.mode() {
            Mode::Search => "Search for apps and commands…".into(),
            Mode::Windows => "Filter open windows…".into(),
            Mode::Actions => "Search system commands…".into(),
            Mode::Calc => "Calculate or convert units…".into(),
            Mode::Run => "Run a shell command…".into(),
            Mode::Note => format!("Append a note to {}…", self.cfg.note_name()),
            Mode::Emoji => "Search symbols & emoji…".into(),
            Mode::Clip => "Search clipboard history…".into(),
            Mode::Files => "Find files in ~ and ~/.dotfiles…".into(),
            Mode::Controls => "Search connectors…".into(),
        }
    }

    pub fn completion(&self) -> String {
        if self.mode() != Mode::Controls {
            return String::new();
        }
        if self.inbox() && !self.locked_section.is_empty() {
            return String::new();
        }
        let Some(first) = self.items.get(self.selected) else {
            return String::new();
        };
        if self.directory_mode() {
            let mut path = format!("@{} ", self.locked_section);
            if !self.locked_action.is_empty() {
                path.push_str(&self.locked_action);
                path.push(' ');
            }
            path.push_str(&first.name);
            return path;
        }
        first.prefix.clone()
    }

    pub fn suggestion(&self) -> String {
        if self.mode() != Mode::Controls || self.input.is_empty() {
            return String::new();
        }
        let Some(first) = self.items.get(self.selected) else {
            return String::new();
        };
        let typed = self.input.to_lowercase();
        let candidate = if self.directory_mode() {
            &first.name
        } else if !first.key.is_empty() {
            &first.key
        } else {
            &first.name
        };
        if candidate.to_lowercase().starts_with(&typed) && candidate.len() > typed.len() {
            let char_count = typed.chars().count();
            return candidate.chars().skip(char_count).collect();
        }
        String::new()
    }

    pub fn footer_hint(&self) -> String {
        if self.pending_network.is_some() {
            return "Alt+H Show / hide password".into();
        }
        if !self.armed.is_empty() {
            return if self.armed == "Delete" {
                "Press Shift+↵ to delete · Ctrl+H to cancel".into()
            } else {
                "Ctrl+H  Cancel".into()
            };
        }
        if self.inbox() && self.action_notice.is_some() {
            return "↵ Run action".into();
        }
        if self.inbox() {
            return "↵ Open   ·   TAB Actions   ·   DEL Dismiss   ·   CTRL+Y Copy".into();
        }
        match self.mode() {
            Mode::Clip => return "↵ Copy   ·   SHIFT+↵ ×2 Delete".into(),
            Mode::Files => return "↵ Open / Neovim   ·   SHIFT+↵ Alternate   ·   y Yank Path".into(),
            Mode::Calc => {
                return if self.calc_ready() {
                    "↵ Copy result   ·   CTRL+Y Copy".into()
                } else {
                    "Type an expression".into()
                };
            }
            Mode::Run => return "↵ Run in Ghostty   ·   SHIFT+↵ Background".into(),
            Mode::Note => return format!("↵ Append to {}", self.cfg.note_name()),
            Mode::Emoji => return "↵ Copy symbol".into(),
            Mode::Controls => {
                if self.locked_section == "tms" {
                    return "↵ Attach / open   ·   SHIFT+↵ Open here".into();
                }
                if self.locked_section == "ssh" {
                    return "↵ SSH in Ghostty   ·   SHIFT+↵ Copy host".into();
                }
                if self.locked_section == "theme" {
                    return "↵ Switch theme".into();
                }
                match self.locked_action.as_str() {
                    "connect" => return "↵ Connect".into(),
                    "pair" => return "↵ Pair device".into(),
                    "disconnect" => return "↵ Disconnect".into(),
                    "profile" => return "↵ Set power profile".into(),
                    _ => {
                        return if !self.locked_section.is_empty() {
                            "↵ Select   ·   TAB Complete".into()
                        } else {
                            "↵ Enter section   ·   SPACE / TAB Complete".into()
                        };
                    }
                }
            }
            _ => {}
        }
        if let Some(first) = self.items.get(self.selected) {
            match first.kind {
                ItemKind::Window => return "↵ Focus window   ·   SHIFT+↵ New instance".into(),
                ItemKind::Sum => return "↵ Copy result   ·   CTRL+Y Copy".into(),
                ItemKind::Mode => return "↵ Enter mode".into(),
                ItemKind::Tmux | ItemKind::Project => {
                    return "↵ Open project   ·   SHIFT+↵ Open here".into();
                }
                _ => {}
            }
        }
        "↵ Open   ·   ↑↓ Navigate   ·   @ Controls".into()
    }

    pub fn empty_message(&self) -> String {
        if self.inbox() && self.qs.privacy {
            return "Notifications are hidden while screen sharing.".into();
        }
        if self.inbox() && self.qs.notifications.count == 0 {
            return "Inbox is empty — you’re all caught up.".into();
        }
        if self.inbox() && self.arg().eq_ignore_ascii_case("unread") {
            return "No unread notifications.".into();
        }
        if self.scanning_wifi && self.qs.wifi.networks.is_empty() {
            return "Scanning for nearby Wi-Fi networks…".into();
        }
        if self.discovering_bt {
            return "Searching for nearby Bluetooth devices…".into();
        }
        if self.mode() == Mode::Clip && self.qs.privacy {
            return "Clipboard history is hidden while screen sharing.".into();
        }
        if self.is_loading() {
            return if self.mode() == Mode::Files {
                "Indexing files…".into()
            } else {
                "Loading…".into()
            };
        }
        if !self.arg().is_empty() {
            return "No matches. Try a shorter search.".into();
        }
        match self.mode() {
            Mode::Search => "Type an app or command, or press @ to browse connectors.".into(),
            Mode::Windows => "No other open windows.".into(),
            Mode::Clip => "Clipboard history is empty.".into(),
            Mode::Files => "No files found in home directory.".into(),
            Mode::Run => {
                "Type a command — ↵ runs in Ghostty, Shift+↵ runs in background.".into()
            }
            Mode::Note => format!("Type a note to append to {}.", self.cfg.note_name()),
            Mode::Calc => "Try 240 * 1.15, sqrt(144), or 100 usd to eur.".into(),
            Mode::Controls if self.locked_section == "tms" => {
                "No tmux sessions or projects found.".into()
            }
            Mode::Controls if self.locked_section == "ssh" => {
                "No SSH hosts or Tailscale peers found.".into()
            }
            _ => "No results.".into(),
        }
    }

    pub fn is_loading(&self) -> bool {
        (self.mode() == Mode::Clip && self.loading_clip)
            || (self.mode() == Mode::Files && self.loading_files && self.file_entries.is_empty())
            || (self.locked_section == "tms" && self.loading_tmux)
            || (self.locked_section == "ssh" && self.loading_ssh)
    }

    pub fn toggle_help(&mut self) {
        if self.pending_network.is_some() {
            return;
        }
        self.show_help = !self.show_help;
        if self.show_help {
            self.panel = None;
            self.hovered_row = None;
        }
    }

    pub fn toggle_preview(&mut self) {
        if self.pending_network.is_some() {
            return;
        }
        let next = !self.preview_visible();
        self.preview_override = Some(next);
    }

    pub fn context_path(&self) -> Vec<String> {
        if let Some(ref net) = self.pending_network {
            return vec!["@".into(), "wi-fi".into(), net.clone()];
        }
        if let Some(ref n) = self.action_notice {
            return vec!["@".into(), "notifications".into(), n.sender.clone()];
        }
        match self.mode() {
            Mode::Search => Vec::new(),
            Mode::Controls => {
                let mut out = vec!["@".to_string()];
                if !self.locked_section.is_empty() {
                    out.push(section_title(&self.locked_section).to_lowercase());
                }
                if !self.locked_action.is_empty() {
                    out.push(self.locked_action.clone());
                }
                out
            }
            Mode::Actions => vec![":commands".into()],
            Mode::Windows => vec!["#windows".into()],
            Mode::Calc => vec!["=calc".into()],
            Mode::Run => vec![">run".into()],
            Mode::Note => vec!["+note".into()],
            Mode::Emoji => vec![":emoji".into()],
            Mode::Clip => vec![";clip".into()],
            Mode::Files => vec!["?".into()],
        }
    }

    pub fn help_bindings(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        vec![
            ("MOTION", "Ctrl+J / K", "Next / previous result"),
            ("MOTION", "Ctrl+N / P", "Next / previous result"),
            ("MOTION", "Ctrl+D / U", "Half page down / up"),
            ("MOTION", "Ctrl+H", "Back or cancel"),
            ("MOTION", "Ctrl+O", "Jump back in history"),
            ("EDIT", "Ctrl+W", "Delete previous word"),
            ("EDIT", "Ctrl+A / E", "Start / end of input"),
            ("EDIT", "Ctrl+R", "Recent searches"),
            ("EDIT", "Alt+H", "Restore hidden results"),
            ("MODES", "@ / Super+P", "Connectors"),
            ("MODES", "?", "Find files"),
            ("MODES", "Super+N", "Notifications"),
            ("MODES", "; / :", "Clipboard / emoji"),
            ("MODES", "= / > / +", "Calculator / shell / note"),
            ("ACTIONS", "Ctrl+L / ↵", "Open selection"),
            ("ACTIONS", "Alt+Enter", "Contextual actions"),
            ("ACTIONS", "Ctrl+Y", "Copy selection"),
            ("ACTIONS", "Alt+P", "Toggle preview"),
            ("ACTIONS", "Esc / Ctrl+C", "Close launcher"),
        ]
    }

    pub fn open_with(&mut self, prefix: &str) {
        self.theme.reload_if_changed(&self.cfg.theme_file);
        if self.open && prefix == self.current_prefix_sig() {
            self.close();
            return;
        }
        let was_open = self.open;
        self.show_help = false;
        if !was_open {
            self.nav_history.clear();
            self.preview_override = None;
            self.pending_requests.push(AsyncRequest::RefreshApps);
        }
        self.open = true;
        self.pending_requests.push(AsyncRequest::QsState);
        self.start_inner(prefix, was_open);
    }

    pub fn toggle(&mut self, prefix: &str) {
        if self.open && (prefix.is_empty() || prefix == self.current_prefix_sig()) {
            self.close();
        } else {
            self.open_with(prefix);
        }
    }

    // Acknowledge only IDs from the visible snapshot. New arrivals stay unread.
    fn leave_inbox(&mut self) {
        if !self.inbox() || self.qs.privacy { return; }
        let ids: Vec<_> = self.qs.notifications.items.iter().filter(|n| n.unread)
            .map(|n| n.id.to_string()).collect();
        if !ids.is_empty() {
            self.pending_requests.push(AsyncRequest::ReadNotices(ids.join(",")));
            self.pending_requests.push(AsyncRequest::QsState);
        }
    }

    pub fn close(&mut self) {
        self.leave_inbox();
        self.show_help = false;
        self.preview_override = None;
        self.nav_history.clear();
        self.panel = None;
        self.set_scan_states(false, false);
        self.open = false;
        self.armed.clear();
        self.pending_network = None;
        self.password.clear();
        self.show_password = false;
        self.action_notice = None;
        self.active_prefix.clear();
        self.locked_section.clear();
        self.locked_action.clear();
        self.input.clear();
        self.cursor = 0;
        self.hovered_row = None;
        self.hovered_back = false;
        self.hovered_clear = false;
        self.hovered_eye = false;
        self.clip_entries.clear();
        self.clip_thumbs.clear();
        self.clip_thumb_requested.clear();
    }

    pub fn start(&mut self, pref: &str) {
        self.start_inner(pref, true);
    }

    fn start_inner(&mut self, pref: &str, record_history: bool) {
        self.leave_inbox();
        let prev_entry = if record_history && self.open {
            Some(NavEntry {
                prefix_sig: self.current_prefix_sig(),
                input: self.input.clone(),
                selected: self.selected,
            })
        } else {
            None
        };
        self.show_help = false;
        self.panel = None;
        // Ctrl+H, Backspace and breadcrumb clicks all return through here.
        let return_key = if pref == "@" {
            self.locked_section.clone()
        } else if !self.locked_action.is_empty() && pref == self.parent_controls_query() {
            self.locked_action.clone()
        } else {
            String::new()
        };
        self.hovered_row = None;
        self.action_notice = None;
        self.pending_network = None;
        self.password.clear();
        self.show_password = false;
        self.armed.clear();

        let prefix = if pref == "windows" || pref == "actions" {
            pref
        } else if let Some(first) = pref.chars().next()
            && matches!(first, '=' | '>' | '+' | ':' | ';' | '@' | '?')
        {
            &pref[..first.len_utf8()]
        } else {
            ""
        };

        self.locked_section.clear();
        self.locked_action.clear();
        self.active_prefix = prefix.to_string();
        self.input = pref[prefix.len()..].to_string();
        self.cursor = self.input.len();
        self.lock_tokens();
        let next_sig = self.current_prefix_sig();
        if let Some(prev) = prev_entry
            && prev.prefix_sig != next_sig
            && self.nav_history.last() != Some(&prev)
        {
            if self.nav_history.len() >= 32 {
                self.nav_history.remove(0);
            }
            self.nav_history.push(prev);
        }
        self.selected = 0;
        self.scroll_offset = 0;
        self.trigger_probes();
        self.update_calc();
        self.rebuild_items();
        if !return_key.is_empty()
            && let Some(index) = self.items.iter().position(|item| item.key == return_key)
        {
            self.selected = index;
        }
    }

    pub fn jump_back(&mut self) -> bool {
        if self.show_help {
            self.show_help = false;
            return true;
        }
        if self.panel.is_some() {
            self.panel_back();
            return true;
        }
        if let Some(prev) = self.nav_history.pop() {
            self.start_inner(&prev.prefix_sig, false);
            self.input = prev.input;
            self.cursor = self.input.len();
            self.update_calc();
            self.rebuild_items();
            self.selected = prev.selected.min(self.items.len().saturating_sub(1));
            return true;
        }
        if self.can_step_back() {
            self.step_back();
            return true;
        }
        false
    }

    pub fn toggle_actions(&mut self) {
        let query = if matches!(self.mode(), Mode::Search | Mode::Actions) {
            self.input.clone()
        } else {
            String::new()
        };
        let next = if self.mode() == Mode::Actions {
            ""
        } else {
            "actions"
        };
        self.start(next);
        self.input = query;
        self.cursor = self.input.len();
        self.update_calc();
        self.rebuild_items();
    }

    pub fn step_back(&mut self) {
        if !self.armed.is_empty() {
            self.armed.clear();
        } else if self.pending_network.is_some() {
            self.pending_network = None;
            self.password.clear();
            self.show_password = false;
        } else if self.inbox() && self.action_notice.is_some() {
            self.action_notice = None;
            self.rebuild_items();
            self.selected = self
                .notice_index
                .min(self.items.len().saturating_sub(1));
        } else if self.mode() == Mode::Controls {
            let parent = self.parent_controls_query();
            self.start(&parent);
        } else if !self.active_prefix.is_empty() {
            self.start("");
        } else {
            self.close();
        }
    }

    pub fn insert_text(&mut self, text: &str) {
        if self.pending_network.is_some() {
            self.password.push_str(text);
            return;
        }
        if self.action_notice.is_some() {
            return;
        }
        self.armed.clear();
        self.input.insert_str(self.cursor, text);
        self.cursor += text.len();
        self.on_input_edited();
    }

    pub fn backspace(&mut self) {
        if self.pending_network.is_some() {
            self.password.pop();
            return;
        }
        if self.action_notice.is_some() {
            self.step_back();
            return;
        }
        if self.input.is_empty() && !self.active_prefix.is_empty() {
            if !self.locked_action.is_empty() {
                let sec = self.locked_section.clone();
                self.start(&format!("@{sec} "));
            } else if !self.locked_section.is_empty() {
                self.start("@");
            } else {
                self.start("");
            }
            return;
        }
        if self.cursor > 0 {
            let prev = self.input[..self.cursor]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.input.drain(prev..self.cursor);
            self.cursor = prev;
            self.armed.clear();
            self.on_input_edited();
        }
    }

    pub fn clear_input(&mut self) {
        if self.pending_network.is_some() {
            self.password.clear();
            return;
        }
        if !self.input.is_empty() {
            self.input.clear();
            self.cursor = 0;
            self.armed.clear();
            self.on_input_edited();
        } else if !self.active_prefix.is_empty() {
            self.start("");
        }
    }

    pub(crate) fn on_input_edited(&mut self) {
        if self.active_prefix.is_empty()
            && let Some(first) = self.input.chars().next()
            && matches!(first, '=' | '>' | '+' | ':' | ';' | '@' | '?')
        {
            let full = self.input.clone();
            self.start(&full);
            return;
        }
        let prev_sec = self.locked_section.clone();
        let prev_act = self.locked_action.clone();
        self.lock_tokens();
        if self.locked_section != prev_sec || self.locked_action != prev_act {
            self.trigger_probes();
        }
        self.selected = 0;
        self.scroll_offset = 0;
        self.update_calc();
        self.rebuild_items();
    }

    fn lock_tokens(&mut self) {
        if self.mode() != Mode::Controls {
            return;
        }
        let mut rest = self.input.trim_start().to_string();
        let mut section = self.locked_section.clone();
        let mut action = self.locked_action.clone();

        if section.is_empty()
            && let Some(ws_idx) = rest.find(char::is_whitespace)
        {
            let tok = &rest[..ws_idx];
            if let Some(matched) = match_section(tok) {
                section = matched.to_string();
                rest = rest[ws_idx..].trim_start().to_string();
            }
        }
        if !section.is_empty()
            && action.is_empty()
            && !matches!(section.as_str(), "theme" | "tms" | "ssh" | "notifications")
            && let Some(ws_idx) = rest.find(char::is_whitespace)
        {
            let tok = &rest[..ws_idx];
            if let Some(matched) = match_action(&section, tok) {
                action = matched.to_string();
                rest = rest[ws_idx..].trim_start().to_string();
            }
        }

        self.locked_section = section;
        self.locked_action = action;
        if self.input != rest {
            self.input = rest;
            self.cursor = self.input.len();
        }
    }

    fn trigger_probes(&mut self) {
        let want_wifi_scan =
            self.mode() == Mode::Controls && self.locked_section == "wifi" && self.locked_action == "connect" && self.qs.wifi.enabled;
        let want_bt_disc =
            self.mode() == Mode::Controls && self.locked_section == "bluetooth" && self.locked_action == "pair" && self.qs.bluetooth.enabled;
        self.set_scan_states(want_wifi_scan, want_bt_disc);

        if self.mode() == Mode::Clip {
            self.loading_clip = true;
            self.clip_entries.clear();
            self.clip_thumbs.clear();
            self.clip_thumb_requested.clear();
            self.pending_requests.push(AsyncRequest::Cliphist);
        } else if self.mode() == Mode::Files {
            let stale = self
                .files_loaded_at
                .is_none_or(|t| t.elapsed().as_secs() >= 30);
            if (self.file_entries.is_empty() || stale) && !self.loading_files {
                self.loading_files = true;
                self.pending_requests.push(AsyncRequest::Files);
            }
        } else if (self.mode() == Mode::Controls && self.locked_section == "tms")
            || self.mode() == Mode::Search
        {
            if self.tmux_entries.is_empty() {
                self.loading_tmux = true;
            }
            self.pending_requests.push(AsyncRequest::Tmux);
            if self.mode() == Mode::Search && !self.qs.privacy && self.prefs.needs_ssh() {
                self.pending_requests.push(AsyncRequest::Ssh);
            }
        } else if self.mode() == Mode::Controls && self.locked_section == "ssh" {
            self.loading_ssh = true;
            self.pending_requests.push(AsyncRequest::Ssh);
        } else if self.mode() == Mode::Controls {
            self.pending_requests.push(AsyncRequest::QsState);
        }
    }

    fn set_scan_states(&mut self, wifi: bool, bt: bool) {
        if self.scanning_wifi != wifi {
            self.scanning_wifi = wifi;
            let _ = qs_ipc::call_qs(
                &self.cfg.qs_sock,
                "wifi",
                "scan",
                &[if wifi { "1" } else { "0" }],
            );
        }
        if self.discovering_bt != bt {
            self.discovering_bt = bt;
            let _ = qs_ipc::call_qs(
                &self.cfg.qs_sock,
                "bluetooth",
                "discover",
                &[if bt { "1" } else { "0" }],
            );
        }
    }

    fn update_calc(&mut self) {
        if !self.calc_active() || self.arg().is_empty() {
            return;
        }
        let expr = self.arg().to_string();
        if let Some(res) = math::eval_fast(&expr) {
            self.calc_for = expr;
            self.calc_result = res;
        } else if self.calc_for != expr {
            self.pending_requests.push(AsyncRequest::Qalc(expr));
        }
    }

    pub fn apply_qalc_result(&mut self, expr: String, res: Option<String>) {
        if self.arg() == expr {
            self.calc_for = expr;
            self.calc_result = res.unwrap_or_default();
            self.rebuild_items();
        }
    }

    pub fn move_selection(&mut self, delta: isize, max_visible: usize) {
        if self.items.is_empty() {
            return;
        }
        self.armed.clear();
        let len = self.items.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(len)) as usize;
        self.ensure_selected_visible(max_visible);
        self.queue_selected_file_preview();
    }

    pub fn page_selection(&mut self, delta: isize, max_visible: usize) {
        if self.items.is_empty() {
            return;
        }
        self.armed.clear();
        let next = (self.selected as isize + delta).clamp(0, self.items.len() as isize - 1);
        self.selected = next as usize;
        self.ensure_selected_visible(max_visible);
        self.queue_selected_file_preview();
    }

    pub fn ensure_selected_visible(&mut self, max_visible: usize) {
        if max_visible == 0 {
            return;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + max_visible {
            self.scroll_offset = self.selected + 1 - max_visible;
        }
        let max_off = self.items.len().saturating_sub(max_visible);
        self.scroll_offset = self.scroll_offset.min(max_off);
    }

    pub fn scroll_wheel(&mut self, delta_rows: isize, max_visible: usize) {
        let max_off = self.items.len().saturating_sub(max_visible) as isize;
        let next = (self.scroll_offset as isize + delta_rows).clamp(0, max_off);
        self.scroll_offset = next as usize;
    }

    pub fn submit_password(&mut self) {
        let Some(net) = self.pending_network.take() else {
            return;
        };
        let psk = std::mem::take(&mut self.password);
        self.show_password = false;
        if psk.is_empty() {
            return;
        }
        if qs_ipc::call_qs(&self.cfg.qs_sock, "wifi", "connect", &[&net, &psk]).is_err() {
            let _ = Command::new("nmcli")
                .args(["device", "wifi", "connect", &net, "password", &psk])
                .spawn();
        }
        self.pending_requests.push(AsyncRequest::QsState);
        self.rebuild_items();
    }

    pub fn open_notice_actions(&mut self) {
        if !self.inbox() || self.action_notice.is_some() {
            return;
        }
        if let Some(item) = self.items.get(self.selected)
            && let ItemAction::NoticeOp { notice, .. } = &item.action
        {
            self.notice_index = self.selected;
            self.action_notice = Some(notice.clone());
            self.selected = 0;
            self.scroll_offset = 0;
            self.rebuild_items();
        }
    }

    pub fn quick_notice_op(&mut self, copy: bool) {
        if !self.inbox() {
            return;
        }
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        if let ItemAction::NoticeOp { notice, .. } = item.action.clone() {
            self.perform_notice(&notice, if copy { NoticeOp::Copy } else { NoticeOp::Dismiss });
        }
    }

    pub fn copy_selected_quick(&mut self) -> bool {
        if self.inbox() {
            self.quick_notice_op(true);
            return true;
        }
        let Some(item) = self.items.get(self.selected).cloned() else {
            return false;
        };
        if self.qs.privacy && matches!(item.kind, ItemKind::Clip | ItemKind::Notice) {
            return false;
        }
        match &item.action {
            ItemAction::CopyValue(v) => {
                self.wl_copy(v);
                self.close();
                true
            }
            ItemAction::SshConnect { copy_value, .. } => {
                self.wl_copy(copy_value);
                self.close();
                true
            }
            ItemAction::ClipEntry { .. } => {
                self.activate(self.selected, false);
                true
            }
            ItemAction::OpenFile { path, .. } => {
                self.wl_copy(path);
                self.close();
                true
            }
            ItemAction::OpenProject(entry) => {
                let value = if !entry.path.is_empty() {
                    entry.path.as_str()
                } else {
                    entry.name.as_str()
                };
                self.wl_copy(value);
                self.close();
                true
            }
            ItemAction::LaunchApp(app) => {
                let value = app
                    .command
                    .first()
                    .map(String::as_str)
                    .unwrap_or(app.name.as_str());
                self.wl_copy(value);
                self.close();
                true
            }
            ItemAction::FocusWindow { win_id, .. } => {
                let value = if self.qs.privacy {
                    item.name.clone()
                } else {
                    self.niri
                        .snapshot()
                        .windows
                        .get(win_id)
                        .and_then(|w| w.title.clone())
                        .unwrap_or_else(|| item.name.clone())
                };
                self.wl_copy(&value);
                self.close();
                true
            }
            ItemAction::RunShell(cmd) => {
                if cmd.is_empty() {
                    return false;
                }
                self.wl_copy(cmd);
                self.close();
                true
            }
            ItemAction::AppendNote(note) => {
                if note.is_empty() {
                    return false;
                }
                self.wl_copy(note);
                self.close();
                true
            }
            ItemAction::EnterPrefix(pref) => {
                self.wl_copy(pref);
                self.close();
                true
            }
            ItemAction::SetTheme(_) => {
                let value = if let Some(sw) = item.swatch {
                    format!("#{:02X}{:02X}{:02X}", sw.accent.r, sw.accent.g, sw.accent.b)
                } else {
                    item.name.clone()
                };
                self.wl_copy(&value);
                self.close();
                true
            }
            _ => false,
        }
    }

    pub fn activate(&mut self, idx: usize, shift: bool) {
        if self.pending_network.is_some() {
            self.submit_password();
            return;
        }
        let Some(item) = self.items.get(idx).cloned() else {
            return;
        };
        if item.kind == ItemKind::Hint {
            return;
        }
        self.selected = idx;

        if item.kind == ItemKind::Clip && shift && self.armed != "Delete" {
            self.armed = "Delete".into();
            return;
        }
        if item.confirm {
            let token = if !item.verb.is_empty() {
                item.verb.clone()
            } else {
                item.name.clone()
            };
            if self.armed != token {
                self.armed = token;
                return;
            }
        }
        self.armed.clear();
        if !(shift && matches!(item.action, ItemAction::SshConnect { .. })) {
            self.learn_selection(&item);
        }

        match item.action {
            ItemAction::None => {}
            ItemAction::EnterPrefix(pref) => {
                self.start(&pref);
            }
            ItemAction::FocusWindow { win_id, app } => {
                if !shift || app.is_none() {
                    self.niri.focus_window(win_id);
                    self.close();
                } else if let Some(a) = app {
                    self.launch_app(&a);
                    self.close();
                }
            }
            ItemAction::LaunchApp(app) => {
                self.launch_app(&app);
                self.close();
            }
            ItemAction::QsCall {
                target,
                func,
                args,
                keep_open,
            } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let _ = qs_ipc::call_qs(&self.cfg.qs_sock, target, func, &refs);
                if keep_open {
                    self.pending_requests.push(AsyncRequest::QsState);
                } else {
                    self.close();
                }
            }
            ItemAction::SetTheme(id) => {
                if qs_ipc::call_qs(&self.cfg.qs_sock, "theme", "set", &[&id]).is_err() {
                    let _ = Command::new(&self.cfg.theme_switch_bin)
                        .args([&id, "--quiet"])
                        .spawn();
                }
                self.theme = Theme::preset(&id);
                self.close();
            }
            ItemAction::CopyValue(v) => {
                self.wl_copy(&v);
                self.close();
            }
            ItemAction::ClipEntry { line } => {
                if shift {
                    let _ = Command::new("sh")
                        .args([
                            "-c",
                            r#"printf "%s" "$1" | "$2" delete"#,
                            "sh",
                            &line,
                            &self.cfg.cliphist_bin,
                        ])
                        .spawn();
                    self.clip_entries.retain(|l| l != &line);
                    self.rebuild_items();
                } else {
                    let _ = Command::new("sh")
                        .args([
                            "-c",
                            r#"printf "%s" "$1" | "$2" decode | "$3""#,
                            "sh",
                            &line,
                            &self.cfg.cliphist_bin,
                            &self.cfg.wl_copy_bin,
                        ])
                        .spawn();
                    self.close();
                }
            }
            ItemAction::OpenFile {
                path,
                is_dir,
                is_text,
                ..
            } => {
                if is_dir {
                    if shift {
                        self.niri.spawn(&["xdg-open".into(), path]);
                    } else {
                        self.niri.spawn(&[
                            self.cfg.terminal_bin.clone(),
                            format!("--working-directory={path}"),
                        ]);
                    }
                } else if is_text {
                    if shift {
                        self.niri.spawn(&["xdg-open".into(), path]);
                    } else {
                        self.niri.spawn(&[
                            self.cfg.terminal_bin.clone(),
                            "-e".into(),
                            self.cfg.editor_bin.clone(),
                            path,
                        ]);
                    }
                } else if shift {
                    let parent = std::path::Path::new(&path)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or(path);
                    self.niri.spawn(&[
                        self.cfg.terminal_bin.clone(),
                        format!("--working-directory={parent}"),
                    ]);
                } else {
                    self.niri.spawn(&["xdg-open".into(), path]);
                }
                self.close();
            }
            ItemAction::RunShell(cmd) => {
                if cmd.is_empty() {
                    return;
                }
                if shift {
                    self.niri.spawn(&["sh".into(), "-c".into(), cmd]);
                } else {
                    let shell_cmd = format!(r#"{cmd}; exec "${{SHELL:-sh}}""#);
                    self.niri.spawn(&[
                        self.cfg.terminal_bin.clone(),
                        "-e".into(),
                        "sh".into(),
                        "-c".into(),
                        shell_cmd,
                    ]);
                }
                self.close();
            }
            ItemAction::AppendNote(note) => {
                if !note.is_empty() {
                    if let Some(parent) = self.cfg.notes_file.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Ok(mut f) = OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&self.cfg.notes_file)
                    {
                        let _ = writeln!(f, "- {note}");
                    }
                }
                self.close();
            }
            ItemAction::OpenProject(entry) => {
                let niri = self.niri.snapshot();
                if !shift
                    && let Some(wid) = entry.window_id
                    && niri.windows.contains_key(&wid)
                {
                    self.niri.focus_window(wid);
                    self.close();
                    return;
                }
                if !shift
                    && let Some(ws) = niri
                        .workspaces
                        .iter()
                        .find(|w| w.name.as_deref() == Some("code"))
                {
                    self.niri.focus_workspace(ws.id);
                }
                let mut cmd = vec![
                    self.cfg.terminal_bin.clone(),
                    "--gtk-single-instance=false".into(),
                    "-e".into(),
                    "tmux".into(),
                ];
                if entry.is_session {
                    cmd.extend(["attach-session".into(), "-t".into(), format!("={}", entry.name)]);
                } else {
                    cmd.extend([
                        "new-session".into(),
                        "-As".into(),
                        entry.session_name,
                        "-c".into(),
                        entry.path,
                    ]);
                }
                self.niri.spawn(&cmd);
                self.close();
            }
            ItemAction::SshConnect { host, copy_value } => {
                if shift {
                    self.wl_copy(&copy_value);
                } else {
                    self.niri.spawn(&[
                        self.cfg.terminal_bin.clone(),
                        "-e".into(),
                        "ssh".into(),
                        host,
                    ]);
                }
                self.close();
            }
            ItemAction::ExecDetached(cmd) => {
                if !cmd.is_empty() {
                    let _ = Command::new(&cmd[0])
                        .args(&cmd[1..])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }
                self.close();
            }
            ItemAction::WifiConnect { name, needs_psk } => {
                if needs_psk {
                    self.pending_network = Some(name);
                    self.password.clear();
                    self.show_password = false;
                } else {
                    if qs_ipc::call_qs(&self.cfg.qs_sock, "wifi", "connect", &[&name]).is_err() {
                        let _ = Command::new("nmcli")
                            .args(["device", "wifi", "connect", &name])
                            .spawn();
                    }
                    self.pending_requests.push(AsyncRequest::QsState);
                }
            }
            ItemAction::NoticeOp { notice, op } => {
                self.perform_notice(&notice, op);
            }
        }
    }

    pub(crate) fn perform_notice(&mut self, notice: &QsNotice, op: NoticeOp) {
        if self.qs.privacy {
            return;
        }
        self.action_notice = None;
        match op {
            NoticeOp::Copy => {
                let text = if notice.body.is_empty() {
                    notice.summary.clone()
                } else if notice.summary.is_empty() {
                    notice.body.clone()
                } else {
                    format!("{}\n{}", notice.summary, notice.body)
                };
                self.wl_copy(&text);
                self.close();
            }
            NoticeOp::Dismiss => {
                let id_s = notice.id.to_string();
                let _ = qs_ipc::call_qs(&self.cfg.qs_sock, "notifications", "dismiss", &[&id_s]);
                self.qs.notifications.items.retain(|n| n.id != notice.id);
                self.qs.notifications.count = self.qs.notifications.items.len();
                self.rebuild_items();
            }
            NoticeOp::Invoke(act_id) => {
                let id_s = notice.id.to_string();
                let _ = qs_ipc::call_qs(
                    &self.cfg.qs_sock,
                    "notifications",
                    "invoke",
                    &[&id_s, &act_id],
                );
                self.close();
            }
            NoticeOp::Open => {
                let id_s = notice.id.to_string();
                let _ = qs_ipc::call_qs(&self.cfg.qs_sock, "notifications", "open", &[&id_s]);
                self.close();
            }
        }
    }

    fn launch_app(&self, app: &DesktopApp) {
        if !self.qs.privacy { self.apps.bump_usage(&app.id); }
        if app.terminal {
            let mut cmd = vec![self.cfg.terminal_bin.clone(), "-e".into()];
            cmd.extend(app.command.clone());
            self.niri.spawn(&cmd);
        } else {
            self.niri.spawn(&app.command);
        }
    }

    pub(crate) fn wl_copy(&self, text: &str) {
        if let Ok(mut child) = Command::new(&self.cfg.wl_copy_bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
        }
    }

    pub fn queue_selected_file_preview(&mut self) {
        if self.mode() != Mode::Files {
            return;
        }
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        if let ItemAction::OpenFile { ref path, .. } = item.action
            && !self.file_previews.contains_key(path)
            && self.file_preview_requested.insert(path.clone())
        {
            self.pending_requests.push(AsyncRequest::FilePreview {
                path: path.clone(),
            });
        }
    }

    pub fn rebuild_items(&mut self) {
        if self.pending_network.is_some() {
            self.items.clear();
            self.selected = 0;
            return;
        }
        let q = self.arg().to_lowercase();
        let niri = self.niri.snapshot();

        let next = match self.mode() {
            Mode::Clip => self.build_clip_items(&q),
            Mode::Files => self.build_file_items(&q),
            Mode::Run => {
                if self.arg().is_empty() {
                    Vec::new()
                } else {
                    vec![LauncherItem {
                        kind: ItemKind::Run,
                        key: String::new(),
                        verb: "Run".into(),
                        name: self.arg().to_string(),
                        body: String::new(),
                        detail: "in Ghostty".into(),
                        badge: "Shell".into(),
                        icon: "terminal".into(),
                        app_icon: String::new(),
                        emoji: String::new(),
                        swatch: None,
                        color_clip: None,
                        clip_id: String::new(),
                        clip_format: String::new(),
                        is_code: true,
                        active: false,
                        confirm: false,
                        prefix: String::new(),
                        action: ItemAction::RunShell(self.arg().to_string()),
                    }]
                }
            }
            Mode::Note => {
                if self.arg().is_empty() {
                    Vec::new()
                } else {
                    vec![LauncherItem {
                        kind: ItemKind::Note,
                        key: String::new(),
                        verb: "Note".into(),
                        name: self.arg().to_string(),
                        body: String::new(),
                        detail: "Append bullet".into(),
                        badge: self.cfg.note_name(),
                        icon: "edit_note".into(),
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
                        action: ItemAction::AppendNote(self.arg().to_string()),
                    }]
                }
            }
            Mode::Emoji => self.build_emoji_items(&q),
            Mode::Calc => self.build_calc_items(),
            Mode::Controls => {
                if self.inbox() {
                    self.build_notification_items(&q)
                } else if self.directory_mode() {
                    self.build_directory_items(&q)
                } else {
                    self.build_control_items(&q)
                }
            }
            Mode::Actions => self.build_actions_filtered(&q),
            Mode::Windows => self.build_windows_items(&q, &niri, true).0,
            Mode::Search => self.build_search_items(&q, &niri),
        };

        // Worker and compositor updates may reorder results while the panel is open.
        if self.qs.privacy
            && self.panel.as_ref().is_some_and(|p| {
                p.standalone
                    || p.editing_alias()
                    || self
                        .items
                        .get(self.selected)
                        .is_some_and(LauncherItem::personal)
            })
        {
            self.panel = Some(crate::actions::ActionPanel::unavailable());
        }
        if self.panel.as_ref().is_some_and(|p| !p.standalone) {
            let target = self.items.get(self.selected).and_then(|old| {
                next.iter().position(|row| {
                    row.action == old.action && row.name == old.name && row.confirm == old.confirm
                })
            });
            if let Some(index) = target
                && !(self.qs.privacy && matches!(next[index].kind, ItemKind::Window | ItemKind::Clip | ItemKind::Notice))
            {
                self.selected = index;
            } else {
                // Keep keyboard focus here until explicitly dismissed. An Enter
                // already in flight must not run the next result underneath.
                self.panel = Some(crate::actions::ActionPanel::unavailable());
            }
        }
        self.items = next;
        if self.items.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
        } else {
            self.selected = self.selected.min(self.items.len() - 1);
        }
        self.armed.clear();

        // Enqueue visible clipboard image thumbnails cleanly.
        if self.mode() == Mode::Clip && !self.qs.privacy {
            let mut queued = 0;
            for item in self.items.iter().take(12) {
                if !item.clip_format.is_empty()
                    && !item.clip_id.is_empty()
                    && !self.clip_thumbs.contains_key(&item.clip_id)
                    && self.clip_thumb_requested.insert(item.clip_id.clone())
                {
                    self.pending_requests.push(AsyncRequest::ClipThumb {
                        clip_id: item.clip_id.clone(),
                        format: item.clip_format.clone(),
                    });
                    queued += 1;
                    if queued >= 8 {
                        break;
                    }
                }
            }
        }
        self.queue_selected_file_preview();
    }

    fn build_file_items(&self, q: &str) -> Vec<LauncherItem> {
        let mut scored: Vec<(f64, usize, &FileEntry)> = Vec::new();
        for (idx, entry) in self.file_entries.iter().enumerate() {
            let score = if q.is_empty() {
                let depth_pen = entry.rel_path.matches('/').count() as f64 * 4.0;
                let dir_bias = if entry.is_dir { 1.5 } else { 0.0 };
                Some(depth_pen + dir_bias)
            } else {
                fuzzy_score(q, &[&entry.name, &entry.rel_path]).map(|s| {
                    let name_bonus = if entry.name.to_lowercase().contains(q) {
                        -8.0
                    } else {
                        0.0
                    };
                    let depth_pen = entry.rel_path.matches('/').count() as f64 * 0.6;
                    s + name_bonus + depth_pen
                })
            };
            if let Some(sc) = score {
                scored.push((sc, idx, entry));
            }
        }
        scored.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.2.rel_path.len().cmp(&b.2.rel_path.len()))
                .then_with(|| a.1.cmp(&b.1))
        });

        scored
            .into_iter()
            .take(80)
            .map(|(_, _, e)| {
                let icon = if e.is_dir {
                    "folder"
                } else if matches!(
                    e.ext.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg"
                ) {
                    "image"
                } else if e.is_text {
                    "code"
                } else {
                    "description"
                };
                let badge = if e.is_dir {
                    "Dir".to_string()
                } else if !e.ext.is_empty() && e.ext.len() <= 5 {
                    e.ext.to_lowercase()
                } else {
                    String::new()
                };
                LauncherItem {
                    kind: ItemKind::File,
                    key: e.rel_path.clone(),
                    verb: String::new(),
                    name: e.name.clone(),
                    body: e.rel_path.clone(),
                    detail: e.parent_rel.clone(),
                    badge,
                    icon: icon.into(),
                    app_icon: String::new(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: true,
                    active: false,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::OpenFile {
                        path: e.abs_path.clone(),
                        rel_path: e.rel_path.clone(),
                        is_dir: e.is_dir,
                        is_text: e.is_text,
                    },
                }
            })
            .collect()
    }

    fn build_clip_items(&self, q: &str) -> Vec<LauncherItem> {
        if self.qs.privacy {
            return Vec::new();
        }
        let words: Vec<&str> = q.split_whitespace().collect();
        let mut out = Vec::new();
        for line in &self.clip_entries {
            let (clip_id, raw_preview) = line.split_once('\t').unwrap_or(("", line.as_str()));
            let lower = raw_preview.to_lowercase();
            if !words.iter().all(|w| lower.contains(w)) {
                continue;
            }
            let preview = raw_preview.split_whitespace().collect::<Vec<_>>().join(" ");
            let image_info = parse_clip_image(&preview);
            let link_host = parse_link_host(&preview);
            let color_clip = parse_hex_color(&preview);
            let is_code = looks_like_code(&preview);
            let (label, icon, name, detail, format) = if let Some((fmt, dims)) = image_info {
                (
                    "Image",
                    "image",
                    format!("{}  ·  {}", fmt.to_uppercase(), dims),
                    String::new(),
                    fmt,
                )
            } else if let Some(host) = link_host {
                ("Link", "link", preview.clone(), host, String::new())
            } else if color_clip.is_some() {
                ("Color", "palette", preview.clone(), String::new(), String::new())
            } else if is_code {
                ("Code", "code", preview.clone(), String::new(), String::new())
            } else {
                ("Text", "content_paste", preview.clone(), String::new(), String::new())
            };
            out.push(LauncherItem {
                kind: ItemKind::Clip,
                key: String::new(),
                verb: "Copy".into(),
                name,
                body: String::new(),
                detail,
                badge: label.into(),
                icon: icon.into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip,
                clip_id: clip_id.to_string(),
                clip_format: format,
                is_code,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::ClipEntry { line: line.clone() },
            });
            if out.len() >= 40 {
                break;
            }
        }
        out
    }

    fn build_emoji_items(&self, q: &str) -> Vec<LauncherItem> {
        let words: Vec<&str> = q.split_whitespace().collect();
        self.emojis
            .iter()
            .filter(|e| words.iter().all(|w| e.name_lower.contains(w)))
            .take(48)
            .map(|e| LauncherItem {
                kind: ItemKind::Emoji,
                key: String::new(),
                verb: "Copy".into(),
                name: e.pretty.clone(),
                body: String::new(),
                detail: String::new(),
                badge: String::new(),
                icon: "mood".into(),
                app_icon: String::new(),
                emoji: e.ch.clone(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::CopyValue(e.ch.clone()),
            })
            .collect()
    }

    fn build_calc_items(&self) -> Vec<LauncherItem> {
        let arg = self.arg();
        if self.calc_ready() {
            vec![LauncherItem {
                kind: ItemKind::Sum,
                key: String::new(),
                verb: "Copy".into(),
                name: self.calc_result.clone(),
                body: String::new(),
                detail: arg.to_string(),
                badge: "Result".into(),
                icon: "calculate".into(),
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
                action: ItemAction::CopyValue(self.calc_result.clone()),
            }]
        } else if !arg.is_empty() {
            vec![LauncherItem {
                kind: ItemKind::Hint,
                key: String::new(),
                verb: String::new(),
                name: if self.calc_for == arg {
                    "Unable to evaluate expression".into()
                } else {
                    "Calculating…".into()
                },
                body: String::new(),
                detail: arg.to_string(),
                badge: String::new(),
                icon: "more_horiz".into(),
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
                action: ItemAction::None,
            }]
        } else {
            Vec::new()
        }
    }

    fn build_notification_items(&self, q: &str) -> Vec<LauncherItem> {
        if q == "dnd" {
            return vec![simple_setting(
                "Do Not Disturb",
                if self.qs.toggles.dnd { "Turn off" } else { "Turn on" },
                if self.qs.toggles.dnd { "On" } else { "Off" },
                "do_not_disturb_on",
                false,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "toggleDnd",
                    args: vec![],
                    keep_open: true,
                },
            )];
        }
        if self.qs.privacy {
            return Vec::new();
        }
        if let Some(ref n) = self.action_notice {
            let mut rows = vec![LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: "Open notification".into(),
                body: String::new(),
                detail: String::new(),
                badge: String::new(),
                icon: "open_in_new".into(),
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
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Open,
                },
            }];
            for act in &n.actions {
                rows.push(LauncherItem {
                    kind: ItemKind::Notice,
                    key: String::new(),
                    verb: String::new(),
                    name: act.text.clone(),
                    body: String::new(),
                    detail: String::new(),
                    badge: String::new(),
                    icon: "bolt".into(),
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
                    action: ItemAction::NoticeOp {
                        notice: n.clone(),
                        op: NoticeOp::Invoke(act.id.clone()),
                    },
                });
            }
            rows.push(LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: "Copy text".into(),
                body: String::new(),
                detail: String::new(),
                badge: "^Y".into(),
                icon: "content_copy".into(),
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
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Copy,
                },
            });
            rows.push(LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: "Dismiss".into(),
                body: String::new(),
                detail: String::new(),
                badge: "Del".into(),
                icon: "delete".into(),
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
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Dismiss,
                },
            });
            return rows;
        }
        if q == "clear" {
            if self.qs.notifications.count == 0 {
                return Vec::new();
            }
            let mut item = simple_setting(
                "Clear all notifications",
                "Remove all from history",
                &self.qs.notifications.count.to_string(),
                "delete_sweep",
                true,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "clear",
                    args: vec![],
                    keep_open: true,
                },
            );
            item.verb = "Clear all".into();
            return vec![item];
        }

        let mut words: Vec<&str> = q.split_whitespace().collect();
        let unread_only = words.first().copied() == Some("unread");
        if unread_only {
            words.remove(0);
        }
        self.qs
            .notifications
            .items
            .iter()
            .filter(|n| !unread_only || n.unread)
            .filter(|n| {
                let hay = format!("{} {} {}", n.sender, n.summary, n.body).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .map(|n| LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: if n.summary.is_empty() {
                    n.sender.clone()
                } else {
                    n.summary.clone()
                },
                body: n.body.clone(),
                detail: format!("{} · {}", n.sender, n.ago),
                badge: if n.unread { "Unread".into() } else { String::new() },
                icon: if n.unread {
                    "mark_email_unread".into()
                } else {
                    "drafts".into()
                },
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: n.unread,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Open,
                },
            })
            .collect()
    }

    fn build_directory_items(&self, q: &str) -> Vec<LauncherItem> {
        if self.locked_section == "tms" {
            let mut scored: Vec<(f64, LauncherItem)> = self
                .tmux_entries
                .iter()
                .filter_map(|e| {
                    let s = fuzzy_score(q, &[&e.name, &e.detail, &e.path])?;
                    Some((s, tmux_to_item(e)))
                })
                .collect();
            if !q.is_empty() {
                scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
            }
            return scored.into_iter().take(28).map(|(_, i)| i).collect();
        }
        let mut scored: Vec<(f64, LauncherItem)> = self
            .ssh_entries
            .iter()
            .filter_map(|e| {
                let s = fuzzy_score(q, &[&e.name, &e.detail, &e.copy_value])?;
                Some((s, ssh_to_item(e)))
            })
            .collect();
        if !q.is_empty() {
            scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
        }
        scored.into_iter().take(28).map(|(_, i)| i).collect()
    }

    fn connector_rows(&self, q: &str) -> Vec<LauncherItem> {
        let wifi = &self.qs.wifi;
        let bt = &self.qs.bluetooth;
        let notices = &self.qs.notifications;
        let mut rows = Vec::new();
        for &(key, alias, title) in SECTIONS {
            if !q.is_empty() && !key.starts_with(q) && !alias.starts_with(q)
                && !title.to_lowercase().contains(q) {
                continue;
            }
            let (icon, status, active): (&str, String, bool) = match key {
                "wifi" => {
                    let connected = !wifi.active.is_empty();
                    let status = if connected { wifi.active.clone() }
                        else if !wifi.available { "Unavailable".into() }
                        else if wifi.enabled { "Not connected".into() }
                        else { "Off".into() };
                    (if wifi.icon.is_empty() { "wifi" } else { &wifi.icon }, status, connected)
                }
                "bluetooth" => {
                    let status = if !bt.power_error.is_empty() { bt.power_error.clone() }
                        else if bt.starting { "Starting…".into() }
                        else if !bt.available { "Unavailable".into() }
                        else if !bt.enabled { "Off".into() }
                        else if let Some(device) = bt.devices.iter().find(|d| d.connected) { device.display_name().into() }
                        else { "On".into() };
                    ("bluetooth", status, bt.enabled && bt.power_error.is_empty())
                }
                "power" => ("bolt", self.qs.power.active_name.clone(), false),
                "display" => {
                    let choice = self.qs.display.choice;
                    let status = if !self.qs.display.available { "Night light".into() }
                        else if choice == 0 { "Auto".into() }
                        else { format!("{} Hz", (choice + 500) / 1000) };
                    ("monitor", status, false)
                }
                "audio" => ("graphic_eq", self.qs.audio.device_name.clone(), false),
                "theme" => ("palette", self.theme.name.clone(), false),
                "notifications" => {
                    let unread = !self.qs.privacy && notices.unread_count > 0;
                    let status = if self.qs.privacy { "Hidden while sharing".into() }
                        else if unread { format!("{} unread", notices.unread_count) }
                        else if notices.count > 0 { format!("{} in inbox", notices.count) }
                        else { "All caught up".into() };
                    ("notifications", status, unread)
                }
                "tms" => ("terminal", "Sessions and directories".into(), false),
                "ssh" => ("dns", "Hosts and tailnet peers".into(), false),
                _ => continue,
            };
            let mut row = ctrl_mode(key, &format!("@{alias}"), title, &status, icon, &format!("@{key} "));
            row.active = active;
            rows.push(row);
        }
        // An exact shortcut must select the same section as its space completion.
        if let Some(exact) = match_section(q) {
            rows.sort_by_key(|row| row.key != exact);
        }
        rows
    }

    fn build_control_items(&self, q: &str) -> Vec<LauncherItem> {
        if self.locked_section.is_empty() {
            return self.connector_rows(q);
        }
        if matches!(self.locked_section.as_str(), "audio" | "display") {
            return self.build_actions_filtered(q);
        }
        if self.locked_section == "theme" {
            return theme_swatches()
                .iter()
                .filter(|t| {
                    q.is_empty()
                        || t.name.to_lowercase().contains(q)
                        || t.id.starts_with(q)
                })
                .map(|t| {
                    let is_cur = t.id == self.theme.id;
                    LauncherItem {
                        kind: ItemKind::Scheme,
                        key: t.id.into(),
                        verb: "Apply".into(),
                        name: t.name.into(),
                        body: String::new(),
                        detail: if t.is_light {
                            "Light theme".into()
                        } else {
                            "Dark theme".into()
                        },
                        badge: if is_cur { "Active".into() } else { String::new() },
                        icon: "palette".into(),
                        app_icon: String::new(),
                        emoji: String::new(),
                        swatch: Some(*t),
                        color_clip: None,
                        clip_id: String::new(),
                        clip_format: String::new(),
                        is_code: false,
                        active: is_cur,
                        confirm: false,
                        prefix: format!("@theme {}", t.name),
                        action: ItemAction::SetTheme(t.id.into()),
                    }
                })
                .collect();
        }

        // Section-level commands (when locked_action is empty)
        if self.locked_action.is_empty() {
            let base = format!("@{} ", self.locked_section);
            let mut cmds: Vec<LauncherItem> = Vec::new();
            match self.locked_section.as_str() {
                "wifi" => {
                    cmds.push(ctrl_mode(
                        "connect",
                        "c",
                        "Connect to network",
                        if self.qs.wifi.active.is_empty() {
                            "Browse nearby networks"
                        } else {
                            &self.qs.wifi.active
                        },
                        "wifi",
                        &format!("{base}connect "),
                    ));
                    cmds.push(ctrl_action(
                        "toggle",
                        "t",
                        if self.qs.wifi.enabled {
                            "Turn Wi-Fi off"
                        } else {
                            "Turn Wi-Fi on"
                        },
                        "",
                        if self.qs.wifi.enabled {
                            "wifi_off"
                        } else {
                            "wifi"
                        },
                        false,
                        &format!("{base}toggle"),
                        ItemAction::QsCall {
                            target: "wifi",
                            func: "toggle",
                            args: vec![],
                            keep_open: true,
                        },
                    ));
                    if !self.qs.wifi.active.is_empty() {
                        cmds.push(ctrl_action(
                            "disconnect",
                            "d",
                            "Disconnect",
                            &self.qs.wifi.active,
                            "link_off",
                            false,
                            &format!("{base}disconnect"),
                            ItemAction::QsCall {
                                target: "wifi",
                                func: "disconnect",
                                args: vec![],
                                keep_open: true,
                            },
                        ));
                        cmds.push(ctrl_action(
                            "ip",
                            "i",
                            "Copy IP address",
                            &self.qs.wifi.label,
                            "content_copy",
                            false,
                            &format!("{base}ip"),
                            ItemAction::QsCall {
                                target: "wifi",
                                func: "copyIp",
                                args: vec![],
                                keep_open: false,
                            },
                        ));
                    }
                }
                "bluetooth" => {
                    cmds.push(ctrl_mode(
                        "connect",
                        "c",
                        "Connect device",
                        "Paired devices",
                        "bluetooth_connected",
                        &format!("{base}connect "),
                    ));
                    cmds.push(ctrl_mode(
                        "pair",
                        "p",
                        "Pair new device",
                        "Scan for nearby devices",
                        "bluetooth_searching",
                        &format!("{base}pair "),
                    ));
                    if let Some(device) = self.qs.bluetooth.devices.iter().find(|d| d.connected) {
                        cmds.push(ctrl_mode(
                            "disconnect",
                            "d",
                            "Disconnect device",
                            device.display_name(),
                            "link_off",
                            &format!("{base}disconnect "),
                        ));
                    }
                    cmds.push(ctrl_action(
                        "toggle",
                        "t",
                        if self.qs.bluetooth.enabled {
                            "Turn Bluetooth off"
                        } else {
                            "Turn Bluetooth on"
                        },
                        if self.qs.bluetooth.starting {
                            "Starting…"
                        } else {
                            ""
                        },
                        if self.qs.bluetooth.enabled {
                            "bluetooth_disabled"
                        } else {
                            "bluetooth"
                        },
                        false,
                        &format!("{base}toggle"),
                        ItemAction::QsCall {
                            target: "bluetooth",
                            func: "toggle",
                            args: vec![],
                            keep_open: true,
                        },
                    ));
                }
                "power" => {
                    cmds.push(ctrl_mode(
                        "profile",
                        "p",
                        "Power profile",
                        if self.qs.power.active_name.is_empty() {
                            "Balanced"
                        } else {
                            &self.qs.power.active_name
                        },
                        if self.qs.power.active_icon.is_empty() {
                            "speed"
                        } else {
                            &self.qs.power.active_icon
                        },
                        &format!("{base}profile "),
                    ));
                    cmds.push(ctrl_action(
                        "lock",
                        "l",
                        "Lock screen",
                        "",
                        "lock",
                        false,
                        &format!("{base}lock"),
                        ItemAction::ExecDetached(vec![self.cfg.lock_command.clone()]),
                    ));
                    cmds.push(ctrl_action(
                        "sleep",
                        "s",
                        "Suspend",
                        "",
                        "bedtime",
                        false,
                        &format!("{base}sleep"),
                        ItemAction::ExecDetached(vec!["systemctl".into(), "suspend".into()]),
                    ));
                    cmds.push(ctrl_action(
                        "restart",
                        "r",
                        "Restart",
                        "",
                        "restart_alt",
                        true,
                        &format!("{base}restart"),
                        ItemAction::ExecDetached(vec!["systemctl".into(), "reboot".into()]),
                    ));
                    cmds.push(ctrl_action(
                        "shutdown",
                        "off",
                        "Shut down",
                        "",
                        "power_settings_new",
                        true,
                        &format!("{base}shutdown"),
                        ItemAction::ExecDetached(vec!["systemctl".into(), "poweroff".into()]),
                    ));
                    cmds.push(ctrl_action(
                        "logout",
                        "out",
                        "Log out",
                        "",
                        "logout",
                        true,
                        &format!("{base}logout"),
                        ItemAction::ExecDetached(vec![
                            "niri".into(),
                            "msg".into(),
                            "action".into(),
                            "quit".into(),
                            "--skip-confirmation".into(),
                        ]),
                    ));
                }
                _ => {}
            }

            let settings = match self.locked_section.as_str() {
                "wifi" => Some(("Edit network connections", "nm-connection-editor")),
                "bluetooth" => Some(("Advanced Bluetooth settings", "blueman-manager")),
                _ => None,
            };
            if let Some((title, app)) = settings {
                cmds.push(ctrl_action("settings", "s", title, "", "settings", false,
                    &format!("{base}settings"), ItemAction::ExecDetached(vec![app.into()])));
            }
            if !q.is_empty() {
                cmds.sort_by_key(|item| !item.badge.eq_ignore_ascii_case(q));
            }
            return cmds
                .into_iter()
                .filter(|a| {
                    q.is_empty()
                        || a.key.starts_with(q)
                        || a.badge.eq_ignore_ascii_case(q)
                        || a.name.to_lowercase().contains(q)
                })
                .collect();
        }

        // Leaf targets (wifi connect, bluetooth connect/pair/disconnect, power profile)
        match self.locked_section.as_str() {
            "power" => {
                let modes = if self.qs.power.modes.is_empty() {
                    vec![
                        ("silent", "Silent", "low-power · 2.0 GHz", "eco", false),
                        ("balanced", "Balanced", "balanced · boost", "balance", true),
                        ("performance", "Performance", "performance · max", "bolt", false),
                    ]
                    .into_iter()
                    .map(|(k, n, d, i, act)| {
                        let mut item = simple_setting(
                            n,
                            d,
                            if act { "Active" } else { "" },
                            i,
                            false,
                            ItemAction::QsCall {
                                target: "power",
                                func: "set",
                                args: vec![k.into()],
                                keep_open: true,
                            },
                        );
                        item.active = act;
                        item
                    })
                    .collect::<Vec<_>>()
                } else {
                    self.qs
                        .power
                        .modes
                        .iter()
                        .filter(|m| self.qs.power.available || m.key != "performance")
                        .map(|m| {
                            let mut item = simple_setting(
                                &m.name,
                                &m.detail,
                                if m.active { "Active" } else { "" },
                                &m.icon,
                                false,
                                ItemAction::QsCall {
                                    target: "power",
                                    func: "set",
                                    args: vec![m.key.clone()],
                                    keep_open: true,
                                },
                            );
                            item.active = m.active;
                            item
                        })
                        .collect()
                };
                modes
                    .into_iter()
                    .filter(|t| {
                        q.is_empty()
                            || t.name.to_lowercase().contains(q)
                            || t.detail.to_lowercase().contains(q)
                    })
                    .collect()
            }
            "wifi" => {
                if !self.qs.wifi.enabled {
                    return vec![simple_setting(
                        "Turn Wi-Fi on",
                        "Wi-Fi is currently off",
                        "Enable",
                        "wifi",
                        false,
                        ItemAction::QsCall {
                            target: "wifi",
                            func: "enable",
                            args: vec![],
                            keep_open: true,
                        },
                    )];
                }
                self.qs
                    .wifi
                    .networks
                    .iter()
                    .filter(|n| q.is_empty() || n.name.to_lowercase().contains(q))
                    .map(|n| {
                        let detail = if n.changing {
                            "Connecting…"
                        } else if n.connected {
                            "Connected"
                        } else if n.known {
                            "Saved"
                        } else if n.secure {
                            "Secured"
                        } else {
                            "Open"
                        };
                        let mut item = simple_setting(
                            &n.name,
                            detail,
                            &format!("{}%", n.signal),
                            &n.icon,
                            false,
                            if n.connected || n.changing {
                                ItemAction::None
                            } else {
                                ItemAction::WifiConnect {
                                    name: n.name.clone(),
                                    needs_psk: n.secure && !n.known,
                                }
                            },
                        );
                        item.active = n.connected;
                        item
                    })
                    .collect()
            }
            "bluetooth" => {
                if !self.qs.bluetooth.enabled {
                    return vec![simple_setting(
                        "Turn Bluetooth on",
                        "Bluetooth is currently off",
                        "Enable",
                        "bluetooth",
                        false,
                        ItemAction::QsCall {
                            target: "bluetooth",
                            func: "enable",
                            args: vec![],
                            keep_open: true,
                        },
                    )];
                }
                let op = self.locked_action.as_str();
                let fn_name: &'static str = match op {
                    "pair" => "pair",
                    "disconnect" => "disconnect",
                    _ => "connect",
                };
                self.qs
                    .bluetooth
                    .devices
                    .iter()
                    .filter(|d| match op {
                        "pair" => !d.paired,
                        "disconnect" => d.connected,
                        _ => d.paired && !d.connected,
                    })
                    .filter(|d| q.is_empty() || d.name.to_lowercase().contains(q))
                    .map(|d| {
                        let detail = if d.pairing {
                            "Pairing…"
                        } else if d.connecting {
                            "Connecting…"
                        } else if d.connected {
                            "Connected"
                        } else if d.paired {
                            "Paired"
                        } else {
                            "Available"
                        };
                        let badge = if d.pairing {
                            "Pairing"
                        } else if d.connecting {
                            "Busy"
                        } else {
                            op
                        };
                        let target_id = if d.address.is_empty() {
                            d.name.clone()
                        } else {
                            d.address.clone()
                        };
                        let mut item = simple_setting(
                            d.display_name(),
                            detail,
                            badge,
                            &d.icon,
                            false,
                            ItemAction::QsCall {
                                target: "bluetooth",
                                func: fn_name,
                                args: vec![target_id],
                                keep_open: true,
                            },
                        );
                        item.active = d.connected;
                        item
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn build_all_actions(&self) -> Vec<(LauncherItem, String)> {
        let mut list: Vec<(LauncherItem, String)> = Vec::with_capacity(48);

        let panel_open = |name: &'static str, detail: &str, icon: &str, panel: &'static str, badge: &str| {
            let mut item = simple_setting(
                name,
                detail,
                badge,
                icon,
                false,
                ItemAction::QsCall {
                    target: "panels",
                    func: "open",
                    args: vec![panel.into()],
                    keep_open: false,
                },
            );
            item.verb = "Open".into();
            item.key = format!("cmd:{name}");
            item.name = format!("Open {name}");
            item
        };

        list.push((
            panel_open("Dashboard", "Super+A", "dashboard", "dashboard", ""),
            "control center settings brightness".into(),
        ));
        list.push((
            panel_open(
                "VPN settings",
                if self.qs.wifi.vpn_name.is_empty() {
                    "Throne"
                } else {
                    &self.qs.wifi.vpn_name
                },
                "vpn_lock",
                "vpn",
                "Network",
            ),
            "vpn tunnel throne".into(),
        ));
        list.push((
            cmd_item(
                "Copy",
                "IP address",
                "Network",
                &self.qs.wifi.label,
                "content_copy",
                false,
                ItemAction::QsCall {
                    target: "wifi",
                    func: "copyIp",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "ip network local address".into(),
        ));

        for sw in theme_swatches() {
            if sw.id == self.theme.id {
                continue;
            }
            list.push((
                LauncherItem {
                    kind: ItemKind::Scheme,
                    key: sw.id.into(),
                    verb: "Use".into(),
                    name: sw.name.into(),
                    body: String::new(),
                    detail: if sw.is_light {
                        "Light theme".into()
                    } else {
                        "Dark theme".into()
                    },
                    badge: "Theme".into(),
                    icon: "palette".into(),
                    app_icon: String::new(),
                    emoji: String::new(),
                    swatch: Some(*sw),
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: false,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::SetTheme(sw.id.into()),
                },
                "theme scheme colour color switch appearance".into(),
            ));
        }

        list.push((
            simple_setting(
                "Colour pictures",
                if self.qs.colour { "Tinted" } else { "Monochrome" },
                "Theme",
                "tonality",
                false,
                ItemAction::QsCall {
                    target: "theme",
                    func: "toggleColour",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "colour color tint shaders pictures".into(),
        ));

        list.push((
            cmd_item(
                if self.qs.toggles.focus_seconds > 0 {
                    "End"
                } else {
                    "Start"
                },
                "focus mode",
                "Focus",
                &if self.qs.toggles.focus_seconds > 0 {
                    format!("{} min left", (self.qs.toggles.focus_seconds + 59) / 60)
                } else {
                    "25 min · hide the bar".into()
                },
                "timer",
                false,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "toggleFocus",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "pomodoro focus work timer".into(),
        ));

        list.push((
            simple_setting(
                if self.qs.toggles.dnd { "Turn off Do Not Disturb" } else { "Turn on Do Not Disturb" },
                "",
                if self.qs.toggles.dnd { "On" } else { "Off" },
                if self.qs.toggles.dnd {
                    "notifications_off"
                } else {
                    "notifications"
                },
                false,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "toggleDnd",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "quiet dnd do not disturb mute notifications".into(),
        ));

        list.push((
            simple_setting(
                if self.qs.toggles.night_light { "Turn off night light" } else { "Turn on night light" },
                "",
                if self.qs.toggles.night_light { "On" } else { "Off" },
                "nightlight",
                false,
                ItemAction::QsCall {
                    target: "toggles",
                    func: "nightLight",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "night light warm redshift wlsunset".into(),
        ));

        list.push((
            simple_setting(
                if self.qs.toggles.caffeine { "Allow sleep" } else { "Keep awake" },
                "",
                if self.qs.toggles.caffeine { "On" } else { "Off" },
                "coffee",
                false,
                ItemAction::QsCall {
                    target: "toggles",
                    func: "caffeine",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "keep awake caffeine stay awake sleep idle".into(),
        ));

        if !self.qs.privacy {
            for output in &self.qs.audio.outputs {
                let mut row = simple_setting(
                    &format!("Use {}", output.label), "Audio output",
                    if output.active { "Current" } else { "" }, "graphic_eq", false,
                    ItemAction::QsCall {
                        target: "audio", func: "selectOutput",
                        args: vec![output.name.clone()], keep_open: false,
                    },
                );
                row.verb = "Select output".into();
                row.active = output.active;
                list.push((row, "audio sound output speakers headphones".into()));
            }
        }
        list.push((
            simple_setting(
                if self.qs.audio.mic_muted { "Unmute microphone" } else { "Mute microphone" },
                "",
                if self.qs.audio.mic_muted { "Muted" } else { "Live" },
                if self.qs.audio.mic_muted { "mic_off" } else { "mic" },
                false,
                ItemAction::QsCall {
                    target: "audio",
                    func: "toggleMicMute",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "mic microphone mute audio".into(),
        ));

        list.push((
            simple_setting(
                if self.qs.audio.muted { "Unmute audio" } else { "Mute audio" },
                if self.qs.privacy { "" } else { &self.qs.audio.device_name },
                &if self.qs.audio.muted {
                    "Muted".into()
                } else {
                    format!("{}%", self.qs.audio.volume)
                },
                if self.qs.audio.muted {
                    "volume_off"
                } else {
                    "volume_up"
                },
                false,
                ItemAction::QsCall {
                    target: "audio",
                    func: "toggleMute",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "volume sound mute audio".into(),
        ));

        list.push((
            simple_setting("Open audio mixer", "", "", "tune", false, ItemAction::QsCall {
                target: "audio", func: "mixer", args: vec![], keep_open: false,
            }),
            "volume mixer pwvucontrol".into(),
        ));

        if self.qs.bluetooth.enabled && !self.qs.privacy {
            for device in &self.qs.bluetooth.devices {
                if !device.paired || device.pairing || device.connecting || device.name.is_empty() {
                    continue;
                }
                let op = if device.connected { "Disconnect" } else { "Connect" };
                let id = if device.address.is_empty() { &device.name } else { &device.address };
                let mut row = simple_setting(
                    &format!("{op} {}", device.display_name()), "",
                    if device.connected { "Connected" } else { "Paired" },
                    &device.icon, device.connected,
                    ItemAction::QsCall {
                        target: "bluetooth",
                        func: if device.connected { "disconnect" } else { "connect" },
                        args: vec![id.to_string()],
                        keep_open: false,
                    },
                );
                row.verb = row.name.clone();
                list.push((row, format!("bluetooth {} {}", device.icon, device.name)));
            }
        }
        list.push((
            panel_open("Calendar", "Date & schedule", "calendar_today", "calendar", ""),
            "calendar date month week".into(),
        ));
        list.push((
            cmd_item(
                "Show",
                "Keyboard shortcuts",
                "Help",
                "Key & mouse bindings",
                "keyboard",
                false,
                ItemAction::QsCall {
                    target: "panels",
                    func: "open",
                    args: vec!["keys".into()],
                    keep_open: false,
                },
            ),
            "keys keybinds shortcuts help sheet".into(),
        ));
        list.push((
            cmd_item(
                if self.qs.bar_hidden { "Show" } else { "Hide" },
                "the top bar",
                "View",
                "Zen full-height mode",
                "web_asset",
                false,
                ItemAction::QsCall {
                    target: "bar",
                    func: "toggle",
                    args: vec![],
                    keep_open: false,
                },
            ),
            "bar top rail hide show zen fullscreen".into(),
        ));

        for (view_id, title, detail, icon, words) in [
            ("orbit", "Orbit view", "Workspaces in orbit", "blur_circular", "orbit view planets desk"),
            ("cosmos", "Cosmos view", "Galaxies, nebulas & stars", "auto_awesome", "cosmos universe galaxy stars space view"),
            ("dial", "Dial view", "24-hour activity ring", "schedule", "dial view clock ring day"),
            ("numeral", "Numeral view", "Particle desk number", "tag", "numeral view number desk"),
            ("plate", "Plate view", "Interference waves", "waves", "plate view generative waves art"),
            ("words", "Words view", "Spoken time & live lyrics", "format_quote", "words view lyrics waves"),
        ] {
            list.push((
                cmd_item(
                    "Show",
                    title,
                    "Canvas",
                    detail,
                    icon,
                    false,
                    ItemAction::QsCall {
                        target: "folio",
                        func: "setView",
                        args: vec![view_id.into()],
                        keep_open: false,
                    },
                ),
                words.into(),
            ));
        }

        // Power commands
        list.push((
            cmd_item(
                "Lock",
                "screen",
                "Power",
                "Session lock",
                "lock",
                false,
                ItemAction::ExecDetached(vec![self.cfg.lock_command.clone()]),
            ),
            "lock screen desk".into(),
        ));
        list.push((
            cmd_item(
                "Suspend",
                "machine",
                "Power",
                "Sleep",
                "bedtime",
                false,
                ItemAction::ExecDetached(vec!["systemctl".into(), "suspend".into()]),
            ),
            "suspend sleep hibernate".into(),
        ));
        list.push((
            cmd_item(
                "Log out",
                "of niri",
                "Power",
                "End session",
                "logout",
                true,
                ItemAction::ExecDetached(vec![
                    "niri".into(),
                    "msg".into(),
                    "action".into(),
                    "quit".into(),
                    "--skip-confirmation".into(),
                ]),
            ),
            "logout log out quit exit niri".into(),
        ));
        list.push((
            cmd_item(
                "Restart",
                "machine",
                "Power",
                "Reboot",
                "restart_alt",
                true,
                ItemAction::ExecDetached(vec!["systemctl".into(), "reboot".into()]),
            ),
            "restart reboot".into(),
        ));
        list.push((
            cmd_item(
                "Shut down",
                "machine",
                "Power",
                "Power off",
                "power_settings_new",
                true,
                ItemAction::ExecDetached(vec!["systemctl".into(), "poweroff".into()]),
            ),
            "shutdown shut down poweroff power off".into(),
        ));

        if self.qs.power.available {
            for m in &self.qs.power.modes {
                let mut item = simple_setting(
                    &format!("Enable {} mode", m.name),
                    &m.detail,
                    if m.active { "Current" } else { "" },
                    &m.icon,
                    false,
                    ItemAction::QsCall {
                        target: "power",
                        func: "set",
                        args: vec![m.key.clone()],
                        keep_open: false,
                    },
                );
                item.active = m.active;
                list.push((
                    item,
                    format!("power mode cpu {} {} tdp battery", m.name, m.key),
                ));
            }
        }

        if self.qs.display.available {
            for rate in std::iter::once(0).chain(self.qs.display.rates.iter().copied()) {
                let hz = (rate + 500) / 1000;
                let (title, detail, keywords) = if rate == 0 {
                    ("Set refresh rate to Auto".into(), "Lower on battery", "automatic adaptive".into())
                } else {
                    (format!("Set refresh rate to {hz} Hz"), "", format!("{hz}hz {hz} hz"))
                };
                let current = self.qs.display.choice == rate;
                let mut item = simple_setting(
                    &title, detail, if current { "Current" } else { "" }, "monitor", false,
                    ItemAction::QsCall {
                        target: "display",
                        func: "setChoice",
                        args: vec![rate.to_string()],
                        keep_open: false,
                    },
                );
                item.active = current;
                item.verb = "Apply".into();
                list.push((item, format!("refresh rate hz display screen monitor {keywords}")));
            }
        }

        if self.qs.media.active {
            list.push((
                cmd_item(
                    if self.qs.media.playing { "Pause" } else { "Play" },
                    &self.qs.media.title,
                    "Media",
                    &self.qs.media.artist,
                    if self.qs.media.playing {
                        "pause"
                    } else {
                        "play_arrow"
                    },
                    false,
                    ItemAction::QsCall {
                        target: "media",
                        func: "togglePlaying",
                        args: vec![],
                        keep_open: false,
                    },
                ),
                "play pause music media track song".into(),
            ));
            list.push((
                cmd_item(
                    "Next",
                    "track",
                    "Media",
                    &self.qs.media.title,
                    "skip_next",
                    false,
                    ItemAction::QsCall {
                        target: "media",
                        func: "next",
                        args: vec![],
                        keep_open: false,
                    },
                ),
                "next skip track song music".into(),
            ));
        }

        for (name, badge, icon, detail, prefix, words) in [
            ("Find files", "?", "description", "Search files & folders in ~ and ~/.dotfiles", "?", "file files find search path open folder nvim"),
            ("Connectors", "@", "tune", "Browse system controls", "@", "controls settings connectors"),
            ("Clipboard history", ";", "content_paste", "Search & paste recent copies", ";", "clip clipboard history paste copy"),
            ("Symbols & emoji", ":", "mood", "Search Unicode symbols", ":", "emoji symbol unicode"),
            ("Calculator", "=", "calculate", "Math & unit conversions", "=", "calc calculator math convert currency"),
            ("Run shell command", ">", "terminal", "Execute in Ghostty or background", ">", "run shell command exec terminal"),
            ("Append quick note", "+", "edit_note", "Save to quick note", "+", "note append dump obsidian"),
        ] {
            list.push((
                LauncherItem {
                    kind: ItemKind::Mode,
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
                    confirm: false,
                    prefix: prefix.into(),
                    action: ItemAction::EnterPrefix(prefix.into()),
                },
                words.into(),
            ));
        }

        if self.mode() != Mode::Controls {
            for mut row in self.connector_rows("") {
                let (id, words) = match row.key.as_str() {
                    "wifi" => ("cmd:Wi-Fi", "wifi network internet connect"),
                    "bluetooth" => ("cmd:Bluetooth", "bluetooth bt headphones devices"),
                    "audio" => ("cmd:Audio", "audio sound output speakers headphones volume"),
                    "display" => ("mode:@display", "display monitor screen"),
                    "power" => ("cmd:Power & display", "power battery profiles performance session"),
                    "theme" => ("mode:@theme", "theme palette colors appearance"),
                    "notifications" => ("cmd:Notifications", "inbox notices notifications history"),
                    "tms" => ("mode:@tms", "tms tmux sessions projects"),
                    "ssh" => ("mode:@ssh", "ssh tailscale hosts tailnet"),
                    _ => continue,
                };
                if self.qs.privacy && matches!(row.key.as_str(), "bluetooth" | "audio" | "wifi") {
                    row.detail.clear();
                }
                if row.key == "power" && !self.qs.battery.is_empty() {
                    row.detail = format!("{} · {}", row.detail, self.qs.battery);
                }
                row.key = id.into();
                list.push((row, words.into()));
            }
        }
        for (row, _) in &mut list {
            row.key = match &row.action {
                // Keep saved favorites and aliases stable when shortcuts change.
                ItemAction::EnterPrefix(_) | ItemAction::QsCall { .. } if !row.key.is_empty() => continue,
                ItemAction::EnterPrefix(p) if p == "?" => "mode:~".into(),
                ItemAction::EnterPrefix(p) => format!("mode:{}", p.trim()),
                ItemAction::SetTheme(id) => format!("theme:{id}"),
                ItemAction::QsCall { target: "audio", func: "selectOutput", .. } => continue,
                ItemAction::QsCall {
                    target: "media" | "bluetooth", ..
                } => continue,
                ItemAction::QsCall { target: "panels", .. } => format!("cmd:{}", row.name),
                ItemAction::QsCall {
                    target, func, args, ..
                } => {
                    let mut id = format!("cmd:{target}.{func}");
                    for arg in args {
                        id.push(':');
                        id.push_str(arg);
                    }
                    id
                }
                ItemAction::ExecDetached(_) => format!("cmd:{}", row.display_title()),
                _ => continue,
            };
        }
        list
    }

    fn build_actions_filtered(&self, q: &str) -> Vec<LauncherItem> {
        let mut scored: Vec<(f64, usize, LauncherItem)> = Vec::new();
        for (idx, (item, words)) in self.build_all_actions().into_iter().enumerate() {
            if self.mode() == Mode::Controls && item.connector() != Some(self.locked_section.as_str()) {
                continue;
            }
            if let Some(s) = item.command_score(q, &words) {
                scored.push((s + 5.0, idx, item));
            }
        }
        if !q.is_empty() {
            scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        }
        scored.into_iter().map(|(_, _, item)| item).collect()
    }

    fn build_windows_items(
        &self,
        q: &str,
        niri: &NiriState,
        skip_focused: bool,
    ) -> (Vec<LauncherItem>, HashSet<String>) {
        let mut running_apps = HashSet::new();
        let mut rows: Vec<(f64, u64, LauncherItem)> = Vec::new();
        for win in niri.windows.values() {
            let app_id = win.app_id.as_deref().unwrap_or("");
            let app = self.apps.lookup_by_app_id(app_id);
            if let Some(ref a) = app {
                running_apps.insert(a.id.clone());
            }
            if skip_focused && Some(win.id) == niri.focused_window_id {
                continue;
            }
            let app_name = app.as_ref().map(|a| a.name.as_str()).unwrap_or(app_id);
            let title_raw = if self.qs.privacy {
                ""
            } else {
                win.title.as_deref().unwrap_or("")
            };
            let (name, title) = in_focus(app_name, title_raw);
            let desk = niri.slot_label_for_workspace(win.workspace_id);
            let key = app.as_ref().map(|a| format!("app:{}", a.id)).unwrap_or_default();
            let alias = self.mode() == Mode::Search && !q.is_empty() && self.prefs.alias(q) == Some(&key);
            let Some(score) = fuzzy_score(q, &[&name, &title, app_id, &desk]).or(alias.then_some(0.)) else {
                continue;
            };
            let detail = match (title.is_empty(), desk.is_empty()) {
                (false, false) => format!("{title} · {desk}"),
                (false, true) => title,
                (true, false) => desk,
                (true, true) => String::new(),
            };
            let recent = niri.focus_order.get(&win.id).copied().unwrap_or(0);
            rows.push((
                score,
                recent,
                LauncherItem {
                    kind: ItemKind::Window,
                    key,
                    verb: String::new(),
                    name,
                    body: String::new(),
                    detail,
                    badge: "Open".into(),
                    icon: "web_asset".into(),
                    app_icon: app.as_ref().map(|a| a.icon_name.clone()).unwrap_or_default(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: true,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::FocusWindow {
                        win_id: win.id,
                        app,
                    },
                },
            ));
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        (rows.into_iter().map(|(_, _, i)| i).collect(), running_apps)
    }

    fn build_search_items(&self, q: &str, niri: &NiriState) -> Vec<LauncherItem> {
        let (mut windows, running_apps) = self.build_windows_items(q, niri, q.is_empty());
        let prefs = &self.prefs;
        let alias = prefs.alias(q).filter(|_| !q.is_empty());
        let boosts = prefs.boosts(q, crate::preferences::now(), self.apps.snapshot_usage());
        let mut results = Vec::new();
        let mut favorites = Vec::new();
        let mut add = |item: LauncherItem, score: Option<f64>| {
            if prefs.hidden.contains(&item.key) {
                return;
            }
            let pin = prefs.favorites.iter().position(|id| id == &item.key);
            if q.is_empty()
                && let Some(index) = pin
            {
                favorites.push((index, item));
                return;
            }
            if q.is_empty() {
                if !self.qs.privacy && !item.confirm && let Some(boost) = boosts.get(&item.key) {
                    results.push((-*boost, item));
                }
            } else if alias == Some(&item.key) {
                results.push((-100., item));
            } else if let Some(score) = score {
                let boost = boosts.get(&item.key).copied().unwrap_or_default();
                results.push((score - boost, item));
            }
        };
        windows.retain(|w| !prefs.hidden.contains(&w.key));
        for app in self.apps.snapshot_apps() {
            let key = format!("app:{}", app.id);
            let pinned = prefs.favorites.contains(&key);
            if prefs.hidden.contains(&key) {
                continue;
            }
            if running_apps.contains(&app.id) {
                if q.is_empty() && !pinned {
                    continue;
                }
                if let Some(i) = windows.iter().position(|w| w.key == key) {
                    if q.is_empty() {
                        add(windows.remove(i), None);
                    }
                    continue;
                }
            }
            let detail = if !app.generic_name.is_empty()
                && !app.generic_name.eq_ignore_ascii_case(&app.name)
            {
                app.generic_name.clone()
            } else {
                String::new()
            };
            if q.is_empty() && !pinned && !boosts.contains_key(&key) {
                continue;
            }
            let score = fuzzy_score(q, &[&app.name, &detail, &app.id, &app.keywords]);
            if score.is_none() && alias != Some(&key) {
                continue;
            }
            add(
                LauncherItem {
                    kind: ItemKind::App,
                    key,
                    verb: String::new(),
                    name: app.name.clone(),
                    body: String::new(),
                    detail,
                    badge: String::new(),
                    icon: "apps".into(),
                    app_icon: app.icon_name.clone(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: false,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::LaunchApp(app),
                },
                score.map(|s| s + 2.),
            );
        }
        if !q.is_empty() {
            for w in windows.drain(..) {
                let score = fuzzy_score(q, &[&w.name, &w.detail]).unwrap_or(0.);
                add(w, Some(score));
            }
        }
        for e in &self.tmux_entries {
            let score = if q.len() >= 2 {
                fuzzy_score(q, &[&e.name, e.name.trim_start_matches('.')])
            } else {
                None
            };
            add(tmux_to_item(e), score.map(|s| s + 3.));
        }
        if !self.qs.privacy && prefs.needs_ssh() {
            for e in &self.ssh_entries {
                let item = ssh_to_item(e);
                if prefs.favorites.contains(&item.key) || alias == Some(&item.key) {
                    let score = if q.is_empty() {
                        None
                    } else {
                        fuzzy_score(q, &[&item.name])
                    };
                    add(item, score.map(|s| s + 3.));
                }
            }
        }
        if !q.is_empty() || !prefs.favorites.is_empty() || !boosts.is_empty() {
            for (item, words) in self.build_all_actions() {
                let score = if q.is_empty() {
                    None
                } else {
                    item.command_score(q, &words)
                };
                add(item, score.map(|s| s + 5.));
            }
        }
        results.sort_by(|a, b| a.0.total_cmp(&b.0));
        if q.is_empty() {
            favorites.sort_by_key(|(index, _)| *index);
            let mut out: Vec<_> = favorites.into_iter().map(|(_, item)| item).collect();
            let suggestions = 8usize
                .saturating_sub(out.len() + windows.len().min(3))
                .max(3);
            out.extend(results.into_iter().take(suggestions).map(|(_, item)| item));
            out.extend(windows.into_iter().take(3));
            return out;
        }
        let mut top: Vec<_> = results.into_iter().take(32).map(|(_, item)| item).collect();

        if self.looks_like_math() && !top.first().is_some_and(|item| alias == Some(&item.key)) {
            if self.calc_ready() {
                top.insert(
                    0,
                    LauncherItem {
                        kind: ItemKind::Sum,
                        key: String::new(),
                        verb: "Copy".into(),
                        name: self.calc_result.clone(),
                        body: String::new(),
                        detail: self.arg().to_string(),
                        badge: "Calc".into(),
                        icon: "calculate".into(),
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
                        action: ItemAction::CopyValue(self.calc_result.clone()),
                    },
                );
            } else if top.is_empty() && self.calc_for != self.arg() {
                top.push(LauncherItem {
                    kind: ItemKind::Hint,
                    key: String::new(),
                    verb: String::new(),
                    name: "Calculating…".into(),
                    body: String::new(),
                    detail: self.arg().to_string(),
                    badge: String::new(),
                    icon: "more_horiz".into(),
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
                    action: ItemAction::None,
                });
            }
        }

        top
    }
}

fn match_section(tok: &str) -> Option<&'static str> {
    let t = tok.trim().to_lowercase();
    SECTIONS
        .iter()
        .find(|(k, a, _)| *k == t || *a == t)
        .map(|(k, _, _)| *k)
}

fn match_action(sec: &str, tok: &str) -> Option<&'static str> {
    let t = tok.trim().to_lowercase();
    match (sec, t.as_str()) {
        ("wifi", "connect" | "c") => Some("connect"),
        ("bluetooth", "connect" | "c") => Some("connect"),
        ("bluetooth", "pair" | "p") => Some("pair"),
        ("bluetooth", "disconnect" | "d") => Some("disconnect"),
        ("power", "profile" | "p") => Some("profile"),
        _ => None,
    }
}

fn section_title(sec: &str) -> &'static str {
    SECTIONS
        .iter()
        .find(|(k, _, _)| *k == sec)
        .map(|(_, _, title)| *title)
        .unwrap_or("Controls")
}

fn simple_setting(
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

fn cmd_item(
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

fn ctrl_mode(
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
fn ctrl_action(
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

fn tmux_to_item(e: &TmuxEntry) -> LauncherItem {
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

fn ssh_to_item(e: &SshEntry) -> LauncherItem {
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

fn parse_clip_image(preview: &str) -> Option<(String, String)> {
    if !preview.starts_with("[[ binary data ") || !preview.ends_with(" ]]") {
        return None;
    }
    let inner = &preview[15..preview.len() - 3];
    let parts: Vec<&str> = inner.split_whitespace().collect();
    if parts.len() < 2 {
        return None;
    }
    let dims = parts[parts.len() - 1];
    let fmt = parts[parts.len() - 2].to_lowercase();
    if matches!(fmt.as_str(), "png" | "jpg" | "jpeg" | "webp") && dims.contains('x') {
        Some((fmt, dims.to_string()))
    } else {
        None
    }
}

fn parse_link_host(preview: &str) -> Option<String> {
    let rest = preview
        .strip_prefix("https://")
        .or_else(|| preview.strip_prefix("http://"))?;
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .filter(|h| !h.is_empty() && !h.contains(' '))?;
    Some(host.to_string())
}

fn parse_hex_color(preview: &str) -> Option<Rgba> {
    let s = preview.trim();
    if !s.starts_with('#') {
        return None;
    }
    let hex = &s[1..];
    if (hex.len() == 3 || hex.len() == 6) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(Rgba::from_hex(s))
    } else {
        None
    }
}

fn looks_like_code(preview: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "const ",
        "let ",
        "var ",
        "function ",
        "def ",
        "class ",
        "import ",
        "fn ",
        "#include ",
        "#!",
    ];
    PREFIXES.iter().any(|p| preview.starts_with(p))
        || preview.contains("=>")
        || preview.ends_with('{')
        || preview.ends_with('}')
        || preview.ends_with(';')
}

#[allow(dead_code)]
pub fn _swatch_lookup(id: &str) -> Option<ThemeSwatch> {
    swatch_for(id)
}
