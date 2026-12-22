use super::Renderer;
use super::layout::{FOOTER_H, HitTarget, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout};
use super::primitives::fill_rect;
use crate::presentation::LauncherView;
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    pub(super) fn draw_footer(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherView,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
        footer: crate::layout::Footer,
    ) {
        let t = state.theme;
        let font = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let y = (SHADOW_PAD_TOP + layout.footer_y) as f32;
        let h = FOOTER_H as f32;
        let cy = y + h * 0.5;
        let armed = !state.armed.is_empty();
        let panel = state.panel.as_ref().filter(|_| frame.panel_alpha >= 0.35);
        // Full-span 1px hairline matching the header divider.
        fill_rect(
            pixmap,
            scale,
            SHADOW_PAD_X as f32 + 1.,
            y,
            layout.sheet_w as f32 - 2.,
            1.,
            t.fg.alpha(if t.is_light { 0.08 } else { 0.07 }),
        );

        let keycap_fill = t.fg.alpha(if t.is_light { 0.075 } else { 0.085 });
        let keycap_border = t.fg.alpha(if t.is_light { 0.15 } else { 0.155 });
        let keycap_fg = t.dim.mix(t.fg, 0.36);
        let muted_lbl = t.dim.mix(t.fg, 0.28);

        let crate::layout::Footer {
            buttons,
            left,
            right,
        } = footer;
        for b in buttons {
            let weight = if b.primary {
                Weight::MEDIUM
            } else {
                Weight::NORMAL
            };
            let shortened;
            let label = if b.shorten {
                shortened = self
                    .elide_text(scale, b.label, &font, 12., weight, b.width)
                    .0;
                shortened.as_str()
            } else {
                b.label
            };
            let color = match b.target {
                HitTarget::ActivateSelected if armed => t.bar_alert,
                HitTarget::ActivateSelected => t.text_strong,
                HitTarget::PanelRow(_) if panel.is_some_and(|p| p.confirming) => t.bar_alert,
                HitTarget::PanelRow(_) => t.text_strong,
                _ => muted_lbl,
            };
            self.draw_text(
                pixmap,
                scale,
                label,
                &font,
                12.,
                weight,
                Style::Normal,
                None,
                color,
                b.rect.x + b.text_pad,
                cy - 7.5,
                b.width + 2.,
                !b.utility,
            );
            if !b.compact {
                self.draw_keycap_mono(
                    pixmap,
                    scale,
                    b.rect.x + b.width + b.cap_pad,
                    cy - 10.,
                    b.cap,
                    20.,
                    5.5,
                    keycap_fill,
                    keycap_border,
                    b.key,
                    10.5,
                    keycap_fg,
                );
            }
        }

        // Render left contextual hints using the EXACT same `Label [Key]` grammar as right actions,
        // dropping segments cleanly if width is tight (never truncating labels mid-word).
        let mut hint = if state.sheet.show_help {
            let (rows, columns) = layout.help_grid();
            if state.help_bindings.as_slice().len() > rows * columns {
                "↑↓  Scroll".into()
            } else {
                String::new()
            }
        } else {
            state.footer_hint.clone()
        };
        // Suppress Scroll preview hint when the entire file preview already fits, reclaiming space for Back.
        if hint == "Alt+↑↓  Scroll preview"
            && let Some(content) = state.file_content
            && layout.file_scroll_limit(content) == 0
        {
            hint = if state.can_step_back {
                "Esc  Back".into()
            } else {
                String::new()
            };
        }
        if state.sheet.dashboard && layout.sheet_w < 480 {
            if hint.starts_with("Space  Toggle ") {
                hint = "Space  Toggle".into();
            } else if hint.starts_with("←→  Volume") {
                hint = "←→  Volume".into();
            } else if hint.starts_with("←→  Brightness") {
                hint = "←→  Brightness".into();
            }
        }
        if !hint.is_empty() && right > left + 24. {
            let mut hx = left;
            for (seg_idx, segment) in hint.split(" · ").enumerate() {
                let seg = segment.trim();
                if seg.is_empty() {
                    continue;
                }
                let gap = if seg_idx > 0 { 14. } else { 0. };
                if let Some((key, label)) = seg.split_once("  ") {
                    let key = key.trim();
                    let label = label.trim();
                    let lw = self.measure_text(scale, label, &font, 12., Weight::NORMAL, None);
                    let parts: Vec<&str> = key
                        .split(" / ")
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                        .collect();
                    let part_widths: Vec<f32> = parts
                        .iter()
                        .map(|p| {
                            (self.measure_text(scale, p, &mono, 10.5, Weight::MEDIUM, None) + 10.)
                                .max(20.)
                        })
                        .collect();
                    let caps_total: f32 = part_widths.iter().sum::<f32>()
                        + (parts.len().saturating_sub(1) as f32) * 4.;
                    let need = gap + lw + 6. + caps_total;
                    if hx + need > right {
                        break;
                    }
                    hx += gap;
                    self.draw_text(
                        pixmap,
                        scale,
                        label,
                        &font,
                        12.,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        if armed { t.bar_alert } else { muted_lbl },
                        hx,
                        cy - 7.5,
                        lw + 2.,
                        false,
                    );
                    let mut kx = hx + lw + 6.;
                    for (part, cap) in parts.iter().zip(part_widths.iter()) {
                        self.draw_keycap_mono(
                            pixmap,
                            scale,
                            kx,
                            cy - 10.,
                            *cap,
                            20.,
                            5.5,
                            keycap_fill,
                            keycap_border,
                            part,
                            10.5,
                            keycap_fg,
                        );
                        kx += *cap + 4.;
                    }
                    hx += lw + 6. + caps_total;
                } else {
                    let lw = self.measure_text(scale, seg, &font, 12., Weight::NORMAL, None);
                    if hx + gap + lw > right {
                        break;
                    }
                    hx += gap;
                    self.draw_text(
                        pixmap,
                        scale,
                        seg,
                        &font,
                        12.,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        if armed { t.bar_alert } else { muted_lbl },
                        hx,
                        cy - 7.5,
                        lw + 2.,
                        false,
                    );
                    hx += lw;
                }
            }
        }
        if let Some(panel) = panel {
            self.draw_action_panel(pixmap, panel, t, layout, scale, frame);
        }
    }
}
