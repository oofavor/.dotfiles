use super::Renderer;
use super::layout::{
    HitMap, HitTarget, INPUT_H, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout,
};
use super::primitives::{fill_rect, fill_rounded_rect, stroke_rounded_rect};
use crate::config::Rgba;
use crate::state::{ItemKind, LauncherState};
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
        let mono = self.mono_code_family.clone();
        let placeholder_col = if t.is_light {
            Rgba::from_hex("#74716b")
        } else {
            Rgba::from_hex("#a1a1ab")
        };

        // ── 1. Top Search / Input Bar (52pt, Telescope × fzf) ────────────
        let input_h = INPUT_H as f32;
        let mut cx = ox + 16.0;
        let right_edge = ox + sw - 14.0;

        // Leading back button when inside a sub-mode or password prompt
        if state.can_step_back() {
            let btn_rect = LogicalRect {
                x: ox + 12.0,
                y: oy + (input_h - 24.0) * 0.5,
                w: 24.0,
                h: 24.0,
            };
            let btn_bg = if state.hovered_back {
                t.fg.alpha(if t.is_light { 0.09 } else { 0.11 })
            } else {
                t.fg.alpha(if t.is_light { 0.045 } else { 0.055 })
            };
            fill_rounded_rect(
                pixmap, scale, btn_rect.x, btn_rect.y, btn_rect.w, btn_rect.h, 5.0, btn_bg,
            );
            self.draw_icon_centered(
                pixmap,
                scale,
                "arrow_back",
                14.5,
                btn_rect.x + 12.0,
                btn_rect.y + 12.0,
                if armed {
                    t.bar_alert
                } else if state.hovered_back {
                    t.fg
                } else {
                    t.dim
                },
            );
            hits.targets.push((btn_rect, HitTarget::Back));
            cx = btn_rect.x + btn_rect.w + 8.0;
        }

        // Path-style monospace breadcrumbs (e.g. `@ / wi-fi / connect`)
        let path_crumbs = state.context_path();
        if !path_crumbs.is_empty() {
            for (idx, seg) in path_crumbs.iter().enumerate() {
                if idx > 0 {
                    let slash_w = self.measure_text("/", &mono, 12.0, Weight::NORMAL, None);
                    self.draw_text(
                        pixmap,
                        scale,
                        "/",
                        &mono,
                        12.0,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim.alpha(0.55),
                        cx,
                        oy + (input_h - 15.0) * 0.5,
                        slash_w + 2.0,
                        false,
                    );
                    cx += slash_w + 6.0;
                }
                let (elided, tw) = self.elide_text(seg, &mono, 12.0, Weight::MEDIUM, 150.0);
                let is_root = idx == 0;
                let ch = 22.0;
                let cy = oy + (input_h - ch) * 0.5;
                if is_root {
                    let cw = tw + 12.0;
                    fill_rounded_rect(
                        pixmap,
                        scale,
                        cx,
                        cy,
                        cw,
                        ch,
                        4.5,
                        t.accent.alpha(if t.is_light { 0.11 } else { 0.14 }),
                    );
                    stroke_rounded_rect(
                        pixmap,
                        scale,
                        cx + 0.5,
                        cy + 0.5,
                        cw - 1.0,
                        ch - 1.0,
                        4.0,
                        1.0,
                        t.accent.alpha(if t.is_light { 0.24 } else { 0.28 }),
                    );
                    self.draw_text(
                        pixmap,
                        scale,
                        &elided,
                        &mono,
                        12.0,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        t.accent,
                        cx + 6.0,
                        cy + (ch - 15.0) * 0.5,
                        cw - 12.0,
                        false,
                    );
                    hits.targets.push((
                        LogicalRect {
                            x: cx,
                            y: cy,
                            w: cw,
                            h: ch,
                        },
                        HitTarget::Breadcrumb(idx),
                    ));
                    cx += cw + 6.0;
                } else {
                    let cw = tw + 4.0;
                    let col = if idx + 1 == path_crumbs.len() {
                        t.fg
                    } else {
                        t.dim
                    };
                    self.draw_text(
                        pixmap,
                        scale,
                        &elided,
                        &mono,
                        12.0,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        col,
                        cx + 2.0,
                        cy + (ch - 15.0) * 0.5,
                        tw + 2.0,
                        false,
                    );
                    hits.targets.push((
                        LogicalRect {
                            x: cx,
                            y: cy,
                            w: cw,
                            h: ch,
                        },
                        HitTarget::Breadcrumb(idx),
                    ));
                    cx += cw + 6.0;
                }
            }
            cx += 2.0;
        }

        let prompt_col = if armed { t.bar_alert } else { t.accent };
        self.draw_icon_centered(
            pixmap,
            scale,
            "chevron_right",
            19.0,
            cx + 5.0,
            oy + input_h * 0.5,
            prompt_col,
        );
        cx += 18.0;

        // Right side of input bar (right-to-left): Eye / Clear × / Split Preview toggle / fzf N/M counter
        let mut input_right = right_edge;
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
            if layout.sheet_w >= super::layout::MIN_PREVIEW_WIDTH && state.can_preview() && !state.show_help {
                // Split preview toggle button (p / Alt+P)
                let prev_rect = LogicalRect {
                    x: input_right - 24.0,
                    y: oy + (input_h - 24.0) * 0.5,
                    w: 24.0,
                    h: 24.0,
                };
                let prev_active = layout.preview_w > 0;
                fill_rounded_rect(
                    pixmap,
                    scale,
                    prev_rect.x,
                    prev_rect.y,
                    prev_rect.w,
                    prev_rect.h,
                    5.0,
                    if prev_active {
                        t.accent.alpha(if t.is_light { 0.14 } else { 0.18 })
                    } else {
                        t.fg.alpha(if t.is_light { 0.04 } else { 0.05 })
                    },
                );
                if prev_active {
                    stroke_rounded_rect(
                        pixmap,
                        scale,
                        prev_rect.x + 0.5,
                        prev_rect.y + 0.5,
                        prev_rect.w - 1.0,
                        prev_rect.h - 1.0,
                        4.5,
                        1.0,
                        t.accent.alpha(0.35),
                    );
                }
                self.draw_icon_centered(
                    pixmap,
                    scale,
                    "vertical_split",
                    14.5,
                    prev_rect.x + 12.0,
                    prev_rect.y + 12.0,
                    if prev_active { t.accent } else { t.dim },
                );
                hits.targets.push((prev_rect, HitTarget::TogglePreview));
                input_right = prev_rect.x - 8.0;

            }
            if !state.input.is_empty() && state.action_notice.is_none() {
                let clr_rect = LogicalRect {
                    x: input_right - 22.0,
                    y: oy + (input_h - 22.0) * 0.5,
                    w: 22.0,
                    h: 22.0,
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
                    clr_rect.x + 11.0,
                    clr_rect.y + 11.0,
                    (if state.hovered_clear { t.fg } else { t.dim }).alpha(frame.clear),
                );
                hits.targets.push((clr_rect, HitTarget::ClearInput));
                input_right = clr_rect.x - 8.0;
            }

            if state.is_loading() || state.scanning_wifi || state.discovering_bt {
                let status = if state.scanning_wifi {
                    "scanning…"
                } else if state.discovering_bt {
                    "discovering…"
                } else {
                    "loading…"
                };
                let sw_txt = self.measure_text(status, &mono, 11.5, Weight::MEDIUM, None);
                let sx = input_right - sw_txt;
                self.draw_text(
                    pixmap,
                    scale,
                    status,
                    &mono,
                    11.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    t.accent.alpha(0.85),
                    sx,
                    oy + (input_h - 14.5) * 0.5,
                    sw_txt + 2.0,
                    false,
                );
                input_right = sx - 10.0;
            } else {
                // fzf-style tabular match counter (`1/7`)
                let actionable = state
                    .items
                    .iter()
                    .filter(|i| i.kind != ItemKind::Hint)
                    .count();
                if actionable > 0 {
                    let cur = (state.selected + 1).min(actionable);
                    let count_str = format!("{cur}/{actionable}");
                    let cw = self.measure_text(&count_str, &mono, 11.5, Weight::MEDIUM, None);
                    let c_x = input_right - cw;
                    let c_col = if !state.input.is_empty() {
                        t.accent.alpha(0.85)
                    } else {
                        t.dim.alpha(0.82)
                    };
                    self.draw_text(
                        pixmap,
                        scale,
                        &count_str,
                        &mono,
                        11.5,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        c_col,
                        c_x,
                        oy + (input_h - 14.5) * 0.5,
                        cw + 2.0,
                        false,
                    );
                    input_right = c_x - 10.0;
                }
            }
        }

        // Input text / placeholder / ghost completion / caret (always monospace)
        let input_w = (input_right - cx).max(40.0);
        let in_family: &str = &mono;
        let in_size: f32 = 15.0;
        let in_line_h = (in_size * 1.25).round();
        let in_y = oy + (input_h - in_line_h) * 0.5;

        let caret = t.accent.alpha(if state.panel.is_some() || state.show_help {
            0.
        } else {
            frame.caret
        });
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
                fill_rect(
                    pixmap,
                    scale,
                    cx - 1.5,
                    oy + (input_h - 19.0) * 0.5,
                    2.0,
                    19.0,
                    caret,
                );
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
                    if state.show_password { state.password_cursor } else {
                        state.password[..state.password_cursor].chars().count() * "•".len()
                    },
                    in_size,
                    t.text_strong,
                    cx,
                    in_y,
                    input_w,
                );
                fill_rect(
                    pixmap,
                    scale,
                    caret_x,
                    oy + (input_h - 19.0) * 0.5,
                    2.0,
                    19.0,
                    caret,
                );
            }
        } else if state.input.is_empty() {
            fill_rect(
                pixmap,
                scale,
                cx - 2.0,
                oy + (input_h - 19.0) * 0.5,
                2.0,
                19.0,
                caret,
            );
            let (ph, _) = self.elide_text(
                &state.placeholder(),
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
            if state.action_notice.is_none() {
                fill_rect(
                    pixmap,
                    scale,
                    caret_x,
                    oy + (input_h - 19.0) * 0.5,
                    2.0,
                    19.0,
                    caret,
                );
            }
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
        }
    }
}
