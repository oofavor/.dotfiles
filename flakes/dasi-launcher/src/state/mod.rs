pub mod effects;
pub mod dashboard;
use effects::Ticket;
mod activate;
mod commands;
mod controls;
mod items;
mod modes;
pub(crate) use modes::parse_clip_image;
mod nav;
mod search;
mod ui;
pub mod shortcuts;

pub use items::{ItemAction, ItemKind, LauncherItem, Mode, NoticeOp};

use crate::apps::AppStore;
use crate::assets::DecodedImage;
use crate::config::{AppConfig, Theme, ThemeSwatch, swatch_for};
use crate::levels::{self, LevelKind, SystemLevels};
use crate::math;
use crate::niri::{DisplayInfo, NiriClient};
use crate::qs_ipc::{self, QsNotice, QsState};
use crate::files::FileEntry;
use crate::sources::{EmojiEntry, FilePreviewContent, RexEntry, RexHost, SshEntry, TmuxEntry};
use crate::system::{self, SystemAction, SystemState};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub enum AsyncRequest {
    DashboardStats,
    Qalc(String),
    Cliphist(u64),
    CopyClips(Ticket, Vec<String>),
    CopyText(Ticket, String),
    CopySnippet(Ticket, String),
    ClipAction { ticket: Ticket, id: String, delete: bool },
    Note(Ticket, String),
    Theme(Ticket, String),
    Launch(Ticket, Vec<String>, bool),
    FocusWindow(Ticket, u64),
    PrepareFocus(crate::niri::Focus),
    WindowAction(serde_json::Value),
    ClipThumb { epoch: u64, clip_id: String, format: String, preview: bool },
    WarmFiles,
    Files { epoch: u64, query: String, recent: Vec<String>, refresh: bool },
    Tmux(u64),
    RexLocal,
    RexRemote(Vec<RexHost>),
    RexCreate { ticket: Ticket, name: String, host_label: String, endpoint: Option<String>, is_local: bool },
    RexKill { ticket: Ticket, session_id: String, server: Option<String> },
    Ssh(u64),
    QsState,
    SystemState { epoch: u64, wifi_epoch: u64 },
    Shell { ticket: Ticket, target: &'static str, func: &'static str, args: Vec<String> },
    Scan { generation: u64, action: Option<SystemAction>, snapshot: SystemState, wifi_epoch: u64 },
    SystemAction {
        epoch: u64,
        ticket: Option<Ticket>,
        wifi_epoch: u64,
        action: SystemAction,
        snapshot: SystemState,
    },
    SystemLevels,
    SetLevel { ticket: Ticket, kind: LevelKind, value: u8 },
    ToggleMute { ticket: Ticket, mic: bool },
    SelectAudioOutput { ticket: Ticket, id: u32 },
    DisplayInfo { prev_choice: i32 },
    SetDisplayRefresh { ticket: Ticket, info: DisplayInfo, rate: i32 },
    RefreshApps,
    ReadNotices(String),
    SavePreferences(Box<crate::preferences::Preferences>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavEntry {
    pub prefix_sig: String,
    pub input: String,
    pub cursor: usize,
    pub destination: Option<&'static str>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub preview_line: usize,
    pub preview_path: String,
}

pub struct LauncherState {
    pub(crate) revision: u64,
    explicit_selection: bool,
    pub effects: effects::Effects,
    pub clip_epoch: u64,
    pub prefs: crate::preferences::Preferences,
    pub(crate) ranking: crate::preferences::Ranking,
    home_focus: Option<u64>,
    pub password_cursor: usize,
    pub wifi_error: bool,
    pub failed_wifi: Option<String>,
    pub(crate) connecting_wifi: Option<String>,
    // Probes and effects run concurrently. Only accept Wi-Fi from this generation.
    pub(crate) wifi_epoch: u64,
    report_wifi_failure: bool,
    pub help_query: String,
    pub help_offset: usize,
    pub undo_hidden: Option<String>,
    pub show_help: bool,
    pub(crate) preview_modes: HashMap<Mode, bool>,
    keep_search_preview: bool,
    pub nav_history: Vec<NavEntry>,
    pub cfg: AppConfig,
    pub theme: Theme,
    pub apps: AppStore,
    pub niri: NiriClient,
    pub stats: dashboard::Stats,
    pub shell_online: bool,
    pub qs: QsState,
    pub sys: SystemState,
    pub levels: SystemLevels,
    pub display: DisplayInfo,
    pub emojis: Vec<EmojiEntry>,
    pub marked_clips: Vec<String>,
    pub clip_entries: Vec<String>,
    pub clip_preview: Option<(String, Option<DecodedImage>)>,
    pub clip_thumbs: HashMap<String, DecodedImage>,
    pub clip_thumb_requested: HashSet<String>,
    pub file_worker: bool,
    pub file_epoch: u64,
    pub directory_epoch: u64,
    pub file_query: Option<String>,
    pub file_warning: Option<&'static str>,
    pub file_entries: Vec<FileEntry>,
    pub recent_dirs: Vec<String>,
    pub preview_line: usize,
    pub preview_path: String,
    pub file_previews: HashMap<String, FilePreviewContent>,
    pub tmux_entries: Vec<TmuxEntry>,
    pub rex_entries: Vec<RexEntry>,
    pub rex_hosts: Vec<RexHost>,
    pub rex_new_name: String,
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
    // Last rendered position, including partial rows and section headings.
    pub viewport_y: Option<f32>,
    pub hovered_row: Option<usize>,
    pub hovered_back: bool,
    pub hovered_clear: bool,
    pub hovered_eye: bool,
    pub hovered_actions: bool,

    pub calc_for: String,
    pub calc_result: String,
    pub loading_clip: bool,
    pub loading_files: bool,
    pub loading_tmux: bool,
    pub loading_rex: bool,
    pub loading_ssh: bool,
    pending_learning: Option<(Ticket, Option<(String, String)>, Option<String>)>,
    pub preview_epoch: u64,
    pub scan_generation: u64,
    scan_intent: (bool, bool),
    background_scan: bool,
    next_scan: Option<std::time::Instant>,
    pub scan_failed: bool,
    pub scanning_wifi: bool,
    pub discovering_bt: bool,

    pub pending_requests: Vec<AsyncRequest>,
}

// Navigation keys and persisted result IDs are different namespaces. Keep the
// historical IDs so pins, aliases and usage work across both entry points.
pub(crate) struct Connector {
    pub key: &'static str,
    pub alias: &'static str,
    pub title: &'static str,
    pub id: &'static str,
    pub group: &'static str,
    pub keywords: &'static str,
}

const SECTIONS: &[Connector] = &[
    Connector { key: "wifi", alias: "w", title: "Wi-Fi", id: "cmd:Wi-Fi", group: "Connectivity",
        keywords: "wifi network internet wireless connect disconnect copy ip address" },
    Connector { key: "bluetooth", alias: "bt", title: "Bluetooth", id: "cmd:Bluetooth", group: "Connectivity",
        keywords: "bluetooth bt headphones devices pair connect disconnect" },
    Connector { key: "power", alias: "p", title: "Power", id: "cmd:Power & display", group: "System",
        keywords: "power battery profiles performance session" },
    Connector { key: "display", alias: "d", title: "Display", id: "mode:@display", group: "System",
        keywords: "display monitor screen brightness refresh rate night light" },
    Connector { key: "audio", alias: "a", title: "Audio", id: "cmd:Audio", group: "System",
        keywords: "audio sound output speakers headphones volume microphone mute" },
    Connector { key: "theme", alias: "t", title: "Themes", id: "mode:@theme", group: "System",
        keywords: "theme palette colors appearance" },
    Connector { key: "notifications", alias: "n", title: "Notifications", id: "cmd:Notifications", group: "System",
        keywords: "inbox notices notifications history" },
    Connector { key: "tmux", alias: "tmux", title: "Tmux sessions", id: "mode:@tms", group: "Developer",
        keywords: "tmux tms sessions projects" },
    Connector { key: "rex", alias: "r", title: "Rex", id: "mode:@rex", group: "Developer",
        keywords: "rex rune sessions hosts remote mux" },
    Connector { key: "ssh", alias: "ssh", title: "SSH & Tailscale", id: "mode:@ssh", group: "Developer",
        keywords: "ssh tailscale hosts tailnet" },
];

fn section(key: &str) -> Option<&'static Connector> {
    SECTIONS.iter().find(|c| c.key == key)
}

impl LauncherState {
    pub fn new(
        cfg: AppConfig,
        apps: AppStore,
        niri: NiriClient,
        emojis: Vec<EmojiEntry>,
    ) -> Self {
        let theme = Theme::load(&cfg.theme_file);
        let qs = qs_ipc::fetch_state(&cfg.qs_sock);
        let offline = qs.is_none();
        let sys = system::probe_all();
        let levels = levels::probe_all(&cfg.wpctl_bin);
        let display = niri.probe_display(&cfg.internal_output, -1).unwrap_or_default();
        let prefs = crate::preferences::Preferences::load(&cfg.usage_file, &cfg.search_file);
        let mut state = Self::from_snapshot(cfg, apps, niri, emojis, theme, qs, sys, levels, display, prefs);
        if offline { state.qs.privacy = true; }
        state
    }

    #[cfg(test)]
    pub(crate) fn fixture() -> Self {
        Self::from_snapshot(AppConfig::default(), AppStore::empty(), NiriClient::disconnected(),
            vec![], Theme::preset("iris"), None, SystemState::default(), SystemLevels::default(),
            DisplayInfo::default(), Default::default())
    }

    fn from_snapshot(
        cfg: AppConfig, apps: AppStore, niri: NiriClient, emojis: Vec<EmojiEntry>,
        theme: Theme, qs: Option<QsState>, sys: SystemState, levels: SystemLevels,
        display: DisplayInfo, prefs: crate::preferences::Preferences,
    ) -> Self {
        let mut s = Self {
            revision: 0,
            explicit_selection: false,
            ranking: prefs.ranking(crate::preferences::now(), &apps.snapshot_usage()),
            home_focus: None,
            prefs,
            cfg,
            theme,
            apps,
            niri,
            stats: Default::default(),
            shell_online: qs.is_some(),
            qs: qs.unwrap_or_default(),
            sys,
            levels,
            display,
            emojis,
            marked_clips: Vec::new(),
            clip_entries: Vec::new(),
            clip_preview: None,
            clip_thumbs: HashMap::new(),
            clip_thumb_requested: HashSet::new(),
            file_worker: false,
            file_epoch: 0,
            directory_epoch: 0,
            file_query: None,
            file_warning: None,
            file_entries: Vec::new(),
            recent_dirs: Vec::new(),
            preview_line: 0,
            preview_path: String::new(),
            file_previews: HashMap::new(),
            tmux_entries: Vec::new(),
            rex_entries: Vec::new(),
            rex_hosts: Vec::new(),
            rex_new_name: String::new(),
            ssh_entries: Vec::new(),
            password_cursor: 0,
            wifi_error: false,
            failed_wifi: None,
            connecting_wifi: None,
            effects: Default::default(),
            clip_epoch: 0,
            wifi_epoch: 0,
            report_wifi_failure: false,
            help_query: String::new(),
            help_offset: 0,
            undo_hidden: None,
            show_help: false,
            preview_modes: HashMap::new(),
            keep_search_preview: false,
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
            viewport_y: None,
            hovered_row: None,
            hovered_back: false,
            hovered_clear: false,
            hovered_eye: false,
            hovered_actions: false,
            calc_for: String::new(),
            calc_result: String::new(),
            loading_clip: false,
            loading_files: false,
            loading_tmux: false,
            loading_rex: false,
            loading_ssh: false,
            pending_learning: None,
            preview_epoch: 0,
            scan_generation: 0,
            scan_intent: (false, false),
            background_scan: false,
            next_scan: None,
            scan_failed: false,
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
            && matches!(self.locked_section.as_str(), "tmux" | "rex" | "ssh")
    }

    pub fn screen_policy(&self) -> crate::experience::ScreenPolicy {
        let policy = crate::experience::ScreenPolicy::for_mode(self.mode());
        if self.show_help || self.panel.is_some() || !self.armed.is_empty() || self.pending_network.is_some() {
            policy.with_standard_sheet()
        } else {
            policy
        }
    }

    pub fn reduce_motion(&self, system_reduced: bool) -> bool {
        system_reduced || self.screen_policy().instant
    }

    pub fn auto_preview_mode(&self) -> bool {
        self.screen_policy().preview_by_default || self.mode() == Mode::Files
            || (self.mode() == Mode::Search && (self.keep_search_preview
                || self.items.get(self.selected).is_some_and(|row| row.kind == ItemKind::File)))
            || self.mode() == Mode::Clip
            || (self.inbox() && self.action_notice.is_none())
            || (self.mode() == Mode::Controls && self.locked_section == "theme")
    }

    pub fn can_preview(&self) -> bool {
        self.pending_network.is_none()
            && !(self.qs.privacy && self.mode() == Mode::Search)
            && self.items.get(self.selected).is_some_and(|i| {
                i.kind != ItemKind::Hint && !(self.qs.privacy && i.kind == ItemKind::File)
            })
    }

    pub fn preview_visible(&self) -> bool {
        if self.dashboard() || !self.can_preview() { return false; }
        self.preview_modes.get(&self.mode()).copied()
            .unwrap_or_else(|| self.auto_preview_mode())
    }

    pub fn calculator_answer(&self) -> bool {
        self.mode() == Mode::Calc
            && matches!(self.items.as_slice(), [item] if item.kind == ItemKind::Sum)
    }

    pub fn active_row_height(&self) -> i32 {
        if self.calculator_answer() {
            116
        } else if self.inbox() && self.action_notice.is_none() {
            50
        } else if self.controls_root() {
            32
        } else {
            42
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
            || (!self.active_prefix.is_empty() && (!self.dashboard() || !self.nav_history.is_empty()))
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

    // Retain only one large image. None in the slot means pending or unavailable.
    pub fn queue_clip_preview(&mut self) {
        if !self.accept_clip(self.clip_epoch) || !self.preview_visible() || self.show_help {
            return;
        }
        let Some(item) = self.items.get(self.selected) else { return };
        if item.clip_format.is_empty() || item.clip_id.is_empty()
            || self.clip_preview.as_ref().is_some_and(|(id, _)| id == &item.clip_id)
        {
            return;
        }
        self.clip_preview = Some((item.clip_id.clone(), None));
        self.pending_requests.push(AsyncRequest::ClipThumb {
            epoch: self.clip_epoch,
            clip_id: item.clip_id.clone(),
            format: item.clip_format.clone(),
            preview: true,
        });
    }

    fn wants_files(&self) -> bool {
        self.open && !self.qs.privacy && (self.mode() == Mode::Files
            || (self.mode() == Mode::Search && self.prefs.global_files
                && self.arg().chars().nth(2).is_some()))
    }

    pub fn accept_files(&self, epoch: u64) -> bool {
        self.wants_files() && self.file_epoch == epoch
            && self.loading_files && self.file_query.is_some()
    }

    pub fn visible_file_path(&self) -> Option<&str> {
        if !self.preview_visible() || self.show_help { return None; }
        match &self.items.get(self.selected)?.action {
            ItemAction::OpenFile { path, .. } => Some(path),
            _ => None,
        }
    }

    pub fn rebuild_items(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        if self.file_worker {
            let query = self.wants_files()
                .then(|| self.arg().to_lowercase());
            if self.file_query != query {
                self.file_epoch = self.file_epoch.wrapping_add(1);
                // Recheck the last worker page (at most 80 paths) against the new
                // query. Never expose a stale action, even for one intermediate frame.
                // The worker still searches the full index for the new epoch.
                if let Some(q) = query.as_deref()
                    && !q.is_empty() && !self.file_entries.is_empty()
                {
                    self.file_entries = crate::files::match_files(&self.file_entries, q, &self.recent_dirs);
                } else {
                    self.file_entries.clear();
                }
                self.file_warning = None;
                self.loading_files = query.is_some();
                if let Some(q) = &query {
                    self.pending_requests.push(AsyncRequest::Files {
                        epoch: self.file_epoch, query: q.clone(), recent: self.recent_dirs.clone(), refresh: false,
                    });
                }
                self.file_query = query;
            }
        }
        if self.qs.privacy { self.show_password = false; self.pending_learning = None; }
        if self.pending_network.is_some() {
            self.items.clear();
            self.selected = 0;
            return;
        }
        // A notification submenu owns a snapshot, including the sender in its
        // breadcrumb. Drop it before building the privacy-mode surface.
        if self.qs.privacy {
            self.request_clips();
            self.action_notice = None;
            self.undo_hidden = None;
            self.recent_dirs.clear();
            self.marked_clips.clear();
        }
        if self.dashboard() {
            let next = self.dashboard_items();
            // Never run an open menu against a different player or control. Keep
            // focus in the panel until the user explicitly dismisses it.
            if self.panel.is_some() && (!self.items.get(self.selected)
                .zip(next.get(self.selected))
                .is_some_and(|(old, new)| old.action == new.action && old.name == new.name && old.detail == new.detail))
            {
                self.panel = Some(crate::actions::ActionPanel::unavailable());
            }
            self.items = next;
            // Do not redirect a playback key to the Keep awake switch if the player exits.
            if self.selected >= self.items.len() { self.selected = dashboard::VOLUME; }
            return;
        }
        let q = self.arg().to_lowercase();
        let niri = self.niri.snapshot();

        let next = match self.mode() {
            Mode::Clip => self.build_clip_items(&q),
            Mode::Files if self.qs.privacy => Vec::new(),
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
            Mode::Windows => self
                .build_windows_items(&q, &niri, true)
                .0
                .into_iter()
                .map(|(_, item)| item)
                .collect(),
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
        // Background updates may move a confirmed row. Never transfer consent
        // to another row with the same label (especially clipboard entries).
        if !self.armed.is_empty() {
            let confirmed = self.items.get(self.selected).and_then(|old| {
                next.iter().position(|row| row.kind == old.kind && row.key == old.key
                    && row.clip_id == old.clip_id && row.action == old.action
                    && row.name == old.name && row.verb == old.verb && row.confirm == old.confirm)
            });
            if let Some(index) = confirmed.filter(|_| !self.qs.privacy) {
                self.selected = index;
            } else {
                self.armed.clear();
            }
        }
        self.items = next;
        if self.items.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
            self.viewport_y = None;
        } else {
            self.selected = self.selected.min(self.items.len() - 1);
        }
    }

    pub fn queue_thumbnails(&mut self, visible: usize) {
        if self.mode() == Mode::Clip && !self.qs.privacy {
            for item in self.items.iter().skip(self.scroll_offset.saturating_sub(1)).take(visible + 2) {
                if !item.clip_format.is_empty()
                    && !item.clip_id.is_empty()
                    && !self.clip_thumbs.contains_key(&item.clip_id)
                    && self.clip_thumb_requested.insert(item.clip_id.clone())
                {
                    self.pending_requests.push(AsyncRequest::ClipThumb {
                        epoch: self.clip_epoch,
                        clip_id: item.clip_id.clone(),
                        format: item.clip_format.clone(),
                        preview: false,
                    });
                }
            }
        }
    }
}

fn match_section(tok: &str) -> Option<&'static str> {
    let t = tok.trim();
    SECTIONS.iter().find(|c| c.key.eq_ignore_ascii_case(t) || c.alias.eq_ignore_ascii_case(t)
        || c.title.eq_ignore_ascii_case(t)).map(|c| c.key)
}

fn match_action(sec: &str, tok: &str) -> Option<&'static str> {
    let t = tok.trim().to_lowercase();
    match (sec, t.as_str()) {
        ("wifi", "connect" | "c") => Some("connect"),
        ("bluetooth", "connect" | "c") => Some("connect"),
        ("bluetooth", "pair" | "p") => Some("pair"),
        ("bluetooth", "disconnect" | "d") => Some("disconnect"),
        ("power", "profile" | "p") => Some("profile"),
        ("rex", "new" | "n") => Some("new"),
        _ => None,
    }
}

fn section_title(sec: &str) -> &'static str {
    section(sec).map_or("Controls", |c| c.title)
}

#[allow(dead_code)]
pub fn _swatch_lookup(id: &str) -> Option<ThemeSwatch> {
    swatch_for(id)
}
