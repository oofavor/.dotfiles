mod interaction;
use crate::experience::{InputEdge, ActionsPlacement};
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
    pub grid_label: Option<&'static str>,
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

/// Shared visual and input geometry. Only expose complete rows to input.
#[derive(Clone, Copy)]
pub struct TileGrid {
    pub spec: crate::experience::GridSpec,
    body_y: i32,
    pub columns: usize,
    width: f32,
    height: f32,
    first: usize,
    end: usize,
}

impl TileGrid {
    pub fn neighbor(self, i: usize, count: usize, dir: Direction) -> usize {
        let cols = self.columns;
        match dir {
            Direction::Up => i.checked_sub(cols).unwrap_or(i),
            Direction::Down if (i / cols + 1) * cols < count => (i + cols).min(count - 1),
            Direction::Left if i % cols != 0 => i - 1,
            Direction::Right if (i + 1) % cols != 0 && i + 1 < count => i + 1,
            _ => i,
        }
    }

    pub fn cells(self) -> impl Iterator<Item = (usize, LogicalRect)> {
        (self.first..self.end).map(move |i| {
            let offset = i - self.first;
            (i, LogicalRect {
                x: SHADOW_PAD_X as f32 + 12. + (offset % self.columns) as f32 * self.width,
                y: (SHADOW_PAD_TOP + self.body_y + LIST_TOP_PAD) as f32 + (offset / self.columns) as f32 * self.height,
                w: self.width, h: self.height,
            })
        })
    }
}

pub struct SheetLayout {
    pub top: i32,
    pub input_y: i32,
    pub body_y: i32,
    pub body_h: i32,
    pub has_footer: bool,
    pub preview_left: bool,
    pub grid: Option<TileGrid>,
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
    pub fn list_x(&self) -> i32 {
        SHADOW_PAD_X + if self.preview_left { self.preview_w } else { 0 }
    }

    pub fn preview_rect(&self) -> LogicalRect {
        LogicalRect {
            x: (SHADOW_PAD_X + if self.preview_left { 0 } else { self.list_w() }) as f32,
            y: (SHADOW_PAD_TOP + self.body_y) as f32,
            w: self.preview_w as f32,
            h: self.body_h as f32,
        }
    }

    pub fn inline_actions(&self) -> Option<LogicalRect> {
        (!self.has_footer).then_some(LogicalRect {
            x: (SHADOW_PAD_X + self.sheet_w - 48) as f32,
            y: (SHADOW_PAD_TOP + self.input_y + INPUT_H / 2 - 16) as f32,
            w: 32., h: 32.,
        })
    }

    /// The password eye and clear button occupy the same slot. Reserve room
    /// for the inline menu only when the current result actually has actions.
    pub fn input_controls(&self, has_actions: bool) -> (Option<LogicalRect>, LogicalRect) {
        let actions = self.inline_actions().filter(|_| has_actions);
        let right = actions.map_or((SHADOW_PAD_X + self.sheet_w - 16) as f32, |r| r.x - 8.);
        let trailing = LogicalRect {
            x: right - 26.,
            y: (SHADOW_PAD_TOP + self.input_y + INPUT_H / 2 - 13) as f32,
            w: 26.,
            h: 26.,
        };
        (actions, trailing)
    }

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
        let mut y = (SHADOW_PAD_TOP + self.body_y + LIST_TOP_PAD) as f32 + self.content_offset;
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

fn body_height(state: &SheetView, available: i32, preview_w: i32) -> i32 {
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
    let max_body = max_body.min(state.spec.body_limit.unwrap_or(max_body));
    available
        // Compact control pickers can be shorter than the usual minimum.
        .clamp(140.min(max_body), max_body)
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
    let sheet_w = (screen_w - 32).clamp(320, state.spec.max_width);
    let preview_w = if preview && sheet_w >= MIN_PREVIEW_WIDTH {
        if state.mode == Mode::Clip {
            ((sheet_w as f32 * 0.62).round() as i32).min(sheet_w - 252)
        } else {
            (sheet_w as f32 * 0.50).round() as i32
        }
    } else {
        0
    };
    let has_footer = matches!(state.spec.actions, ActionsPlacement::Footer);
    let footer_h = if has_footer { FOOTER_H } else { 0 };
    let min_top = if state.spec.centered { state.bar_offset + 16 } else { sheet_top(state.bar_offset, screen_h) };
    let body_h = body_height(state, screen_h - min_top - INPUT_H - footer_h - 22, preview_w);
    let body_span = if body_h == 0 { 0 } else { body_h + 2 };
    let (input_y, body_y) = match state.spec.input {
        InputEdge::Top => (0, INPUT_H + 1),
        InputEdge::Bottom => (body_span, 1),
    };
    let footer_y = INPUT_H + body_span;
    let sheet_h = footer_y + footer_h;
    let top = if state.spec.centered { min_top.max((screen_h - sheet_h) / 2) } else { min_top };
    let preview_left = state.spec.preview_left;
    let avail = (body_h - LIST_TOP_PAD - LIST_BOTTOM_PAD).max(0) as f32;
    if let Some(spec) = state.grid
        && !state.show_help && !state.prompt && !state.items.is_empty()
        // Passive feedback (e.g. Calculating…) belongs in the list, not a clickable tile.
        && !(state.items.len() == 1 && state.items.at(0).kind == crate::presentation::ItemKind::Hint)
        && (preview_w == 0 || !spec.list_on_preview)
    {
        let count = state.items.len();
        let columns = ((sheet_w - 24) / i32::from(spec.min_width)).max(1) as usize;
        let rows = ((avail / f32::from(spec.min_height)) as usize).max(1);
        let height = avail / rows as f32;
        let max_start = count.div_ceil(columns).saturating_sub(rows);
        let target = state.selected.min(count - 1) / columns;
        let old = state.viewport_y.unwrap_or_default();
        let start = if let Some(y) = pixels {
            (y / height).round() as usize
        } else {
            ((old / height).round() as usize).clamp((target + 1).saturating_sub(rows), target)
        }.min(max_start);
        let first = start * columns;
        let end = (first + columns * rows).min(count);
        return SheetLayout {
            top, input_y, body_y, body_h, has_footer, preview_left,
            grid: Some(TileGrid { spec, body_y, columns, width: (sheet_w - 24) as f32 / columns as f32, height, first, end }),
            sheet_w, sheet_h, preview_w: 0, surface_w: sheet_w + 2 * SHADOW_PAD_X,
            surface_h: sheet_h + SHADOW_PAD_TOP + SHADOW_PAD_BOTTOM,
            max_rows: rows * columns, visible_rows: end - first, first_full: first,
            scroll_y: start as f32 * height, scroll_limit: max_start as f32 * height,
            content_offset: 0., sticky_header: None, entries: Vec::new(), footer_y,
        };
    }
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
    SheetLayout {
        top, input_y, body_y, body_h, has_footer, preview_left,
        grid: None,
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
        let LogicalRect { x: px, y: py, w: pw, h: ph } = layout.preview_rect();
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
