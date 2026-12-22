use super::DaemonApp;
use crate::render::HitTarget;
use crate::state::Mode;
use smithay_client_toolkit::delegate_pointer;
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, BTN_LEFT, PointerEvent, PointerEventKind, PointerHandler,
};
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::{Connection, QueueHandle};

impl DaemonApp {
    fn handle_sheet_click(&mut self, x: f32, y: f32) {
        let Some(ref win) = self.window else {
            return;
        };
        let target = win.hit_map.hit(x, y);
        if self.state.show_help
            && !matches!(&target, Some(HitTarget::HelpBody | HitTarget::ToggleHelp))
        {
            self.state.show_help = false;
            self.mark_content_dirty();
            self.redraw();
            return;
        }
        if self.state.panel.is_some()
            && !matches!(
                &target,
                Some(
                    HitTarget::PanelRow(_)
                        | HitTarget::PanelBody
                        | HitTarget::TogglePanel
                        | HitTarget::PanelBack
                )
            )
        {
            self.state.panel = None;
            self.mark_content_dirty();
            self.redraw();
            return;
        }
        if let Some(sheet_rect) = win.hit_map.sheet_rect
            && !sheet_rect.contains(x, y)
        {
            self.close_window();
            return;
        }
        let Some(target) = target else {
            return;
        };
        self.activate_at(target, Some(x));
    }

    pub(super) fn activate_target(&mut self, target: HitTarget) {
        self.activate_at(target, None);
    }

    fn activate_at(&mut self, target: HitTarget, pointer_x: Option<f32>) {
        if let Some(win) = &mut self.window { win.scroll = None; }
        match target {
            HitTarget::TogglePanel => {
                self.cancel_repeat();
                self.state.toggle_panel();
            }
            HitTarget::ToggleHelp => {
                self.cancel_repeat();
                self.state.toggle_help();
            }
            HitTarget::TogglePreview => {
                self.cancel_repeat();
                self.state.toggle_preview();
            }
            HitTarget::HelpBody => return,
            HitTarget::PanelBack => self.state.panel_back(),
            HitTarget::PanelBody => return,
            HitTarget::PanelRow(index) => {
                if let Some(panel) = &mut self.state.panel {
                    panel.select(index);
                    self.state.run_panel_action();
                }
            }
            HitTarget::Back => self.state.step_back(),
            HitTarget::ClearInput => self.state.clear_input(),
            HitTarget::TogglePasswordVis => {
                self.state.show_password = !self.state.show_password;
            }
            HitTarget::Row(idx) => self.state.activate(idx, self.modifiers.shift),
            HitTarget::LevelBar {
                row,
                kind,
                x: bar_x,
                w: bar_w,
            } => {
                let Some(x) = pointer_x else { return };
                self.state.selected = row;
                let frac = ((x - bar_x) / bar_w.max(1.0)).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round() as i32;
                self.state.set_level(kind, pct);
                self.dragging_level = Some((kind, bar_x, bar_w));
            }
            HitTarget::ConfirmDelete => {
                if self.state.armed == "Delete" {
                    self.state.activate(self.state.selected, true);
                }
            }
            HitTarget::ActivateSelected => {
                if self.state.pending_network.is_some() {
                    self.state.submit_password();
                } else {
                    let sel = self.state.selected;
                    self.state.activate(sel, self.modifiers.shift);
                }
            }
        }
        self.flush_async_requests();
        if !self.state.open {
            self.close_window();
        } else {
            self.mark_content_dirty();
            self.redraw();
        }
    }

    fn handle_sheet_hover(&mut self, x: f32, y: f32) {
        let Some(ref win) = self.window else {
            return;
        };
        let target = win.hit_map.hit(x, y);
        if let Some(panel) = &mut self.state.panel {
            if let Some(HitTarget::PanelRow(index)) = target
                && panel.selected != index
            {
                panel.select(index);
                self.mark_content_dirty();
                self.redraw();
            }
            return;
        }
        let prev_row = self.state.hovered_row;
        let prev_back = self.state.hovered_back;
        let prev_clear = self.state.hovered_clear;
        let prev_eye = self.state.hovered_eye;

        self.state.hovered_row = None;
        self.state.hovered_back = false;
        self.state.hovered_clear = false;
        self.state.hovered_eye = false;

        match target {
            Some(HitTarget::Row(idx) | HitTarget::LevelBar { row: idx, .. }) => {
                self.state.hovered_row = Some(idx);
            }
            Some(HitTarget::Back) => self.state.hovered_back = true,
            Some(HitTarget::ClearInput) => self.state.hovered_clear = true,
            Some(HitTarget::TogglePasswordVis) => self.state.hovered_eye = true,
            _ => {}
        }

        if self.state.hovered_row != prev_row
            || self.state.hovered_back != prev_back
            || self.state.hovered_clear != prev_clear
            || self.state.hovered_eye != prev_eye
        {
            self.mark_content_dirty();
            self.redraw();
        }
    }
}

impl PointerHandler for DaemonApp {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &WlPointer,
        events: &[PointerEvent],
    ) {
        if !self.state.open {
            return;
        }
        for ev in events {
            let on_sheet = self
                .window
                .as_ref()
                .and_then(|w| w.sheet_surface.as_ref())
                .is_some_and(|s| *s == ev.surface);

            match ev.kind {
                PointerEventKind::Enter { .. } => {
                    self.pointer_on_sheet = on_sheet;
                    if on_sheet {
                        self.handle_sheet_hover(ev.position.0 as f32, ev.position.1 as f32);
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if on_sheet {
                        self.pointer_on_sheet = false;
                        if self.state.hovered_row.is_some()
                            || self.state.hovered_back
                            || self.state.hovered_clear
                            || self.state.hovered_eye
                        {
                            self.state.hovered_row = None;
                            self.state.hovered_back = false;
                            self.state.hovered_clear = false;
                            self.state.hovered_eye = false;
                            if self.state.open {
                                self.mark_content_dirty();
                                self.redraw();
                            }
                        }
                    }
                }
                PointerEventKind::Motion { .. } => {
                    self.pointer_on_sheet = on_sheet;
                    if let Some((kind, bar_x, bar_w)) = self.dragging_level {
                        if on_sheet {
                            let frac =
                                ((ev.position.0 as f32 - bar_x) / bar_w.max(1.0)).clamp(0.0, 1.0);
                            let pct = (frac * 100.0).round() as i32;
                            if self.state.set_level(kind, pct) {
                                self.flush_async_requests();
                                self.mark_content_dirty();
                                self.redraw();
                            }
                        }
                    } else if on_sheet {
                        self.handle_sheet_hover(ev.position.0 as f32, ev.position.1 as f32);
                    }
                }
                PointerEventKind::Release { button, .. } if button == BTN_LEFT => {
                    self.dragging_level = None;
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    self.state.effects.interact();
                    if on_sheet {
                        self.handle_sheet_click(ev.position.0 as f32, ev.position.1 as f32);
                    } else if self.state.show_help {
                        self.state.show_help = false;
                        self.mark_content_dirty();
                        self.redraw();
                    } else if self.state.panel.take().is_some() {
                        self.mark_content_dirty();
                        self.redraw();
                    } else {
                        self.close_window();
                    }
                }
                PointerEventKind::Axis {
                    vertical:
                        AxisScroll {
                            absolute, discrete, ..
                        },
                    ..
                } if on_sheet => {
                    let preview = self.state.mode() == Mode::Files && self.window.as_ref()
                        .and_then(|w| w.last_layout.as_ref()).is_some_and(|l| l.preview_w > 0
                            && ev.position.0 >= (crate::render::SHADOW_PAD_X + l.list_w()) as f64);
                    if !self.state.show_help && !self.state.dashboard() && self.state.panel.is_none()
                        && self.state.pending_network.is_none() && !preview
                    {
                        if let Some(win) = &mut self.window
                            && let Some(layout) = &win.last_layout
                            && layout.scroll_limit > 0.
                            && (absolute != 0. || discrete != 0)
                        {
                            let wheel = discrete != 0;
                            let delta = if wheel { discrete as f32 * 84. } else { absolute as f32 };
                            win.scroll = Some(crate::motion::ListScroll::retarget(
                                win.scroll.as_ref(), layout.scroll_y, delta, layout.scroll_limit,
                                wheel && !self.reduced, std::time::Instant::now(),
                            ));
                            self.state.effects.interact();
                            self.state.hovered_row = None;
                            self.mark_content_dirty();
                            self.redraw();
                        }
                        continue;
                    }
                    let steps = if discrete != 0 {
                        discrete as isize
                    } else {
                        self.scroll_accum += absolute;
                        let s = (self.scroll_accum / 24.0).trunc() as isize;
                        self.scroll_accum -= (s as f64) * 24.0;
                        s
                    };
                    if steps != 0 {
                        self.state.effects.interact();
                        if self.state.show_help {
                            self.state.scroll_help(steps);
                        } else if self.state.dashboard() && self.state.panel.is_none() {
                            if let Some(HitTarget::Row(row) | HitTarget::LevelBar {row, ..}) = self.window.as_ref()
                                .and_then(|w| w.hit_map.hit(ev.position.0 as f32, ev.position.1 as f32)) {
                                self.state.dashboard_step(row, -3 * steps.clamp(-10,10) as i32);
                            }
                        } else if let Some(panel) = &mut self.state.panel {
                            // Unlike arrow keys, a wheel stops at the list edges.
                            let next = panel.selected.saturating_add_signed(steps);
                            panel.select(next.min(panel.len().saturating_sub(1)));
                        } else if preview {
                            self.scroll_preview(steps);
                        }
                        self.flush_async_requests();
                        self.mark_content_dirty();
                        self.redraw();
                    }
                }
                _ => {}
            }
        }
    }
}

delegate_pointer!(DaemonApp);
