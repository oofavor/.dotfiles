use crate::levels::LevelKind;
use crate::state::{ItemKind, LauncherItem, LauncherState, Mode};

pub const SHADOW_PAD_X: i32 = 28;
pub const SHADOW_PAD_TOP: i32 = 16;
const SHADOW_PAD_BOTTOM: i32 = 36;

pub const CORNER_RADIUS: f32 = 20.;
pub const MIN_PREVIEW_WIDTH: i32 = 560;
pub(super) const INPUT_H: i32 = 66;
pub(super) const FOOTER_H: i32 = 48;
pub(super) const FIRST_HEADER_H: i32 = 24;
pub(super) const SUB_HEADER_H: i32 = 25;
pub(super) const LIST_BOTTOM_PAD: i32 = 8;
pub(super) const LIST_TOP_PAD: i32 = 6;

#[derive(Clone, Copy, Debug)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LogicalRect {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum HitTarget {
    TogglePanel,
    ToggleHelp,
    TogglePreview,
    HelpBody,
    PanelBody,
    PanelBack,
    PanelRow(usize),
    Back,
    ClearInput,
    TogglePasswordVis,
    Row(usize),
    LevelBar {
        row: usize,
        kind: LevelKind,
        x: f32,
        w: f32,
    },
    ActivateSelected,
    ConfirmDelete,
    ToggleActions,
    SwitchMode(&'static str),
}

#[derive(Clone, Debug, Default)]
pub struct HitMap {
    pub sheet_rect: Option<LogicalRect>,
    pub list_rect: Option<LogicalRect>,
    pub targets: Vec<(LogicalRect, HitTarget)>,
}

impl HitMap {
    pub fn hit(&self, x: f32, y: f32) -> Option<HitTarget> {
        for (rect, target) in self.targets.iter().rev() {
            if rect.contains(x, y) {
                return Some(target.clone());
            }
        }
        None
    }
}

#[derive(Clone, Debug)]
pub enum DisplayEntry {
    Header { title: String, is_first: bool },
    Row(usize),
}

pub struct SheetLayout {
    pub sheet_w: i32,
    pub sheet_h: i32,
    pub preview_w: i32,
    pub surface_w: i32,
    pub surface_h: i32,
    pub max_rows: usize,
    pub visible_rows: usize,
    pub entries: Vec<DisplayEntry>,
    pub footer_y: i32,
}

impl SheetLayout {
    pub fn panel_capacity(&self) -> usize {
        ((self.footer_y - INPUT_H - 96) / 30).clamp(1, 7) as usize
    }

    pub fn help_grid(&self) -> (usize, usize) {
        let height = (self.footer_y - INPUT_H - 2 - 20).max(120);
        (
            ((height - 4) / 24).max(1) as usize,
            if self.sheet_w >= 640 { 2 } else { 1 },
        )
    }

    pub fn list_w(&self) -> i32 {
        self.sheet_w - self.preview_w
    }

    pub fn row_y(&self, index: usize, row_h: f32) -> Option<f32> {
        let mut y = (SHADOW_PAD_TOP + INPUT_H + 1 + LIST_TOP_PAD) as f32;
        for entry in &self.entries {
            y += match entry {
                DisplayEntry::Header { is_first: true, .. } => FIRST_HEADER_H as f32,
                DisplayEntry::Header { .. } => SUB_HEADER_H as f32,
                DisplayEntry::Row(i) if *i == index => return Some(y),
                DisplayEntry::Row(_) => row_h,
            };
        }
        None
    }
}

fn group_title(state: &LauncherState, item: &LauncherItem) -> &'static str {
    if state.controls_root() {
        item.destination().map_or("Commands", |c| c.group)
    } else if state.prefs.favorites.contains(&item.key)
        && (item.kind != ItemKind::Window
            || state
                .items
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
    state.arg().is_empty() && (state.mode() == Mode::Search || state.controls_root())
}

fn build_display_entries(state: &LauncherState, visible_rows: usize) -> Vec<DisplayEntry> {
    if state.pending_network.is_some() || visible_rows == 0 {
        return Vec::new();
    }
    let mut entries = Vec::with_capacity(visible_rows + 3);
    let mut last_group = None;
    for index in state.scroll_offset..state.scroll_offset + visible_rows {
        if grouped(state) {
            let group = group_title(state, &state.items[index]);
            if last_group != Some(group) {
                entries.push(DisplayEntry::Header {
                    title: group.into(),
                    is_first: last_group.is_none(),
                });
                last_group = Some(group);
            }
        }
        entries.push(DisplayEntry::Row(index));
    }
    entries
}

pub fn sheet_top(state: &LauncherState, height: i32) -> i32 {
    if height <= 680 {
        return (state.bar_offset() + 12).max(((height - 492) / 2).max(20));
    }
    (state.bar_offset() + 24).max((height as f32 * 0.16).round() as i32)
}

fn body_height(state: &LauncherState, screen_h: i32) -> i32 {
    if state.pending_network.is_some() {
        return if state.wifi_error { 48 } else { 0 };
    }
    // Keep Home, results and Dashboard stationary. Give the Help overlay comfortable
    // vertical breathing room for full shortcut chords, and content-fit bounded sparse views
    // (control submenus, short Notifications inbox, short Clipboard history) so they never
    // leave a large empty void above the footer.
    let max_body = if state.show_help {
        480
    } else if state.inbox()
        && state.panel.is_none()
        && !state.items.is_empty()
        && state.items.len() <= 4
    {
        let rows = (state.items.len() as i32).max(2);
        (LIST_TOP_PAD + rows * state.active_row_height() + LIST_BOTTOM_PAD + 38).clamp(164, 320)
    } else if state.mode() == Mode::Clip
        && state.panel.is_none()
        && !state.items.is_empty()
        && state.items.len() <= 5
    {
        let rows = (state.items.len() as i32).max(4);
        (LIST_TOP_PAD + rows * state.active_row_height() + LIST_BOTTOM_PAD + 48).clamp(228, 340)
    } else if state.mode() == Mode::Controls
        && !state.controls_root()
        && !state.inbox()
        && !state.preview_visible()
        && state.panel.is_none()
        && !matches!(state.locked_section.as_str(), "tms" | "ssh")
        && !state.items.is_empty()
        && state.items.len() <= 6
    {
        let rows = (state.items.len() as i32).max(2);
        LIST_TOP_PAD + rows * state.active_row_height() + LIST_BOTTOM_PAD + 4
    } else {
        // 376px body -> 492px sheet height shared identically by Search, Commands, and Dashboard.
        LIST_TOP_PAD + 26 + 8 * 42 + LIST_BOTTOM_PAD
    };
    (screen_h - sheet_top(state, screen_h) - INPUT_H - FOOTER_H - 2 - 20).clamp(140, max_body)
}

pub fn max_rows(state: &LauncherState, screen_h: i32) -> usize {
    let row_h = state.active_row_height();
    let avail = body_height(state, screen_h) - LIST_TOP_PAD - LIST_BOTTOM_PAD;
    if !grouped(state) || state.items.is_empty() {
        return (avail / row_h).max(1) as usize;
    }
    let start = state.scroll_offset.min(state.items.len().saturating_sub(1));
    let mut used = 0;
    let mut count = 0usize;
    let mut last_group: Option<&'static str> = None;
    for item in &state.items[start..] {
        let g = group_title(state, item);
        let hdr = if last_group == Some(g) {
            0
        } else if last_group.is_none() {
            FIRST_HEADER_H
        } else {
            SUB_HEADER_H
        };
        if used + hdr + row_h > avail && count > 0 {
            break;
        }
        used += hdr + row_h;
        last_group = Some(g);
        count += 1;
    }
    count.max(1)
}

pub fn compute_layout(state: &LauncherState, screen_w: i32, screen_h: i32) -> SheetLayout {
    let preview = state.preview_visible() && !state.show_help;
    // A preview divides the existing sheet at one consistent 50/50 split; it never resizes the surface.
    let sheet_w = (screen_w - 32).clamp(320, 760);
    let preview_w = if preview && sheet_w >= MIN_PREVIEW_WIDTH {
        (sheet_w as f32 * 0.50).round() as i32
    } else {
        0
    };
    let max_rows = max_rows(state, screen_h);
    let visible_rows = state
        .items
        .len()
        .saturating_sub(state.scroll_offset)
        .min(max_rows);
    let entries = build_display_entries(state, visible_rows);
    // Keep the surface and cached chrome stable as the result count changes.
    let body_h = body_height(state, screen_h);
    let footer_y = if body_h == 0 {
        INPUT_H
    } else {
        INPUT_H + 1 + body_h + 1
    };
    let sheet_h = footer_y + FOOTER_H;

    SheetLayout {
        sheet_w,
        sheet_h,
        preview_w,
        surface_w: sheet_w + SHADOW_PAD_X * 2,
        surface_h: sheet_h + SHADOW_PAD_TOP + SHADOW_PAD_BOTTOM,
        max_rows,
        visible_rows,
        entries,
        footer_y,
    }
}
