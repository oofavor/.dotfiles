use super::Renderer;
use super::layout::{
    FOOTER_H, HitMap, HitTarget, LogicalRect, MIN_PREVIEW_WIDTH, SHADOW_PAD_TOP, SHADOW_PAD_X,
    SheetLayout,
};
use super::primitives::fill_rect;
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
        let mono = self.mono_code_family.clone();
        let y = (SHADOW_PAD_TOP + layout.footer_y) as f32;
        let h = FOOTER_H as f32;
        let cy = y + h * 0.5;
        let mut left = SHADOW_PAD_X as f32 + 12.;
        let edge = (SHADOW_PAD_X + layout.sheet_w) as f32 - 12.;
        let mut right = edge;
        let armed = !state.armed.is_empty();
        let prompt = state.pending_network.is_some();
        let panel = state.panel.as_ref();
        let normal = !armed && !prompt && !state.show_help && panel.is_none();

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

        let narrow = layout.sheet_w < 480;
        let keycap_fill = t.fg.alpha(if t.is_light { 0.075 } else { 0.085 });
        let keycap_border = t.fg.alpha(if t.is_light { 0.15 } else { 0.155 });
        let keycap_fg = t.dim.mix(t.fg, 0.36);
        let muted_lbl = t.dim.mix(t.fg, 0.28);

        if normal {
            let show_preview_btn = !state.dashboard()
                && layout.sheet_w >= MIN_PREVIEW_WIDTH
                && state.can_preview()
                && (layout.preview_w > 0
                    || state.auto_preview_mode()
                    || state.mode() == Mode::Calc);

            // Consistent `Label [Key]` grammar across both left and right footer controls.
            // On narrow sheets (<440px), omit Help instead of emitting an unlabeled orphan keycap
            // that could be misread as the prefix for the adjacent hint.
            if layout.sheet_w >= 440 {
                let help_key = "Ctrl+/";
                let help_cap_w =
                    (self.measure_text(scale, help_key, &mono, 10.5, Weight::MEDIUM, None) + 10.)
                        .max(40.);
                let help_lbl = "Help";
                let lw = self.measure_text(scale, help_lbl, &font, 12.0, Weight::NORMAL, None);
                let item_w = lw + 6. + help_cap_w;
                self.draw_text(
                    pixmap,
                    scale,
                    help_lbl,
                    &font,
                    12.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    muted_lbl,
                    left,
                    cy - 7.5,
                    lw + 2.,
                    false,
                );
                self.draw_keycap_mono(
                    pixmap,
                    scale,
                    left + lw + 6.,
                    cy - 10.,
                    help_cap_w,
                    20.,
                    5.5,
                    keycap_fill,
                    keycap_border,
                    help_key,
                    10.5,
                    keycap_fg,
                );
                hits.targets.push((
                    LogicalRect {
                        x: left - 4.,
                        y,
                        w: item_w + 8.,
                        h,
                    },
                    HitTarget::ToggleHelp,
                ));
                left += item_w + 14.;
            }

            if show_preview_btn {
                let active = layout.preview_w > 0;
                let prev_lbl = if active { "Hide preview" } else { "Show preview" };
                let prev_key = "Alt+P";
                let lw = self.measure_text(scale, prev_lbl, &font, 12.0, Weight::NORMAL, None);
                let cap_w =
                    (self.measure_text(scale, prev_key, &mono, 10.5, Weight::MEDIUM, None) + 10.)
                        .max(38.);
                let item_w = lw + 6. + cap_w;
                self.draw_text(
                    pixmap,
                    scale,
                    prev_lbl,
                    &font,
                    12.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    muted_lbl,
                    left,
                    cy - 7.5,
                    lw + 2.,
                    false,
                );
                self.draw_keycap_mono(
                    pixmap,
                    scale,
                    left + lw + 6.,
                    cy - 10.,
                    cap_w,
                    20.,
                    5.5,
                    keycap_fill,
                    keycap_border,
                    prev_key,
                    10.5,
                    keycap_fg,
                );
                hits.targets.push((
                    LogicalRect {
                        x: left - 4.,
                        y,
                        w: item_w + 8.,
                        h,
                    },
                    HitTarget::TogglePreview,
                ));
                left += item_w + 14.;
            }
        }

        let primary = state.primary_action_label();
        let primary_display: &str = primary.as_str();
        let mut buttons = Vec::with_capacity(2);
        if state.show_help {
            buttons.push(("Close", "Esc", HitTarget::ToggleHelp));
        } else if let Some(menu) = panel {
            if menu.len() > 0 {
                buttons.push((
                    if menu.confirming { "Confirm" } else { "Run" },
                    "↵",
                    HitTarget::PanelRow(menu.selected),
                ));
            }
            if menu.confirming {
                buttons.push(("Cancel", "Esc", HitTarget::PanelBack));
            } else if menu.has_parent() {
                buttons.push(("Back", "Esc", HitTarget::PanelBack));
            } else {
                buttons.push(("Close", "Esc", HitTarget::TogglePanel));
            }
        } else {
            if state.armed == "Delete" {
                buttons.push(("Confirm delete", "Shift+↵", HitTarget::ConfirmDelete));
            } else if !primary_display.is_empty() {
                buttons.push((primary_display, "↵", HitTarget::ActivateSelected));
            }
            if armed {
                buttons.push(("Disarm", "Esc", HitTarget::Back));
            } else if prompt {
                buttons.push(("Cancel", "Esc", HitTarget::Back));
            } else if state.has_actions() {
                buttons.push((
                    "Actions",
                    crate::state::shortcuts::ACTIONS,
                    HitTarget::TogglePanel,
                ));
            } else if primary.is_empty() && state.can_step_back() {
                buttons.push(("Back", "Esc", HitTarget::Back));
            } else if !state.dashboard()
                && (layout.sheet_w < 540 || !state.input.is_empty())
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
        let btn_pad = if narrow { 16. } else { 22. };
        let cap_pad = if narrow { 8. } else { 14. };
        let text_pad = if narrow { 4. } else { 8. };
        let available = right - left - 4.;
        let mut fitted = Vec::with_capacity(2);
        let mut total = 0.;
        for (label, key, target) in buttons {
            let is_primary = matches!(target, HitTarget::ActivateSelected | HitTarget::PanelRow(_));
            let wgt = if is_primary { Weight::MEDIUM } else { Weight::NORMAL };
            let width = self.measure_text(scale, label, &font, 12.0, wgt, None);
            let cap =
                (self.measure_text(scale, key, &mono, 10.5, Weight::MEDIUM, None) + 10.).max(20.);
            total += width + cap + btn_pad;
            fitted.push((label, key, target, width, cap, wgt));
        }
        if !fitted.is_empty() {
            let compact = total > available;
            if compact {
                total = fitted.iter().map(|(_, _, _, w, _, _)| w + 16.).sum();
            }
            right -= total.min(available);
            let mut x = right;
            for (index, (label, key, target, mut width, cap, wgt)) in fitted.into_iter().enumerate() {
                let shortened;
                let label = if index == 0 && total > available {
                    width -= total - available;
                    shortened = self
                        .elide_text(scale, label, &font, 12.0, wgt, width)
                        .0;
                    shortened.as_str()
                } else {
                    label
                };
                let button_w = width + if compact { 16. } else { cap + btn_pad };
                let color = match target {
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
                    12.0,
                    wgt,
                    Style::Normal,
                    None,
                    color,
                    x + text_pad,
                    cy - 7.5,
                    width + 2.,
                    true,
                );
                if !compact {
                    self.draw_keycap_mono(
                        pixmap,
                        scale,
                        x + width + cap_pad,
                        cy - 10.,
                        cap,
                        20.,
                        5.5,
                        keycap_fill,
                        keycap_border,
                        key,
                        10.5,
                        keycap_fg,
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
            right -= if narrow { 4. } else { 8. };
        }

        // Render left contextual hints using the EXACT same `Label [Key]` grammar as right actions,
        // dropping segments cleanly if width is tight (never truncating labels mid-word).
        let mut hint = if state.show_help {
            let (rows, columns) = layout.help_grid();
            if state.help_bindings().len() > rows * columns {
                "↑↓  Scroll".into()
            } else {
                String::new()
            }
        } else {
            state.footer_hint()
        };
        // Suppress Scroll preview hint when the entire file preview already fits, reclaiming space for Back.
        if hint == "Alt+↑↓  Scroll preview"
            && let Some(item) = state.items.get(state.selected)
            && let crate::state::ItemAction::OpenFile { path, .. } = &item.action
            && let Some(content) = state.file_previews.get(path)
            && layout.file_scroll_limit(content) == 0
        {
            hint = if state.can_step_back() {
                "Esc  Back".into()
            } else {
                String::new()
            };
        }
        if state.dashboard() && layout.sheet_w < 480 {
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
                    let parts: Vec<&str> = key.split(" / ").map(str::trim).filter(|p| !p.is_empty()).collect();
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
            self.draw_action_panel(pixmap, hits, panel, t, layout, scale, frame);
        }
    }
}
