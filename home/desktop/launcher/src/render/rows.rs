use super::Renderer;
use super::layout::{
    DisplayEntry, FIRST_HEADER_H, HitMap, HitTarget, INPUT_H, LogicalRect, SHADOW_PAD_TOP,
    SHADOW_PAD_X, SUB_HEADER_H, SheetLayout,
};
use super::primitives::{
    blit_image_fit, draw_icon_tile, fill_circle, fill_rect, fill_rounded_rect, semantic_icon_tile,
    stroke_rounded_rect,
};
use crate::config::Rgba;
use crate::state::{ItemAction, ItemKind, LauncherItem, LauncherState, Mode};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    pub(super) fn draw_body(
        &mut self,
        pixmap: &mut Pixmap,
        hits: &mut HitMap,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) {
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let t = &state.theme;
        let armed = !state.armed.is_empty();
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();

        // ── 2. Body Area (List Pane + Optional Telescope Split Preview) ──
        let mut y = oy + (INPUT_H + 1) as f32;
        let list_w = layout.list_w() as f32;

        if state.show_help {
            self.draw_help_overlay(pixmap, hits, state, layout, scale);
        } else if let Some(ref net_name) = state.pending_network {
            let info_h = 64.0;
            let blue = Rgba::from_hex("#2979d6");
            draw_icon_tile(
                pixmap,
                scale,
                ox + 18.0,
                y + (info_h - 22.0) * 0.5,
                22.0,
                blue.alpha(if t.is_light { 0.14 } else { 0.18 }),
                Some(blue.alpha(0.32)),
            );
            self.draw_icon_centered(
                pixmap,
                scale,
                "wifi_lock",
                13.5,
                ox + 18.0 + 11.0,
                y + info_h * 0.5,
                if t.is_light {
                    blue
                } else {
                    Rgba::from_hex("#69b1ff")
                },
            );
            let msg = if state.wifi_error {
                "Enter a password to connect.".to_string()
            } else {
                format!("Password for {net_name}")
            };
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
                ox + 48.0,
                y + (info_h - 16.0) * 0.5,
                sw - 66.0,
                true,
            );
        } else if layout.visible_rows > 0 {
            let body_start_y = y;
            let row_h = state.active_row_height() as f32;
            let has_scroll = state.items.len() > layout.max_rows;
            let pill_x = ox + 8.0;
            let pill_w = if has_scroll {
                list_w - 20.0
            } else {
                list_w - 16.0
            };

            // Paint below all labels so the moving highlight never covers adjacent text.
            if let Some(i) = state.hovered_row
                && i != state.selected
                && let Some(hy) = layout.row_y(i, row_h)
            {
                fill_rounded_rect(
                    pixmap,
                    scale,
                    pill_x,
                    hy,
                    pill_w,
                    row_h,
                    6.0,
                    t.fg.alpha(0.05 * frame.hover),
                );
            }
            if state
                .items
                .get(state.selected)
                .is_some_and(|it| it.kind != ItemKind::Hint)
                && let Some(sy) = layout.row_y(state.selected, row_h)
            {
                let sy = sy + frame.selection;
                let bg = if armed {
                    t.bar_alert.alpha(0.20)
                } else {
                    t.accent.alpha(if t.is_light { 0.11 } else { 0.13 })
                };
                // Concentric inner corner: outer 14px - 8px inset = 6px
                fill_rounded_rect(pixmap, scale, pill_x, sy, pill_w, row_h, 6.0, bg);
                let rim = if armed {
                    t.bar_alert.alpha(0.72)
                } else {
                    t.accent.alpha(0.22)
                };
                stroke_rounded_rect(
                    pixmap,
                    scale,
                    pill_x + 0.5,
                    sy + 0.5,
                    pill_w - 1.0,
                    row_h - 1.0,
                    5.5,
                    1.0,
                    rim,
                );
                // Signature thin vertical left accent bar
                let bar_h = (row_h - 10.0).max(12.0);
                let bar_col = if armed { t.bar_alert } else { t.accent };
                fill_rounded_rect(
                    pixmap,
                    scale,
                    pill_x + 1.5,
                    sy + (row_h - bar_h) * 0.5,
                    2.5,
                    bar_h,
                    1.25,
                    bar_col,
                );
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
                        let upper = title.to_uppercase();
                        let text_y = y + if *is_first { 8.0 } else { 9.0 };
                        let tw = self.draw_text(
                            pixmap,
                            scale,
                            &upper,
                            &mono,
                            10.0,
                            Weight::SEMIBOLD,
                            Style::Normal,
                            Some(0.75),
                            t.dim.alpha(0.85),
                            ox + 16.0,
                            text_y,
                            list_w - 36.0,
                            true,
                        );
                        // Subtle hairline rule extending right from section header
                        let line_x = ox + 16.0 + tw + 10.0;
                        let line_w = (ox + list_w - 14.0) - line_x;
                        if line_w > 12.0 {
                            fill_rect(
                                pixmap,
                                scale,
                                line_x,
                                text_y + 6.5,
                                line_w,
                                1.0,
                                t.fg.alpha(if t.is_light { 0.08 } else { 0.065 }),
                            );
                        }
                        y += hh;
                    }
                    DisplayEntry::Row(item_idx) => {
                        let item_idx = *item_idx;
                        let Some(item) = state.items.get(item_idx) else {
                            continue;
                        };
                        let ry = y;
                        let is_selected = item_idx == state.selected && item.kind != ItemKind::Hint;
                        let is_danger = is_selected && armed;
                        if item.kind != ItemKind::Hint {
                            hits.targets.push((
                                LogicalRect {
                                    x: pill_x,
                                    y: ry,
                                    w: pill_w,
                                    h: row_h,
                                },
                                HitTarget::Row(item_idx),
                            ));
                        }

                        let lx = self.draw_row_leading_icon(
                            pixmap,
                            state,
                            item,
                            ox,
                            ry,
                            row_h,
                            is_selected,
                            is_danger,
                            scale,
                        );
                        let rx = self.draw_row_right_meta(
                            pixmap,
                            hits,
                            state,
                            item,
                            item_idx,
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
                            scale,
                        );

                        y += row_h;
                    }
                }
            }

            let list_h = y - body_start_y;
            hits.list_rect = Some(LogicalRect {
                x: ox + 8.0,
                y: body_start_y,
                w: list_w - 16.0,
                h: list_h,
            });

            // Thin rounded scrollbar inside the list pane
            if has_scroll {
                let total = state.items.len() as f32;
                let vis = layout.max_rows as f32;
                let track_top = body_start_y + 6.0;
                let track_h = (list_h - 6.0).max(24.0);
                let thumb_h = (track_h * (vis / total)).max(22.0);
                let max_off = (state.items.len() - layout.max_rows) as f32;
                let frac = if max_off > 0.0 {
                    (state.scroll_offset as f32) / max_off
                } else {
                    0.0
                };
                let thumb_y = track_top + frac * (track_h - thumb_h);
                let thumb_col = if t.is_light {
                    Rgba::new(0, 0, 0, 52)
                } else {
                    Rgba::new(255, 255, 255, 52)
                };
                fill_rounded_rect(
                    pixmap,
                    scale,
                    ox + list_w - 7.0,
                    thumb_y,
                    3.0,
                    thumb_h,
                    1.5,
                    thumb_col,
                );
            }

            // Optional Telescope split preview pane
            if layout.preview_w > 0 {
                self.draw_preview_pane(pixmap, state, layout, scale);
            }
        } else {
            let msg = state.empty_message();
            let mid = (y + oy + layout.footer_y as f32) * 0.5;
            let mw = self
                .measure_text(&msg, &mono, 13.0, Weight::MEDIUM, None)
                .min(sw - 40.0);
            self.draw_icon_centered(
                pixmap,
                scale,
                &state.mode_icon(),
                26.0,
                ox + sw * 0.5,
                mid - 14.0,
                t.dim,
            );
            self.draw_text(
                pixmap,
                scale,
                &msg,
                &mono,
                13.0,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.dim,
                ox + (sw - mw) * 0.5,
                mid + 9.0,
                mw + 2.0,
                true,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row_leading_icon(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        ox: f32,
        ry: f32,
        row_h: f32,
        is_selected: bool,
        is_danger: bool,
        scale: f32,
    ) -> f32 {
        let t = &state.theme;
        // Leading icon (compact 20pt glass-tinted tile)
        let icon_x = ox + 17.0;
        let icon_sz = if state.controls_root() { 22.0 } else { 20.0 };
        let icon_y = ry + (row_h - icon_sz) * 0.5;
        let mut lx = icon_x + icon_sz + 11.0;
        let is_thumb = !item.clip_format.is_empty() && !state.qs.privacy;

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
            let tw = 26.0;
            fill_rounded_rect(pixmap, scale, icon_x, icon_y, tw, icon_sz, 4.0, t.surface);
            if let Some(img) = state.clip_thumbs.get(&item.clip_id) {
                blit_image_fit(
                    pixmap,
                    scale,
                    img,
                    icon_x + 1.0,
                    icon_y + 1.0,
                    tw - 2.0,
                    icon_sz - 2.0,
                );
            } else {
                self.draw_icon_centered(
                    pixmap,
                    scale,
                    "image",
                    12.5,
                    icon_x + tw * 0.5,
                    icon_y + icon_sz * 0.5,
                    t.dim,
                );
            }
            lx = icon_x + tw + 10.0;
        } else if item.kind == ItemKind::Emoji && !item.emoji.is_empty() {
            self.draw_text(
                pixmap,
                scale,
                &item.emoji,
                &self.emoji_family.clone(),
                16.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.fg,
                icon_x + 1.0,
                ry + (row_h - 19.5) * 0.5,
                22.0,
                false,
            );
        } else if let Some(img) = state.apps.get_icon(&item.app_icon) {
            blit_image_fit(pixmap, scale, &img, icon_x, icon_y, icon_sz, icon_sz);
            if item.kind == ItemKind::Window {
                let ring = if is_selected { t.surface } else { t.panel_bg };
                fill_circle(
                    pixmap,
                    scale,
                    icon_x + icon_sz - 1.5,
                    icon_y + icon_sz - 1.5,
                    3.6,
                    ring,
                );
                fill_circle(
                    pixmap,
                    scale,
                    icon_x + icon_sz - 1.5,
                    icon_y + icon_sz - 1.5,
                    2.3,
                    Rgba::from_hex("#22c55e"),
                );
            }
        } else if item.kind == ItemKind::Hint {
            self.draw_icon_centered(
                pixmap,
                scale,
                item.fallback_icon(),
                14.5,
                icon_x + icon_sz * 0.5,
                icon_y + icon_sz * 0.5,
                t.dim,
            );
        } else {
            let (tile_bg, tile_border, glyph_col) = semantic_icon_tile(item, t.is_light, is_danger);
            draw_icon_tile(pixmap, scale, icon_x, icon_y, icon_sz, tile_bg, tile_border);
            self.draw_icon_centered(
                pixmap,
                scale,
                item.fallback_icon(),
                13.5,
                icon_x + icon_sz * 0.5,
                icon_y + icon_sz * 0.5,
                glyph_col,
            );
            if item.kind == ItemKind::Window {
                let ring = if is_selected { t.surface } else { t.panel_bg };
                fill_circle(
                    pixmap,
                    scale,
                    icon_x + icon_sz - 1.5,
                    icon_y + icon_sz - 1.5,
                    3.6,
                    ring,
                );
                fill_circle(
                    pixmap,
                    scale,
                    icon_x + icon_sz - 1.5,
                    icon_y + icon_sz - 1.5,
                    2.3,
                    Rgba::from_hex("#22c55e"),
                );
            }
        }
        lx
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row_right_meta(
        &mut self,
        pixmap: &mut Pixmap,
        hits: &mut HitMap,
        state: &LauncherState,
        item: &LauncherItem,
        item_idx: usize,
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
        let t = &state.theme;
        let mono = self.mono_code_family.clone();
        // Right-aligned metadata/badge (laid out right-to-left from pill right - 10)
        let mut rx = pill_x + pill_w - 10.0 + frame.offset;

        if is_danger {
            let key = if state.armed == "Delete" {
                "Shift+Enter"
            } else {
                "Enter"
            };
            let width = self.measure_text(key, &mono, 10.5, Weight::MEDIUM, None) + 12.;
            self.draw_keycap_mono(
                pixmap,
                scale,
                rx - width,
                ry + (row_h - 19.) * 0.5,
                width,
                19.,
                4.5,
                t.bar_alert.alpha(0.10),
                t.bar_alert.alpha(0.55),
                key,
                10.5,
                t.bar_alert,
            );
            rx -= width + 10.;
        } else if state.mode() == Mode::Controls
            && !item.badge.is_empty()
            && !item.prefix.is_empty()
            && matches!(item.kind, ItemKind::Mode | ItemKind::Setting)
        {
            let kw = (self.measure_text(&item.badge, &mono, 10.5, Weight::MEDIUM, None) + 12.0)
                .max(22.0);
            self.draw_keycap_mono(
                pixmap,
                scale,
                rx - kw,
                ry + (row_h - 19.0) * 0.5,
                kw,
                19.0,
                4.5,
                t.fg.alpha(if is_selected { 0.11 } else { 0.055 }),
                t.fg.alpha(0.11),
                &item.badge,
                10.5,
                if is_selected { t.accent } else { t.dim },
            );
            rx -= kw + 12.0;
        } else {
            let right_label = if item.kind == ItemKind::Window && !item.badge.is_empty() {
                self.elide_text(&item.badge, &mono, 11., Weight::NORMAL, (rx - lx).max(0.) * 0.32).0
            } else if state.input.is_empty()
                && state.mode() == Mode::Search
                && item.level_bar().is_none()
            {
                String::new()
            } else {
                row_right_label(item)
            };
            if !right_label.is_empty() {
                let rw = self.measure_text(&right_label, &mono, 11.0, Weight::NORMAL, None);
                let rl_x = rx - rw;
                self.draw_text(
                    pixmap,
                    scale,
                    &right_label,
                    &mono,
                    11.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    if is_selected {
                        t.dim.mix(t.fg, 0.25)
                    } else {
                        t.dim
                    },
                    rl_x,
                    ry + (row_h - 14.0) * 0.5,
                    rw + 2.0,
                    false,
                );
                rx = rl_x - 8.0;

                // Subtle green active dot for active settings/themes/connections
                if item.active
                    && matches!(
                        item.kind,
                        ItemKind::Setting | ItemKind::Scheme | ItemKind::Notice
                    )
                {
                    fill_circle(
                        pixmap,
                        scale,
                        rx,
                        ry + row_h * 0.5,
                        2.8,
                        Rgba::from_hex("#22c55e"),
                    );
                    rx -= 10.0;
                } else {
                    rx -= 4.0;
                }
            }
            if let Some((kind, value, dimmed)) = item.level_bar()
                && rx - lx > 150.0
            {
                let bar_w = 88.0;
                let bar_h = 3.0;
                let bar_x = rx - bar_w;
                let bar_y = ry + (row_h - bar_h) * 0.5;
                let frac = (value as f32 / 100.0).clamp(0.0, 1.0);
                let fill_w = (bar_w * frac).clamp(0.0, bar_w);

                fill_rounded_rect(
                    pixmap,
                    scale,
                    bar_x,
                    bar_y,
                    bar_w,
                    bar_h,
                    1.5,
                    t.fg.alpha(if is_selected { 0.16 } else { 0.10 }),
                );
                if fill_w > 0.5 {
                    let fill_col = if dimmed {
                        t.dim.alpha(0.55)
                    } else if is_selected {
                        t.accent
                    } else {
                        t.accent.alpha(0.78)
                    };
                    fill_rounded_rect(pixmap, scale, bar_x, bar_y, fill_w, bar_h, 1.5, fill_col);
                }
                let thumb_w = 2.0;
                let thumb_h = 10.0;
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
                    1.0,
                    if dimmed {
                        t.dim
                    } else if is_selected {
                        t.text_strong
                    } else {
                        t.fg.alpha(0.75)
                    },
                );
                if matches!(item.action, ItemAction::AdjustLevel { .. }) {
                    hits.targets.push((
                        LogicalRect {
                            x: bar_x - 6.0,
                            y: ry,
                            w: bar_w + 12.0,
                            h: row_h,
                        },
                        HitTarget::LevelBar {
                            row: item_idx,
                            kind,
                            x: bar_x,
                            w: bar_w,
                        },
                    ));
                }
                rx = bar_x - 12.0;
            }
        }
        rx
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row_text(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        ox: f32,
        list_w: f32,
        ry: f32,
        row_h: f32,
        lx: f32,
        rx: f32,
        is_selected: bool,
        scale: f32,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        // A shared status column leaves a predictable scan line for each row.
        let status_x = (state.controls_root() && list_w >= 460.0)
            .then_some(ox + (list_w * 0.39).clamp(192.0, 248.0));
        let text_max_w = (status_x.map_or(rx, |x| x - 20.0) - lx).max(52.0);
        if item.kind == ItemKind::Notice && !item.body.is_empty() {
            let (t1, t1_w) = self.elide_text(&item.name, &sans, 13.0, Weight::MEDIUM, text_max_w);
            self.draw_text(
                pixmap,
                scale,
                &t1,
                &sans,
                13.0,
                Weight::MEDIUM,
                Style::Normal,
                None,
                if is_selected { t.text_strong } else { t.fg },
                lx,
                ry + 8.0,
                text_max_w,
                false,
            );
            if !item.detail.is_empty() && lx + t1_w + 16.0 < rx {
                let sub_max = rx - (lx + t1_w + 8.0);
                let (sub_elided, _) =
                    self.elide_text(&item.detail, &mono, 11.0, Weight::NORMAL, sub_max);
                self.draw_text(
                    pixmap,
                    scale,
                    &sub_elided,
                    &mono,
                    11.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    lx + t1_w + 8.0,
                    ry + 9.5,
                    sub_max,
                    false,
                );
            }
            let (t2, _) = self.elide_text(&item.body, &sans, 12.0, Weight::NORMAL, text_max_w);
            self.draw_text(
                pixmap,
                scale,
                &t2,
                &sans,
                12.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim,
                lx,
                ry + 27.0,
                text_max_w,
                false,
            );
        } else {
            let title = item.display_title();
            let (t_fam, t_sz, t_w): (&str, f32, Weight) = if item.kind == ItemKind::Sum {
                (&mono, 14.0, Weight::SEMIBOLD)
            } else if item.is_code
                || matches!(
                    item.kind,
                    ItemKind::Run | ItemKind::Tmux | ItemKind::Ssh | ItemKind::Tailnet
                )
            {
                (&mono, 12.5, Weight::MEDIUM)
            } else {
                (&sans, 13.5, Weight::MEDIUM)
            };
            let t_col = if item.kind == ItemKind::Hint {
                t.dim
            } else if is_selected {
                t.text_strong
            } else {
                t.fg
            };
            let (elided_title, title_w) = self.elide_text(&title, t_fam, t_sz, t_w, text_max_w);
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
                t_col,
                lx,
                ry + (row_h - t_lh) * 0.5,
                text_max_w,
                false,
            );

            // Inline subtitle 8pt after title
            let subtitle = if item.kind == ItemKind::Sum && !item.detail.is_empty() {
                format!("= {}", item.detail)
            } else if item.kind == ItemKind::Window {
                item.detail.strip_suffix(&item.badge).unwrap_or(&item.detail)
                    .trim_end_matches(" · ").to_string()
            } else {
                item.detail.clone()
            };
            if !subtitle.is_empty() && !subtitle.eq_ignore_ascii_case(&title) {
                let sub_x = status_x.unwrap_or(lx + title_w + 8.0);
                if status_x.is_some() && item.active {
                    let dot = if item.key == "notifications" {
                        t.accent
                    } else if t.is_light {
                        Rgba::from_hex("#138047")
                    } else {
                        Rgba::from_hex("#55d995")
                    };
                    fill_circle(pixmap, scale, sub_x - 10.0, ry + row_h * 0.5, 2.8, dot);
                }
                let sub_avail = rx - sub_x;
                if sub_avail >= 24.0 {
                    let (s_fam, s_sz): (&str, f32) = if matches!(
                        item.kind,
                        ItemKind::Sum
                            | ItemKind::File
                            | ItemKind::Tmux
                            | ItemKind::Project
                            | ItemKind::Ssh
                            | ItemKind::Tailnet
                    ) {
                        (&mono, 11.5)
                    } else {
                        (&sans, 12.0)
                    };
                    let (elided_sub, _) =
                        self.elide_text(&subtitle, s_fam, s_sz, Weight::NORMAL, sub_avail);
                    let s_lh = (s_sz * 1.25).round();
                    self.draw_text(
                        pixmap,
                        scale,
                        &elided_sub,
                        s_fam,
                        s_sz,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim,
                        sub_x,
                        ry + (row_h - s_lh) * 0.5,
                        sub_avail,
                        false,
                    );
                }
            }
        }
    }
}

fn row_right_label(item: &LauncherItem) -> String {
    if item.kind == ItemKind::Scheme && !item.active {
        return String::new();
    }
    if matches!(
        item.kind,
        ItemKind::Emoji | ItemKind::Sum | ItemKind::Notice | ItemKind::File | ItemKind::Setting
    ) || !item.badge.is_empty()
        && matches!(
            item.kind,
            ItemKind::Scheme | ItemKind::Clip | ItemKind::Mode
        )
    {
        return item.badge.clone();
    }
    item.kind_label().to_string()
}
