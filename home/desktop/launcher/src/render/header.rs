use super::Renderer;
use super::layout::{
    HitMap, HitTarget, INPUT_H, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout,
};
use super::primitives::fill_rounded_rect;
use crate::state::{LauncherState, Mode};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    pub(super) fn draw_input_bar(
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
        let placeholder_col = t.dim;
        let input_h = INPUT_H as f32;
        let cy = oy + input_h * 0.5;
        let mut input_right = ox + sw - 16.;
        let mut cx = ox + 55.;
        let mut icon = state.mode_icon();
        if state.can_step_back() {
            let leading = LogicalRect {
                x: ox + 15.,
                y: cy - 15.,
                w: 30.,
                h: 30.,
            };
            if state.hovered_back {
                fill_rounded_rect(
                    pixmap,
                    scale,
                    leading.x,
                    leading.y,
                    leading.w,
                    leading.h,
                    6.,
                    t.fg.alpha(0.08),
                );
            }
            hits.targets.push((leading, HitTarget::Back));
            // Make the navigation target explicit, even without hover. Keep the
            // mode visible while typing, when the placeholder disappears.
            self.draw_icon_centered(pixmap, scale, "arrow_back", 20., ox + 30., cy,
                if state.hovered_back { t.fg } else { t.dim });
            if sw >= 480. && !state.locked_section.is_empty() {
                let label = state.mode_label();
                let width = self.measure_text(scale, label, &sans, 13., Weight::MEDIUM, None);
                self.draw_text(pixmap, scale, label, &sans, 13., Weight::MEDIUM, Style::Normal,
                    None, t.dim, cx, cy - 8., width + 2., true);
                cx += width + 17.;
                icon = "chevron_right";
            } else if sw < 400. {
                icon = "";
            }
        } else {
            cx = ox + 20.;
        }
        if !icon.is_empty() {
            let separator = icon == "chevron_right";
            self.draw_icon_centered(pixmap, scale, icon, if separator { 16. } else { 22. },
                cx + 10., cy, if armed { t.bar_alert } else { t.dim });
            cx += if separator { 26. } else { 35. };
        }

        if state.pending_network.is_some() {
            let eye_rect = LogicalRect {
                x: input_right - 26.0,
                y: oy + (input_h - 26.0) * 0.5,
                w: 26.0,
                h: 26.0,
            };
            self.draw_icon_centered(
                pixmap,
                scale,
                if state.show_password {
                    "visibility_off"
                } else {
                    "visibility"
                },
                17.0,
                eye_rect.x + 13.0,
                eye_rect.y + 13.0,
                if state.hovered_eye { t.fg } else { t.dim },
            );
            hits.targets.push((eye_rect, HitTarget::TogglePasswordVis));
            input_right = eye_rect.x - 8.0;
        } else {
            if !state.input.is_empty() && state.action_notice.is_none() {
                let clr_rect = LogicalRect {
                    x: input_right - 26.0,
                    y: oy + (input_h - 26.0) * 0.5,
                    w: 26.0,
                    h: 26.0,
                };
                if state.hovered_clear {
                    fill_rounded_rect(
                        pixmap,
                        scale,
                        clr_rect.x,
                        clr_rect.y,
                        clr_rect.w,
                        clr_rect.h,
                        5.0,
                        t.fg.alpha(0.09),
                    );
                }
                self.draw_icon_centered(
                    pixmap,
                    scale,
                    "close",
                    14.5,
                    clr_rect.x + 13.0,
                    clr_rect.y + 13.0,
                    (if state.hovered_clear { t.fg } else { t.dim }).alpha(frame.clear),
                );
                hits.targets.push((clr_rect, HitTarget::ClearInput));
                input_right = clr_rect.x - 8.0;
            }

            if !state.items.is_empty()
                && input_right - cx > 220.
                && (state.is_loading() || state.scanning_wifi || state.discovering_bt)
            {
                let status = if state.scanning_wifi {
                    "scanning…"
                } else if state.discovering_bt {
                    "discovering…"
                } else {
                    "loading…"
                };
                let sw_txt = self.measure_text(scale, status, &sans, 11.5, Weight::MEDIUM, None);
                let sx = input_right - sw_txt;
                self.draw_text(
                    pixmap,
                    scale,
                    status,
                    &sans,
                    11.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    t.dim,
                    sx,
                    oy + (input_h - 14.5) * 0.5,
                    sw_txt + 2.0,
                    false,
                );
                input_right = sx - 10.0;
            } else if !armed
                && !state.show_help
                && state.panel.is_none()
                && state.input.is_empty()
                && !state.dashboard() // Tab moves between dashboard controls.
                && sw >= 520.
                && (state.mode() == Mode::Search || state.controls_root())
            {
                let label = if state.mode() == Mode::Search {
                    "Commands"
                } else {
                    "Search"
                };
                let width = self.measure_text(scale, label, &sans, 13., Weight::MEDIUM, None);
                let x = input_right - 40. - width;
                self.draw_text(
                    pixmap,
                    scale,
                    label,
                    &sans,
                    13.,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    t.dim,
                    x,
                    cy - 8.,
                    width + 2.,
                    true,
                );
                self.draw_keycap_mono(
                    pixmap,
                    scale,
                    input_right - 32.,
                    cy - 11.,
                    32.,
                    22.,
                    6.,
                    t.fg.alpha(0.02),
                    t.fg.alpha(0.24),
                    "Tab",
                    11.,
                    t.dim,
                );
                hits.targets.push((
                    LogicalRect {
                        x: x - 6.,
                        y: cy - 16.,
                        w: width + 52.,
                        h: 32.,
                    },
                    HitTarget::ToggleActions,
                ));
                input_right = x - 16.;
            }
        }

        // Keep placeholder, query and ghost completion on the same baseline.
        let input_w = (input_right - cx).max(40.0);
        let editorial = self.editorial_family.clone();
        let in_family = if state.appearance == crate::appearance::Appearance::Atelier
            && state.mode() == Mode::Search && state.pending_network.is_none() {
            editorial.as_str()
        } else { sans.as_str() };
        let in_size = state.appearance.metrics().search;
        let in_line_h = (in_size * 1.25).round();
        let in_y = oy + (input_h - in_line_h) * 0.5;

        let show_main_caret = state.panel.is_none() && !state.show_help;
        let caret = t
            .text_strong
            .alpha(if show_main_caret { frame.caret } else { 0. });
        if state.pending_network.is_some() {
            if state.password.is_empty() {
                self.draw_text(
                    pixmap,
                    scale,
                    "Enter Wi-Fi password…",
                    in_family,
                    in_size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    placeholder_col,
                    cx,
                    in_y,
                    input_w,
                    true,
                );
                if show_main_caret {
                    self.draw_caret(
                        pixmap,
                        scale,
                        cx - 2.0,
                        oy + (input_h - 26.0) * 0.5,
                        2.0,
                        26.0,
                        caret,
                    );
                }
            } else {
                let shown = if state.show_password {
                    state.password.clone()
                } else {
                    "•".repeat(state.password.chars().count())
                };
                let caret_x = self.draw_input(
                    pixmap,
                    scale,
                    &shown,
                    in_family,
                    if state.show_password {
                        state.password_cursor
                    } else {
                        state.password[..state.password_cursor].chars().count() * "•".len()
                    },
                    in_size,
                    t.text_strong,
                    cx,
                    in_y,
                    input_w,
                );
                if show_main_caret {
                    self.draw_caret(
                        pixmap,
                        scale,
                        caret_x,
                        oy + (input_h - 26.0) * 0.5,
                        2.0,
                        26.0,
                        caret,
                    );
                }
            }
        } else if let Some(notice) = &state.action_notice {
            // The inbox filter is preserved but not editable in this submenu.
            let title = format!("Actions for {}", if notice.summary.is_empty() {
                &notice.sender
            } else {
                &notice.summary
            });
            let (title, _) = self.elide_text(scale, &title, in_family, in_size, Weight::NORMAL, input_w);
            self.draw_text(
                pixmap, scale, &title, in_family, in_size, Weight::NORMAL, Style::Normal,
                None, t.text_strong, cx, in_y, input_w, true,
            );
        } else if state.input.is_empty() {
            let placeholder = if state.mode() == Mode::Search && input_w < 330. {
                "Search Folio…".into()
            } else {
                state.placeholder()
            };
            let (ph, _) = self.elide_text(
                scale,
                &placeholder,
                in_family,
                in_size,
                Weight::NORMAL,
                input_w,
            );
            self.draw_text(
                pixmap,
                scale,
                &ph,
                in_family,
                in_size,
                Weight::NORMAL,
                Style::Normal,
                None,
                placeholder_col,
                cx,
                in_y,
                input_w,
                true,
            );
            if show_main_caret {
                self.draw_caret(
                    pixmap,
                    scale,
                    cx - 2.0,
                    oy + (input_h - 26.0) * 0.5,
                    2.0,
                    26.0,
                    caret,
                );
            }
        } else {
            let caret_x = self.draw_input(
                pixmap,
                scale,
                &state.input,
                in_family,
                state.cursor,
                in_size,
                t.text_strong,
                cx,
                in_y,
                input_w,
            );
            let sugg = state.suggestion();
            if state.cursor == state.input.len() && !sugg.is_empty() && caret_x + 8.0 < input_right
            {
                self.draw_text(
                    pixmap,
                    scale,
                    &sugg,
                    in_family,
                    in_size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    placeholder_col,
                    caret_x + 2.0,
                    in_y,
                    (input_right - caret_x - 3.0).max(0.0),
                    true,
                );
            }
            if show_main_caret {
                self.draw_caret(
                    pixmap,
                    scale,
                    caret_x,
                    oy + (input_h - 26.0) * 0.5,
                    2.0,
                    26.0,
                    caret,
                );
            }
        }
    }
}
