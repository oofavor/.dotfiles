mod interaction;
use crate::levels::LevelKind;
use crate::presentation::{Mode, SheetView};
pub use interaction::*;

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

#[derive(Clone, Copy, Debug, PartialEq)]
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HitMap {
    pub revision: u64,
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

pub fn sheet_top(bar_offset: i32, height: i32) -> i32 {
    if height <= 680 {
        return (bar_offset + 12).max(((height - 492) / 2).max(20));
    }
    (bar_offset + 24).max((height as f32 * 0.16).round() as i32)
}

fn body_height(state: &SheetView, screen_h: i32, preview_w: i32) -> i32 {
    if state.prompt {
        return if state.wifi_error { 48 } else { 0 };
    }
    // Keep the sheet height stable as the query changes. Keep sparse submenus compact.
    let max_body = if state.show_help {
        480
    } else if state.inbox && !state.panel_open && !state.items.is_empty() && state.items.len() <= 4
    {
        let rows = (state.items.len() as i32).max(2);
        (LIST_TOP_PAD + rows * state.active_row_height + LIST_BOTTOM_PAD + 38).clamp(164, 320)
    } else if state.mode == Mode::Clip
        && preview_w == 0
        && !state.panel_open
        && !state.items.is_empty()
        && state.items.len() <= 5
    {
        let rows = (state.items.len() as i32).max(4);
        (LIST_TOP_PAD + rows * state.active_row_height + LIST_BOTTOM_PAD + 48).clamp(228, 340)
    } else if state.mode == Mode::Controls
        && !state.controls_root
        && !state.inbox
        && !state.preview_visible
        && !state.panel_open
        && !state.directory
        && !state.items.is_empty()
        && state.items.len() <= 6
    {
        let rows = (state.items.len() as i32).max(2);
        LIST_TOP_PAD + rows * state.active_row_height + LIST_BOTTOM_PAD + 4
    } else {
        // 376px body -> 492px sheet height shared identically by Search, Commands, and Dashboard.
        LIST_TOP_PAD + 26 + 8 * 42 + LIST_BOTTOM_PAD
    };
    (screen_h - sheet_top(state.bar_offset, screen_h) - INPUT_H - FOOTER_H - 2 - 20)
        .clamp(140, max_body)
}

pub fn compute_layout(state: &SheetView, screen_w: i32, screen_h: i32) -> SheetLayout {
    layout_at(state, screen_w, screen_h, None)
}

pub fn layout_at(
    state: &SheetView,
    screen_w: i32,
    screen_h: i32,
    pixels: Option<f32>,
) -> SheetLayout {
    let preview = state.preview_visible && !state.show_help;
    // Give clipboard media more room, retaining enough list width for dimensions.
    let sheet_w = (screen_w - 32).clamp(320, 760);
    let preview_w = if preview && sheet_w >= MIN_PREVIEW_WIDTH {
        if state.mode == Mode::Clip {
            ((sheet_w as f32 * 0.62).round() as i32).min(sheet_w - 252)
        } else {
            (sheet_w as f32 * 0.50).round() as i32
        }
    } else {
        0
    };
    let body_h = body_height(state, screen_h, preview_w);
    let avail = (body_h - LIST_TOP_PAD - LIST_BOTTOM_PAD).max(0) as f32;
    let row_h = state.active_row_height as f32;
    let header_height = |i: usize| if i == 0 { FIRST_HEADER_H } else { SUB_HEADER_H } as f32;
    // Keep headings in the document so their positions determine the handoff.
    let mut headers = Vec::new();
    let mut height = 0.;
    let mut previous = None;
    let grouped = state.grouped;
    let mut tops = Vec::with_capacity(state.items.len());
    for i in 0..state.items.len() {
        if grouped {
            let group = state.items.group(i);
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
    let sticky = grouped && state.mode == Mode::Search && !state.dashboard;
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
            let current = state
                .viewport_y
                .unwrap_or_else(|| start(state.scroll_offset));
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
    if !state.prompt {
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

#[derive(Clone, Copy)]
pub(super) struct PreviewArea {
    pub px: f32,
    pub pw: f32,
    pub inner_x: f32,
    pub inner_w: f32,
    pub cy: f32,
    pub max_y: f32,
}

impl PreviewArea {
    pub(super) fn new(layout: &SheetLayout) -> Self {
        let px = SHADOW_PAD_X as f32 + layout.list_w() as f32;
        let py = SHADOW_PAD_TOP as f32 + (INPUT_H + 1) as f32;
        let pw = layout.preview_w as f32;
        let ph = (layout.footer_y - INPUT_H - 2) as f32;
        let pad = 14.0;
        let inner_x = px + pad;
        let inner_w = (pw - pad * 2.0).max(40.0);
        let max_y = py + ph - 12.0;

        PreviewArea {
            px,
            pw,
            inner_x,
            inner_w,
            cy: py + pad,
            max_y,
        }
    }
}

pub(crate) const TEXT_LINE: f32 = 17.0;
pub(crate) const DIR_LINE: f32 = 18.0;

impl PreviewArea {
    pub(crate) fn file_height(self) -> f32 {
        // Two header lines, then room for the footer.
        (self.max_y - self.cy - 36. - 22.).max(60.)
    }

    pub(crate) fn file_rows(self, line_height: f32) -> usize {
        ((self.file_height() - 14.) / line_height).floor().max(1.) as usize
    }
}

impl SheetLayout {
    pub fn file_scroll_limit(&self, content: &crate::presentation::FilePreviewContent) -> usize {
        use crate::presentation::FilePreviewContent;
        let area = PreviewArea::new(self);
        match content {
            FilePreviewContent::Text { lines, .. } => {
                lines.len().saturating_sub(area.file_rows(TEXT_LINE))
            }
            FilePreviewContent::Directory { entries, .. } => {
                entries.len().saturating_sub(area.file_rows(DIR_LINE))
            }
            _ => 0,
        }
    }
}
