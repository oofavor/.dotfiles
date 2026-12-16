use super::Renderer;
use super::layout::{
    FOOTER_H, HitMap, HitTarget, LogicalRect, MIN_PREVIEW_WIDTH, SHADOW_PAD_TOP, SHADOW_PAD_X,
    SheetLayout,
};
use super::primitives::{fill_rounded_rect, stroke_rounded_rect};
use crate::state::{LauncherState, Mode};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    pub(super) fn draw_footer(
        &mut self,
        pixmap: &mut Pixmap,
        hits: &mut HitMap,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) {
        let t = &state.theme;
        let font = self.sans_family.clone();
        let y = (SHADOW_PAD_TOP + layout.footer_y) as f32;
        let h = FOOTER_H as f32;
        let cy = y + h * 0.5;
        let mut left = SHADOW_PAD_X as f32 + 10.;
        let edge = (SHADOW_PAD_X + layout.sheet_w) as f32 - 10.;
        let mut right = edge;
        let armed = !state.armed.is_empty();
        let prompt = state.pending_network.is_some();
        let panel = state.panel.as_ref();
        let normal = !armed && !prompt && !state.show_help && panel.is_none();

        let pill = |pm: &mut Pixmap, x: f32, width: f32| {
            fill_rounded_rect(pm, scale, x, cy - 19., width, 38., 19., t.fg.alpha(0.045));
            stroke_rounded_rect(
                pm,
                scale,
                x + 0.5,
                cy - 18.5,
                width - 1.,
                37.,
                18.5,
                1.,
                t.fg.alpha(0.20),
            );
        };
        if normal {
            for (icon, target) in [
                ("help", HitTarget::ToggleHelp),
                ("vertical_split", HitTarget::TogglePreview),
            ] {
                let preview = matches!(target, HitTarget::TogglePreview);
                if preview && (state.dashboard() || layout.sheet_w < MIN_PREVIEW_WIDTH || !state.can_preview()) {
                    continue;
                }
                pill(pixmap, left, 38.);
                self.draw_icon_centered(
                    pixmap,
                    scale,
                    icon,
                    18.,
                    left + 19.,
                    cy,
                    if preview && layout.preview_w > 0 {
                        t.accent
                    } else {
                        t.dim
                    },
                );
                hits.targets.push((
                    LogicalRect {
                        x: left,
                        y,
                        w: 38.,
                        h,
                    },
                    target,
                ));
                left += 44.;
            }
        }
        let primary = state.primary_action_label();
        let mut buttons = Vec::with_capacity(2);
        if state.show_help {
            buttons.push(("Close", "Ctrl+/", HitTarget::ToggleHelp));
        } else if state.dashboard() {
            if !primary.is_empty() {
                buttons.push((primary.as_str(), "↵", HitTarget::ActivateSelected));
            }
        } else if let Some(menu) = panel {
            if menu.confirming {
                buttons.push(("Cancel", "Ctrl+H", HitTarget::PanelBack));
            } else if menu.has_parent() {
                buttons.push(("Back", "Ctrl+H", HitTarget::PanelBack));
            }
            buttons.push(("Close menu", "Alt+↵", HitTarget::TogglePanel));
        } else {
            if state.armed == "Delete" {
                buttons.push(("Confirm delete", "Shift+↵", HitTarget::ConfirmDelete));
            } else if !primary.is_empty() {
                buttons.push((primary.as_str(), "↵", HitTarget::ActivateSelected));
            }
            if armed || prompt {
                buttons.push(("Cancel", "Ctrl+H", HitTarget::Back));
            } else if state.has_actions() {
                buttons.push(("Actions", "Alt+↵", HitTarget::TogglePanel));
            } else if (layout.sheet_w < 520 || !state.input.is_empty())
                && (state.mode() == Mode::Search || state.controls_root())
            {
                let label = if state.controls_root() {
                    "Search"
                } else {
                    "Commands"
                };
                buttons.push((label, "Tab", HitTarget::ToggleActions));
            }
        }
        // Keep both actions clickable on narrow sheets. Drop shortcut caps
        // before shortening a long primary label; never drop Cancel or Actions.
        let mono = self.mono_code_family.clone();
        let available = right - left - 6.;
        let mut fitted = Vec::with_capacity(2);
        let mut total = 0.;
        for (label, key, target) in buttons {
            let width = self.measure_text(scale, label, &font, 13., Weight::MEDIUM, None);
            let cap =
                (self.measure_text(scale, key, &mono, 11., Weight::MEDIUM, None) + 10.).max(20.);
            total += width + cap + 32.;
            fitted.push((label, key, target, width, cap));
        }
        if !fitted.is_empty() {
            let compact = total > available;
            if compact {
                total = fitted.iter().map(|(_, _, _, w, _)| w + 24.).sum();
            }
            right -= total.min(available);
            pill(pixmap, right, edge - right);
            let mut x = right;
            for (index, (label, key, target, mut width, cap)) in fitted.into_iter().enumerate() {
                let shortened;
                let label = if index == 0 && total > available {
                    width -= total - available;
                    shortened = self.elide_text(scale, label, &font, 13., Weight::MEDIUM, width).0;
                    shortened.as_str()
                } else {
                    label
                };
                let button_w = width + if compact { 24. } else { cap + 32. };
                let color = match target {
                    HitTarget::ActivateSelected if armed => t.bar_alert,
                    HitTarget::ActivateSelected => t.fg,
                    _ => t.dim,
                };
                self.draw_text(
                    pixmap,
                    scale,
                    label,
                    &font,
                    13.,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    color,
                    x + 12.,
                    cy - 8.,
                    width + 2.,
                    true,
                );
                if !compact {
                    self.draw_keycap_mono(
                        pixmap,
                        scale,
                        x + width + 20.,
                        cy - 10.,
                        cap,
                        20.,
                        6.,
                        t.fg.alpha(0.02),
                        t.fg.alpha(0.24),
                        key,
                        11.,
                        t.dim,
                    );
                }
                hits.targets.push((
                    LogicalRect {
                        x,
                        y,
                        w: button_w,
                        h,
                    },
                    target,
                ));
                x += button_w;
            }
            right -= 10.;
        }
        let hint = if state.show_help {
            let (rows, columns) = layout.help_grid();
            if state.help_bindings().len() > rows * columns {
                "↑↓  Scroll".into()
            } else {
                String::new()
            }
        } else {
            state.footer_hint()
        };
        if !hint.is_empty() && right > left {
            let (text, _) = self.elide_text(scale, &hint, &font, 12., Weight::NORMAL, right - left);
            self.draw_text(
                pixmap,
                scale,
                &text,
                &font,
                12.,
                Weight::NORMAL,
                Style::Normal,
                None,
                if armed { t.bar_alert } else { t.dim },
                left,
                cy - 7.5,
                right - left,
                true,
            );
        }
        if let Some(panel) = panel {
            self.draw_action_panel(pixmap, hits, panel, t, layout, scale, frame);
        }
    }
}
