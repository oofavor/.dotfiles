use super::Renderer;
use super::layout::{
    DisplayEntry, FIRST_HEADER_H, FOOTER_FADE, LIST_BOTTOM_PAD, LIST_TOP_PAD,
    SHADOW_PAD_TOP, SUB_HEADER_H, SheetLayout,
};
use super::primitives::{
    blit_image_fit, draw_preview_image, draw_icon_tile, draw_wifi_signal_arcs, fill_circle, fill_rounded_rect,
    stroke_rounded_rect,
};
use crate::config::Rgba;
use crate::presentation::{ControlMark, ItemKind, RowView, LauncherView, Mode};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    pub(super) fn draw_body(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherView,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) {
        let ox = layout.list_x() as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let t = state.theme;
        let armed = !state.armed.is_empty();
        let sans = self.sans_family.clone();

        // ── 2. Body Area (List Pane + Optional Telescope Split Preview) ──
        let mut y = oy + layout.body_y as f32;
        let list_w = layout.list_w() as f32;

        if state.sheet.show_help {
            self.draw_help_overlay(pixmap, state, layout, scale, frame);
        } else if state.pending_network.is_some() {
            if state.sheet.wifi_error {
                let info_h = 48.0;
                self.draw_text(
                    pixmap,
                    scale,
                    "Password required — enter the Wi-Fi passphrase above.",
                    &sans,
                    13.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.bar_alert,
                    ox + 52.0,
                    y + (info_h - 16.0) * 0.5,
                    sw - 70.0,
                    true,
                );
            }
        } else if let Some(grid) = layout.grid {
            let font = self.emoji_family.clone();
            let alpha = frame.content_alpha.clamp(0., 1.);
            for (i, rect) in grid.cells() {
                let selected = state.sheet.selected == i;
                let labeled = grid.spec.content == crate::experience::TileContent::IconLabel;
                let fill = if selected { t.accent.alpha(0.30 * alpha) }
                    else { t.fg.alpha(if state.hovered_row == Some(i) { 0.12 * alpha } else { 0.045 * alpha }) };
                if !labeled || selected || state.hovered_row == Some(i) {
                    fill_rounded_rect(pixmap, scale, rect.x + 3., rect.y + 3., rect.w - 6., rect.h - 6., 10., fill);
                }
                if selected && labeled {
                    stroke_rounded_rect(pixmap, scale, rect.x + 3.5, rect.y + 3.5, rect.w - 7., rect.h - 7.,
                        9.5, 1., t.accent.alpha(0.85 * alpha));
                } else if selected {
                    fill_rounded_rect(pixmap, scale, rect.x + rect.w * 0.32, rect.y + rect.h - 6., rect.w * 0.36, 2., 1., t.accent.alpha(alpha));
                }
                let item = state.sheet.items.at(i);
                if labeled {
                    let cx = rect.x + rect.w * 0.5;
                    let cy = rect.y + rect.h * 0.5 - 18.;
                    if let Some(img) = state.icon(item.app_icon) {
                        blit_image_fit(pixmap, scale, &img, cx - 16., cy - 16., 32., 32.);
                    } else {
                        let ink = if item.confirm { t.bar_alert } else { t.accent };
                        self.draw_icon_centered(pixmap, scale, item.fallback_icon(), 26., cx, cy, ink.alpha(alpha));
                    }
                    self.draw_wrapped_lines(pixmap, scale, &item.display_title(), &sans, 12.5,
                        t.fg.alpha(alpha), rect.x + 9., cy + 19., rect.w - 18., 2, true);
                    continue;
                }
                let emoji = item.emoji;
                let width = self.measure_text(scale, emoji, &font, 23., Weight::NORMAL, None).min(rect.w - 8.);
                self.draw_text(pixmap, scale, emoji, &font, 23., Weight::NORMAL, Style::Normal, None,
                    t.fg.alpha(alpha), rect.x + (rect.w - width) / 2., rect.y + (rect.h - 29.) / 2., width + 2., false);
            }
        } else if !layout.entries.is_empty() {
            y += LIST_TOP_PAD as f32;
            let body_start_y = y;
            let row_h = state.sheet.active_row_height as f32;
            let is_answer = state.calculator_answer;
            let uniform_kind = state.sheet.items.uniform();
            let has_scroll = layout.scroll_limit > 0.;
            let bottom = oy + (layout.body_y + layout.body_h - LIST_BOTTOM_PAD) as f32;
            let list_h = bottom - body_start_y;
            // Rows draw directly into the sheet. Save just the edge strips so the
            // clip and fade include icons, text and pills without tinting the glass.
            let stride = pixmap.width() as usize * 4;
            let row_top = body_start_y + layout.sticky_header.map_or(0., |(_, h)| h);
            let top_px = (row_top * scale).round() as usize;
            let end_px = (bottom * scale).round() as usize;
            let fade_px = if layout.scroll_y < layout.scroll_limit {
                (FOOTER_FADE.min(list_h) * scale).round() as usize
            } else { 0 };
            let fade_start = end_px.saturating_sub(fade_px);
            let saved = has_scroll.then(|| (
                pixmap.data()[..top_px * stride].to_vec(),
                pixmap.data()[fade_start * stride..].to_vec(),
            ));
            y += layout.content_offset;
            let content_a = frame.content_alpha.clamp(0.0, 1.0);
            let sel_content_a = content_a;
            let panel_open = state.panel.is_some();
            // Keep selection pill right edge identical across scrolled and unscrolled views.
            let pill_x = ox + 8.0;
            let pill_w = list_w - 22.0;

            let draw_heading = |renderer: &mut Self, pm: &mut Pixmap, title: &str, label_y: f32| {
                renderer.draw_text(
                    pm, scale, title, &sans, 12.0, Weight::SEMIBOLD, Style::Normal, None,
                    t.dim.mix(t.fg, 0.36).alpha(content_a), ox + frame.offset + 18.,
                    label_y, list_w - 36., true,
                );
            };

            // Paint below all labels so the moving highlight never covers adjacent text.
            if !panel_open
                && let Some(i) = state.hovered_row
                && i != state.sheet.selected
                && let Some(hy) = layout.row_y(i, row_h)
            {
                fill_rounded_rect(
                    pixmap,
                    scale,
                    pill_x,
                    hy,
                    pill_w,
                    row_h,
                    state.sheet.spec.selection_radius,
                    t.fg.alpha(0.05 * frame.hover * content_a),
                );
            }
            if state.sheet
                .items
                .get(state.sheet.selected)
                .is_some_and(|it| it.kind != ItemKind::Hint)
                && let Some(sy) = layout.row_y(state.sheet.selected, row_h)
            {
                let sy = sy + frame.selection;
                {
                    let anchor_mul = if panel_open { 0.55 } else { 1.0 };
                    let sel_a = frame.selection_alpha.clamp(0.0, 1.0) * sel_content_a * anchor_mul;
                    let bg = if armed && !panel_open {
                        t.bar_alert.alpha(0.20 * sel_content_a)
                    } else {
                        let base = t.selection().mix(t.accent, state.sheet.spec.accent_mix);
                        base.alpha((base.a as f32 / 255.0) * sel_a)
                    };
                    fill_rounded_rect(pixmap, scale, pill_x, sy, pill_w, row_h, state.sheet.spec.selection_radius, bg);
                    // Clean inset leading stripe matching Action Panel with zero double-edge border noise.
                    let bar_max_h = (row_h - 14.0).max(16.0);
                    let bar_h = bar_max_h * (0.65 + 0.35 * frame.selection_alpha.clamp(0.0, 1.0));
                    let bar_y = sy + (row_h - bar_h) * 0.5;
                    fill_rounded_rect(
                        pixmap,
                        scale,
                        pill_x + 3.5,
                        bar_y,
                        2.5,
                        bar_h,
                        1.25,
                        if armed && !panel_open {
                            t.bar_alert.alpha(sel_content_a)
                        } else {
                            t.accent.alpha(sel_content_a * anchor_mul)
                        },
                    );
                }
            }

            for entry in &layout.entries {
                let ox = ox + frame.offset;
                match entry {
                    DisplayEntry::Header { title, is_first } => {
                        let hh = if *is_first {
                            FIRST_HEADER_H as f32
                        } else {
                            SUB_HEADER_H as f32
                        };
                        let label_y = if *is_first {
                            y + hh - 17.0
                        } else {
                            // Clear ~2:1 top/bottom proximity binds each heading to its own rows.
                            y + hh - 16.5
                        };
                        draw_heading(self, pixmap, title, label_y);
                        y += hh;
                    }
                    DisplayEntry::Row(item_idx) => {
                        let item_idx = *item_idx;
                        let Some(ref item) = state.sheet.items.get(item_idx) else {
                            continue;
                        };
                        let ry = y;
                        let is_selected =
                            !panel_open && item_idx == state.sheet.selected && item.kind != ItemKind::Hint;
                        let is_danger = is_selected && armed;
                        let row_alpha = if is_selected { sel_content_a } else { content_a };
                        if is_answer {
                            self.draw_calculator_answer(
                                pixmap, state, item, scale, ox + 26.0, ry, pill_w - 36.0,
                            );
                            y += row_h;
                            continue;
                        }

                        let lx = self.draw_row_leading_icon(
                            pixmap, state, item, ox, ry, row_h, is_selected, is_danger, row_alpha, scale,
                        );
                        let rx = self.draw_row_right_meta(
                            pixmap,
                            state,
                            item,
                            uniform_kind,
                            pill_x,
                            pill_w,
                            ry,
                            row_h,
                            lx,
                            is_selected,
                            is_danger,
                            scale,
                            frame,
                        );
                        self.draw_row_text(
                            pixmap,
                            state,
                            item,
                            ox,
                            list_w,
                            ry,
                            row_h,
                            lx,
                            rx,
                            is_selected,
                            is_danger,
                            row_alpha,
                            scale,
                        );

                        y += row_h;
                    }
                }
            }

            if let Some((above, below)) = saved {
                let pixels = pixmap.data_mut();
                pixels[..above.len()].copy_from_slice(&above);
                pixels[end_px * stride..].copy_from_slice(&below[fade_px * stride..]);
                for (line, row) in pixels[fade_start * stride..end_px * stride].chunks_exact_mut(stride).enumerate() {
                    let t = (line + 1) as f32 / fade_px as f32;
                    let weight = (t * t * (3. - 2. * t) * 256.).round() as u32;
                    for (dst, &bg) in row.iter_mut().zip(&below[line * stride..]) {
                        *dst = ((*dst as u32 * (256 - weight) + bg as u32 * weight) >> 8) as u8;
                    }
                }
                if let Some((title, _)) = layout.sticky_header {
                    draw_heading(self, pixmap, title, row_top - 17.);
                }
            }
            if has_scroll && !panel_open {
                let track_top = body_start_y + 6.0;
                let track_h = (list_h - 6.0).max(24.0);
                let thumb_h = (track_h * list_h / (list_h + layout.scroll_limit)).max(22.0);
                let frac = layout.scroll_y / layout.scroll_limit;
                let thumb_y = track_top + frac * (track_h - thumb_h);
                let thumb_col = if t.is_light {
                    Rgba::new(0, 0, 0, 48)
                } else {
                    Rgba::new(255, 255, 255, 48)
                };
                fill_rounded_rect(
                    pixmap,
                    scale,
                    ox + list_w - 6.5,
                    thumb_y,
                    2.5,
                    thumb_h,
                    1.25,
                    thumb_col,
                );
            }

            // Optional Telescope split preview pane
            if layout.preview_w > 0 {
                self.draw_preview_pane(pixmap, state, layout, scale);
            }
        } else {
            let msg = &state.empty_message;
            let mid = y + (layout.body_h + 1) as f32 * 0.5;
            let mw = self.measure_text(scale, &msg, &sans, 13.0, Weight::NORMAL, None);
            if mw > sw - 40.0 {
                self.draw_wrapped_text(
                    pixmap, scale, &msg, &sans, 13.0, t.dim,
                    ox + 20.0, mid - 18.0, sw - 40.0, 4,
                );
                return;
            }
            self.draw_text(
                pixmap,
                scale,
                &msg,
                &sans,
                13.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim,
                ox + (sw - mw) * 0.5,
                mid - 8.0,
                mw + 2.0,
                true,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_calculator_answer(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherView,
        item: &RowView,
        scale: f32,
        x: f32,
        y: f32,
        width: f32,
    ) {
        let t = state.theme;
        let mono = self.mono_code_family.clone();
        // The expression is already in the input. Keep the full row as one Copy target.
        self.draw_text(
            pixmap,
            scale,
            item.badge,
            &self.sans_family.clone(),
            13.0,
            Weight::MEDIUM,
            Style::Normal,
            None,
            t.dim,
            x,
            y + 15.0,
            width - 28.0,
            true,
        );
        self.draw_icon_centered(
            pixmap,
            scale,
            "content_copy",
            17.0,
            x + width - 9.0,
            y + 23.0,
            t.dim,
        );

        // Prefer a complete single line, then wrap rather than shrinking to tiny digits.
        let answer = item.name.as_str();
        if answer.len() <= 512 && !answer.contains(['\n', '\r']) {
            for size in [40.0, 30.0, 22.0] {
                if self.measure_text(scale, answer, &mono, size, Weight::SEMIBOLD, None) <= width {
                    self.draw_text(
                        pixmap,
                        scale,
                        answer,
                        &mono,
                        size,
                        Weight::SEMIBOLD,
                        Style::Normal,
                        None,
                        t.text_strong,
                        x,
                        y + 66.0 - (size * 1.25).round() * 0.5,
                        width,
                        true,
                    );
                    return;
                }
            }
        }
        self.draw_wrapped_text(
            pixmap, scale, answer, &mono, 16.0, t.text_strong, x, y + 38.0, width, 3,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row_leading_icon(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherView,
        item: &RowView,
        ox: f32,
        ry: f32,
        row_h: f32,
        is_selected: bool,
        is_danger: bool,
        content_a: f32,
        scale: f32,
    ) -> f32 {
        let t = state.theme;
        let icon_x = ox + 18.0;
        let icon_slot = 24.0;
        let icon_sz = if state.sheet.controls_root { 22.0 } else { 24.0 };
        let icon_y = ry + (row_h - icon_sz) * 0.5;
        let icon_cx = icon_x + icon_slot * 0.5;
        let icon_cy = ry + row_h * 0.5;
        let mut lx = icon_x + icon_slot + 13.0;
        let is_thumb = !item.clip_format.is_empty() && !state.privacy;

        if let Some(sw_data) = item.swatch {
            // Miniature palette swatch
            let palette_w = 42.0;
            fill_rounded_rect(
                pixmap, scale, icon_x, icon_y, palette_w, icon_sz, 5.0, sw_data.bg,
            );
            for (i, color) in [sw_data.bg.mix(sw_data.fg, 0.30), sw_data.fg, sw_data.accent]
                .iter()
                .enumerate()
            {
                fill_circle(
                    pixmap,
                    scale,
                    icon_x + 9.0 + i as f32 * 12.0,
                    icon_y + icon_sz * 0.5,
                    4.2,
                    *color,
                );
            }
            stroke_rounded_rect(
                pixmap,
                scale,
                icon_x + 0.5,
                icon_y + 0.5,
                palette_w - 1.0,
                icon_sz - 1.0,
                4.5,
                1.0,
                if item.active { t.accent } else { t.outline },
            );
            lx = icon_x + palette_w + 10.0;
        } else if let Some(col) = item.color_clip {
            draw_icon_tile(pixmap, scale, icon_x, icon_y, icon_sz, col, Some(t.outline));
        } else if is_thumb {
            if let Some(img) = state.clip_thumbs.and_then(|m| m.get(item.clip_id)) {
                draw_preview_image(pixmap, scale, img, icon_x, icon_y, icon_sz, icon_sz, true);
            } else {
                self.draw_icon_centered(
                    pixmap,
                    scale,
                    "image",
                    12.5,
                    icon_cx,
                    icon_y + icon_sz * 0.5,
                    t.dim.alpha(content_a),
                );
            }
        } else if item.kind == ItemKind::Emoji && !item.emoji.is_empty() {
            self.draw_text(
                pixmap,
                scale,
                item.emoji,
                &self.emoji_family.clone(),
                16.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.fg.alpha(content_a),
                icon_x + 1.0,
                ry + (row_h - 19.5) * 0.5,
                22.0,
                false,
            );
        } else if let Some(img) = state.icon(item.app_icon) {
            blit_image_fit(pixmap, scale, &img, icon_x, icon_y, icon_sz, icon_sz);
        } else {
            let icon_col = if is_danger {
                t.bar_alert
            } else if item.confirm {
                if is_selected {
                    t.bar_alert
                } else {
                    t.fg.alpha(0.78)
                }
            } else if is_selected {
                t.accent
            } else if item.active {
                t.fg
            } else {
                t.fg.alpha(0.78)
            };
            let drawn_col = icon_col.alpha((icon_col.a as f32 / 255.0) * content_a);
            let wifi_bars = match item.fallback_icon() {
                "signal_wifi_4_bar" => Some(4),
                "network_wifi_3_bar" => Some(3),
                "network_wifi_2_bar" | "wifi_2_bar" => Some(2),
                "network_wifi_1_bar" | "wifi_1_bar" => Some(1),
                _ => None,
            };
            if let Some(bars) = wifi_bars {
                draw_wifi_signal_arcs(
                    pixmap,
                    scale,
                    icon_cx,
                    icon_cy,
                    19.0,
                    bars,
                    drawn_col,
                    t.dim.alpha(0.30 * content_a),
                );
            } else {
                self.draw_icon_centered(
                    pixmap,
                    scale,
                    item.fallback_icon(),
                    20.0,
                    icon_cx,
                    icon_cy,
                    drawn_col,
                );
            }
        }
        lx
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row_right_meta(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherView,
        item: &RowView,
        uniform_kind: bool,
        pill_x: f32,
        pill_w: f32,
        ry: f32,
        row_h: f32,
        lx: f32,
        is_selected: bool,
        is_danger: bool,
        scale: f32,
        frame: &crate::motion::Frame,
    ) -> f32 {
        let t = state.theme;
        // Right-aligned metadata/badge (laid out right-to-left from pill right - 10)
        let mut rx = pill_x + pill_w - 10.0 + frame.offset;

        if is_danger {
            // Footer already shows Confirm [↵] / Cancel [Esc] and the row subtitle
            // states the confirmation step; avoid stacking a third Enter keycap here.
        } else {
            let sans = self.sans_family.clone();
            let is_notice_unread =
                item.kind == ItemKind::Notice && item.badge.eq_ignore_ascii_case("Unread");
            if is_notice_unread {
                fill_circle(pixmap, scale, rx - 4.0, ry + row_h * 0.5, 2.8, t.accent);
                rx -= 14.0;
            }
            // Reserve the trailing edge before fitting labels, including shortcut aliases.
            if rx - lx >= 88.0 && let Some(mark) = state.control_mark(item) {
                let cy = ry + row_h * 0.5;
                let alpha = frame.content_alpha.clamp(0.0, 1.0);
                let accent = t.accent.mix(t.fg, 0.18).alpha(alpha);
                let quiet = t.dim.mix(t.fg, 0.24).alpha(alpha);
                match mark {
                    ControlMark::Choice(active) => {
                        let ink = if active { accent } else { quiet };
                        stroke_rounded_rect(pixmap, scale, rx - 14., cy - 7., 14., 14., 7., 1.5, ink);
                        if active {
                            fill_circle(pixmap, scale, rx - 7., cy, 3.5, ink);
                        }
                        rx -= 22.;
                    }
                    ControlMark::Switch(on) => {
                        if on {
                            fill_rounded_rect(pixmap, scale, rx - 26., cy - 7., 26., 14., 7., accent);
                            fill_circle(pixmap, scale, rx - 7., cy, 4.5, t.bg.alpha(alpha));
                        } else {
                            stroke_rounded_rect(pixmap, scale, rx - 26., cy - 7., 26., 14., 7., 1.5, quiet);
                            fill_circle(pixmap, scale, rx - 19., cy, 3.5, quiet);
                        }
                        rx -= 34.;
                    }
                }
            }
            let metadata = crate::presentation::row_metadata(state, item, uniform_kind, is_notice_unread);
            let (m_fam, m_sz) = (&sans, 12.5);
            let (right_label, rw) = self.elide_text(
                scale,
                metadata,
                m_fam,
                m_sz,
                Weight::NORMAL,
                (rx - lx).max(0.) * 0.32,
            );
            if !right_label.is_empty() {
                let rl_x = rx - rw;
                let m_lh = (m_sz * 1.25).round();
                let content_a = frame.content_alpha.clamp(0.0, 1.0);
                let col = if is_selected {
                    t.dim.mix(t.fg, 0.36)
                } else {
                    t.dim.mix(t.fg, 0.16)
                };
                self.draw_text(
                    pixmap,
                    scale,
                    &right_label,
                    m_fam,
                    m_sz,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    col.alpha((col.a as f32 / 255.0) * content_a),
                    rl_x,
                    ry + (row_h - m_lh) * 0.5,
                    rw + 2.0,
                    false,
                );
                rx = rl_x - 12.;
            }
            if let Some((_, value, dimmed)) = item.level_bar()
                && rx - lx > 150.0
            {
                let bar_w = 88.0;
                let bar_x = rx - bar_w;
                Self::draw_level_track(
                    pixmap,
                    scale,
                    t,
                    bar_x,
                    ry,
                    bar_w,
                    row_h,
                    value as f32,
                    dimmed,
                    is_selected,
                );
                rx = bar_x - 12.0;
            }
        }
        rx
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row_text(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherView,
        item: &RowView,
        ox: f32,
        list_w: f32,
        ry: f32,
        row_h: f32,
        lx: f32,
        rx: f32,
        is_selected: bool,
        is_danger: bool,
        content_a: f32,
        scale: f32,
    ) {
        let t = state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        // A shared status column aligns every row in Commands root cleanly on one scan line.
        let status_x = (state.sheet.controls_root && list_w >= 460.0)
            .then_some(ox + (list_w * 0.36).clamp(184.0, 240.0));
        let text_max_w = (status_x.map_or(rx, |x| x - 20.0) - lx).max(52.0);
        if item.kind == ItemKind::Notice && !item.body.is_empty() {
            let preview_open = state.sheet.preview_visible;
            let title_sz = if preview_open { 13.5 } else { 13.0 };
            let (t1, t1_w) =
                self.elide_text(scale, item.name, &sans, title_sz, Weight::MEDIUM, text_max_w);
            self.draw_text(
                pixmap,
                scale,
                &t1,
                &sans,
                title_sz,
                Weight::MEDIUM,
                Style::Normal,
                None,
                (if is_selected { t.text_strong } else { t.fg }).alpha(content_a),
                lx,
                ry + 8.0,
                text_max_w,
                false,
            );
            if preview_open {
                // Preview pane already displays the full message body; show source & time
                // cleanly on line 2 so the list stays scannable with zero duplicated copy.
                if !item.detail.is_empty() {
                    let (sub_elided, _) = self.elide_text(
                        scale,
                        item.detail,
                        &sans,
                        12.0,
                        Weight::NORMAL,
                        text_max_w,
                    );
                    self.draw_text(
                        pixmap,
                        scale,
                        &sub_elided,
                        &sans,
                        12.0,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim.alpha(content_a),
                        lx,
                        ry + 28.0,
                        text_max_w,
                        false,
                    );
                }
            } else {
                if !item.detail.is_empty() && lx + t1_w + 16.0 < rx {
                    let sub_max = rx - (lx + t1_w + 8.0);
                    let (sub_elided, _) =
                        self.elide_text(scale, item.detail, &mono, 11.0, Weight::NORMAL, sub_max);
                    self.draw_text(
                        pixmap,
                        scale,
                        &sub_elided,
                        &mono,
                        11.0,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim.alpha(content_a),
                        lx + t1_w + 8.0,
                        ry + 9.5,
                        sub_max,
                        false,
                    );
                }
                let (t2, _) =
                    self.elide_text(scale, item.body, &sans, 12.0, Weight::NORMAL, text_max_w);
                self.draw_text(
                    pixmap,
                    scale,
                    &t2,
                    &sans,
                    12.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim.alpha(content_a),
                    lx,
                    ry + 27.0,
                    text_max_w,
                    false,
                );
            }
        } else {
            let title = item.display_title();
            let (t_fam, t_sz, t_w): (&str, f32, Weight) = if item.kind == ItemKind::Sum {
                (&mono, 14.0, Weight::SEMIBOLD)
            } else if item.kind == ItemKind::File {
                (&sans, 14.0, Weight::MEDIUM)
            } else if item.is_code
                || (matches!(
                    item.kind,
                    ItemKind::Run
                        | ItemKind::Tmux
                        | ItemKind::Rex
                        | ItemKind::RexHost
                        | ItemKind::Ssh
                        | ItemKind::Tailnet
                ) && !item.new_session())
            {
                (&mono, 12.5, Weight::MEDIUM)
            } else {
                (&sans, 15., Weight::MEDIUM)
            };
            let t_col = if is_danger {
                t.text_strong
            } else if item.kind == ItemKind::Hint {
                t.dim
            } else if is_selected {
                t.text_strong
            } else {
                t.fg
            };
            let (elided_title, title_w) = if item.kind == ItemKind::File {
                self.elide_filename(scale, &title, t_sz, t_w, text_max_w)
            } else if item.kind == ItemKind::Clip
                && (title.starts_with("http://") || title.starts_with("https://"))
            {
                self.elide_middle_path(scale, &title, t_fam, t_sz, t_w, text_max_w)
            } else {
                self.elide_text(scale, &title, t_fam, t_sz, t_w, text_max_w)
            };
            let t_lh = (t_sz * 1.25).round();
            self.draw_text(
                pixmap,
                scale,
                &elided_title,
                t_fam,
                t_sz,
                t_w,
                Style::Normal,
                None,
                t_col.alpha((t_col.a as f32 / 255.0) * content_a),
                lx,
                ry + (row_h - t_lh) * 0.5,
                text_max_w,
                item.kind == ItemKind::File,
            );

            let subtitle = if is_danger {
                if state.armed == "Delete" {
                    "Press Enter to confirm deletion".to_string()
                } else {
                    "Press Enter again to confirm".to_string()
                }
            } else if matches!(item.kind, ItemKind::App | ItemKind::File) {
                String::new()
            } else if item.kind == ItemKind::Sum && !item.detail.is_empty() {
                format!("= {}", item.detail)
            } else if item.kind == ItemKind::Window {
                item.detail
                    .strip_suffix(item.badge)
                    .unwrap_or(item.detail)
                    .trim_end_matches(" · ")
                    .to_string()
            } else if state.sheet.mode == Mode::Controls
                && !state.sheet.controls_root
                && item.kind == ItemKind::Command
                && item.detail.len() <= 3
                && item.detail.chars().all(|c| c.is_ascii_lowercase())
            {
                // Suppress cryptic single/short-letter filter aliases (p, l, s, off, out).
                String::new()
            } else {
                item.detail.clone()
            };
            let mut badge_x = lx + title_w + 13.;
            if !subtitle.is_empty()
                && (!subtitle.eq_ignore_ascii_case(&title) || item.kind == ItemKind::Rex)
            {
                let show_active_dot = !is_danger
                    && item.active
                    && (status_x.is_some()
                        || subtitle.eq_ignore_ascii_case("Connected")
                        || matches!(item.kind, ItemKind::Rex | ItemKind::RexHost | ItemKind::Tailnet));
                let sub_x = if is_danger {
                    badge_x
                } else if let Some(sx) = status_x {
                    sx
                } else if show_active_dot {
                    badge_x + 10.0
                } else {
                    badge_x
                };
                if show_active_dot {
                    let dot = if item.connector() == Some("notifications") {
                        t.accent
                    } else if t.is_light {
                        Rgba::from_hex("#138047")
                    } else {
                        Rgba::from_hex("#55d995")
                    };
                    fill_circle(pixmap, scale, sub_x - 10.0, ry + row_h * 0.5, 2.8, dot.alpha(content_a));
                }
                let sub_avail = rx - sub_x;
                if sub_avail >= 24.0 {
                    let (s_fam, s_sz): (&str, f32) = if !is_danger
                        && matches!(
                            item.kind,
                            ItemKind::Sum
                                | ItemKind::Tmux
                                | ItemKind::Project
                                | ItemKind::Rex
                                | ItemKind::RexHost
                                | ItemKind::Ssh
                                | ItemKind::Tailnet
                        ) {
                        (&mono, 11.5)
                    } else {
                        (&sans, 12.5)
                    };
                    let (elided_sub, sub_w) =
                        self.elide_text(scale, &subtitle, s_fam, s_sz, Weight::NORMAL, sub_avail);
                    badge_x = sub_x + sub_w + 13.;
                    let s_lh = (s_sz * 1.25).round();
                    let sub_col = if is_danger {
                        t.bar_alert.mix(t.text_strong, 0.30).alpha(content_a)
                    } else {
                        t.dim.mix(t.fg, 0.16).alpha(content_a)
                    };
                    self.draw_text(
                        pixmap,
                        scale,
                        &elided_sub,
                        s_fam,
                        s_sz,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        sub_col,
                        sub_x,
                        ry + (row_h - s_lh) * 0.5,
                        sub_avail,
                        false,
                    );
                    if !is_danger
                        && state.locked_section == "wifi"
                        && state.locked_action == "connect"
                        && item.detail.contains("Secured")
                        && sub_x + sub_w + 18.0 <= rx
                    {
                        self.draw_icon_centered(
                            pixmap,
                            scale,
                            "lock",
                            12.5,
                            sub_x + sub_w + 11.0,
                            ry + row_h * 0.5,
                            t.dim.mix(t.fg, 0.16).alpha(0.85 * content_a),
                        );
                    }
                }
            }
            if is_selected
                && item.kind == ItemKind::Mode
                && !item.badge.is_empty()
                && state.sheet.mode == Mode::Search
            {
                let width =
                    self.measure_text(scale, item.badge, &mono, 11., Weight::MEDIUM, None) + 14.;
                if badge_x + width <= rx {
                    self.draw_keycap_mono(
                        pixmap,
                        scale,
                        badge_x,
                        ry + (row_h - 20.) * 0.5,
                        width,
                        20.,
                        6.,
                        t.fg.alpha(0.08),
                        t.fg.alpha(0.13),
                        item.badge,
                        11.,
                        t.dim,
                    );
                }
            }
        }
    }
}

impl Renderer {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_level_track(
        pixmap: &mut Pixmap,
        scale: f32,
        t: &crate::config::Theme,
        bar_x: f32,
        ry: f32,
        bar_w: f32,
        row_h: f32,
        value: f32,
        dimmed: bool,
        is_selected: bool,
    ) {
        let bar_h = 3.5;
        let bar_y = ry + (row_h - bar_h) * 0.5;
        let frac = (value / 100.0).clamp(0.0, 1.0);
        let fill_w = (bar_w * frac).clamp(0.0, bar_w);
        fill_rounded_rect(
            pixmap,
            scale,
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            1.75,
            t.fg.alpha(if is_selected { 0.24 } else { 0.18 }),
        );
        if fill_w > 0.5 {
            let fill_col = if dimmed {
                t.dim.alpha(0.55)
            } else if is_selected {
                t.accent
            } else {
                t.accent.alpha(0.80)
            };
            fill_rounded_rect(pixmap, scale, bar_x, bar_y, fill_w, bar_h, 1.75, fill_col);
        }
        let thumb_w = if is_selected { 12. } else { 9.5 };
        let thumb_h = thumb_w;
        let thumb_x =
            (bar_x + fill_w - thumb_w * 0.5).clamp(bar_x, bar_x + bar_w - thumb_w);
        let thumb_y = ry + (row_h - thumb_h) * 0.5;
        fill_rounded_rect(
            pixmap,
            scale,
            thumb_x,
            thumb_y,
            thumb_w,
            thumb_h,
            thumb_w * 0.5,
            if dimmed {
                t.dim
            } else if is_selected {
                t.text_strong
            } else {
                t.fg.alpha(0.92)
            },
        );
    }
}
