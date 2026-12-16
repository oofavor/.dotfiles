use super::Renderer;
use super::layout::{
    HitMap, HitTarget, INPUT_H, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout,
};
use super::primitives::{draw_return_glyph, fill_rect, fill_rounded_rect, stroke_rounded_rect};
use crate::config::Rgba;
use crate::state::LauncherState;
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    /// Keyboard shortcuts overlay (`Ctrl+/`), sharing the main header search input.
    pub(super) fn draw_help_overlay(
        &mut self,
        pm: &mut Pixmap,
        hits: &mut HitMap,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let body_top = oy + (INPUT_H + 1) as f32;
        let body_h = (layout.footer_y - INPUT_H - 2) as f32;
        let alpha = frame.help_alpha.clamp(0.0, 1.0);
        let y_shift = frame.help_offset;

        let x = ox + 14.0;
        let y = body_top + 10.0 + y_shift;
        let w = (sw - 28.0).max(240.0);
        let h = (body_h - 18.0).max(120.0);
        hits.targets.push((
            LogicalRect {
                x: ox,
                y: body_top,
                w: sw,
                h: body_h,
            },
            HitTarget::HelpBody,
        ));

        let bindings = state.help_bindings();
        let (rows, columns) = layout.help_grid();
        let capacity = (columns * rows).max(1);
        let first = state.help_offset.min(bindings.len().saturating_sub(capacity));
        let last = (first + capacity).min(bindings.len());
        let has_scroll = bindings.len() > capacity;

        let list_top = y + 6.0;
        if bindings.is_empty() {
            self.draw_text(
                pm,
                scale,
                "No shortcuts match that filter. Try a key or action name.",
                &sans,
                13.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim.alpha(alpha),
                x + 4.0,
                list_top + 12.0,
                w - 12.0,
                true,
            );
            return;
        }

        let content_w = if has_scroll { w - 12.0 } else { w };
        let col_gap = if columns > 1 { 20.0 } else { 0.0 };
        let column_w = (content_w - col_gap * (columns - 1) as f32) / columns as f32;
        let per_column = (last - first).div_ceil(columns).max(1);
        let row_step = 26.0;

        // Subtle vertical column divider in 2-column layout
        if columns == 2 {
            let div_x = x + column_w + col_gap * 0.5;
            let div_h = (per_column as f32 * row_step - 6.0).min(h - 10.0);
            fill_rect(pm, scale, div_x, list_top, 1.0, div_h, t.fg.alpha(0.06 * alpha));
        }

        let key_col_w = if column_w >= 310.0 { 128.0 } else { 104.0 };
        let mut prev_group = "";
        for (i, &(group, key, label)) in bindings[first..last].iter().enumerate() {
            let col = i / per_column;
            let row = i % per_column;
            let cx = x + 4.0 + col as f32 * (column_w + col_gap);
            let cy = list_top + row as f32 * row_step;

            // Neutral, restrained keycap matching footer chrome.
            let kw = (self.measure_text(scale, key, &mono, 10.5, Weight::MEDIUM, None) + 12.0)
                .clamp(24.0, key_col_w);
            self.draw_keycap_mono(
                pm,
                scale,
                cx,
                cy,
                kw,
                19.0,
                4.5,
                t.fg.alpha((if t.is_light { 0.06 } else { 0.075 }) * alpha),
                t.fg.alpha((if t.is_light { 0.14 } else { 0.13 }) * alpha),
                key,
                10.5,
                t.fg.alpha(0.92 * alpha),
            );

            let lx = cx + key_col_w + 8.0;
            let show_group = group != prev_group && !group.is_empty();
            prev_group = group;
            let mut label_right = cx + column_w - 6.0;
            if show_group && column_w >= 280.0 {
                let gw = self.measure_text(scale, group, &sans, 10.5, Weight::MEDIUM, None);
                let gx = label_right - gw;
                if gx > lx + 78.0 {
                    self.draw_text(
                        pm,
                        scale,
                        group,
                        &sans,
                        10.5,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        t.dim.alpha(0.70 * alpha),
                        gx,
                        cy + 2.5,
                        gw + 2.0,
                        true,
                    );
                    label_right = gx - 10.0;
                }
            }

            let avail = (label_right - lx).max(40.0);
            let (elided, _) = self.elide_text(scale, label, &sans, 12.5, Weight::NORMAL, avail);
            self.draw_text(
                pm,
                scale,
                &elided,
                &sans,
                12.5,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.fg.alpha(0.92 * alpha),
                lx,
                cy + 1.5,
                avail,
                true,
            );
        }

        if has_scroll {
            let track_h = (h - 10.0).max(28.0);
            let thumb_h = (track_h * (capacity as f32 / bindings.len() as f32)).max(24.0);
            let max_off = (bindings.len() - capacity) as f32;
            let frac = if max_off > 0.0 {
                first as f32 / max_off
            } else {
                0.0
            };
            let thumb_y = list_top + frac * (track_h - thumb_h);
            fill_rounded_rect(
                pm,
                scale,
                x + w - 3.5,
                thumb_y,
                2.5,
                thumb_h,
                1.25,
                t.fg.alpha(0.20 * alpha),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_action_panel(
        &mut self,
        pm: &mut Pixmap,
        hits: &mut HitMap,
        panel: &crate::actions::ActionPanel,
        t: &crate::config::Theme,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) {
        let font = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let alpha = frame.panel_alpha.clamp(0.0, 1.0);
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;

        // Subtle backdrop scrim over the sheet body to separate the floating popover cleanly.
        let body_y = oy + (INPUT_H + 1) as f32;
        let body_h = (layout.footer_y - INPUT_H - 1) as f32;
        let scrim = Rgba::new(0, 0, 0, 255).alpha((if t.is_light { 0.09 } else { 0.30 }) * alpha);
        fill_rect(pm, scale, ox + 1.0, body_y, layout.sheet_w as f32 - 2.0, body_h, scrim);

        let row_h = 31.0;
        let width = (layout.sheet_w as f32 - 24.0).min(340.0);
        let x = ox + layout.sheet_w as f32 - width - 10.0;
        let bottom = (SHADOW_PAD_TOP + layout.footer_y) as f32 - 8.0 + frame.panel_offset;
        let capacity = layout.panel_capacity();
        let count = panel.len().clamp(1, capacity);
        let first = panel.viewport_start(capacity);
        let has_scroll = panel.len() > capacity;
        let height = 74.0 + count as f32 * row_h;
        let y = bottom - height;
        let surface = t
            .panel_bg
            .mix(t.fg, if t.is_light { 0.015 } else { 0.065 })
            .alpha(alpha);
        for (spread, s_alpha) in [(10.0, 0.05), (5.0, 0.095), (2.0, 0.16)] {
            fill_rounded_rect(
                pm,
                scale,
                x - spread,
                y + 3.0 - spread,
                width + spread * 2.0,
                height + spread * 2.0,
                10.0 + spread,
                Rgba::new(0, 0, 0, 255).alpha(s_alpha * alpha),
            );
        }
        fill_rounded_rect(pm, scale, x, y, width, height, 10.0, surface);
        stroke_rounded_rect(
            pm,
            scale,
            x + 0.5,
            y + 0.5,
            width - 1.0,
            height - 1.0,
            9.5,
            1.0,
            t.fg.alpha((if t.is_light { 0.14 } else { 0.14 }) * alpha),
        );
        hits.targets.push((
            LogicalRect {
                x,
                y,
                w: width,
                h: height,
            },
            HitTarget::PanelBody,
        ));

        let (title, _) = self.elide_text(scale, &panel.title, &font, 12.5, Weight::MEDIUM, width - 74.0);
        self.draw_text(
            pm,
            scale,
            &title,
            &font,
            12.5,
            Weight::MEDIUM,
            Style::Normal,
            None,
            t.dim.mix(t.fg, 0.30).alpha(alpha),
            x + 14.0,
            y + 9.0,
            width - 70.0,
            true,
        );
        if has_scroll {
            let position = format!("{} / {}", panel.selected + 1, panel.len());
            let pw = self.measure_text(scale, &position, &mono, 10.5, Weight::NORMAL, None);
            self.draw_text(
                pm,
                scale,
                &position,
                &mono,
                10.5,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim.alpha(alpha),
                x + width - pw - 14.0,
                y + 10.0,
                pw + 4.0,
                true,
            );
        }

        let row_right_pad = if has_scroll { 12.0 } else { 6.0 };
        let row_w = width - 6.0 - row_right_pad;
        let rows_top = y + 32.0;

        for i in first..first + count {
            let ry = rows_top + (i - first) as f32 * row_h;
            let Some(choice) = panel.choice(i) else {
                self.draw_text(
                    pm,
                    scale,
                    panel.empty_message(),
                    &font,
                    12.5,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim.alpha(alpha),
                    x + 14.0,
                    ry + 7.0,
                    width - 28.0,
                    true,
                );
                break;
            };
            let selected = panel.selected == i;
            let color = if choice.danger { t.bar_alert } else { t.fg };
            if selected {
                fill_rounded_rect(
                    pm,
                    scale,
                    x + 6.0,
                    ry,
                    row_w,
                    row_h,
                    6.0,
                    if choice.danger {
                        t.bar_alert.alpha(0.16 * alpha)
                    } else {
                        t.accent.alpha((if t.is_light { 0.11 } else { 0.14 }) * alpha)
                    },
                );
                fill_rounded_rect(
                    pm,
                    scale,
                    x + 7.5,
                    ry + 5.5,
                    2.0,
                    row_h - 11.0,
                    1.0,
                    if choice.danger {
                        t.bar_alert.alpha(alpha)
                    } else {
                        t.accent.alpha(alpha)
                    },
                );
            }
            self.draw_icon_centered(
                pm,
                scale,
                choice.icon,
                15.0,
                x + 23.0,
                ry + row_h * 0.5,
                if selected {
                    if choice.danger {
                        t.bar_alert.alpha(alpha)
                    } else {
                        t.accent.alpha(alpha)
                    }
                } else if choice.danger {
                    t.bar_alert.alpha(0.82 * alpha)
                } else {
                    t.dim.alpha(alpha)
                },
            );
            let confirm = selected && panel.confirming;
            let label = if confirm {
                format!("Confirm {}", choice.label)
            } else {
                choice.label.clone()
            };
            let kw = if !selected && !choice.shortcut.is_empty() {
                (self.measure_text(scale, choice.shortcut, &mono, 10.0, Weight::MEDIUM, None)
                    + 12.0)
                    .max(24.0)
            } else {
                0.0
            };
            let right_edge = x + 6.0 + row_w - 8.0;
            let right_reserve = if selected {
                26.0
            } else if kw > 0.0 {
                kw + 10.0
            } else {
                4.0
            };
            let available = (right_edge - right_reserve - (x + 40.0)).max(40.0);
            let (label, _) = self.elide_text(scale, &label, &font, 12.5, Weight::MEDIUM, available);
            self.draw_text(
                pm,
                scale,
                &label,
                &font,
                12.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                (if selected && !choice.danger {
                    t.text_strong
                } else {
                    color
                })
                .alpha(alpha),
                x + 40.0,
                ry + (row_h - 16.0) * 0.5,
                available,
                true,
            );
            if selected {
                draw_return_glyph(
                    pm,
                    scale,
                    right_edge - 8.0,
                    ry + row_h * 0.5,
                    if choice.danger {
                        t.bar_alert.alpha(alpha)
                    } else {
                        t.accent.alpha(alpha)
                    },
                );
            } else if kw > 0.0 {
                self.draw_keycap_mono(
                    pm,
                    scale,
                    right_edge - kw,
                    ry + (row_h - 18.0) * 0.5,
                    kw,
                    18.0,
                    4.0,
                    t.fg.alpha(0.06 * alpha),
                    t.fg.alpha(0.11 * alpha),
                    choice.shortcut,
                    10.0,
                    t.dim.alpha(alpha),
                );
            }
            hits.targets.push((
                LogicalRect {
                    x: x + 6.0,
                    y: ry,
                    w: row_w,
                    h: row_h,
                },
                HitTarget::PanelRow(i),
            ));
        }

        if has_scroll {
            let track_h = (count as f32 * row_h - 4.0).max(24.0);
            let thumb_h = (track_h * (capacity as f32 / panel.len() as f32)).max(20.0);
            let max_off = (panel.len() - capacity) as f32;
            let frac = if max_off > 0.0 {
                first as f32 / max_off
            } else {
                0.0
            };
            let thumb_y = rows_top + 2.0 + frac * (track_h - thumb_h);
            fill_rounded_rect(
                pm,
                scale,
                x + width - 6.0,
                thumb_y,
                2.5,
                thumb_h,
                1.25,
                t.fg.alpha(0.22 * alpha),
            );
        }

        fill_rect(
            pm,
            scale,
            x + 1.0,
            bottom - 38.0,
            width - 2.0,
            1.0,
            t.fg.alpha(0.10 * alpha),
        );
        self.draw_icon_centered(
            pm,
            scale,
            "chevron_right",
            17.0,
            x + 17.0,
            bottom - 19.0,
            t.accent.alpha(alpha),
        );
        let empty = panel.query.is_empty();
        let query = if empty && panel.editing_alias() {
            "Type alias or clear to remove…"
        } else if empty && panel.standalone {
            "Filter…"
        } else if empty {
            "Filter actions…"
        } else {
            panel.query.as_str()
        };
        let available = width - 48.0;
        let caret_x = self.draw_input(
            pm,
            scale,
            query,
            if empty { 0 } else { query.len() },
            12.5,
            (if empty { t.dim } else { t.fg }).alpha(alpha),
            x + 32.0,
            bottom - 26.5,
            available,
        );
        self.draw_caret(
            pm,
            scale,
            caret_x,
            bottom - 27.0,
            2.0,
            16.0,
            t.text_strong.alpha(frame.caret * alpha),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_keycap_mono(
        &mut self,
        pixmap: &mut Pixmap,
        scale: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Rgba,
        border: Rgba,
        label: &str,
        font_size: f32,
        fg: Rgba,
    ) {
        fill_rounded_rect(pixmap, scale, x, y, w, h, radius, fill);
        stroke_rounded_rect(
            pixmap,
            scale,
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            (radius - 0.5).max(0.5),
            1.0,
            border,
        );
        let fam = self.mono_code_family.clone();
        let tw = self.measure_text(scale, label, &fam, font_size, Weight::MEDIUM, None);
        let lh = (font_size * 1.25).round();
        self.draw_text(
            pixmap,
            scale,
            label,
            &fam,
            font_size,
            Weight::MEDIUM,
            Style::Normal,
            None,
            fg,
            x + (w - tw) * 0.5,
            y + (h - lh) * 0.5 + 0.5,
            tw + 2.0,
            false,
        );
    }
}
