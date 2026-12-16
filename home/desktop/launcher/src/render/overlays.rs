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
        let y = body_top + 8.0 + y_shift;
        let w = (sw - 28.0).max(240.0);
        let h = (body_h - 14.0).max(120.0);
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

        let list_top = y + 2.0;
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

        // Group consecutive shortcuts by section so every category gets an aligned heading
        // and never splits awkwardly across columns.
        let mut groups: Vec<(&'static str, Vec<(&'static str, &'static str)>)> = Vec::new();
        for &(group, key, label) in &bindings {
            if let Some(last_g) = groups.last_mut()
                && last_g.0 == group
            {
                last_g.1.push((key, label));
            } else {
                groups.push((group, vec![(key, label)]));
            }
        }

        let row_step = 19.0_f32;
        let hdr_h = 15.5_f32;
        let sec_gap = 6.5_f32;
        let key_h = 16.5_f32;
        let group_h = |count: usize, is_first: bool| -> f32 {
            (if is_first { 0.0 } else { sec_gap }) + hdr_h + count as f32 * row_step
        };

        // Pack whole groups cleanly into 2 balanced columns when wide enough and not scrolled.
        let mut col_groups: Vec<Vec<usize>> = vec![Vec::new(); columns];
        let mut fits_grouped = columns == 2 && state.help_offset == 0;
        if fits_grouped {
            let mut left_h = 0.0_f32;
            let mut right_h = 0.0_f32;
            let mut on_right = false;
            for (gi, (_, items)) in groups.iter().enumerate() {
                let gh_left = group_h(items.len(), col_groups[0].is_empty());
                let gh_right = group_h(items.len(), col_groups[1].is_empty());
                if !on_right && left_h + gh_left <= h + 2.0 {
                    let next_total_left = left_h + gh_left;
                    let remaining_h: f32 = groups[gi..]
                        .iter()
                        .enumerate()
                        .map(|(k, (_, it))| group_h(it.len(), k == 0))
                        .sum();
                    if !col_groups[0].is_empty() && next_total_left > remaining_h + 40.0 {
                        on_right = true;
                    }
                }
                if !on_right && left_h + gh_left <= h + 2.0 {
                    col_groups[0].push(gi);
                    left_h += gh_left;
                } else if right_h + gh_right <= h + 2.0 {
                    on_right = true;
                    col_groups[1].push(gi);
                    right_h += gh_right;
                } else {
                    fits_grouped = false;
                    break;
                }
            }
        }

        let content_w = if has_scroll && !fits_grouped { w - 12.0 } else { w };
        let col_gap = if columns > 1 { 22.0 } else { 0.0 };
        let column_w = (content_w - col_gap * (columns - 1) as f32) / columns as f32;
        let key_col_w = if column_w >= 310.0 { 126.0 } else { 102.0 };

        if fits_grouped {
            let div_x = x + column_w + col_gap * 0.5;
            fill_rect(pm, scale, div_x, list_top + 2.0, 1.0, (h - 6.0).max(40.0), t.fg.alpha(0.06 * alpha));

            for (col_idx, grp_indices) in col_groups.iter().enumerate() {
                let cx = x + 4.0 + col_idx as f32 * (column_w + col_gap);
                let mut cy = list_top;
                for (local_i, &gi) in grp_indices.iter().enumerate() {
                    if local_i > 0 {
                        cy += sec_gap;
                    }
                    let (group_name, ref items) = groups[gi];
                    self.draw_text(
                        pm,
                        scale,
                        group_name,
                        &sans,
                        10.5,
                        Weight::SEMIBOLD,
                        Style::Normal,
                        None,
                        t.dim.mix(t.fg, 0.20).alpha(0.88 * alpha),
                        cx,
                        cy,
                        column_w - 8.0,
                        true,
                    );
                    cy += hdr_h;
                    for &(key, label) in items {
                        let kw = (self.measure_text(scale, key, &mono, 9.8, Weight::MEDIUM, None) + 10.0)
                            .clamp(20.0, key_col_w);
                        self.draw_keycap_mono(
                            pm,
                            scale,
                            cx,
                            cy,
                            kw,
                            key_h,
                            4.0,
                            t.fg.alpha((if t.is_light { 0.06 } else { 0.075 }) * alpha),
                            t.fg.alpha((if t.is_light { 0.14 } else { 0.13 }) * alpha),
                            key,
                            9.8,
                            t.fg.alpha(0.92 * alpha),
                        );
                        let lx = cx + key_col_w + 8.0;
                        let avail = (cx + column_w - 6.0 - lx).max(40.0);
                        let (elided, _) = self.elide_text(scale, label, &sans, 11.8, Weight::NORMAL, avail);
                        self.draw_text(
                            pm,
                            scale,
                            &elided,
                            &sans,
                            11.8,
                            Weight::NORMAL,
                            Style::Normal,
                            None,
                            t.fg.alpha(0.90 * alpha),
                            lx,
                            cy + 0.5,
                            avail,
                            true,
                        );
                        cy += row_step;
                    }
                }
            }
            return;
        }

        // Paginated fallback (narrow width or scrolled list)
        let per_column = (last - first).div_ceil(columns).max(1);
        let fallback_step = 24.0;
        if columns == 2 {
            let div_x = x + column_w + col_gap * 0.5;
            let div_h = (per_column as f32 * fallback_step - 6.0).min(h - 10.0);
            fill_rect(pm, scale, div_x, list_top, 1.0, div_h, t.fg.alpha(0.06 * alpha));
        }

        for (i, &(_group, key, label)) in bindings[first..last].iter().enumerate() {
            let col = i / per_column;
            let row = i % per_column;
            let cx = x + 4.0 + col as f32 * (column_w + col_gap);
            let cy = list_top + row as f32 * fallback_step;

            let kw = (self.measure_text(scale, key, &mono, 10.0, Weight::MEDIUM, None) + 11.0)
                .clamp(22.0, key_col_w);
            self.draw_keycap_mono(
                pm,
                scale,
                cx,
                cy,
                kw,
                18.0,
                4.5,
                t.fg.alpha((if t.is_light { 0.06 } else { 0.075 }) * alpha),
                t.fg.alpha((if t.is_light { 0.14 } else { 0.13 }) * alpha),
                key,
                10.0,
                t.fg.alpha(0.92 * alpha),
            );
            let lx = cx + key_col_w + 8.0;
            let avail = (cx + column_w - 6.0 - lx).max(40.0);
            let (elided, _) = self.elide_text(scale, label, &sans, 12.0, Weight::NORMAL, avail);
            self.draw_text(
                pm,
                scale,
                &elided,
                &sans,
                12.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.fg.alpha(0.90 * alpha),
                lx,
                cy + 1.0,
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
        let raw_alpha = frame.panel_alpha.clamp(0.0, 1.0);
        let alpha = 0.68 + 0.32 * raw_alpha;
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;

        // Subtle backdrop scrim over the sheet body to separate the floating popover cleanly.
        let body_y = oy + (INPUT_H + 1) as f32;
        let body_h = (layout.footer_y - INPUT_H - 1) as f32;
        let scrim = Rgba::new(0, 0, 0, 255).alpha((if t.is_light { 0.09 } else { 0.30 }) * raw_alpha);
        fill_rect(pm, scale, ox + 1.0, body_y, layout.sheet_w as f32 - 2.0, body_h, scrim);

        let row_h = 31.0;
        let width = (layout.sheet_w as f32 - 24.0).min(340.0);
        let x = ox + layout.sheet_w as f32 - width - 10.0;
        let bottom = (SHADOW_PAD_TOP + layout.footer_y) as f32 - 8.0 + frame.panel_offset;
        let capacity = layout.panel_capacity();
        let count = panel.len().clamp(1, capacity);
        let first = panel.viewport_start(capacity);
        let has_scroll = panel.len() > capacity;

        // Detect first visible launcher-management action (Pin/Hide/Alias) after item operations
        // so we can place a clean hairline divider between primary actions and meta controls.
        let mut sep_before: Option<usize> = None;
        if panel.query.is_empty() && !panel.standalone {
            let mut saw_primary = false;
            for i in first..first + count {
                if let Some(c) = panel.choice(i) {
                    if c.is_launcher_meta() {
                        if saw_primary {
                            sep_before = Some(i);
                        }
                        break;
                    } else {
                        saw_primary = true;
                    }
                }
            }
        }
        let sep_extra = if sep_before.is_some() { 9.0 } else { 0.0 };
        let height = 74.0 + count as f32 * row_h + sep_extra;
        let y = bottom - height;

        // Keep the floating surface 100% opaque immediately so background text never bleeds through.
        let mut surface = t
            .panel_bg
            .mix(t.fg, if t.is_light { 0.015 } else { 0.065 });
        surface.a = 255;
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
            t.fg.alpha(0.14 * alpha),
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

        // Header: item title on left, position count on right.
        let (title, _) = self.elide_text(scale, &panel.title, &font, 12.0, Weight::MEDIUM, width - 74.0);
        self.draw_text(
            pm,
            scale,
            &title,
            &font,
            12.0,
            Weight::MEDIUM,
            Style::Normal,
            None,
            t.dim.mix(t.fg, 0.30).alpha(alpha),
            x + 14.0,
            y + 8.0,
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
                y + 9.0,
                pw + 4.0,
                true,
            );
        }

        // Top filter input immediately below title, matching the launcher's top-down search model
        // so the active caret and first matched action sit right next to each other.
        let filter_cy = y + 45.0;
        self.draw_icon_centered(
            pm,
            scale,
            "search",
            15.0,
            x + 18.0,
            filter_cy,
            t.dim.alpha(alpha),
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
        let available_q = width - 46.0;
        let caret_x = self.draw_input(
            pm,
            scale,
            query,
            if empty { 0 } else { query.len() },
            13.0,
            (if empty { t.dim } else { t.fg }).alpha(alpha),
            x + 32.0,
            filter_cy - 8.0,
            available_q,
        );
        self.draw_caret(
            pm,
            scale,
            caret_x,
            filter_cy - 8.0,
            2.0,
            16.0,
            t.text_strong.alpha(frame.caret * alpha),
        );
        fill_rect(
            pm,
            scale,
            x + 1.0,
            y + 62.0,
            width - 2.0,
            1.0,
            t.fg.alpha(0.09 * alpha),
        );

        let row_right_pad = if has_scroll { 12.0 } else { 6.0 };
        let row_w = width - 6.0 - row_right_pad;
        let rows_top = y + 68.0;
        let mut ry = rows_top;

        for i in first..first + count {
            if sep_before == Some(i) {
                fill_rect(
                    pm,
                    scale,
                    x + 12.0,
                    ry + 4.0,
                    row_w - 12.0,
                    1.0,
                    t.fg.alpha(0.08 * alpha),
                );
                ry += 9.0;
            }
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
            ry += row_h;
        }

        if has_scroll {
            let track_h = (count as f32 * row_h + sep_extra - 4.0).max(24.0);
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
