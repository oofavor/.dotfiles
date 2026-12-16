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

        let row_step = 20.0_f32;
        let hdr_h = 18.0_f32;
        let sec_gap = 7.0_f32;
        let key_h = 17.5_f32;
        let group_h = |count: usize, is_first: bool| -> f32 {
            (if is_first { 0.0 } else { sec_gap }) + hdr_h + count as f32 * row_step
        };

        // Pack whole groups cleanly into 2 balanced columns when wide enough and not scrolled.
        let mut col_groups: Vec<Vec<usize>> = vec![Vec::new(); columns];
        let mut fits_grouped = columns == 2 && state.help_offset == 0;
        if fits_grouped {
            // Find the split point between groups that minimizes max(left_h, right_h)
            // while keeping every category intact and fitting cleanly inside `h`.
            let mut best_split: Option<usize> = None;
            let mut best_max = f32::MAX;
            for split in 1..=groups.len() {
                let lh: f32 = groups[..split]
                    .iter()
                    .enumerate()
                    .map(|(k, (_, it))| group_h(it.len(), k == 0))
                    .sum();
                let rh: f32 = groups[split..]
                    .iter()
                    .enumerate()
                    .map(|(k, (_, it))| group_h(it.len(), k == 0))
                    .sum();
                let mx = lh.max(rh);
                if mx <= h + 4.0 && mx < best_max {
                    best_max = mx;
                    best_split = Some(split);
                }
            }
            if let Some(split) = best_split {
                col_groups[0].extend(0..split);
                col_groups[1].extend(split..groups.len());
            } else {
                fits_grouped = false;
            }
        }

        let content_w = if has_scroll && !fits_grouped { w - 12.0 } else { w };
        let col_gap = if columns > 1 { 22.0 } else { 0.0 };
        let column_w = (content_w - col_gap * (columns - 1) as f32) / columns as f32;
        let key_col_w = if column_w >= 310.0 { 156.0 } else { 118.0 };

        if fits_grouped {
            let div_x = x + column_w + col_gap * 0.5;
            fill_rect(pm, scale, div_x, list_top + 2.0, 1.0, (h - 6.0).max(40.0), t.fg.alpha(0.07 * alpha));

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
                        12.0,
                        Weight::SEMIBOLD,
                        Style::Normal,
                        None,
                        t.dim.mix(t.fg, 0.36).alpha(alpha),
                        cx,
                        cy,
                        column_w - 8.0,
                        true,
                    );
                    cy += hdr_h;
                    for &(key, label) in items {
                        self.draw_keycap_combo(
                            pm,
                            scale,
                            cx,
                            cy,
                            key_col_w,
                            key_h,
                            key,
                            10.5,
                            alpha,
                            t,
                        );
                        let lx = cx + key_col_w + 8.0;
                        let avail = (cx + column_w - 6.0 - lx).max(40.0);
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
                            t.fg.alpha(0.88 * alpha),
                            lx,
                            cy + 1.5,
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
            fill_rect(pm, scale, div_x, list_top, 1.0, div_h, t.fg.alpha(0.07 * alpha));
        }

        for (i, &(_group, key, label)) in bindings[first..last].iter().enumerate() {
            let col = i / per_column;
            let row = i % per_column;
            let cx = x + 4.0 + col as f32 * (column_w + col_gap);
            let cy = list_top + row as f32 * fallback_step;

            self.draw_keycap_combo(pm, scale, cx, cy, key_col_w, 19.0, key, 10.5, alpha, t);
            let lx = cx + key_col_w + 8.0;
            let avail = (cx + column_w - 6.0 - lx).max(40.0);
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
                t.fg.alpha(0.88 * alpha),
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

    /// Renders compound shortcut strings like `"Ctrl+D / Ctrl+U"` or `"Alt+1 / Alt+2 / Alt+3"` as separate
    /// individual keycaps separated by subtle muted delimiters so every chord is unambiguous.
    #[allow(clippy::too_many_arguments)]
    fn draw_keycap_combo(
        &mut self,
        pm: &mut Pixmap,
        scale: f32,
        x: f32,
        y: f32,
        max_w: f32,
        key_h: f32,
        key: &str,
        font_size: f32,
        alpha: f32,
        t: &crate::config::Theme,
    ) {
        let mono = self.mono_code_family.clone();
        // Tokenize on " · " and " / " while keeping the delimiter between keycaps.
        let mut tokens: Vec<(&str, Option<&str>)> = Vec::new();
        for (dot_i, dot_part) in key.split(" · ").enumerate() {
            for (sl_i, part) in dot_part.split(" / ").enumerate() {
                let sep = if sl_i > 0 {
                    Some("/")
                } else if dot_i > 0 {
                    Some("·")
                } else {
                    None
                };
                tokens.push((part.trim(), sep));
            }
        }
        let fill = t.fg.alpha((if t.is_light { 0.075 } else { 0.088 }) * alpha);
        let border = t.fg.alpha((if t.is_light { 0.16 } else { 0.165 }) * alpha);
        let fg = t.text_strong.alpha(0.96 * alpha);
        let mut cur_x = x;
        let limit_x = x + max_w;
        for (part, sep) in tokens {
            if let Some(s) = sep {
                let sw = self.measure_text(scale, s, &mono, 10.0, Weight::NORMAL, None);
                if cur_x + sw + 4.0 > limit_x {
                    break;
                }
                self.draw_text(
                    pm,
                    scale,
                    s,
                    &mono,
                    10.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim.mix(t.fg, 0.20).alpha(0.85 * alpha),
                    cur_x + 2.0,
                    y + (key_h - 13.0) * 0.5,
                    sw + 2.0,
                    false,
                );
                cur_x += sw + 4.0;
            }
            let kw = (self.measure_text(scale, part, &mono, font_size, Weight::MEDIUM, None) + 8.0)
                .max(19.0);
            let draw_w = kw.min((limit_x - cur_x).max(16.0));
            if cur_x + 16.0 > limit_x {
                break;
            }
            self.draw_keycap_mono(pm, scale, cur_x, y, draw_w, key_h, 4.5, fill, border, part, font_size, fg);
            cur_x += draw_w;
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
        // Ramp popover opacity and backdrop scrim cleanly from 0.0 at t=0ms across the 145ms rise
        // while keeping settled rest frames (raw_alpha == 1.0) at crisp contrast.
        let alpha = raw_alpha;
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;

        // Dim BOTH the inactive search header and underlying result list smoothly from 0 -> 0.42,
        // leaving the popover's own footer crisp below `layout.footer_y` and background context legible.
        let scrim_a = if t.is_light {
            0.16 * raw_alpha
        } else {
            0.42 * raw_alpha
        };
        if scrim_a > 0.005 {
            let scrim = Rgba::new(0, 0, 0, 255).alpha(scrim_a);
            let scrim_h = (layout.footer_y as f32 - 1.0).max(0.0);
            if scrim_h > 0.0 {
                let sx0 = (ox + 1.0) * scale;
                let sy0 = (oy + 1.0) * scale;
                let sx1 = (ox + layout.sheet_w as f32 - 1.0) * scale;
                let sy1 = (oy + layout.footer_y as f32) * scale;
                let cr = ((super::layout::CORNER_RADIUS - 1.0) * scale)
                    .min((sx1 - sx0) * 0.5)
                    .min(sy1 - sy0)
                    .max(0.0);
                let k = 0.552_284_8 * cr;
                let mut pb = tiny_skia::PathBuilder::new();
                pb.move_to(sx0, sy1);
                pb.line_to(sx0, sy0 + cr);
                pb.cubic_to(sx0, sy0 + cr - k, sx0 + cr - k, sy0, sx0 + cr, sy0);
                pb.line_to(sx1 - cr, sy0);
                pb.cubic_to(sx1 - cr + k, sy0, sx1, sy0 + cr - k, sx1, sy0 + cr);
                pb.line_to(sx1, sy1);
                pb.close();
                if let Some(path) = pb.finish() {
                    let mut paint = tiny_skia::Paint::default();
                    paint.set_color(scrim.to_skia());
                    paint.anti_alias = true;
                    pm.fill_path(
                        &path,
                        &paint,
                        tiny_skia::FillRule::Winding,
                        tiny_skia::Transform::identity(),
                        None,
                    );
                }
            }
        }
        if alpha <= 0.01 {
            return;
        }

        let row_h = 31.0;
        let width = (layout.sheet_w as f32 - 28.0).min(340.0);
        let x = ox + layout.sheet_w as f32 - width - 14.0;
        let bottom = (SHADOW_PAD_TOP + layout.footer_y) as f32 - 12.0 + frame.panel_offset;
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

        let mut surface = t
            .panel_bg
            .mix(t.fg, if t.is_light { 0.015 } else { 0.07 });
        surface.a = (255.0 * alpha).round().clamp(0.0, 255.0) as u8;
        let shadow_a = raw_alpha;
        for (spread, s_alpha) in [(10.0, 0.055), (5.0, 0.105), (2.0, 0.18)] {
            fill_rounded_rect(
                pm,
                scale,
                x - spread,
                y + 3.0 - spread,
                width + spread * 2.0,
                height + spread * 2.0,
                10.0 + spread,
                Rgba::new(0, 0, 0, 255).alpha(s_alpha * shadow_a),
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
            t.fg.alpha(0.16 * alpha),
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
            let pw = self.measure_text(scale, &position, &font, 11.5, Weight::NORMAL, None);
            self.draw_text(
                pm,
                scale,
                &position,
                &font,
                11.5,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim.alpha(alpha),
                x + width - pw - 14.0,
                y + 8.5,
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
        let available_q = width - 48.0;
        let caret_x = if empty {
            self.draw_text(
                pm,
                scale,
                query,
                &font,
                13.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim.alpha(alpha),
                x + 37.0,
                filter_cy - 8.0,
                (available_q - 5.0).max(20.0),
                true,
            );
            x + 32.0
        } else {
            self.draw_input(
                pm,
                scale,
                query,
                query.len(),
                13.0,
                t.fg.alpha(alpha),
                x + 32.0,
                filter_cy - 8.0,
                available_q,
            )
        };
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
            let track_y = rows_top + 2.0;
            let track_h = (count as f32 * row_h + sep_extra - 4.0).max(24.0);
            let thumb_h = (track_h * (capacity as f32 / panel.len() as f32)).max(20.0);
            let max_off = (panel.len() - capacity) as f32;
            let frac = if max_off > 0.0 {
                first as f32 / max_off
            } else {
                0.0
            };
            let thumb_y = track_y + frac * (track_h - thumb_h);
            fill_rounded_rect(
                pm,
                scale,
                x + width - 6.0,
                track_y,
                2.5,
                track_h,
                1.25,
                t.fg.alpha(0.06 * alpha),
            );
            fill_rounded_rect(
                pm,
                scale,
                x + width - 6.0,
                thumb_y,
                2.5,
                thumb_h,
                1.25,
                t.fg.alpha(0.24 * alpha),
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
