use super::*;
use crate::motion::Frame;
use crate::presentation::LauncherView;
use crate::presentation::{ACTIONS, ItemKind, LIGHT, MEDIA, PanelView, VOLUME, row_metadata};

// The platform may supply real shaping or deterministic metrics, without a canvas.
pub trait Metrics {
    fn label(&mut self, text: &str, primary: bool) -> f32;
    fn key(&mut self, text: &str) -> f32;
    fn metadata(&mut self, text: &str, max: f32) -> (String, f32);
}
pub struct Button<'a> {
    pub label: &'a str,
    pub key: &'a str,
    pub target: HitTarget,
    pub rect: LogicalRect,
    pub width: f32,
    pub cap: f32,
    pub primary: bool,
    pub shorten: bool,
    pub compact: bool,
    pub text_pad: f32,
    pub cap_pad: f32,
    pub utility: bool,
}
pub struct Footer<'a> {
    pub buttons: Vec<Button<'a>>,
    pub left: f32,
    pub right: f32,
}
pub fn footer<'a>(
    state: &'a LauncherView,
    layout: &SheetLayout,
    metrics: &mut impl Metrics,
) -> Footer<'a> {
    if !layout.has_footer {
        return Footer { buttons: Vec::new(), left: 0., right: 0. };
    }
    let mut out = Vec::with_capacity(4);
    let narrow = layout.sheet_w < 480;
    let y = (SHADOW_PAD_TOP + layout.footer_y) as f32;
    let h = FOOTER_H as f32;
    let mut left = SHADOW_PAD_X as f32 + 12.;
    let edge = (SHADOW_PAD_X + layout.sheet_w) as f32 - 12.;
    let mut right = edge;
    let armed = !state.armed.is_empty();
    let prompt = state.pending_network.is_some();
    let panel = state.panel.as_ref();
    let normal = !armed && !prompt && !state.sheet.show_help && panel.is_none();

    let mut utility = |label: &'static str, key: &'static str, min: f32, target| {
        let width = metrics.label(label, false);
        let cap = (metrics.key(key) + 10.).max(min);
        let item_w = width + 6. + cap;
        out.push(Button {
            label,
            key,
            target,
            rect: LogicalRect {
                x: left - 4.,
                y,
                w: item_w + 8.,
                h,
            },
            width,
            cap,
            primary: false,
            shorten: false,
            compact: false,
            text_pad: 4.,
            cap_pad: 10.,
            utility: true,
        });
        left += item_w + 14.;
    };
    if !state.sheet.show_help && panel.is_none() && layout.sheet_w >= 440 {
        utility("Help", "Ctrl+/", 40., HitTarget::ToggleHelp);
    }
    if normal
        && !state.sheet.dashboard
        && layout.sheet_w >= MIN_PREVIEW_WIDTH
        && state.can_preview
        && (layout.preview_w > 0 || state.auto_preview_mode || state.sheet.mode == Mode::Calc
            || state.sheet.items.get(state.sheet.selected).is_some_and(|row| row.file_path().is_some()))
    {
        utility(
            if layout.preview_w > 0 {
                "Hide preview"
            } else {
                "Show preview"
            },
            "Alt+P",
            38.,
            HitTarget::TogglePreview,
        );
    }
    let primary = &state.primary_action_label;
    let primary_display: &str = primary.as_str();
    let mut buttons = Vec::with_capacity(2);
    if state.sheet.show_help {
        buttons.push(("Close", "Esc", HitTarget::ToggleHelp));
    } else if let Some(menu) = panel {
        if menu.len() > 0 {
            buttons.push((
                if menu.confirming { "Confirm" } else { "Run" },
                "↵",
                HitTarget::PanelRow(menu.selected),
            ));
        }
        if menu.confirming {
            buttons.push(("Cancel", "Esc", HitTarget::PanelBack));
        } else if menu.has_parent() {
            buttons.push(("Back", "Esc", HitTarget::PanelBack));
        } else {
            buttons.push(("Close", "Esc", HitTarget::TogglePanel));
        }
    } else {
        if state.armed == "Delete" {
            buttons.push(("Confirm delete", "↵", HitTarget::ConfirmDelete));
        } else if !primary_display.is_empty() {
            buttons.push((primary_display, "↵", HitTarget::ActivateSelected));
        }
        if armed {
            buttons.push(("Disarm", "Esc", HitTarget::Back));
        } else if prompt {
            buttons.push(("Cancel", "Esc", HitTarget::Back));
        } else if state.has_actions {
            buttons.push(("Actions", ACTIONS, HitTarget::TogglePanel));
        } else if primary.is_empty() && state.can_step_back {
            buttons.push(("Back", "Ctrl+H", HitTarget::Back));
        }
    }

    // Keep both actions clickable on narrow sheets. Drop shortcut caps
    // before shortening a long primary label; never drop Cancel or Actions.
    let btn_pad = if narrow { 16. } else { 22. };
    let cap_pad = if narrow { 8. } else { 14. };
    let text_pad = if narrow { 4. } else { 8. };
    let available = right - left - 4.;
    let mut fitted = Vec::with_capacity(2);
    let mut total = 0.;
    for (label, key, target) in buttons {
        let is_primary = matches!(target, HitTarget::ActivateSelected | HitTarget::PanelRow(_));
        let wgt = is_primary;
        let width = metrics.label(label, wgt);
        let cap = (metrics.key(key) + 10.).max(20.);
        total += width + cap + btn_pad;
        fitted.push((label, key, target, width, cap, wgt));
    }
    if !fitted.is_empty() {
        let compact = total > available;
        if compact {
            total = fitted.iter().map(|(_, _, _, w, _, _)| w + 16.).sum();
        }
        right -= total.min(available);
        let mut x = right;
        for (index, (label, key, target, mut width, cap, wgt)) in fitted.into_iter().enumerate() {
            let shorten = index == 0 && total > available;
            if shorten {
                width -= total - available;
            }
            let button_w = width + if compact { 16. } else { cap + btn_pad };
            let rect = LogicalRect {
                x,
                y,
                w: button_w,
                h,
            };
            out.push(Button {
                label,
                key,
                target,
                rect,
                width,
                cap,
                primary: wgt,
                shorten,
                compact,
                text_pad,
                cap_pad,
                utility: false,
            });
            x += button_w;
        }
        right -= if narrow { 4. } else { 8. };
    }

    Footer {
        buttons: out,
        left,
        right,
    }
}
pub struct PanelRowGeometry {
    pub index: usize,
    pub y: f32,
    pub separator_y: Option<f32>,
}

pub struct PanelGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub first: usize,
    pub row_h: f32,
    pub row_w: f32,
    pub rows_top: f32,
    pub rows: Vec<PanelRowGeometry>,
    pub capacity: usize,
    pub has_scroll: bool,
}
pub fn panel_geometry(panel: &PanelView, layout: &SheetLayout) -> PanelGeometry {
    let ox = SHADOW_PAD_X as f32;
    let row_h = 31.0;
    let width = (layout.sheet_w as f32 - 28.0).min(340.0);
    let x = ox + layout.sheet_w as f32 - width - 14.0;
    let bottom = (SHADOW_PAD_TOP + layout.footer_y) as f32 - 12.0;
    let capacity = layout.panel_capacity();
    let count = panel.len().clamp(1, capacity);
    let first = panel.viewport_start(capacity);
    let has_scroll = panel.len() > capacity;

    // A scrollable viewport has a fixed pitch. Group lines use the existing
    // gap rather than changing the menu height as they enter or leave view.
    let grouped = panel.query.is_empty() && !panel.standalone;
    let mut rows = Vec::with_capacity(count);
    let mut offset = 0.;
    for index in first..first + count {
        let separator = grouped && index > first && panel.choice(index - 1)
            .zip(panel.choice(index)).is_some_and(|(a, b)| a.group != b.group);
        let gap = if has_scroll && index > first { 1. } else if separator { 3. } else { 0. };
        let separator_y = separator.then_some(offset + (gap - 1.) * 0.5);
        offset += gap;
        rows.push(PanelRowGeometry { index, y: offset, separator_y });
        offset += row_h;
    }
    let height = 74.0 + offset;
    let y = bottom - height;

    let row_right_pad = if has_scroll { 12.0 } else { 6.0 };
    let row_w = width - 6.0 - row_right_pad;
    let rows_top = y + 68.0;
    PanelGeometry {
        x,
        y,
        width,
        height,
        first,
        row_h,
        row_w,
        rows_top,
        rows,
        capacity,
        has_scroll,
    }
}
pub struct DashboardGrid {
    pub rows: [LogicalRect; 11],
    pub bar: (f32, f32),
}
impl DashboardGrid {
    pub fn new(layout: &SheetLayout) -> Self {
        let x = SHADOW_PAD_X as f32 + 12.;
        let y = (SHADOW_PAD_TOP + INPUT_H) as f32;
        let w = layout.sheet_w as f32 - 24.;
        let narrow = layout.sheet_w < 590;
        let k = (layout.sheet_h - INPUT_H - FOOTER_H) as f32 / 390.;
        let col = (w - 12.) / 3.;
        let inner_right = x + w - 12.;
        let quick_y = y + 264. * k;
        let quick_h = if narrow { 52. * k } else { 40. * k };
        let media_y = quick_y + quick_h + (if narrow { 12. } else { 14. }) * k;
        let media_h = (if narrow { 40. } else { 42. }) * k;
        let rows = std::array::from_fn(|i| match i {
            0..=2 => LogicalRect {
                x: x + i as f32 * (col + 6.),
                y: y + 60. * k,
                w: col,
                h: 60. * k,
            },
            VOLUME | LIGHT => LogicalRect {
                x,
                y: y + 158. * k + (i - VOLUME) as f32 * (36. * k),
                w,
                h: 36. * k,
            },
            5..=7 => LogicalRect {
                x: x + (i - 5) as f32 * (col + 6.),
                y: quick_y,
                w: col,
                h: quick_h,
            },
            _ => LogicalRect {
                x: inner_right - 104. + 16. + (i - MEDIA) as f32 * 36. - 16.,
                y: media_y + media_h * 0.5 - 14.,
                w: 32.,
                h: 28.,
            },
        });
        Self {
            rows,
            bar: (x + if narrow { 112. } else { w * 0.48 }, inner_right - 46.),
        }
    }
}

impl SheetLayout {
    #[cfg(any(test, feature = "render-test"))]
    pub fn hit_map(&self, s: &LauncherView, f: &Frame, metrics: &mut impl Metrics) -> HitMap {
        self.interactions(s, f, metrics).0
    }

    /// Compute the ordered map and keep the measured buttons for the painter.
    pub fn interactions<'a>(
        &self,
        s: &'a LauncherView,
        f: &Frame,
        metrics: &mut impl Metrics,
    ) -> (HitMap, Footer<'a>) {
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = self.sheet_w as f32;
        let mut hits = HitMap {
            revision: s.revision,
            sheet_rect: Some(LogicalRect {
                x: ox,
                y: oy,
                w: sw,
                h: self.sheet_h as f32,
            }),
            ..Default::default()
        };
        let cy = oy + self.input_y as f32 + INPUT_H as f32 * 0.5;
        if s.sheet.show_help || s.can_step_back {
            hits.targets.push((
                LogicalRect {
                    x: ox + 14.,
                    y: cy - 15.,
                    w: 30.,
                    h: 30.,
                },
                if s.sheet.show_help {
                    HitTarget::ToggleHelp
                } else {
                    HitTarget::Back
                },
            ));
        }
        if s.sheet.show_help {
            hits.targets.push((
                LogicalRect {
                    x: ox,
                    y: oy + (INPUT_H + 1) as f32,
                    w: sw,
                    h: (self.footer_y - INPUT_H - 2) as f32,
                },
                HitTarget::HelpBody,
            ));
        } else {
            let (actions, trailing) = self.input_controls(s.has_actions);
            if let Some(rect) = actions {
                hits.targets.push((rect, HitTarget::TogglePanel));
            }
            if s.pending_network.is_some() {
                hits.targets.push((trailing, HitTarget::TogglePasswordVis));
            } else if !s.input.is_empty() && s.action_notice.is_none() {
                hits.targets.push((trailing, HitTarget::ClearInput));
            }
            if s.sheet.dashboard {
                let grid = DashboardGrid::new(self);
                for (i, &r) in grid.rows.iter().take(s.sheet.items.len()).enumerate() {
                    hits.targets.push((r, HitTarget::Row(i)));
                    if matches!(i, VOLUME | LIGHT)
                        && let Some((kind, _)) = s.dashboard_level(i)
                    {
                        let (x, end) = grid.bar;
                        let w = end - x;
                        hits.targets.push((
                            LogicalRect {
                                x: x - 8.,
                                w: w + 16.,
                                ..r
                            },
                            HitTarget::LevelBar { row: i, kind, x, w },
                        ));
                    }
                }
            } else if s.pending_network.is_none() && (self.grid.is_some() || !self.entries.is_empty()) {
                self.list_targets(s, f, metrics, &mut hits);
            }
        }
        let footer = footer(s, self, metrics);
        hits.targets
            .extend(footer.buttons.iter().map(|b| (b.rect, b.target.clone())));
        if let Some(panel) = s.panel.as_ref() {
            let p = panel_geometry(panel, self);
            hits.targets.push((
                LogicalRect {
                    x: p.x,
                    y: p.y,
                    w: p.width,
                    h: p.height,
                },
                HitTarget::PanelBody,
            ));
            for row in &p.rows {
                if panel.choice(row.index).is_some() {
                    hits.targets.push((
                        LogicalRect {
                            x: p.x + 6.,
                            y: p.rows_top + row.y,
                            w: p.row_w,
                            h: p.row_h,
                        },
                        HitTarget::PanelRow(row.index),
                    ));
                }
            }
        }
        (hits, footer)
    }

    fn list_targets(&self, s: &LauncherView, f: &Frame, m: &mut impl Metrics, hits: &mut HitMap) {
        let x = self.list_x() as f32 + 8.;
        let w = self.list_w() as f32 - 22.;
        let h = s.sheet.active_row_height as f32;
        let start = (SHADOW_PAD_TOP + self.body_y + LIST_TOP_PAD) as f32;
        let top = start + self.sticky_header.map_or(0., |(_, h)| h);
        let bottom = (SHADOW_PAD_TOP + self.body_y + self.body_h - LIST_BOTTOM_PAD) as f32;
        hits.list_rect = Some(LogicalRect {
            x,
            y: start,
            w: w + 6.,
            h: bottom - start,
        });
        if let Some(grid) = self.grid {
            hits.grid_label = Some(grid.spec.label);
            hits.targets.extend(grid.cells()
                .filter(|(i, _)| s.sheet.items.at(*i).kind != ItemKind::Hint)
                .map(|(i, rect)| (rect, HitTarget::Row(i))));
            return;
        }
        let mut y = start + self.content_offset;
        for entry in &self.entries {
            let i = match *entry {
                DisplayEntry::Header { is_first, .. } => {
                    y += if is_first {
                        FIRST_HEADER_H
                    } else {
                        SUB_HEADER_H
                    } as f32;
                    continue;
                }
                DisplayEntry::Row(i) => i,
            };
            let Some(item) = s.sheet.items.get(i) else {
                continue;
            };
            let mut r = LogicalRect { x, y, w, h };
            y += h;
            if self.scroll_limit > 0. {
                r.y = r.y.max(top);
                r.h = (y.min(bottom) - r.y).max(0.);
            }
            if item.kind != ItemKind::Hint {
                hits.targets.push((r, HitTarget::Row(i)));
            }
            if item.adjustable()
                && !(s.panel.is_none() && i == s.sheet.selected && !s.armed.is_empty())
                && let Some((kind, _, _)) = item.level_bar()
            {
                let lx = self.list_x() as f32 + f.offset + 55.;
                let mut rx = x + w - 10. + f.offset;
                let (label, rw) = m.metadata(
                    row_metadata(s, &item, s.sheet.items.uniform(), false),
                    (rx - lx).max(0.) * 0.32,
                );
                if !label.is_empty() {
                    rx -= rw;
                    rx -= 12.;
                }
                if rx - lx > 150. {
                    let x = rx - 88.;
                    hits.targets.push((
                        LogicalRect {
                            x: x - 6.,
                            w: 100.,
                            ..r
                        },
                        HitTarget::LevelBar {
                            row: i,
                            kind,
                            x,
                            w: 88.,
                        },
                    ));
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}
impl DashboardGrid {
    // Tile bands, two full-width sliders, quick settings and optional media.
    // Entering a wider band from a slider lands on its middle column.
    const BANDS: [usize; 6] = [0, VOLUME, LIGHT, LIGHT + 1, MEDIA, MEDIA + 3];
    pub fn neighbor(index: usize, count: usize, dir: Direction) -> usize {
        let bands = Self::BANDS;
        let Some(row) = bands.windows(2).position(|w| index >= w[0] && index < w[1]) else {
            return 0;
        };
        let first = bands[row];
        let width = bands[row + 1] - first;
        let col = index - first;
        let next = match dir {
            Direction::Left => first + (col + width - 1) % width,
            Direction::Right => first + (col + 1) % width,
            Direction::Up | Direction::Down => {
                let other = if matches!(dir, Direction::Up) {
                    row.saturating_sub(1)
                } else {
                    (row + 1).min(bands.len() - 2)
                };
                let start = bands[other];
                let columns = bands[other + 1] - start;
                start
                    + if width == 1 {
                        columns / 2
                    } else {
                        col.min(columns - 1)
                    }
            }
        };
        if next < count {
            next
        } else {
            index.min(count.saturating_sub(1))
        }
    }
}
