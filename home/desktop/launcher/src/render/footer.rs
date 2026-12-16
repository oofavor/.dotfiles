use super::Renderer;
use super::layout::{
    FOOTER_H, HitMap, HitTarget, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout,
};
use super::primitives::{draw_return_glyph, fill_rect, fill_rounded_rect, stroke_rounded_rect};
use crate::config::Rgba;
use crate::state::{LauncherItem, LauncherState, Mode};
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
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let t = &state.theme;
        let armed = !state.armed.is_empty();
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();

        // ── 3. Bottom Statusline Footer (34pt, Neovim / lualine style) ───
        let foot_y = oy + layout.footer_y as f32;
        let foot_h = FOOTER_H as f32;
        let foot_cy = foot_y + foot_h * 0.5;

        let lx_foot = ox + 12.0;
        let status_txt = if armed {
            state.footer_hint()
        } else if state.pending_network.is_some() {
            "Alt+H  Show / hide password".into()
        } else if state.show_help {
            "↑↓ Scroll  ·  Ctrl+/ Close".into()
        } else if state.panel.as_ref().is_some_and(|p| p.editing_alias()) {
            "Enter  Save alias".into()
        } else if state.panel.is_some() {
            "↑↓  Select   ·   Enter  Choose".into()
        } else if state.undo_hidden.is_some() && !state.qs.privacy {
            "Hidden  ·  Ctrl+Z Undo".into()
        } else if let Some(item) = state.items.get(state.selected) && item.level_bar().is_some() {
            if matches!(item.action, crate::state::ItemAction::SetLevel { .. }) {
                "Shift+Enter  Apply and stay".into()
            } else if state.input.is_empty() {
                "←→ Adjust  ·  ⇧ 1%".into()
            } else {
                "Alt+←→ Adjust  ·  ⇧ 1%".into()
            }
        } else if state.mode() == Mode::Clip && !state.qs.privacy && !state.marked_clips.is_empty() {
            format!("Ctrl+Y  Copy {} marked", state.marked_clips.len())
        } else if state.mode() == Mode::Clip && state.items.get(state.selected).is_some_and(|i| i.clip_format.is_empty()) {
            "Ctrl+Space  Mark text".into()
        } else if state.mode() == Mode::Files && !state.items.is_empty() {
            "Ctrl+Y  Copy path".into()
        } else if state.inbox() && state.action_notice.is_none() {
            "Tab  Actions   ·   Del  Dismiss".into()
        } else if state.controls_root() {
            "Tab  Complete   ·   @n  Inbox".into()
        } else if matches!(state.mode(), Mode::Search | Mode::Actions)
            && !state.arg().is_empty()
            && let Some(section) = state
                .items
                .get(state.selected)
                .and_then(LauncherItem::connector)
        {
            format!("@{section}  More options")
        } else if state.mode() == Mode::Search && !state.qs.privacy {
            "?  Files   ·   @  Connectors   ·   Ctrl+R  History".into()
        } else if state.can_step_back() {
            if layout.sheet_w >= super::layout::MIN_PREVIEW_WIDTH && state.can_preview() {
                "Ctrl+H  Back   ·   Alt+P  Preview".into()
            } else {
                "Ctrl+H  Back".into()
            }
        } else {
            "?  Files   ·   @  Connectors".into()
        };
        let status_col = if armed { t.bar_alert } else { t.dim };
        let available = (sw * 0.42).min((ox + sw - lx_foot - 218.).max(0.));
        let available = if armed || state.show_help {
            sw * 0.55
        } else {
            available
        };
        let (status_txt, _) = self.elide_text(&status_txt, &mono, 11., Weight::MEDIUM, available);
        let sw_l = self.draw_text(
            pixmap,
            scale,
            &status_txt,
            &mono,
            11.0,
            Weight::MEDIUM,
            Style::Normal,
            None,
            status_col,
            lx_foot,
            foot_y + (foot_h - 14.0) * 0.5,
            available,
            true,
        );
        let fx_left_limit = lx_foot + sw_l + 14.0;

        // Right-aligned shortcuts
        let mut fx = ox + sw - 12.0;
        let (sec_key_fill, sec_key_border, sec_key_fg, sec_lbl_fg, sep_col) = if t.is_light {
            (
                Rgba::from_hex("#dcdad4"),
                Rgba::from_hex("#c7c5bf"),
                Rgba::from_hex("#4c4a45"),
                Rgba::from_hex("#64625d"),
                Rgba::from_hex("#cfcdc7"),
            )
        } else {
            (
                t.fg.alpha(0.08),
                t.fg.alpha(0.11),
                Rgba::from_hex("#b8b8be"),
                Rgba::from_hex("#9c9ca6"),
                t.fg.alpha(0.11),
            )
        };

        if !armed && state.pending_network.is_none() {
            let kh = 20.0;
            let kw = 52.0;
            let ky = foot_y + (foot_h - kh) * 0.5;
            let kx = fx - kw;
            let (hf, hb, hfg) = if state.show_help {
                (t.accent.alpha(0.22), t.accent, t.accent)
            } else {
                (sec_key_fill, sec_key_border, sec_key_fg)
            };
            self.draw_keycap_mono(
                pixmap, scale, kx, ky, kw, kh, 4.5, hf, hb, "Ctrl+/", 11.0, hfg,
            );
            hits.targets.push((
                LogicalRect {
                    x: kx - 2.0,
                    y: foot_y + 3.0,
                    w: kw + 4.0,
                    h: foot_h - 6.0,
                },
                HitTarget::ToggleHelp,
            ));
            fx = kx - 8.0;
        }

        if !armed && !state.show_help {
            let (sec_lbl, sec_key, sec_target) = if state.panel.is_some() || state.has_actions() {
                (
                    if state.panel.is_some() {
                        "Close menu"
                    } else {
                        "Actions"
                    },
                    "Alt+Enter",
                    HitTarget::TogglePanel,
                )
            } else if matches!(state.mode(), Mode::Search | Mode::Actions)
                && state.pending_network.is_none()
            {
                (
                    if state.mode() == Mode::Actions {
                        "Search"
                    } else {
                        "Commands"
                    },
                    "Tab",
                    HitTarget::ToggleActions,
                )
            } else {
                (
                    if state.pending_network.is_some() {
                        "Cancel"
                    } else {
                        "Back"
                    },
                    "Ctrl+H",
                    HitTarget::Back,
                )
            };

            let kh = 20.0;
            let ky = foot_y + (foot_h - kh) * 0.5;
            let kw =
                (self.measure_text(sec_key, &mono, 10.5, Weight::MEDIUM, None) + 10.0).max(24.0);
            let kx = fx - kw;
            self.draw_keycap_mono(
                pixmap,
                scale,
                kx,
                ky,
                kw,
                kh,
                4.5,
                sec_key_fill,
                sec_key_border,
                sec_key,
                10.5,
                sec_key_fg,
            );
            let lw = self.measure_text(sec_lbl, &sans, 11.5, Weight::MEDIUM, None);
            let lx = kx - 6.0 - lw;
            if lx >= fx_left_limit {
                self.draw_text(
                    pixmap,
                    scale,
                    sec_lbl,
                    &sans,
                    11.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    sec_lbl_fg,
                    lx,
                    foot_y + (foot_h - 14.5) * 0.5,
                    lw + 2.0,
                    false,
                );
                hits.targets.push((
                    LogicalRect {
                        x: lx - 4.0,
                        y: foot_y + 3.0,
                        w: (fx - lx) + 6.0,
                        h: foot_h - 6.0,
                    },
                    sec_target,
                ));
                fx = lx - 10.0;

                if !state.primary_action_label().is_empty() && fx > fx_left_limit + 76.0 {
                    fill_rect(pixmap, scale, fx, foot_cy - 6.0, 1.0, 12.0, sep_col);
                    fx -= 10.0;
                }
            }
        }

        let primary_lbl = if state.panel.is_some() || state.show_help || state.armed == "Delete" {
            String::new()
        } else {
            state.primary_action_label()
        };
        if !primary_lbl.is_empty() && fx > fx_left_limit + 40.0 {
            let kh = 20.0;
            let kw = 52.0;
            let ky = foot_y + (foot_h - kh) * 0.5;
            let kx = fx - kw;
            let (pk_fill, pk_border, pk_fg, pl_fg) = if armed {
                (
                    t.bar_alert.alpha(0.24),
                    t.bar_alert,
                    t.bar_alert,
                    t.bar_alert,
                )
            } else if t.is_light {
                (
                    Rgba::from_hex("#d4d2cc"),
                    Rgba::from_hex("#bfbdb7"),
                    Rgba::from_hex("#1a1a1a"),
                    Rgba::from_hex("#1a1a1a"),
                )
            } else {
                (
                    t.fg.alpha(0.13),
                    t.fg.alpha(0.15),
                    t.text_strong,
                    t.text_strong,
                )
            };

            fill_rounded_rect(pixmap, scale, kx, ky, kw, kh, 4.5, pk_fill);
            stroke_rounded_rect(
                pixmap,
                scale,
                kx + 0.5,
                ky + 0.5,
                kw - 1.0,
                kh - 1.0,
                4.0,
                1.0,
                pk_border,
            );
            draw_return_glyph(pixmap, scale, kx + kw * 0.5, ky + kh * 0.5, pk_fg);

            let lw = self.measure_text(&primary_lbl, &sans, 11.5, Weight::SEMIBOLD, None);
            let lx = kx - 6.0 - lw;
            if lx >= fx_left_limit {
                self.draw_text(
                    pixmap,
                    scale,
                    &primary_lbl,
                    &sans,
                    11.5,
                    Weight::SEMIBOLD,
                    Style::Normal,
                    None,
                    pl_fg,
                    lx,
                    foot_y + (foot_h - 14.5) * 0.5,
                    lw + 2.0,
                    false,
                );
                hits.targets.push((
                    LogicalRect {
                        x: lx - 4.0,
                        y: foot_y + 3.0,
                        w: (fx - lx) + 6.0,
                        h: foot_h - 6.0,
                    },
                    HitTarget::ActivateSelected,
                ));
            }
        }

        if let Some(panel) = &state.panel {
            let esc_x = fx - 54.0;
            self.draw_keycap_mono(
                pixmap,
                scale,
                esc_x,
                foot_cy - 10.0,
                52.0,
                20.0,
                4.5,
                sec_key_fill,
                sec_key_border,
                "Ctrl+H",
                10.5,
                sec_key_fg,
            );
            self.draw_text(
                pixmap,
                scale,
                "Back",
                &sans,
                11.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.fg,
                esc_x - 36.0,
                foot_cy - 7.5,
                34.0,
                true,
            );
            hits.targets.push((
                LogicalRect {
                    x: esc_x - 40.0,
                    y: foot_y,
                    w: 96.0,
                    h: foot_h,
                },
                HitTarget::PanelBack,
            ));
            self.draw_action_panel(pixmap, hits, panel, t, layout, scale, frame);
        }
    }
}
