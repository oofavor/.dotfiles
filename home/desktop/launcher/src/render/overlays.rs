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
    /// Which-Key style floating keyboard shortcuts overlay (`Ctrl+/`).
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

        let pad_x = 18.0;
        let pad_y = 12.0;
        let x = ox + pad_x;
        let y = body_top + pad_y;
        let w = (sw - pad_x * 2.0).max(240.0);
        let h = (body_h - pad_y * 2.0).max(120.0);
        let surface = t.panel_bg.mix(t.fg, if t.is_light { 0.01 } else { 0.055 });

        for (spread, alpha) in [(10.0, 0.06), (5.0, 0.11), (2.0, 0.18)] {
            fill_rounded_rect(
                pm,
                scale,
                x - spread,
                y + 3.0 - spread,
                w + spread * 2.0,
                h + spread * 2.0,
                10.0 + spread,
                Rgba::new(0, 0, 0, 255).alpha(alpha),
            );
        }
        fill_rounded_rect(pm, scale, x, y, w, h, 10.0, surface);
        stroke_rounded_rect(
            pm,
            scale,
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            9.5,
            1.0,
            t.accent.alpha(0.32),
        );
        hits.targets
            .push((LogicalRect { x, y, w, h }, HitTarget::HelpBody));

        let bindings = state.help_bindings();
        let (rows, columns) = layout.help_grid();
        let capacity = columns * rows;
        let first = state.help_offset.min(bindings.len().saturating_sub(capacity));
        let last = (first + capacity).min(bindings.len());
        let count = if bindings.is_empty() { "0".into() } else {
            format!("{}–{}/{}", first + 1, last, bindings.len())
        };
        let empty = state.help_query.is_empty();
        let caret = self.draw_input(
            pm, scale,
            if empty { "Find shortcuts…" } else { &state.help_query },
            &sans, state.help_query.len(), 13., if empty { t.dim } else { t.fg },
            x + 14., y + 7., w - 105.,
        );
        self.draw_caret(pm, scale, caret, y + 7., 2., 16., t.text_strong.alpha(frame.caret));
        self.draw_text(pm, scale, &count, &mono, 11., Weight::MEDIUM, Style::Normal,
            None, t.accent, x + w - 82., y + 8., 76., true);
        fill_rect(pm, scale, x + 1., y + 30., w - 2., 1., t.fg.alpha(0.09));
        if bindings.is_empty() {
            self.draw_text(pm, scale, "No matches. Try a key or action.", &sans, 12., Weight::NORMAL,
                Style::Normal, None, t.dim, x + 12., y + 42., w - 24., true);
        }
        let column_w = (w - 12.) / columns as f32;
        // Balance a short final page instead of leaving one column half empty.
        let per_column = (last - first).div_ceil(columns).max(1);
        for (i, &(_, key, label)) in bindings[first..last].iter().enumerate() {
            let cx = x + 12. + (i / per_column) as f32 * column_w;
            let cy = y + 36. + (i % per_column) as f32 * 23.;
            let kw = self.measure_text(scale, key, &mono, 10.5, Weight::MEDIUM, None) + 10.;
            self.draw_keycap_mono(pm, scale, cx, cy, kw, 18., 3.5, t.accent.alpha(0.1),
                t.accent.alpha(0.22), key, 10.5, t.accent);
            self.draw_text(pm, scale, label, &sans, 11.5, Weight::NORMAL, Style::Normal,
                None, t.fg, cx + 98., cy + 1.5, column_w - 106., true);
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
        let row_h = 30.0;
        let width = (layout.sheet_w as f32 - 24.0).min(340.0);
        let x = SHADOW_PAD_X as f32 + layout.sheet_w as f32 - width - 10.0;
        let bottom = (SHADOW_PAD_TOP + layout.footer_y) as f32 - 8.0 + frame.panel_offset;
        let capacity = layout.panel_capacity();
        let count = panel.len().clamp(1, capacity);
        let first = panel.viewport_start(capacity);
        let height = 74.0 + count as f32 * row_h;
        let y = bottom - height;
        let surface = t.panel_bg.mix(t.fg, if t.is_light { 0.015 } else { 0.065 });
        for (spread, alpha) in [(9.0, 0.045), (5.0, 0.085), (2.0, 0.14)] {
            fill_rounded_rect(
                pm,
                scale,
                x - spread,
                y + 3.0 - spread,
                width + spread * 2.0,
                height + spread * 2.0,
                10.0 + spread,
                Rgba::new(0, 0, 0, 255).alpha(alpha),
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
            t.accent.alpha(0.28),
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

        let hdr = panel.title.to_uppercase();
        let (title, _) = self.elide_text(scale, &hdr, &mono, 10.0, Weight::BOLD, width - 72.0);
        self.draw_text(
            pm,
            scale,
            &title,
            &mono,
            10.0,
            Weight::BOLD,
            Style::Normal,
            Some(0.6),
            t.dim,
            x + 14.0,
            y + 10.0,
            width - 68.0,
            true,
        );
        if panel.len() > capacity {
            let position = format!("{}/{}", panel.selected + 1, panel.len());
            self.draw_text(
                pm,
                scale,
                &position,
                &mono,
                10.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.accent,
                x + width - 44.0,
                y + 10.0,
                40.0,
                true,
            );
        }
        for i in first..first + count {
            let ry = y + 30.0 + (i - first) as f32 * row_h;
            let Some(choice) = panel.choice(i) else {
                self.draw_text(
                    pm,
                    scale,
                    panel.empty_message(),
                    &mono,
                    12.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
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
                    width - 12.0,
                    row_h,
                    5.0,
                    if choice.danger {
                        t.bar_alert.alpha(0.16)
                    } else {
                        t.accent.alpha(if t.is_light { 0.11 } else { 0.14 })
                    },
                );
                fill_rounded_rect(
                    pm,
                    scale,
                    x + 7.5,
                    ry + 5.0,
                    2.0,
                    row_h - 10.0,
                    1.0,
                    if choice.danger { t.bar_alert } else { t.accent },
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
                    if choice.danger { t.bar_alert } else { t.accent }
                } else if choice.danger {
                    t.bar_alert
                } else {
                    t.dim
                },
            );
            let confirm = selected && panel.confirming;
            let label = if confirm {
                format!("Confirm {}", choice.label)
            } else {
                choice.label.clone()
            };
            let right = if selected {
                40.0
            } else if choice.shortcut.is_empty() {
                14.0
            } else {
                74.0
            };
            let available = width - 40.0 - right;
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
                if selected && !choice.danger {
                    t.text_strong
                } else {
                    color
                },
                x + 40.0,
                ry + (row_h - 16.0) * 0.5,
                available,
                true,
            );
            if selected {
                draw_return_glyph(
                    pm,
                    scale,
                    x + width - 22.0,
                    ry + row_h * 0.5,
                    if choice.danger { t.bar_alert } else { t.accent },
                );
            } else if !choice.shortcut.is_empty() {
                self.draw_keycap_mono(
                    pm,
                    scale,
                    x + width - 66.0,
                    ry + (row_h - 18.0) * 0.5,
                    54.0,
                    18.0,
                    4.0,
                    t.fg.alpha(0.06),
                    t.fg.alpha(0.1),
                    choice.shortcut,
                    10.0,
                    t.dim,
                );
            }
            hits.targets.push((
                LogicalRect {
                    x: x + 6.0,
                    y: ry,
                    w: width - 12.0,
                    h: row_h,
                },
                HitTarget::PanelRow(i),
            ));
        }
        fill_rect(
            pm,
            scale,
            x + 1.0,
            bottom - 38.0,
            width - 2.0,
            1.0,
            t.fg.alpha(0.11),
        );
        self.draw_icon_centered(
            pm,
            scale,
            "chevron_right",
            17.0,
            x + 17.0,
            bottom - 19.0,
            t.accent,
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
            &font,
            if empty { 0 } else { query.len() },
            12.5,
            if empty { t.dim } else { t.fg },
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
            t.text_strong.alpha(frame.caret),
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
