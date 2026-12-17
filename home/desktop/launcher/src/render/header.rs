use super::Renderer;
use super::layout::{
    HitMap, HitTarget, INPUT_H, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout,
};
use super::primitives::{fill_circle, fill_rounded_rect, stroke_rounded_rect};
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

        // Integrated Shortcut Help header: eliminates dual stacked search bars.
        if state.show_help {
            let leading = LogicalRect {
                x: ox + 14.,
                y: cy - 15.,
                w: 30.,
                h: 30.,
            };
            self.draw_icon_centered(pixmap, scale, "arrow_back", 19., ox + 29., cy, t.dim);
            hits.targets.push((leading, HitTarget::ToggleHelp));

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

            let bindings = state.help_bindings();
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
        if state.can_step_back() {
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
            hits.targets.push((leading, HitTarget::Back));
            let leading_icon = if state.controls_root() && !state.hovered_back {
                "search"
            } else {
                "arrow_back"
            };
            self.draw_icon_centered(
                pixmap,
                scale,
                leading_icon,
                19.,
                ox + 29.,
                cy,
                if state.hovered_back { t.fg } else { t.dim },
            );

            // Show one clean, compact context pill when inside a sub-mode or control section.
            // On Commands root (`@`), the segmented switcher already shows "Commands", keeping
            // the caret anchored at the exact same x-coordinate as Search!
            let show_chip = !state.controls_root() && sw >= 420.;
            if show_chip {
                let chip_icon = state.mode_icon();
                let chip_text: String = if let Some(ref ssid) = state.pending_network {
                    ssid.clone()
                } else if !state.locked_section.is_empty() && !state.locked_action.is_empty() {
                    let act = match state.locked_action.as_str() {
                        "connect" => "Networks",
                        "pair" => "Pair",
                        "disconnect" => "Disconnect",
                        "profile" => "Profiles",
                        other => other,
                    };
                    format!("{} › {}", state.mode_label(), act)
                } else {
                    state.mode_label().to_string()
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
                state.mode_icon(),
                20.,
                ox + 29.,
                cy,
                t.dim,
            );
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
                hits.targets.push((clr_rect, HitTarget::ClearInput));
                input_right = clr_rect.x - 8.0;
            }

            if !state.items.is_empty()
                && input_right - cx > 210.
                && (state.is_loading() || state.scanning_wifi || state.discovering_bt)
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
            } else if !armed
                && state.input.is_empty()
                && sw >= 320.
                && (state.mode() == Mode::Search || state.controls_root() || state.dashboard())
            {
                // Unified top-level segmented mode switcher: Search | Commands | Dashboard
                // Keep full unabbreviated labels even on narrow sheets with tighter horizontal padding.
                let compact_tabs = sw < 540.;
                let tabs = [
                    ("Search", "", state.mode() == Mode::Search && !state.dashboard()),
                    ("Commands", "@", state.controls_root()),
                    ("Dashboard", "dashboard", state.dashboard()),
                ];
                let tab_sz = if compact_tabs { 11.0 } else { 12.0 };
                let tab_pad = if compact_tabs { 10.0 } else { 18.0 };
                let mut tab_widths = [0.0_f32; 3];
                let mut tab_xs = [0.0_f32; 3];
                let mut total_w = 6.0_f32;
                for (i, (label, _, _)) in tabs.iter().enumerate() {
                    let tw = self.measure_text(scale, label, &sans, tab_sz, Weight::MEDIUM, None);
                    tab_widths[i] = tw + tab_pad;
                    total_w += tab_widths[i];
                }
                let track_x = input_right - total_w;
                let track_h = if compact_tabs { 26.0 } else { 28.0 };
                let track_y = cy - track_h * 0.5;
                fill_rounded_rect(
                    pixmap,
                    scale,
                    track_x,
                    track_y,
                    total_w,
                    track_h,
                    8.0,
                    t.fg.alpha(if t.is_light { 0.045 } else { 0.045 }),
                );
                stroke_rounded_rect(
                    pixmap,
                    scale,
                    track_x + 0.5,
                    track_y + 0.5,
                    total_w - 1.0,
                    track_h - 1.0,
                    7.5,
                    1.0,
                    t.fg.alpha(0.09),
                );
                let mut tx = track_x + 3.0;
                for i in 0..3 {
                    tab_xs[i] = tx;
                    tx += tab_widths[i];
                }
                // Slide active indicator pill smoothly underneath while active text turns crisp immediately.
                let active_pos = if frame.mode_tab >= 0.0 {
                    frame.mode_tab.clamp(0.0, 2.0)
                } else if state.dashboard() {
                    2.0
                } else if state.controls_root() {
                    1.0
                } else {
                    0.0
                };
                let lo = (active_pos.floor() as usize).min(2);
                let hi = (lo + 1).min(2);
                let frac = (active_pos - lo as f32).clamp(0.0, 1.0);
                let pill_x = tab_xs[lo] + (tab_xs[hi] - tab_xs[lo]) * frac;
                let pill_w = tab_widths[lo] + (tab_widths[hi] - tab_widths[lo]) * frac;
                fill_rounded_rect(
                    pixmap,
                    scale,
                    pill_x,
                    track_y + 3.0,
                    pill_w,
                    track_h - 6.0,
                    5.5,
                    t.accent.mix(t.fg, 0.25).alpha(0.18),
                );
                stroke_rounded_rect(
                    pixmap,
                    scale,
                    pill_x + 0.5,
                    track_y + 3.5,
                    pill_w - 1.0,
                    track_h - 7.0,
                    5.0,
                    1.0,
                    t.accent.alpha(0.32),
                );
                for (i, (label, mode_pref, active)) in tabs.iter().enumerate() {
                    let seg = LogicalRect {
                        x: tab_xs[i],
                        y: track_y + 3.0,
                        w: tab_widths[i],
                        h: track_h - 6.0,
                    };
                    let lw = self.measure_text(scale, label, &sans, tab_sz, Weight::MEDIUM, None);
                    self.draw_text(
                        pixmap,
                        scale,
                        label,
                        &sans,
                        tab_sz,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        if *active {
                            t.text_strong
                        } else {
                            t.dim.mix(t.fg, 0.14)
                        },
                        seg.x + (seg.w - lw) * 0.5,
                        cy - tab_sz * 0.625,
                        lw + 2.0,
                        false,
                    );
                    let target = if *mode_pref == "@" && !state.dashboard() {
                        HitTarget::ToggleActions
                    } else {
                        HitTarget::SwitchMode(mode_pref)
                    };
                    hits.targets.push((seg, target));
                }
                input_right = track_x - if compact_tabs { 10.0 } else { 14.0 };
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
            state.panel.is_none() && !state.show_help && !state.dashboard() && !armed;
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
            let title = format!(
                "Actions for {}",
                if notice.summary.is_empty() {
                    &notice.sender
                } else {
                    &notice.summary
                }
            );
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
            let ph_x = if show_main_caret { cx + 3.0 } else { cx };
            let ph_w = (input_right - ph_x).max(24.0);
            let full_ph = state.placeholder();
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
                "Search apps…".into()
            } else {
                "Search…".into()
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
                    oy + (input_h - 24.0) * 0.5,
                    2.0,
                    24.0,
                    caret,
                );
            }
        }
    }
}
