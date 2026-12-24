use super::Renderer;
use super::layout::{
    INPUT_H, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout,
};
use super::primitives::{fill_circle, fill_rounded_rect, stroke_rounded_rect};
use crate::presentation::LauncherView;
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    pub(super) fn draw_input_bar(
        &mut self,
        pixmap: &mut Pixmap,
        state: &LauncherView,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) {
        let ox = SHADOW_PAD_X as f32;
        let oy = (SHADOW_PAD_TOP + layout.input_y) as f32;
        let sw = layout.sheet_w as f32;
        let t = state.theme;
        let armed = !state.armed.is_empty();
        let sans = self.sans_family.clone();
        let placeholder_col = t.dim;
        let input_h = INPUT_H as f32;
        let cy = oy + input_h * 0.5;
        let (actions, trailing) = layout.input_controls(state.has_actions);
        let mut input_right = trailing.x + trailing.w;
        if let Some(rect) = actions {
            let fill = if state.hovered_actions { 0.14 } else { 0.06 };
            fill_rounded_rect(pixmap, scale, rect.x, rect.y, rect.w, rect.h, 8., t.fg.alpha(fill));
            self.draw_icon_centered(pixmap, scale, "more_horiz", 21., rect.x + rect.w / 2., cy, t.fg);
        }

        // Integrated Shortcut Help header: eliminates dual stacked search bars.
        if state.sheet.show_help {
            self.draw_icon_centered(pixmap, scale, "arrow_back", 19., ox + 29., cy, t.dim);

            let mut cx = ox + 52.;
            // Compact "Shortcuts" pill chip with keyboard icon matching every sibling context chip.
            if sw >= 440. {
                let chip_label = "Shortcuts";
                let lw = self.measure_text(scale, chip_label, &sans, 12.5, Weight::MEDIUM, None);
                let chip_w = lw + 20. + 16.;
                fill_rounded_rect(
                    pixmap,
                    scale,
                    cx,
                    cy - 12.5,
                    chip_w,
                    25.,
                    7.,
                    t.fg.alpha(0.065),
                );
                stroke_rounded_rect(
                    pixmap,
                    scale,
                    cx + 0.5,
                    cy - 12.,
                    chip_w - 1.,
                    24.,
                    6.5,
                    1.,
                    t.fg.alpha(0.11),
                );
                self.draw_icon_centered(
                    pixmap,
                    scale,
                    "keyboard",
                    14.5,
                    cx + 15.,
                    cy,
                    t.dim,
                );
                self.draw_text(
                    pixmap,
                    scale,
                    chip_label,
                    &sans,
                    12.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    t.fg,
                    cx + 28.,
                    cy - 7.5,
                    lw + 2.,
                    true,
                );
                cx += chip_w + 12.;
            }

            let bindings = state.help_bindings.as_slice();
            let (rows, columns) = layout.help_grid();
            let capacity = (rows * columns).max(1);
            let first = state.help_offset.min(bindings.len().saturating_sub(capacity));
            let last = (first + capacity).min(bindings.len());
            let count_txt = if bindings.is_empty() {
                "0 results".into()
            } else if bindings.len() > capacity {
                format!("{}–{} of {}", first + 1, last, bindings.len())
            } else {
                format!("{} shortcuts", bindings.len())
            };
            let cw = self.measure_text(scale, &count_txt, &sans, 12.0, Weight::NORMAL, None);
            if input_right - cx > cw + 140. {
                let count_x = input_right - cw;
                self.draw_text(
                    pixmap,
                    scale,
                    &count_txt,
                    &sans,
                    12.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    count_x,
                    cy - 7.5,
                    cw + 2.,
                    false,
                );
                input_right = count_x - 14.;
            }

            let input_w = (input_right - cx).max(40.);
            let in_size = 19.0_f32;
            let in_y = oy + (input_h - (in_size * 1.25).round()) * 0.5;
            let empty = state.help_query.is_empty();
            let caret_x = if empty {
                self.draw_text(
                    pixmap,
                    scale,
                    "Filter shortcuts by key or action…",
                    &sans,
                    in_size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    placeholder_col,
                    cx + 3.,
                    in_y,
                    (input_w - 3.).max(20.),
                    true,
                );
                cx
            } else {
                self.draw_input(
                    pixmap,
                    scale,
                    &state.help_query,
                    state.help_query.len(),
                    in_size,
                    t.text_strong,
                    cx,
                    in_y,
                    input_w,
                )
            };
            self.draw_caret(
                pixmap,
                scale,
                caret_x,
                oy + (input_h - 24.) * 0.5,
                2.,
                24.,
                t.text_strong.alpha(frame.caret),
            );
            return;
        }

        // Fixed leading slot at ox + 14..44 so text origin NEVER jumps between Search & Commands.
        let mut cx = ox + 52.;
        if state.can_step_back {
            let leading = LogicalRect {
                x: ox + 14.,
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
                    7.,
                    t.fg.alpha(0.08),
                );
            }
            self.draw_icon_centered(
                pixmap,
                scale,
                "arrow_back",
                19.,
                ox + 29.,
                cy,
                if state.hovered_back { t.fg } else { t.dim },
            );

            if !state.sheet.controls_root && !state.sheet.dashboard && sw >= 420. {
                let chip_icon = state.mode_icon;
                let chip_text: String = if let Some(ref ssid) = state.pending_network {
                    ssid.to_string()
                } else if !state.locked_section.is_empty() && !state.locked_action.is_empty() {
                    let act = match state.locked_action.as_str() {
                        "connect" => "Networks",
                        "pair" => "Pair",
                        "disconnect" => "Disconnect",
                        "profile" => "Profiles",
                        "new" => "New session",
                        other => other,
                    };
                    format!("{} › {}", state.mode_label, act)
                } else {
                    state.mode_label.to_string()
                };
                let label_w = self.measure_text(scale, &chip_text, &sans, 12.5, Weight::MEDIUM, None);
                let has_icon = !chip_icon.is_empty();
                let icon_space = if has_icon { 20. } else { 0. };
                let chip_w = (label_w + icon_space + 16.).min((sw * 0.44).max(96.));
                let chip_bg = t.fg.alpha(0.065);
                let chip_border = t.fg.alpha(0.11);
                fill_rounded_rect(pixmap, scale, cx, cy - 12.5, chip_w, 25., 7., chip_bg);
                stroke_rounded_rect(
                    pixmap,
                    scale,
                    cx + 0.5,
                    cy - 12.,
                    chip_w - 1.,
                    24.,
                    6.5,
                    1.,
                    chip_border,
                );
                let mut tx = cx + 8.;
                if has_icon {
                    self.draw_icon_centered(
                        pixmap,
                        scale,
                        chip_icon,
                        14.5,
                        tx + 7.,
                        cy,
                        t.dim,
                    );
                    tx += 20.;
                }
                let avail_lbl = (chip_w - (tx - cx) - 8.).max(20.);
                let (elided_lbl, _) =
                    self.elide_text(scale, &chip_text, &sans, 12.5, Weight::MEDIUM, avail_lbl);
                self.draw_text(
                    pixmap,
                    scale,
                    &elided_lbl,
                    &sans,
                    12.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    if state.pending_network.is_some() { t.text_strong } else { t.fg },
                    tx,
                    cy - 7.5,
                    avail_lbl + 2.,
                    true,
                );
                cx += chip_w + 12.;
            }
        } else {
            self.draw_icon_centered(
                pixmap,
                scale,
                state.mode_icon,
                20.,
                ox + 29.,
                cy,
                t.dim,
            );
        }

        if state.pending_network.is_some() {
            let eye_rect = trailing;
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
            input_right = eye_rect.x - 8.0;
        } else {
            if !state.input.is_empty() && state.action_notice.is_none() {
                let clr_rect = trailing;
                if state.hovered_clear {
                    fill_rounded_rect(
                        pixmap,
                        scale,
                        clr_rect.x,
                        clr_rect.y,
                        clr_rect.w,
                        clr_rect.h,
                        6.0,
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
                input_right = clr_rect.x - 8.0;
            }

            if let Some(position) = state.result_position(layout.sheet_w, layout.max_rows) {
                let width = self.measure_text(scale, &position, &sans, 12., Weight::NORMAL, None);
                input_right -= width + 2.;
                self.draw_text(
                    pixmap, scale, &position, &sans, 12., Weight::NORMAL, Style::Normal,
                    None, t.dim.mix(t.fg, 0.28), input_right, cy - 7.5, width + 2., false,
                );
                input_right -= 12.;
            }

            if !state.sheet.items.is_empty()
                && input_right - cx > 210.
                && (state.is_loading || state.scanning_wifi || state.discovering_bt)
            {
                let status = if state.scanning_wifi {
                    "Scanning"
                } else if state.discovering_bt {
                    "Discovering"
                } else {
                    "Loading"
                };
                let sw_txt = self.measure_text(scale, status, &sans, 11.5, Weight::MEDIUM, None);
                let pill_w = sw_txt + 26.;
                let sx = input_right - pill_w;
                fill_rounded_rect(
                    pixmap,
                    scale,
                    sx,
                    cy - 11.,
                    pill_w,
                    22.,
                    11.,
                    t.accent.alpha(0.10),
                );
                fill_circle(pixmap, scale, sx + 10., cy, 2.5, t.accent);
                self.draw_text(
                    pixmap,
                    scale,
                    status,
                    &sans,
                    11.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    t.dim.mix(t.fg, 0.35),
                    sx + 17.,
                    cy - 7.,
                    sw_txt + 2.0,
                    false,
                );
                input_right = sx - 10.0;
            }
        }

        // Keep placeholder, query and ghost completion on the same baseline.
        let input_w = (input_right - cx).max(40.0);
        let in_family: &str = &sans;
        let in_size: f32 = if sw < 440. { 18.0 } else { 20.0 };
        let in_line_h = (in_size * 1.25).round();
        let in_y = oy + (input_h - in_line_h) * 0.5;

        // On Dashboard focus belongs to bento controls; while armed, focus belongs to the confirmation.
        let show_main_caret =
            state.panel.is_none() && !state.sheet.show_help && !state.sheet.dashboard && !armed;
        let caret = t
            .text_strong
            .alpha(if show_main_caret { frame.caret } else { 0. });
        if state.pending_network.is_some() {
            if state.password.is_empty() {
                self.draw_text(
                    pixmap,
                    scale,
                    "Wi-Fi password",
                    in_family,
                    in_size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    placeholder_col,
                    cx + 3.0,
                    in_y,
                    (input_w - 3.0).max(20.0),
                    true,
                );
                if show_main_caret {
                    self.draw_caret(
                        pixmap,
                        scale,
                        cx,
                        oy + (input_h - 24.0) * 0.5,
                        2.0,
                        24.0,
                        caret,
                    );
                }
            } else if state.show_password {
                let caret_x = self.draw_input(
                    pixmap,
                    scale,
                    &state.password,
                    state.password_cursor,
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
                        oy + (input_h - 24.0) * 0.5,
                        2.0,
                        24.0,
                        caret,
                    );
                }
            } else {
                let total_dots = state.password.chars().count();
                let cursor_dots = state.password[..state.password_cursor].chars().count();
                let step = 10.5_f32;
                let max_dots = ((input_w - 8.0) / step).floor().max(1.0) as usize;
                let start = cursor_dots.saturating_sub(max_dots);
                let visible = total_dots.saturating_sub(start).min(max_dots);
                let dot_cy = oy + input_h * 0.5;
                for i in 0..visible {
                    fill_circle(
                        pixmap,
                        scale,
                        cx + 4.0 + i as f32 * step,
                        dot_cy,
                        3.1,
                        t.text_strong,
                    );
                }
                let caret_x = cx + (cursor_dots.saturating_sub(start) as f32) * step + 3.0;
                if show_main_caret {
                    self.draw_caret(
                        pixmap,
                        scale,
                        caret_x.min(cx + input_w - 2.0),
                        oy + (input_h - 24.0) * 0.5,
                        2.0,
                        24.0,
                        caret,
                    );
                }
            }
        } else if let Some(notice) = &state.action_notice {
            // The inbox filter is preserved but not editable in this submenu.
            let title = format!("Actions for {notice}");
            let (title, _) =
                self.elide_text(scale, &title, in_family, in_size, Weight::NORMAL, input_w);
            self.draw_text(
                pixmap,
                scale,
                &title,
                in_family,
                in_size,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.text_strong,
                cx,
                in_y,
                input_w,
                true,
            );
        } else if state.input.is_empty() {
            // Reserve the caret gap even when Actions takes focus. Dashboard has no caret.
            let ph_x = if state.sheet.dashboard { cx } else { cx + 3.0 };
            let ph_w = (input_right - ph_x).max(24.0);
            let full_ph = state.placeholder.as_str();
            let placeholder = if self.measure_text(
                scale,
                &full_ph,
                in_family,
                in_size,
                Weight::NORMAL,
                None,
            ) <= ph_w
            {
                full_ph
            } else if self.measure_text(
                scale,
                "Search apps…",
                in_family,
                in_size,
                Weight::NORMAL,
                None,
            ) <= ph_w
            {
                "Search apps…"
            } else {
                "Search…"
            };
            let (ph, _) = self.elide_text(
                scale,
                &placeholder,
                in_family,
                in_size,
                Weight::NORMAL,
                ph_w,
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
                ph_x,
                in_y,
                ph_w,
                true,
            );
            if show_main_caret {
                self.draw_caret(
                    pixmap,
                    scale,
                    cx,
                    oy + (input_h - 24.0) * 0.5,
                    2.0,
                    24.0,
                    caret,
                );
            }
        } else {
            let caret_x = self.draw_input(
                pixmap,
                scale,
                &state.input,
                state.cursor,
                in_size,
                t.text_strong,
                cx,
                in_y,
                input_w,
            );
            let sugg = &state.suggestion;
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
                    oy + (input_h - 24.0) * 0.5,
                    2.0,
                    24.0,
                    caret,
                );
            }
        }
    }
}
