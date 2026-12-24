use crate::presentation::{LauncherView, SheetView};
use super::DaemonApp;
use crate::motion::{ListScroll, Motion};
use crate::qs_ipc;
use crate::layout::{CORNER_RADIUS, HitMap, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout, compute_layout};
use crate::render::{TextMetrics, copy_pixmap_to_wl_abgr8888, copy_pixmap_to_wl_argb8888};
use smithay_client_toolkit::compositor::Region;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface,
};
use std::thread;
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_shm;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;

#[derive(Clone, Copy, PartialEq, Eq)]
struct VisualMotionKey {
    content_alpha_bits: u32,
    selection_alpha_bits: u32,
    selection_100: i32,
    hover_100: i32,
    clear_100: i32,
    offset_100: i32,
    help_offset_100: i32,
    help_alpha_100: i32,
    vol_10: i32,
    bri_10: i32,
    surface_w: i32,
    surface_h: i32,
    preview_w: i32,
    footer_y: i32,
    scale: i32,
}

pub(super) struct ActiveWindow {
    pub(super) layer: LayerSurface,
    pub(super) viewport: Option<WpViewport>,
    pub(super) sheet_surface: Option<WlSurface>,
    pub(super) subsurface: Option<WlSubsurface>,
    pub(super) configured: bool,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) bar_offset: i32,
    pub(super) scrim: Option<[u8; 4]>,
    pub(super) effect: Option<ExtBackgroundEffectSurfaceV1>,
    pub(super) blur_bounds: Option<(i32, i32, i32, i32)>,
    pub(super) motion: Motion,
    pub(super) scroll: Option<ListScroll>,
    pub(super) closing: Option<Instant>,
    pub(super) pending_frame: bool,
    pub(super) wake: Option<Instant>,
    pub(super) lift: i32,
    pub(super) opacity: f32,
    pub(super) content_dirty: bool,
    last_visual: Option<VisualMotionKey>,
    pub(super) last_blitted_opacity: Option<f32>,
    pub(super) last_sub_pos: Option<(i32, i32)>,
    pub(super) hit_map: HitMap,
    pub(super) last_layout: Option<SheetLayout>,
    pub(super) opened_at: Option<Instant>,
    pub(super) home_deadline: Option<Instant>,
    empty_files_deadline: Option<Instant>,
}

impl ActiveWindow {
    pub(super) fn destroy(self) {
        if let Some(effect) = self.effect {
            effect.destroy();
        }
        if let Some(sub) = self.subsurface {
            sub.destroy();
        }
        if let Some(surf) = self.sheet_surface {
            surf.destroy();
        }
        if let Some(vp) = self.viewport {
            vp.destroy();
        }
        drop(self.layer);
    }
}

impl DaemonApp {
    pub(super) fn update_bar_offset(&mut self) {
        if let Some(win) = &mut self.window {
            let new_bar = self.state.bar_offset();
            if win.bar_offset != new_bar {
                win.bar_offset = new_bar;
                win.layer.set_margin(new_bar, 0, 0, 0);
            }
        }
    }

    pub(super) fn mark_content_dirty(&mut self) {
        self.dirty = true;
        if let Some(ref mut win) = self.window {
            win.content_dirty = true;
        }
    }

    pub(super) fn open_or_toggle(&mut self, cmd: &str, prefix: &str, received_at: Instant) {
        // The cached shell snapshot may predate a screen share that began
        // while closed. Wait for the opening probe before showing private rows.
        if !self.state.open && matches!(cmd, "open" | "toggle") {
            self.state.qs.privacy = true;
        }
        match cmd {
            "close" => {
                self.close_window();
            }
            "open" => {
                self.state.open_with(prefix);
                if self.state.open {
                    self.last_theme_check = Instant::now();
                    self.state.theme.reload_if_changed(&self.state.cfg.theme_file);
                    self.ensure_window(received_at);
                } else {
                    self.close_window();
                }
            }
            "toggle" => {
                self.state.toggle(prefix);
                if self.state.open {
                    self.last_theme_check = Instant::now();
                    self.state.theme.reload_if_changed(&self.state.cfg.theme_file);
                    self.ensure_window(received_at);
                } else {
                    self.close_window();
                }
            }
            _ => {}
        }
        self.flush_async_requests();
    }

    fn ensure_window(&mut self, opened_at: Instant) {
        // Close any open Quickshell overlay panel asynchronously via FastIpc so they never overlap.
        let qs_sock = self.state.cfg.qs_sock.clone();
        thread::spawn(move || {
            let _ = qs_ipc::call_qs(&qs_sock, "panels", "close", &[]);
        });

        if self
            .window
            .as_ref()
            .is_some_and(|win| win.closing.is_some())
        {
            self.destroy_window();
        }
        if let Some(ref mut win) = self.window {
            win.opened_at = Some(opened_at);
            win.scroll = None;
            win.content_dirty = true;
            self.dirty = true;
            if win.configured {
                self.redraw();
            }
            return;
        }

        // Refresh output scale from active output info.
        self.refresh_scale();

        let bar_offset = self.state.bar_offset();
        let wl_surface = self.compositor_state.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl_surface,
            Layer::Overlay,
            Some("dasi-launcher"),
            None,
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_margin(bar_offset, 0, 0, 0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.set_size(0, 0);

        let (viewport, sheet_surface, subsurface) =
            if let (Some(subcomp), Some(vp_global)) = (&self.subcompositor, &self.viewporter) {
                let vp = vp_global.get_viewport(layer.wl_surface(), &self.qh, ());
                let sheet_surf = self.compositor_state.create_surface(&self.qh);
                let sub = subcomp.get_subsurface(&sheet_surf, layer.wl_surface(), &self.qh, ());
                (Some(vp), Some(sheet_surf), Some(sub))
            } else {
                (None, None, None)
            };

        let effect = self
            .effects
            .as_ref()
            .map(|m| m.get_background_effect(layer.wl_surface(), &self.qh, ()));
        layer.commit();

        self.window = Some(ActiveWindow {
            layer,
            viewport,
            sheet_surface,
            subsurface,
            configured: false,
            width: 1280,
            height: 800 - bar_offset,
            bar_offset,
            scrim: None,
            effect,
            blur_bounds: None,
            motion: Motion::default(),
            scroll: None,
            closing: None,
            pending_frame: false,
            wake: None,
            lift: 0,
            opacity: 1.,
            content_dirty: true,
            last_visual: None,
            last_blitted_opacity: None,
            last_sub_pos: None,
            hit_map: HitMap::default(),
            last_layout: None,
            opened_at: Some(opened_at),
            empty_files_deadline: None,
            // Avoid flashing the privacy placeholder while the opening shell probe is in flight.
            home_deadline: (self.state.shell_online && self.state.mode() == crate::state::Mode::Search
                && self.state.input.is_empty()).then_some(opened_at + Duration::from_millis(8)),
        });
        self.dirty = true;
    }

    pub(super) fn close_window(&mut self) {
        self.cancel_repeat();
        let instant = self.state.reduce_motion(self.reduced);
        self.state.close();
        self.flush_async_requests();
        if instant {
            self.destroy_window();
            return;
        }
        if let Some(win) = &mut self.window
            && win.last_layout.is_some()
            && win.sheet_surface.is_some()
        {
            if win.closing.is_some() {
                return;
            }
            win.closing = Some(Instant::now());
            win.layer
                .set_keyboard_interactivity(KeyboardInteractivity::None);
            if let Ok(empty) = Region::new(&self.compositor_state) {
                win.layer.set_input_region(Some(empty.wl_region()));
                win.sheet_surface
                    .as_ref()
                    .unwrap()
                    .set_input_region(Some(empty.wl_region()));
            }
            self.redraw();
            return;
        }
        self.destroy_window();
    }

    pub(super) fn destroy_window(&mut self) {
        self.renderer.clear_panel_backdrop();
        if let Some(win) = self.window.take() {
            win.destroy();
        }
        self.access.adapter.update_window_focus_state(false);
        self.pointer_on_sheet = false;
        self.scroll_accum = 0.0;
        self.dragging_level = None;
        self.dirty = false;
    }

    pub(super) fn refresh_scale(&mut self) {
        let mut best = 1i32;
        for out in self.output_state.outputs() {
            if let Some(info) = self.output_state.info(&out) {
                best = best.max(info.scale_factor);
            }
        }
        self.scale = best.max(1);
    }

    pub(super) fn scroll_preview(&mut self, step: isize) {
        let Some(layout) = self.window.as_ref().and_then(|w| w.last_layout.as_ref()) else { return };
        if layout.preview_w == 0 { return; }
        let state = &mut self.state;
        let Some(crate::state::ItemAction::OpenFile { path, .. }) =
            state.items.get(state.selected).map(|row| &row.action) else { return };
        let Some(content) = state.file_previews.get(path) else { return };
        if state.preview_path != *path {
            state.preview_line = 0;
            state.preview_path.clone_from(path);
        }
        let limit = layout.file_scroll_limit(content);
        state.preview_line = state.preview_line.min(limit).saturating_add_signed(step).min(limit);
    }

    pub(super) fn max_visible_rows(&self) -> usize {
        if let Some(ref win) = self.window
            && let Some(ref layout) = win.last_layout
        {
            return layout.max_rows;
        }
        compute_layout(&SheetView::new(&self.state), 1280, 800).max_rows
    }

    pub(super) fn redraw_panel(&mut self) {
        let reuse = self.window.as_ref().is_some_and(|w| !w.content_dirty
            && w.hit_map.revision == self.state.revision && w.scroll.is_none());
        self.mark_content_dirty();
        self.redraw_inner(reuse);
    }

    pub(super) fn redraw(&mut self) {
        self.redraw_inner(false);
    }

    fn redraw_inner(&mut self, panel_only: bool) {
        let closing = self.window.as_ref().and_then(|w| w.closing);
        if closing.is_some_and(|at| at.elapsed() >= Duration::from_millis(70)) {
            self.destroy_window();
            return;
        }
        if !self.state.open && closing.is_none() {
            self.close_window();
            return;
        }
        let Some(ref mut win) = self.window else {
            return;
        };
        if !win.configured || win.width <= 0 || win.height <= 0 {
            return;
        }

        let t_start = Instant::now();
        // Never block dispatch or typing. A slow probe still gets a privacy-safe first frame.
        if let Some(deadline) = win.home_deadline
            && t_start < deadline && closing.is_none() && self.state.qs.privacy
            && self.state.mode() == crate::state::Mode::Search && self.state.input.is_empty()
            && self.state.panel.is_none() && !self.state.show_help
        {
            win.wake = Some(deadline);
            return;
        }
        win.home_deadline = None;
        // If no previous match survived, give a fast worker reply one paint budget
        // to replace the old frame directly. Never extend the deadline on more input.
        if closing.is_none() && self.state.loading_files && self.state.items.is_empty()
            && !self.state.qs.privacy && !self.state.show_help && self.state.panel.is_none()
            && self.state.pending_network.is_none() && !self.state.input.is_empty()
            && win.last_layout.as_ref().is_some_and(|l| !l.entries.is_empty())
        {
            let deadline = *win.empty_files_deadline.get_or_insert(t_start + Duration::from_millis(12));
            if t_start < deadline {
                win.wake = Some(deadline);
                return;
            }
        }
        win.empty_files_deadline = None;
        let full_h = win.height + win.bar_offset;
        let scale = self.scale.max(1);
        let (layout, moving, pulse, opacity, lift, need_blit, damage_rect) =
            if let Some(at) = closing {
                let progress = (at.elapsed().as_secs_f32() / 0.070).min(1.);
                let opacity = win.opacity * (1. - progress * progress);
                (
                    win.last_layout.take().unwrap(),
                    true,
                    false,
                    opacity,
                    win.lift,
                    true,
                    None,
                )
            } else {
                let (pixels, scrolling) = win.scroll.as_ref().map_or((None, false), |scroll| {
                    let (y, moving) = scroll.sample(t_start);
                    (Some(y), moving)
                });
                let (layout, changed) = crate::controller::resolve_viewport(
                    &mut self.state, win.width, full_h, pixels, win.last_layout.as_ref(),
                );
                win.content_dirty |= changed || win.hit_map.revision != self.state.revision;
                let position = layout
                    .row_y(self.state.selected, self.state.active_row_height() as f32)
                    .unwrap_or_default();
                let mut frame = win
                    .motion
                    .frame(t_start, &self.state, position, self.reduced);
                if pixels.is_some() { frame.selection = 0.; }
                win.lift = frame.lift;
                win.opacity = frame.opacity;

                let cur_visual = VisualMotionKey {
                    content_alpha_bits: frame.content_alpha.to_bits(),
                    selection_alpha_bits: frame.selection_alpha.to_bits(),
                    selection_100: (frame.selection * 100.0).round() as i32,
                    hover_100: (frame.hover * 100.0).round() as i32,
                    clear_100: (frame.clear * 100.0).round() as i32,
                    offset_100: (frame.offset * 100.0).round() as i32,
                    help_offset_100: (frame.help_offset * 100.0).round() as i32,
                    help_alpha_100: (frame.help_alpha * 100.0).round() as i32,
                    vol_10: (frame.vol_level * 10.0).round() as i32,
                    bri_10: (frame.bri_level * 10.0).round() as i32,
                    surface_w: layout.surface_w,
                    surface_h: layout.surface_h,
                    preview_w: layout.preview_w,
                    footer_y: layout.footer_y,
                    scale,
                };
                let can_reuse = !win.content_dirty
                    && win.last_visual == Some(cur_visual)
                    && self.renderer.has_scratch_matching(&layout, scale as f32);

                let (need_blit, damage_rect) = if can_reuse {
                    let caret_dmg = self
                        .renderer
                        .repaint_caret_in_place(self.state.theme.text_strong.alpha(frame.caret));
                    let same_opacity = win.last_blitted_opacity == Some(frame.opacity);
                    let need_blit = caret_dmg.is_some() || !same_opacity;
                    let dmg = if same_opacity { caret_dmg } else { None };
                    (need_blit, dmg)
                } else {
                    let view = LauncherView::new(&self.state);
                    let (hits, footer) = layout.interactions(
                        &view, &frame, &mut TextMetrics(&mut self.renderer, scale as f32),
                    );
                    if win.content_dirty || win.hit_map != hits {
                        self.access.update(&self.state, &hits);
                    }
                    win.hit_map = hits;
                    if panel_only && !changed && win.last_visual == Some(cur_visual) {
                        self.renderer.paint_panel_update(&view, &layout, scale as f32, &frame, footer);
                    } else {
                        self.renderer.paint(&view, &layout, scale as f32, &frame, footer);
                    }
                    win.content_dirty = false;
                    win.last_visual = Some(cur_visual);
                    (true, None)
                };

                (
                    layout,
                    frame.moving || scrolling,
                    frame.pulse,
                    frame.opacity,
                    frame.lift,
                    need_blit,
                    damage_rect,
                )
            };

        // One callback at a time, even when several key presses arrive in one refresh.
        let parent = win.layer.wl_surface();
        let mut parent_dirty = false;
        if moving && !win.pending_frame {
            parent.frame(&self.qh, parent.clone());
            win.pending_frame = true;
            parent_dirty = true;
        }
        self.dirty = moving;
        win.wake = if let Some(at) = closing {
            Some(at + Duration::from_millis(70))
        } else if moving {
            Some(t_start + Duration::from_millis(160))
        } else if pulse && self.state.action_notice.is_none() {
            Some(t_start + Duration::from_millis(66))
        } else {
            None
        };
        let t_render = t_start.elapsed();

        if let (Some(vp), Some(sheet_surf), Some(sub)) =
            (&win.viewport, &win.sheet_surface, &win.subsurface)
        {
            // 1. Paint 1x1 scrim buffer (4 bytes!) once per open or theme/opacity change.
            let px = self
                .state
                .theme
                .scrim
                .alpha(self.state.theme.scrim.a as f32 / 255. * opacity)
                .to_wl_argb8888();
            if win.scrim != Some(px) {
                if let Ok((scrim_buf, scrim_canvas)) =
                    self.scrim_pool
                        .create_buffer(1, 1, 4, wl_shm::Format::Argb8888)
                {
                    scrim_canvas[..4].copy_from_slice(&px);
                    let parent_surf = win.layer.wl_surface();
                    scrim_buf.attach_to(parent_surf).ok();
                    vp.set_destination(win.width, win.height);
                    parent_surf.damage_buffer(0, 0, 1, 1);
                    win.scrim = Some(px);
                    parent_dirty = true;
                }
            }

            let top_y = layout.top;
            let sub_x = (win.width - layout.surface_w) / 2;
            let sub_y = (top_y - win.bar_offset - SHADOW_PAD_TOP + lift).max(0);
            let bounds = (
                sub_x + SHADOW_PAD_X + 1,
                sub_y + SHADOW_PAD_TOP + 1,
                layout.sheet_w - 2,
                layout.sheet_h - 2,
            );
            if let Some(effect) = &win.effect
                && self.state.theme.id == "mono"
                && win.blur_bounds.take().is_some()
            {
                effect.set_blur_region(None);
                parent_dirty = true;
            } else if let Some(effect) = &win.effect
                && self.state.theme.id != "mono"
                && win.blur_bounds != Some(bounds)
                && let Ok(region) = Region::new(&self.compositor_state)
            {
                let (x, y, w, h) = bounds;
                let r = CORNER_RADIUS as i32 - 1;
                region.add(x, y + r, w, h - 2 * r);
                for i in 0..r {
                    let dy = (r - i) as f32 - 0.5;
                    let dx = r - ((r * r) as f32 - dy * dy).sqrt().round() as i32;
                    region.add(x + dx, y + i, w - 2 * dx, 1);
                    region.add(x + dx, y + h - i - 1, w - 2 * dx, 1);
                }
                effect.set_blur_region(Some(region.wl_region()));
                win.blur_bounds = Some(bounds);
                parent_dirty = true;
            }
            if win.last_sub_pos != Some((sub_x, sub_y)) {
                sub.set_position(sub_x, sub_y);
                win.last_sub_pos = Some((sub_x, sub_y));
                parent_dirty = true;
            }

            // 2. Blit sheet onto subsurface buffer @ output scale (Abgr8888 direct memcpy when supported).
            if need_blit
                && let Some(sheet_pm) = self.renderer.last_frame()
            {
                let px_w = sheet_pm.width() as i32;
                let px_h = sheet_pm.height() as i32;
                let stride = px_w * 4;
                let use_abgr = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
                let fmt = if use_abgr {
                    wl_shm::Format::Abgr8888
                } else {
                    wl_shm::Format::Argb8888
                };
                if let Ok((sheet_buf, canvas)) = self.pool.create_buffer(px_w, px_h, stride, fmt) {
                    if use_abgr {
                        copy_pixmap_to_wl_abgr8888(sheet_pm, canvas, opacity);
                    } else {
                        copy_pixmap_to_wl_argb8888(sheet_pm, canvas, opacity);
                    }
                    sheet_surf.set_buffer_scale(scale);
                    sheet_buf.attach_to(sheet_surf).ok();
                    if let Some((dx, dy, dw, dh)) = damage_rect {
                        sheet_surf.damage_buffer(dx, dy, dw, dh);
                    } else {
                        sheet_surf.damage_buffer(0, 0, px_w, px_h);
                    }
                    sheet_surf.commit();
                    win.last_blitted_opacity = Some(opacity);
                    parent_dirty = true;
                }
            }

            if parent_dirty {
                win.layer.wl_surface().commit();
            }
        } else {
            // Fallback path if wp_viewporter / wl_subcompositor is unavailable: single buffer.
            let px_w = win.width;
            let px_h = win.height;
            let stride = px_w * 4;
            if let Ok((buf, canvas)) =
                self.pool
                    .create_buffer(px_w, px_h, stride, wl_shm::Format::Argb8888)
            {
                let scrim_px = self.state.theme.scrim.to_wl_argb8888();
                for chunk in canvas.chunks_exact_mut(4) {
                    chunk.copy_from_slice(&scrim_px);
                }
                let parent_surf = win.layer.wl_surface();
                buf.attach_to(parent_surf).ok();
                parent_surf.damage_buffer(0, 0, px_w, px_h);
                parent_surf.commit();
            }
        }

        win.last_layout = Some(layout);

        if self.bench {
            if let Some(opened) = win.opened_at.take() {
                eprintln!(
                    "[dasi-launcher] first-frame: total={:.2}ms (render={:.2}ms, blit+commit={:.2}ms)",
                    opened.elapsed().as_secs_f64() * 1000.0,
                    t_render.as_secs_f64() * 1000.0,
                    (t_start.elapsed() - t_render).as_secs_f64() * 1000.0
                );
            } else {
                eprintln!(
                    "[dasi-launcher] frame: render={:.2}ms total={:.2}ms",
                    t_render.as_secs_f64() * 1000.0,
                    t_start.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
        self.flush_async_requests();
    }
}
