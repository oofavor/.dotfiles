use super::Renderer;
use super::layout::{INPUT_H, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout};
use super::primitives::{
    blit_image_fit, draw_preview_image, draw_icon_tile, fill_rect, fill_rounded_rect, stroke_rounded_rect,
};
use crate::config::Rgba;
use crate::state::{ItemAction, ItemKind, LauncherItem, LauncherState};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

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

impl Renderer {
    /// Telescope-style split preview pane on the right side of the body.
    pub(super) fn draw_preview_pane(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
    ) {
        let Some(item) = state.items.get(state.selected) else {
            return;
        };
        if item.kind == ItemKind::Hint {
            return;
        }
        let area = PreviewArea::new(layout);

        match item.kind {
            ItemKind::Scheme => self.draw_preview_scheme(pm, state, item, area, scale),
            ItemKind::Clip => self.draw_preview_clip(pm, state, item, area, scale),
            ItemKind::Sum => self.draw_preview_calc(pm, state, item, area, scale),
            ItemKind::Notice => self.draw_preview_notice(pm, state, item, area, scale),
            ItemKind::File => self.draw_preview_file(pm, state, item, area, scale),
            _ => self.draw_preview_general(pm, state, item, area, scale),
        }
    }

    fn draw_preview_scheme(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        area: PreviewArea,
        scale: f32,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let PreviewArea {
            inner_x,
            inner_w,
            mut cy,
            max_y,
            ..
        } = area;
        if let Some(sw) = item.swatch {
            // Miniature Neovim/Dasi theme preview card
            let card_h = 112.0_f32.min((max_y - cy - 90.0).max(74.0));
            fill_rounded_rect(pm, scale, inner_x, cy, inner_w, card_h, 8.0, sw.bg);
            stroke_rounded_rect(
                pm,
                scale,
                inner_x + 0.5,
                cy + 0.5,
                inner_w - 1.0,
                card_h - 1.0,
                7.5,
                1.0,
                if item.active {
                    sw.accent
                } else {
                    sw.fg.alpha(0.18)
                },
            );
            self.draw_icon_centered(
                pm,
                scale,
                "chevron_right",
                15.0,
                inner_x + 16.0,
                cy + 17.5,
                sw.accent,
            );
            self.draw_text(
                pm,
                scale,
                sw.id,
                &mono,
                12.0,
                Weight::MEDIUM,
                Style::Normal,
                None,
                sw.fg,
                inner_x + 26.0,
                cy + 10.0,
                inner_w - 40.0,
                true,
            );
            fill_rect(
                pm,
                scale,
                inner_x + 1.0,
                cy + 30.0,
                inner_w - 2.0,
                1.0,
                sw.fg.alpha(0.12),
            );
            // Simulated active row with left accent bar
            fill_rounded_rect(
                pm,
                scale,
                inner_x + 8.0,
                cy + 38.0,
                inner_w - 16.0,
                22.0,
                4.0,
                sw.accent.alpha(0.16),
            );
            fill_rounded_rect(
                pm,
                scale,
                inner_x + 9.5,
                cy + 42.0,
                2.5,
                14.0,
                1.25,
                sw.accent,
            );
            self.draw_text(
                pm,
                scale,
                "Ghostty",
                &sans,
                11.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                sw.fg,
                inner_x + 18.0,
                cy + 42.0,
                inner_w - 40.0,
                true,
            );
            // Simulated second row
            self.draw_text(
                pm,
                scale,
                "Neovim",
                &sans,
                11.5,
                Weight::NORMAL,
                Style::Normal,
                None,
                sw.fg.alpha(0.62),
                inner_x + 18.0,
                cy + 66.0,
                inner_w - 40.0,
                true,
            );
            // Simulated mini statusline pill
            let sl_y = cy + card_h - 20.0;
            fill_rounded_rect(pm, scale, inner_x + 8.0, sl_y, 42.0, 13.0, 3.0, sw.accent);
            self.draw_text(
                pm,
                scale,
                "NORMAL",
                &mono,
                8.0,
                Weight::BOLD,
                Style::Normal,
                None,
                if sw.is_light {
                    Rgba::new(255, 255, 255, 255)
                } else {
                    sw.bg
                },
                inner_x + 12.0,
                sl_y + 1.5,
                36.0,
                false,
            );
            cy += card_h + 14.0;

            // Palette title + polarity
            self.draw_text(
                pm,
                scale,
                sw.name,
                &sans,
                14.0,
                Weight::SEMIBOLD,
                Style::Normal,
                None,
                t.text_strong,
                inner_x,
                cy,
                inner_w,
                true,
            );
            cy += 20.0;
            let mode_meta = if sw.is_light {
                "Light palette · live switch"
            } else {
                "Dark palette · live switch"
            };
            self.draw_text(
                pm,
                scale,
                mode_meta,
                &sans,
                11.5,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim,
                inner_x,
                cy,
                inner_w,
                true,
            );
            cy += 22.0;

            // 3 hex color chips
            for (label, col) in [("bg", sw.bg), ("fg", sw.fg), ("accent", sw.accent)] {
                if cy + 22.0 > max_y {
                    break;
                }
                fill_rounded_rect(pm, scale, inner_x, cy + 2.0, 14.0, 14.0, 3.5, col);
                stroke_rounded_rect(
                    pm,
                    scale,
                    inner_x + 0.5,
                    cy + 2.5,
                    13.0,
                    13.0,
                    3.0,
                    1.0,
                    t.fg.alpha(0.22),
                );
                let hex = format!("#{:02x}{:02x}{:02x}", col.r, col.g, col.b);
                let line = format!("{label:<7} {hex}");
                self.draw_text(
                    pm,
                    scale,
                    &line,
                    &mono,
                    11.5,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.fg,
                    inner_x + 22.0,
                    cy + 1.5,
                    inner_w - 24.0,
                    true,
                );
                cy += 22.0;
            }
        }
    }

    fn draw_preview_clip(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        area: PreviewArea,
        scale: f32,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let PreviewArea { px, pw, inner_x, inner_w, cy, .. } = area;
        if state.qs.privacy {
            self.draw_icon_centered(
                pm,
                scale,
                "visibility_off",
                28.0,
                px + pw * 0.5,
                cy + 46.0,
                t.dim,
            );
            self.draw_wrapped_text(
                pm,
                scale,
                "Clipboard preview is hidden while screen sharing is active.",
                &sans,
                12.0,
                t.dim,
                inner_x,
                cy + 74.0,
                inner_w,
                3,
            );
            return;
        }

        let raw = match &item.action {
            ItemAction::ClipEntry { line } => line.split_once('\t').map_or(line.as_str(), |(_, v)| v),
            _ => item.name.as_str(),
        };
        let mut rows = Vec::new();
        if let Some(col) = item.color_clip {
            rows.push(("Type", "Color".to_owned()));
            rows.push(("Hex", format!("#{:02X}{:02X}{:02X}", col.r, col.g, col.b)));
            rows.push(("RGB", format!("{}, {}, {}", col.r, col.g, col.b)));
        } else if let Some((fmt, dims, size)) = crate::state::parse_clip_image(raw) {
            rows.push(("Type", format!("Image · {}", fmt.to_uppercase())));
            rows.push(("Dimensions", dims));
            if !size.is_empty() {
                rows.push(("Size", size.to_owned()));
            }
        } else {
            let kind = match item.icon.as_str() {
                "link" => "Link",
                "code" => "Code",
                _ => "Text",
            };
            rows.push(("Type", kind.to_owned()));
            if kind == "Link" {
                rows.push(("Host", item.detail.clone()));
            }
            rows.push(("Characters", raw.chars().count().to_string()));
            let lines = raw.lines().count();
            if lines > 1 {
                rows.push(("Lines", lines.to_string()));
            }
        }

        let media_h = self.draw_preview_info(pm, state, area, scale, &rows);
        let x = inner_x + 8.0;
        let w = inner_w - 16.0;
        if let Some(col) = item.color_clip {
            fill_rounded_rect(pm, scale, x, cy, w, media_h, 12.0, col);
            stroke_rounded_rect(pm, scale, x, cy, w, media_h, 12.0, 1.0, t.fg.alpha(0.2));
        } else if !item.clip_format.is_empty() {
            let image = state.clip_preview.as_ref()
                .filter(|(id, _)| id == &item.clip_id)
                .and_then(|(_, img)| img.as_ref());
            if let Some(img) = image {
                draw_preview_image(pm, scale, img, x, cy, w, media_h, false);
            } else {
                self.draw_icon_centered(pm, scale, "image", 28.0, px + pw * 0.5,
                    cy + media_h * 0.5, t.dim);
            }
        } else {
            let family = if item.is_code { self.mono_code_family.clone() } else { sans.clone() };
            self.draw_wrapped_text(pm, scale, raw, &family, 13.0, t.fg, x, cy, w,
                (media_h / 19.0).floor() as usize);
        }
    }

    /// Return the height left for content above the information rows.
    pub(super) fn draw_preview_info(
        &mut self, pm: &mut Pixmap, state: &LauncherState, area: PreviewArea,
        scale: f32, rows: &[(&str, String)],
    ) -> f32 {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let PreviewArea { inner_x, inner_w, cy, max_y, .. } = area;
        let height = max_y - cy;
        let row_h = if height < 200.0 { 23.0 } else { 28.0 };
        let count = rows.len().min(((height - 72.0) / row_h).floor() as usize);
        if count == 0 { return height; }
        let info_y = max_y - count as f32 * row_h;
        let x = inner_x + 8.0;
        let w = inner_w - 16.0;
        self.draw_text(pm, scale, "Information", &sans, 11.5, Weight::MEDIUM,
            Style::Normal, None, t.dim, x, info_y - 21.0, w, true);
        for (i, (label, value)) in rows[..count].iter().enumerate() {
            let y = info_y + i as f32 * row_h;
            if i % 2 == 0 {
                fill_rounded_rect(pm, scale, inner_x, y, inner_w, row_h, 6.0, t.fg.alpha(0.04));
            }
            let text_y = y + (row_h - 15.0) * 0.5;
            self.draw_text(pm, scale, label, &sans, 12.0, Weight::NORMAL, Style::Normal,
                None, t.dim, x, text_y, w * 0.4, true);
            let (text, width) = if *label == "Folder" {
                self.elide_middle_path(scale, value, &sans, 12.0, Weight::NORMAL, w * 0.58)
            } else {
                self.elide_text(scale, value, &sans, 12.0, Weight::NORMAL, w * 0.58)
            };
            self.draw_text(pm, scale, &text, &sans, 12.0, Weight::NORMAL, Style::Normal,
                None, t.text_strong, x + w - width, text_y, width + 1.0, false);
        }
        info_y - cy - 36.0
    }

    fn draw_preview_calc(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        area: PreviewArea,
        scale: f32,
    ) {
        let t = &state.theme;
        let mono = self.mono_code_family.clone();
        let PreviewArea {
            inner_x,
            inner_w,
            mut cy,
            ..
        } = area;
        if !item.detail.is_empty() {
            let expr = format!("= {}", item.detail);
            self.draw_wrapped_text(
                pm,
                scale,
                &expr,
                &mono,
                12.0,
                t.dim,
                inner_x,
                cy + 4.0,
                inner_w,
                3,
            );
            cy += 42.0;
        }
        let card_h = 64.0;
        fill_rounded_rect(
            pm,
            scale,
            inner_x,
            cy,
            inner_w,
            card_h,
            7.0,
            t.accent.alpha(if t.is_light { 0.10 } else { 0.12 }),
        );
        stroke_rounded_rect(
            pm,
            scale,
            inner_x + 0.5,
            cy + 0.5,
            inner_w - 1.0,
            card_h - 1.0,
            6.5,
            1.0,
            t.accent.alpha(0.28),
        );
        let (res_elided, _) =
            self.elide_text(scale, &item.name, &mono, 22.0, Weight::SEMIBOLD, inner_w - 20.0);
        self.draw_text(
            pm,
            scale,
            &res_elided,
            &mono,
            22.0,
            Weight::SEMIBOLD,
            Style::Normal,
            None,
            t.accent,
            inner_x + 12.0,
            cy + (card_h - 27.0) * 0.5,
            inner_w - 24.0,
            false,
        );
    }

    fn draw_preview_notice(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        area: PreviewArea,
        scale: f32,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let PreviewArea {
            inner_x,
            inner_w,
            mut cy,
            max_y,
            ..
        } = area;
        if state.qs.privacy {
            self.draw_wrapped_text(
                pm,
                scale,
                "Notification details are hidden while screen sharing.",
                &sans,
                12.5,
                t.dim,
                inner_x,
                cy + 20.0,
                inner_w,
                3,
            );
        } else {
            // Avoid repeating the row's headline verbatim; lead with sender & timestamp header
            // matching the Files & Clipboard preview rhythm, then render the full message body.
            let sender = item
                .detail
                .split(" · ")
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(&item.name);
            let time_part = item.detail.split_once(" · ").map(|(_, t)| t).unwrap_or("");
            let unread = item.badge.eq_ignore_ascii_case("Unread");
            let sub_meta = match (time_part.is_empty(), unread) {
                (false, true) => format!("{time_part} · Unread"),
                (false, false) => time_part.to_string(),
                (true, true) => "Unread".to_string(),
                (true, false) => String::new(),
            };
            self.draw_text(
                pm,
                scale,
                sender,
                &sans,
                14.0,
                Weight::SEMIBOLD,
                Style::Normal,
                None,
                t.text_strong,
                inner_x,
                cy,
                inner_w,
                true,
            );
            cy += 19.0;
            if !sub_meta.is_empty() {
                self.draw_text(
                    pm,
                    scale,
                    &sub_meta,
                    &sans,
                    11.5,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    inner_x,
                    cy,
                    inner_w,
                    true,
                );
                cy += 17.0;
            }
            if !item.body.is_empty() {
                let box_h = (max_y - cy - 4.0).max(56.0);
                fill_rounded_rect(
                    pm,
                    scale,
                    inner_x,
                    cy,
                    inner_w,
                    box_h,
                    6.0,
                    t.fg.alpha(if t.is_light { 0.04 } else { 0.045 }),
                );
                stroke_rounded_rect(
                    pm,
                    scale,
                    inner_x + 0.5,
                    cy + 0.5,
                    inner_w - 1.0,
                    box_h - 1.0,
                    5.5,
                    1.0,
                    t.fg.alpha(0.08),
                );
                let rem_lines = ((box_h - 20.0) / 20.0).floor().max(1.0) as usize;
                self.draw_wrapped_text(
                    pm,
                    scale,
                    &item.body,
                    &sans,
                    13.5,
                    t.fg.alpha(0.92),
                    inner_x + 10.0,
                    cy + 10.0,
                    inner_w - 20.0,
                    rem_lines,
                );
            }
        }
    }

    fn draw_preview_general(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        area: PreviewArea,
        scale: f32,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let PreviewArea {
            inner_x,
            inner_w,
            mut cy,
            max_y,
            ..
        } = area;
        // General inspector (Apps, Windows, Controls, Tmux, SSH, Commands, Emoji)
        if item.kind == ItemKind::Emoji && !item.emoji.is_empty() {
            self.draw_text(
                pm,
                scale,
                &item.emoji,
                &self.emoji_family.clone(),
                36.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.fg,
                inner_x,
                cy,
                48.0,
                false,
            );
            cy += 48.0;
        } else if let Some(img) = state.apps.get_icon(&item.app_icon) {
            blit_image_fit(pm, scale, &img, inner_x, cy, 36.0, 36.0);
            cy += 46.0;
        } else {
            let glyph_col = if item.confirm { t.bar_alert } else { t.accent };
            draw_icon_tile(
                pm,
                scale,
                inner_x,
                cy,
                34.0,
                t.fg.alpha(0.06),
                Some(t.fg.alpha(0.10)),
            );
            self.draw_icon_centered(
                pm,
                scale,
                item.fallback_icon(),
                20.0,
                inner_x + 17.0,
                cy + 17.0,
                glyph_col,
            );
            cy += 44.0;
        }

        let title = item.display_title();
        cy = self.draw_wrapped_text(
            pm,
            scale,
            &title,
            &sans,
            14.5,
            t.text_strong,
            inner_x,
            cy,
            inner_w,
            2,
        );
        cy += 6.0;

        if !item.detail.is_empty() {
            cy = self.draw_wrapped_text(
                pm,
                scale,
                &item.detail,
                &mono,
                11.5,
                t.dim,
                inner_x,
                cy,
                inner_w,
                4,
            );
            cy += 10.0;
        }

        // Command / metadata preview box when applicable
        let extra_cmd = match &item.action {
            ItemAction::LaunchApp(app) => Some(app.command.join(" ")),
            ItemAction::SshConnect { host, .. } => Some(format!("ssh {host}")),
            ItemAction::OpenProject(tm) => Some(tm.path.clone()),
            ItemAction::RexSession(rx) => Some(match &rx.endpoint {
                Some(ep) => format!("rex-rune {}", crate::sources::rex_deep_link(ep, &rx.session_id)),
                None => format!("rex-rune --session {}", rx.session_id),
            }),
            ItemAction::RexCreate {
                name, host_label, ..
            } => {
                let mut parts = vec!["rex".to_string()];
                if host_label != "local" {
                    parts.push("-S".into());
                    parts.push(host_label.clone());
                }
                parts.extend(["session".into(), "new".into()]);
                if !name.is_empty() {
                    parts.push(name.clone());
                }
                Some(parts.join(" "))
            }
            ItemAction::RunShell(cmd) => Some(cmd.clone()),
            _ => None,
        };
        if let Some(cmd) = extra_cmd
            && !cmd.is_empty()
            && cy + 36.0 < max_y
        {
            fill_rounded_rect(pm, scale, inner_x, cy, inner_w, 42.0, 6.0, t.fg.alpha(0.045));
            stroke_rounded_rect(
                pm,
                scale,
                inner_x + 0.5,
                cy + 0.5,
                inner_w - 1.0,
                41.0,
                5.5,
                1.0,
                t.fg.alpha(0.08),
            );
            self.draw_wrapped_text(
                pm,
                scale,
                &cmd,
                &mono,
                11.0,
                t.fg.alpha(0.86),
                inner_x + 9.0,
                cy + 8.0,
                inner_w - 18.0,
                2,
            );
        }
    }
}
