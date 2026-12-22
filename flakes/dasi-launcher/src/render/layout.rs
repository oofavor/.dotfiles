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
pub(super) const FOOTER_FADE: f32 = 26.;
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
    pub first_full: usize,
    pub scroll_y: f32,
    pub scroll_limit: f32,
    pub(super) content_offset: f32,
    pub(crate) sticky_header: Option<(&'static str, f32)>,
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
        let mut y = (SHADOW_PAD_TOP + INPUT_H + 1 + LIST_TOP_PAD) as f32 + self.content_offset;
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

pub fn sheet_top(state: &LauncherState, height: i32) -> i32 {
    if height <= 680 {
        return (state.bar_offset() + 12).max(((height - 492) / 2).max(20));
    }
    (state.bar_offset() + 24).max((height as f32 * 0.16).round() as i32)
}

fn body_height(state: &LauncherState, screen_h: i32, preview_w: i32) -> i32 {
    if state.pending_network.is_some() {
        return if state.wifi_error { 48 } else { 0 };
    }
    // Keep the sheet height stable as the query changes. Keep sparse submenus compact.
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
        && preview_w == 0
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
        && !matches!(state.locked_section.as_str(), "tmux" | "rex" | "ssh")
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

pub fn compute_layout(state: &LauncherState, screen_w: i32, screen_h: i32) -> SheetLayout {
    layout_at(state, screen_w, screen_h, None)
}

pub fn layout_at(
    state: &LauncherState,
    screen_w: i32,
    screen_h: i32,
    pixels: Option<f32>,
) -> SheetLayout {
    let preview = state.preview_visible() && !state.show_help;
    // Give clipboard media more room, retaining enough list width for dimensions.
    let sheet_w = (screen_w - 32).clamp(320, 760);
    let preview_w = if preview && sheet_w >= MIN_PREVIEW_WIDTH {
        if state.mode() == Mode::Clip {
            ((sheet_w as f32 * 0.62).round() as i32).min(sheet_w - 252)
        } else {
            (sheet_w as f32 * 0.50).round() as i32
        }
    } else {
        0
    };
    let body_h = body_height(state, screen_h, preview_w);
    let avail = (body_h - LIST_TOP_PAD - LIST_BOTTOM_PAD).max(0) as f32;
    let row_h = state.active_row_height() as f32;
    let header_height = |i: usize| if i == 0 { FIRST_HEADER_H } else { SUB_HEADER_H } as f32;
    // Keep headings in the document so their positions determine the handoff.
    let mut headers = Vec::new();
    let mut height = 0.;
    let mut previous = None;
    let grouped = grouped(state);
    let mut tops = Vec::with_capacity(state.items.len());
    for (i, item) in state.items.iter().enumerate() {
        if grouped {
            let group = group_title(state, item);
            if previous != Some(group) {
                headers.push((i, height, group));
                height += header_height(i);
                previous = Some(group);
            }
        }
        tops.push(height);
        height += row_h;
    }
    let scroll_limit = (height - avail).max(0.);
    let sticky = grouped && state.mode() == Mode::Search && !state.dashboard();
    let start = |i: usize| {
        let top = tops.get(i).copied().unwrap_or_default();
        match headers.iter().rev().find(|h| h.0 <= i) {
            Some(&(index, _, _)) if sticky => top - header_height(index),
            Some(&(index, y, _)) if index == i => y,
            _ => top,
        }
    };
    let scroll_y = pixels
        .unwrap_or_else(|| {
            let selected = tops.get(state.selected).copied().unwrap_or_default();
            // Keep the viewport still until focus reaches a boundary. Rebuilding
            // it from the first whole row loses partial rows and heading heights.
            let current = state.viewport_y.unwrap_or_else(|| start(state.scroll_offset));
            let upper = start(state.selected);
            let lower = (selected + row_h + FOOTER_FADE - avail).min(scroll_limit);
            current.max(lower).min(upper)
        })
        .clamp(0., scroll_limit)
        .round();
    // Hand off when the last row no longer shows a readable label. Keep the
    // incoming heading at its natural position until it reaches the top, so
    // neither the rows nor their hit targets jump during the transition.
    let sticky_header = if sticky && scroll_y > 0. {
        let next = headers.partition_point(|h| h.1 <= scroll_y);
        let (index, _, title) = headers[next - 1];
        let h = header_height(index);
        match headers.get(next) {
            Some(&(i, y, incoming)) if y - scroll_y <= h + row_h * 0.5 => {
                Some((incoming, tops[i] - scroll_y))
            }
            _ => Some((title, h)),
        }
    } else {
        None
    };
    let row_top = scroll_y + sticky_header.map_or(0., |(_, h)| h);
    let bottom = scroll_y + avail;
    let first = tops.partition_point(|&y| y + row_h <= row_top);
    let first_full = tops
        .partition_point(|&y| y < row_top)
        .min(tops.len().saturating_sub(1));
    let full_end = tops.partition_point(|&y| y + row_h <= bottom);
    let visible_rows = full_end.saturating_sub(first_full);
    let max_rows = if scroll_limit == 0. {
        (avail / row_h) as usize
    } else {
        visible_rows
    }
    .max(1);
    let mut entries = Vec::with_capacity(max_rows + 5);
    let mut content_offset = 0.;
    if state.pending_network.is_none() {
        let mut headings = headers.iter().skip_while(|h| h.0 < first).peekable();
        for (i, &y) in tops.iter().enumerate().skip(first) {
            let heading = headings.next_if(|h| h.0 == i).filter(|_| y > row_top);
            let top = heading.map_or(y, |h| h.1);
            if top >= bottom {
                break;
            }
            if i == first {
                content_offset = top - scroll_y;
            }
            if let Some((_, _, title)) = heading {
                entries.push(DisplayEntry::Header {
                    title: (*title).into(),
                    is_first: i == 0,
                });
            }
            if y >= bottom {
                break;
            }
            entries.push(DisplayEntry::Row(i));
        }
    }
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
        first_full,
        scroll_y,
        scroll_limit,
        content_offset,
        sticky_header,
        entries,
        footer_y,
    }
}
