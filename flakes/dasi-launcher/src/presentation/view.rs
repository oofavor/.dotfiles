//! A frame borrows display data, never the launcher or its worker queue.
use crate::actions::ActionPanel;
pub(crate) use crate::assets::DecodedImage;
use crate::config::{Rgba, Theme, ThemeSwatch};
use crate::levels::LevelKind;
pub(crate) use crate::sources::{FilePreviewContent, PreviewInfo, human_bytes};
pub(crate) use crate::state::shortcuts::ACTIONS;
use crate::state::{ItemAction, LauncherItem, LauncherState, dashboard::Stats};
pub(crate) use crate::state::{
    ItemKind, Mode,
    dashboard::{LIGHT, MEDIA, VOLUME},
    parse_clip_image,
};
use std::borrow::Cow;
fn group_title(state: &Rows, item: &LauncherItem) -> &'static str {
    if state.file_results {
        return if item.kind == ItemKind::File || item.key == "files:more" { "Files" }
            else if matches!(item.action, ItemAction::WebSearch(_)) { "Web" }
            else { "Results" };
    }
    if state.controls {
        item.destination().map_or("Commands", |c| c.group)
    } else if state.favorites.contains(&item.key)
        && (item.kind != ItemKind::Window
            || state
                .rows
                .iter()
                .find(|row| row.key == item.key)
                .is_some_and(|first| first.action == item.action))
    {
        "Favorites"
    } else if item.destination().is_some() {
        "Frequent controls"
    } else if item.kind == ItemKind::Window {
        "Open windows"
    } else {
        "Applications"
    }
}

fn grouped(state: &LauncherState) -> bool {
    // Reserve the first heading before the file worker replies. Dropping and
    // reinserting it on every keystroke shifts the selected row by 24 px.
    match state.mode() {
        Mode::Search => state.arg().is_empty() || (state.file_worker && state.prefs.global_files),
        _ => state.arg().is_empty() && state.controls_root(),
    }
}

// Project only requested rows. A 4000-file result set must not allocate 4000 views.
pub struct Rows<'a> {
    rows: &'a [LauncherItem],
    controls: bool,
    file_results: bool,
    favorites: &'a [String],
    shortcuts: Option<&'a crate::preferences::Preferences>,
}
impl<'a> Rows<'a> {
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    pub fn uniform(&self) -> bool {
        self.rows.iter().all(|row| row.kind == self.rows[0].kind)
    }
    pub fn group(&self, i: usize) -> &'static str {
        group_title(self, &self.rows[i])
    }
    pub fn get(&self, i: usize) -> Option<RowView<'a>> {
        self.rows.get(i).map(RowView::new)
    }
    pub fn at(&self, i: usize) -> RowView<'a> {
        RowView::new(&self.rows[i])
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum ControlMark {
    Choice(bool),
    Switch(bool),
}

pub struct RowView<'a> {
    pub name: &'a String,
    pub body: &'a String,
    pub detail: &'a String,
    pub badge: &'a String,
    pub icon: &'a String,
    pub app_icon: &'a String,
    pub emoji: &'a String,
    pub clip_id: &'a String,
    pub clip_format: &'a String,
    pub is_code: bool,
    pub active: bool,
    pub confirm: bool,
    pub swatch: Option<ThemeSwatch>,
    pub color_clip: Option<Rgba>,
    pub kind: ItemKind,
    source: &'a LauncherItem,
}
impl<'a> RowView<'a> {
    fn new(r: &'a LauncherItem) -> Self {
        Self {
            source: r,
            name: &r.name,
            body: &r.body,
            detail: &r.detail,
            badge: &r.badge,
            icon: &r.icon,
            app_icon: &r.app_icon,
            emoji: &r.emoji,
            clip_id: &r.clip_id,
            clip_format: &r.clip_format,
            is_code: r.is_code,
            active: r.active,
            confirm: r.confirm,
            swatch: r.swatch,
            color_clip: r.color_clip,
            kind: r.kind.clone(),
        }
    }
    pub fn command(&self) -> Option<Cow<'_, str>> {
        super::command(&self.source.action)
    }
    pub fn file_path(&self) -> Option<&str> {
        match &self.source.action {
            ItemAction::OpenFile { path, .. } => Some(path),
            _ => None,
        }
    }
    pub fn clip_text(&self) -> &str {
        match &self.source.action {
            ItemAction::ClipEntry { line } => {
                line.split_once('\t').map_or(line.as_str(), |(_, v)| v)
            }
            _ => self.name,
        }
    }
    pub fn adjustable(&self) -> bool {
        matches!(self.source.action, ItemAction::AdjustLevel { .. })
    }
    pub fn new_session(&self) -> bool {
        matches!(self.source.action, ItemAction::RexStartNew { .. })
    }
    pub fn is_destination(&self) -> bool {
        self.source.destination().is_some()
    }
    pub fn connector(&self) -> Option<&'static str> {
        self.source.connector()
    }
    pub fn display_title(&self) -> String {
        self.source.display_title()
    }
    pub fn fallback_icon(&self) -> &str {
        self.source.fallback_icon()
    }
    pub fn kind_label(&self) -> &'static str {
        self.source.kind_label()
    }
    pub fn level_bar(&self) -> Option<(LevelKind, u8, bool)> {
        self.source.level_bar()
    }
}
pub struct PanelView<'a> {
    menu: &'a ActionPanel,
    pub title: &'a str,
    pub query: &'a String,
    pub confirming: bool,
    pub standalone: bool,
    pub selected: usize,
}
pub struct ChoiceView<'a> {
    pub label: &'a String,
    pub shortcut: &'static str,
    pub icon: &'static str,
    pub danger: bool,
    pub group: &'static str,
}
impl<'a> PanelView<'a> {
    fn new(p: &'a ActionPanel) -> Self {
        Self {
            menu: p,
            title: &p.title,
            query: &p.query,
            confirming: p.confirming,
            standalone: p.standalone,
            selected: p.selected,
        }
    }
    pub fn len(&self) -> usize {
        self.menu.len()
    }
    pub fn choice(&self, i: usize) -> Option<ChoiceView<'_>> {
        self.menu.choice(i).map(|c| ChoiceView {
            label: &c.label,
            shortcut: c.shortcut,
            icon: c.icon,
            danger: c.danger,
            group: c.group(),
        })
    }
    pub fn has_parent(&self) -> bool {
        self.menu.has_parent()
    }
    pub fn editing_alias(&self) -> bool {
        self.menu.editing_alias()
    }
    pub fn empty_message(&self) -> &str {
        self.menu.empty_message()
    }
    pub fn viewport_start(&self, n: usize) -> usize {
        self.menu.viewport_start(n)
    }
}
type Binding<'a> = (&'static str, &'a str, &'a str);
/// All inputs to sheet sizing and scrolling. In particular this projection doesn't
/// allocate labels, shape text, inspect icons or collect help bindings on a caret tick.
pub struct SheetView<'a> {
    pub spec: crate::experience::SheetSpec,
    pub grid: Option<crate::experience::GridSpec>,
    pub items: Rows<'a>,
    pub grouped: bool,
    pub bar_offset: i32,
    pub preview_visible: bool,
    pub show_help: bool,
    pub dashboard: bool,
    pub controls_root: bool,
    pub inbox: bool,
    pub prompt: bool,
    pub wifi_error: bool,
    pub panel_open: bool,
    pub directory: bool,
    pub mode: Mode,
    pub active_row_height: i32,
    pub selected: usize,
    pub scroll_offset: usize,
    pub viewport_y: Option<f32>,
}
impl<'a> SheetView<'a> {
    pub fn new(s: &'a LauncherState) -> Self {
        let controls_root = s.controls_root();
        let policy = s.screen_policy();
        Self {
            spec: policy.sheet,
            grid: policy.grid,
            items: Rows {
                rows: &s.items,
                controls: controls_root,
                file_results: s.mode() == Mode::Search && !s.arg().is_empty(),
                favorites: &s.prefs.favorites,
                shortcuts: (!s.qs.privacy && (s.mode() == Mode::Search || controls_root)).then_some(&s.prefs),
            },
            grouped: grouped(s),
            bar_offset: s.bar_offset(),
            preview_visible: s.preview_visible(),
            show_help: s.show_help,
            dashboard: s.dashboard(),
            controls_root,
            inbox: s.inbox(),
            prompt: s.pending_network.is_some(),
            wifi_error: s.wifi_error,
            panel_open: s.panel.is_some(),
            directory: matches!(s.locked_section.as_str(), "tmux" | "rex" | "ssh"),
            mode: s.mode(),
            active_row_height: s.active_row_height(),
            selected: s.selected,
            scroll_offset: s.scroll_offset,
            viewport_y: s.viewport_y,
        }
    }
}

pub struct LauncherView<'a> {
    pub sheet: SheetView<'a>,
    pub revision: u64,
    pub hovered_back: bool,
    pub hovered_clear: bool,
    pub hovered_eye: bool,
    pub hovered_actions: bool,
    pub show_password: bool,
    pub shell_online: bool,
    wifi_enabled: bool,
    bluetooth_enabled: bool,
    night_light: bool,
    caffeine: bool,
    dnd: bool,
    pub scanning_wifi: bool,
    pub discovering_bt: bool,
    pub cursor: usize,
    pub password_cursor: usize,
    pub preview_line: usize,
    pub help_offset: usize,
    pub hovered_row: Option<usize>,
    pub locked_action: &'a String,
    pub locked_section: &'a String,
    pub input: &'a String,
    pub armed: &'a String,
    pub help_query: &'a String,
    pub preview_path: &'a String,
    pub theme: &'a Theme,
    pub stats: &'a Stats,
    pub can_step_back: bool,
    pub is_loading: bool,
    pub calculator_answer: bool,
    pub can_preview: bool,
    pub auto_preview_mode: bool,
    pub has_actions: bool,
    pub mode_label: &'static str,
    pub mode_icon: &'static str,
    pub placeholder: String,
    pub suggestion: String,
    pub primary_action_label: String,
    pub footer_hint: String,
    pub empty_message: String,

    pub panel: Option<PanelView<'a>>,
    pub pending_network: Option<&'a str>,
    pub action_notice: Option<&'a str>,
    pub password: Cow<'a, str>,
    pub privacy: bool,
    pub muted: bool,
    pub online: [bool; 3],
    levels: [Option<(LevelKind, u8)>; 2],
    pub help_bindings: Vec<Binding<'a>>,
    pub clip_preview: Option<&'a (String, Option<DecodedImage>)>,
    pub file_content: Option<&'a FilePreviewContent>,
    pub clip_thumbs: Option<&'a std::collections::HashMap<String, DecodedImage>>,
    icons: &'a std::sync::RwLock<std::collections::HashMap<String, Option<DecodedImage>>>,
}
impl<'a> LauncherView<'a> {
    /// Only stable, scrollable result sets need a position indicator.
    pub fn result_position(&self, width: i32, capacity: usize) -> Option<String> {
        let s = &self.sheet;
        let count = s.items.len();
        (width >= 560 && count > capacity && s.selected < count
            && !s.dashboard && !s.show_help && !s.prompt && self.panel.is_none()
            && self.action_notice.is_none() && self.armed.is_empty()
            && !self.is_loading && !self.scanning_wifi && !self.discovering_bt)
            .then(|| format!("{} / {count}", s.selected + 1))
    }

    pub fn control_mark(&self, row: &RowView) -> Option<ControlMark> {
        use crate::system::SystemAction;
        use ControlMark::{Choice, Switch};
        Some(match &row.source.action {
            ItemAction::System { action: SystemAction::PowerSet(_) }
            | ItemAction::SetTheme(_)
            | ItemAction::AudioSelectOutput { .. }
            | ItemAction::DisplaySetRefresh { .. } => Choice(row.active),
            ItemAction::System { action: SystemAction::WifiToggle | SystemAction::WifiEnable } => Switch(self.wifi_enabled),
            ItemAction::System { action: SystemAction::BtToggle | SystemAction::BtEnable } => Switch(self.bluetooth_enabled),
            ItemAction::QsCall { target: "toggles", func: "nightLight", .. } => Switch(self.night_light),
            ItemAction::QsCall { target: "toggles", func: "caffeine", .. } => Switch(self.caffeine),
            ItemAction::QsCall { target: "notifications", func: "toggleDnd", .. } => Switch(self.dnd),
            _ => return None,
        })
    }

    pub fn icon(&self, name: &str) -> Option<DecodedImage> {
        if name.is_empty() {
            return None;
        }
        self.icons.read().ok()?.get(name)?.clone()
    }
    pub fn dashboard_level(&self, i: usize) -> Option<(LevelKind, u8)> {
        self.levels[i - VOLUME]
    }
    pub fn new(s: &'a LauncherState) -> Self {
        let privacy = s.qs.privacy;
        let sheet = SheetView::new(s);
        let file_content = if privacy {
            None
        } else {
            sheet
                .items
                .get(s.selected)
                .and_then(|r| s.file_previews.get(r.file_path()?))
        };
        let (password, password_cursor) = if s.show_password && !privacy {
            (Cow::Borrowed(s.password.as_str()), s.password_cursor)
        } else {
            (
                Cow::Owned("*".repeat(s.password.chars().count())),
                s.password[..s.password_cursor].chars().count(),
            )
        };
        Self {
            sheet,
            revision: s.revision,
            hovered_back: s.hovered_back,
            hovered_clear: s.hovered_clear,
            hovered_eye: s.hovered_eye,
            hovered_actions: s.hovered_actions,
            show_password: s.show_password && !privacy,
            shell_online: s.shell_online,
            wifi_enabled: s.sys.wifi.enabled,
            bluetooth_enabled: s.sys.bluetooth.enabled,
            night_light: s.qs.toggles.night_light,
            caffeine: s.qs.toggles.caffeine,
            dnd: s.qs.toggles.dnd,
            scanning_wifi: s.scanning_wifi,
            discovering_bt: s.discovering_bt,
            cursor: s.cursor,
            preview_line: s.preview_line,
            help_offset: s.help_offset,
            hovered_row: s.hovered_row,
            locked_action: &s.locked_action,
            locked_section: &s.locked_section,
            input: &s.input,
            armed: &s.armed,
            help_query: &s.help_query,
            preview_path: &s.preview_path,
            theme: &s.theme,
            stats: &s.stats,
            can_step_back: s.can_step_back(),
            is_loading: s.is_loading(),
            calculator_answer: s.calculator_answer(),
            can_preview: s.can_preview(),
            auto_preview_mode: s.auto_preview_mode(),
            has_actions: s.has_actions(),
            mode_label: s.mode_label(),
            mode_icon: s.mode_icon(),
            placeholder: if s.input.is_empty() {
                s.placeholder()
            } else {
                String::new()
            },
            suggestion: s.suggestion(),
            primary_action_label: s.primary_action_label(),
            footer_hint: s.footer_hint(),
            empty_message: if s.items.is_empty() {
                s.empty_message()
            } else {
                String::new()
            },

            panel: s.panel.as_ref().map(PanelView::new),
            pending_network: s.pending_network.as_deref().map(|name| if privacy { "Wi-Fi" } else { name }),
            action_notice: s.action_notice.as_ref().filter(|_| !privacy).map(|n| {
                if n.summary.is_empty() {
                    n.sender.as_str()
                } else {
                    n.summary.as_str()
                }
            }),
            password,
            password_cursor,
            privacy,
            muted: s.levels.muted,
            online: [
                s.sys.wifi.enabled && !s.sys.wifi.active.is_empty(),
                s.sys.bluetooth.devices.iter().any(|d| d.connected),
                false,
            ],
            levels: [s.dashboard_level(VOLUME), s.dashboard_level(LIGHT)],
            help_bindings: if s.show_help {
                s.help_bindings()
            } else {
                Vec::new()
            },
            clip_preview: s.clip_preview.as_ref().filter(|_| !privacy),
            file_content,
            clip_thumbs: (!privacy).then_some(&s.clip_thumbs),
            icons: &s.apps.icons,
        }
    }
}

pub fn row_metadata<'a>(
    state: &'a LauncherView,
    item: &'a RowView,
    uniform_kind: bool,
    is_notice_unread: bool,
) -> &'a str {
    let in_control_sub = state.sheet.mode == Mode::Controls && !state.sheet.controls_root;
    if !is_notice_unread && let Some(prefs) = state.sheet.items.shortcuts {
        if !item.source.key.is_empty() && let Some(alias) = prefs.shortcut_for(&item.source.key) {
            return alias;
        }
        if item.kind == ItemKind::Mode && !item.source.prefix.is_empty() {
            return item.source.prefix.trim();
        }
    }
    let metadata: &str = if is_notice_unread {
        ""
    } else {
        match item.kind {
            // Never repeat "Application" down the right column.
            ItemKind::App => "",
            ItemKind::Command if uniform_kind || in_control_sub => "",
            ItemKind::Command | ItemKind::Run => item.kind_label(),
            ItemKind::Mode if state.sheet.mode == Mode::Search && item.is_destination() => {
                "Control"
            }
            ItemKind::Mode if state.sheet.mode == Mode::Search => "Command",
            ItemKind::Mode if in_control_sub || item.badge.is_empty() => "",
            ItemKind::Setting
                if in_control_sub
                    && item.badge.len() <= 3
                    && item.badge.chars().all(|c| c.is_ascii_lowercase()) =>
            {
                ""
            }
            ItemKind::Window
            | ItemKind::Setting
            | ItemKind::Notice
            | ItemKind::RexHost
            | ItemKind::Tailnet => item.badge,
            ItemKind::Clip if item.badge.starts_with('✓') => item.badge,
            ItemKind::Scheme if item.active => item.badge,
            ItemKind::Mode => item.badge,
            _ => "",
        }
    };
    metadata
}
