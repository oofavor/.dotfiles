use crate::apps::{AppStore, DecodedImage};
use crate::config::AppConfig;
use crate::math;
use crate::motion::Motion;
use crate::niri::NiriClient;
use crate::qs_ipc::{self, QsState};
use crate::render::{CORNER_RADIUS, max_rows, sheet_top};
use crate::render::{
    HitMap, HitTarget, Renderer, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout, compute_layout,
    copy_pixmap_to_wl_argb8888,
};
use crate::sources::{self, SshEntry, TmuxEntry};
use crate::state::{AsyncRequest, InputMode, LauncherState, Mode};
use smithay_client_toolkit::compositor::Region;
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self as effects, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};

use calloop::generic::Generic;
use calloop::ping::{Ping, make_ping};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{
    EventLoop, Interest, LoopHandle, Mode as CalloopMode, PostAction, RegistrationToken,
};
use serde::Deserialize;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers, RepeatInfo,
};
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, BTN_LEFT, PointerEvent, PointerEventKind, PointerHandler,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm, registry_handlers,
};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixListener;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_output::{Transform as WlTransform, WlOutput};
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm;
use wayland_client::protocol::wl_subcompositor::WlSubcompositor;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

#[derive(Debug, Deserialize)]
struct DaemonCmd {
    cmd: String,
    #[serde(default)]
    prefix: String,
}

enum WorkerResult {
    Qalc {
        expr: String,
        res: Option<String>,
    },
    Cliphist(Vec<String>),
    ClipThumb {
        clip_id: String,
        img: Option<DecodedImage>,
    },
    Files(Vec<crate::sources::FileEntry>),
    FilePreview {
        path: String,
        content: Option<crate::sources::FilePreviewContent>,
    },
    Tmux(Vec<TmuxEntry>),
    Ssh(Vec<SshEntry>),
    QsState(QsState),
}

struct ActiveWindow {
    layer: LayerSurface,
    viewport: Option<WpViewport>,
    sheet_surface: Option<WlSurface>,
    subsurface: Option<WlSubsurface>,
    configured: bool,
    width: i32,
    height: i32,
    bar_offset: i32,
    scrim: Option<[u8; 4]>,
    effect: Option<ExtBackgroundEffectSurfaceV1>,
    blur_bounds: Option<(i32, i32, i32, i32)>,
    motion: Motion,
    closing: Option<Instant>,
    pending_frame: bool,
    wake: Option<Instant>,
    lift: i32,
    opacity: f32,
    hit_map: HitMap,
    last_layout: Option<SheetLayout>,
    opened_at: Option<Instant>,
}

impl ActiveWindow {
    fn destroy(self) {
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

struct RepeatKey {
    raw_code: u32,
    token: RegistrationToken,
}

struct DaemonApp {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor_state: CompositorState,
    shm: Shm,
    layer_shell: LayerShell,
    subcompositor: Option<WlSubcompositor>,
    viewporter: Option<WpViewporter>,
    effects: Option<ExtBackgroundEffectManagerV1>,
    reduced: bool,
    qh: QueueHandle<Self>,
    loop_handle: LoopHandle<'static, Self>,

    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    modifiers: Modifiers,
    repeat_info: RepeatInfo,
    repeat_key: Option<RepeatKey>,

    pool: SlotPool,
    scrim_pool: SlotPool,
    renderer: Renderer,
    state: LauncherState,
    window: Option<ActiveWindow>,
    scale: i32,
    dirty: bool,
    bench: bool,
    pointer_on_sheet: bool,
    scroll_accum: f64,

    worker_tx: Sender<AsyncRequest>,
    result_rx: Receiver<WorkerResult>,
    exit: bool,
}

impl DaemonApp {
    fn open_or_toggle(&mut self, cmd: &str, prefix: &str, received_at: Instant) {
        match cmd {
            "close" => {
                self.close_window();
            }
            "open" => {
                self.state.open_with(prefix);
                if self.state.open {
                    self.ensure_window(received_at);
                } else {
                    self.close_window();
                }
            }
            "toggle" => {
                self.state.toggle(prefix);
                if self.state.open {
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
            Some("folio-launcher"),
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
            closing: None,
            pending_frame: false,
            wake: None,
            lift: 0,
            opacity: 1.,
            hit_map: HitMap::default(),
            last_layout: None,
            opened_at: Some(opened_at),
        });
        self.dirty = true;
    }

    fn close_window(&mut self) {
        self.cancel_repeat();
        self.state.close();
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

    fn destroy_window(&mut self) {
        if let Some(win) = self.window.take() {
            win.destroy();
        }
        self.pointer_on_sheet = false;
        self.scroll_accum = 0.0;
        self.dirty = false;
    }

    fn refresh_scale(&mut self) {
        let mut best = 1i32;
        for out in self.output_state.outputs() {
            if let Some(info) = self.output_state.info(&out) {
                best = best.max(info.scale_factor);
            }
        }
        self.scale = best.max(1);
    }

    fn redraw(&mut self) {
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
        let full_h = win.height + win.bar_offset;
        let scale = self.scale.max(1);
        let (sheet_pm, hit_map, layout, moving, pulse, opacity, lift) = if let Some(at) = closing {
            let progress = (at.elapsed().as_secs_f32() / 0.070).min(1.);
            let opacity = win.opacity * (1. - progress * progress);
            (
                self.renderer.last_frame().unwrap(),
                HitMap::default(),
                win.last_layout.take().unwrap(),
                true,
                false,
                opacity,
                win.lift,
            )
        } else {
            self.state
                .ensure_selected_visible(max_rows(&self.state, full_h));
            let layout = compute_layout(&self.state, win.width, full_h);
            let position = layout
                .row_y(self.state.selected, self.state.active_row_height() as f32)
                .unwrap_or_default();
            let frame = win
                .motion
                .frame(t_start, &self.state, position, self.reduced);
            win.lift = frame.lift;
            win.opacity = frame.opacity;
            let (pm, hits) = self
                .renderer
                .render_frame(&self.state, &layout, scale as f32, &frame);
            (
                pm,
                hits,
                layout,
                frame.moving,
                frame.pulse,
                frame.opacity,
                frame.lift,
            )
        };
        // One callback at a time, even when several key presses arrive in one refresh.
        let parent = win.layer.wl_surface();
        if moving && !win.pending_frame {
            parent.frame(&self.qh, parent.clone());
            win.pending_frame = true;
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
            // 1. Paint 1x1 scrim buffer (4 bytes!) once per open or theme change.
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
                }
            }

            // 2. Blit sheet onto subsurface buffer @ output scale.
            let px_w = sheet_pm.width() as i32;
            let px_h = sheet_pm.height() as i32;
            let stride = px_w * 4;
            if let Ok((sheet_buf, canvas)) =
                self.pool
                    .create_buffer(px_w, px_h, stride, wl_shm::Format::Argb8888)
            {
                copy_pixmap_to_wl_argb8888(sheet_pm, canvas, opacity);
                sheet_surf.set_buffer_scale(scale);
                sheet_buf.attach_to(sheet_surf).ok();
                sheet_surf.damage_buffer(0, 0, px_w, px_h);

                let top_y = sheet_top(&self.state, full_h);
                let sub_x = (win.width - layout.surface_w) / 2;
                let sub_y = (top_y - win.bar_offset - SHADOW_PAD_TOP + lift).max(0);
                let bounds = (
                    sub_x + SHADOW_PAD_X + 1,
                    sub_y + SHADOW_PAD_TOP + 1,
                    layout.sheet_w - 2,
                    layout.sheet_h - 2,
                );
                if let Some(effect) = &win.effect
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
                }
                sub.set_position(sub_x, sub_y);
                sheet_surf.commit();
            }

            win.layer.wl_surface().commit();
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

        win.hit_map = hit_map;
        win.last_layout = Some(layout);

        if self.bench {
            if let Some(opened) = win.opened_at.take() {
                eprintln!(
                    "[folio-launcher] first-frame: total={:.2}ms (render={:.2}ms, blit+commit={:.2}ms)",
                    opened.elapsed().as_secs_f64() * 1000.0,
                    t_render.as_secs_f64() * 1000.0,
                    (t_start.elapsed() - t_render).as_secs_f64() * 1000.0
                );
            } else {
                eprintln!(
                    "[folio-launcher] frame: render={:.2}ms total={:.2}ms",
                    t_render.as_secs_f64() * 1000.0,
                    t_start.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
    }

    fn flush_async_requests(&mut self) {
        if self.state.pending_requests.is_empty() {
            return;
        }
        let reqs = std::mem::take(&mut self.state.pending_requests);
        for req in reqs {
            let _ = self.worker_tx.send(req);
        }
    }

    fn drain_worker_results(&mut self) {
        let mut changed = false;
        while let Ok(res) = self.result_rx.try_recv() {
            match res {
                WorkerResult::Qalc { expr, res } => {
                    self.state.apply_qalc_result(expr, res);
                    changed = true;
                }
                WorkerResult::Cliphist(lines) => {
                    self.state.loading_clip = false;
                    self.state.clip_entries = lines;
                    if self.state.mode() == Mode::Clip {
                        self.state.rebuild_items();
                        changed = true;
                    }
                }
                WorkerResult::ClipThumb { clip_id, img } => {
                    if let Some(im) = img {
                        self.state.clip_thumbs.insert(clip_id, im);
                        if self.state.mode() == Mode::Clip {
                            changed = true;
                        }
                    }
                }
                WorkerResult::Files(entries) => {
                    self.state.loading_files = false;
                    self.state.files_loaded_at = Some(Instant::now());
                    self.state.file_entries = entries;
                    if self.state.open && self.state.mode() == Mode::Files {
                        self.state.rebuild_items();
                        changed = true;
                    }
                }
                WorkerResult::FilePreview { path, content } => {
                    if let Some(c) = content {
                        if self.state.file_previews.len() >= 64 {
                            self.state.file_previews.clear();
                            self.state.file_preview_requested.clear();
                        }
                        self.state.file_previews.insert(path, c);
                        if self.state.open && self.state.mode() == Mode::Files {
                            changed = true;
                        }
                    }
                }
                WorkerResult::Tmux(entries) => {
                    self.state.loading_tmux = false;
                    self.state.tmux_entries = entries;
                    if self.state.open
                        && (self.state.mode() == Mode::Search || self.state.locked_section == "tms")
                    {
                        self.state.rebuild_items();
                        changed = true;
                    }
                }
                WorkerResult::Ssh(entries) => {
                    self.state.loading_ssh = false;
                    self.state.ssh_entries = entries;
                    if self.state.open && self.state.locked_section == "ssh" {
                        self.state.rebuild_items();
                        changed = true;
                    }
                }
                WorkerResult::QsState(qs) => {
                    let bar_changed = self.state.qs.bar_hidden != qs.bar_hidden;
                    self.state.qs = qs;
                    if self.state.open {
                        self.state.rebuild_items();
                        if bar_changed && let Some(ref mut win) = self.window {
                            let new_bar = self.state.bar_offset();
                            if win.bar_offset != new_bar {
                                win.bar_offset = new_bar;
                                win.layer.set_margin(new_bar, 0, 0, 0);
                            }
                        }
                        changed = true;
                    }
                }
            }
        }
        self.flush_async_requests();
        if changed && self.state.open {
            self.dirty = true;
            self.redraw();
        }
    }

    fn max_visible_rows(&self) -> usize {
        if let Some(ref win) = self.window
            && let Some(ref layout) = win.last_layout
        {
            return layout.max_rows;
        }
        max_rows(&self.state, 800)
    }

    fn handle_key_action(&mut self, keysym: Keysym, utf8: Option<&str>) {
        if !self.state.open {
            return;
        }
        let max_rows = self.max_visible_rows();
        self.state.hovered_row = None;
        self.dispatch_key(keysym, utf8, max_rows);
        self.flush_async_requests();
        if !self.state.open {
            self.close_window();
        } else {
            self.dirty = true;
            self.redraw();
        }
    }

    fn dispatch_key(&mut self, keysym: Keysym, utf8: Option<&str>, max_rows: usize) {
        let ctrl = self.modifiers.ctrl;
        let alt = self.modifiers.alt;
        let shift = self.modifiers.shift;
        let cmd_key = normalize_command_keysym(keysym);

        if self.state.show_help {
            if matches!(cmd_key, Keysym::Escape | Keysym::q | Keysym::question)
                || (ctrl
                    && matches!(
                        cmd_key,
                        Keysym::c
                            | Keysym::C
                            | Keysym::bracketleft
                            | Keysym::slash
                            | Keysym::question
                            | Keysym::o
                    ))
            {
                self.state.show_help = false;
            }
            return;
        }

        if self.state.pending_network.is_some() {
            if ctrl && !alt && !shift && matches!(cmd_key, Keysym::c | Keysym::bracketleft) {
                self.state.step_back();
                return;
            }
        } else {
            if ctrl && !alt && matches!(cmd_key, Keysym::slash | Keysym::question) {
                self.state.toggle_help();
                return;
            }
            if alt && !ctrl && cmd_key == Keysym::p {
                self.state.toggle_preview();
                return;
            }
            if ctrl && !alt && cmd_key == Keysym::o {
                self.state.jump_back();
                return;
            }
            if !alt
                && ((ctrl && !shift && matches!(cmd_key, Keysym::c | Keysym::bracketleft))
                    || (keysym == Keysym::Escape && self.state.escape_navigates()))
            {
                self.state.input_mode = InputMode::Normal;
                self.state.armed.clear();
                return;
            }
        }

        let mut keysym = if ctrl || alt { cmd_key } else { keysym };
        if self.state.normal_mode() {
            let pending = self.state.input_mode == InputMode::PendingG;
            self.state.input_mode = InputMode::Normal;
            match cmd_key {
                Keysym::u | Keysym::d if ctrl => {
                    let half = (max_rows / 2).max(1) as isize;
                    self.jump(if cmd_key == Keysym::u { -half } else { half }, max_rows);
                    return;
                }
                _ if ctrl || alt => {}
                Keysym::i | Keysym::slash => {
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::a => {
                    self.state.cursor = self.state.input.len();
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::I => {
                    self.state.cursor = 0;
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::c | Keysym::x => {
                    self.state.clear_input();
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::colon => {
                    self.state.start("actions");
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::f | Keysym::asciitilde => {
                    self.state.start("~");
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::at => {
                    self.state.start("@");
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::semicolon => {
                    self.state.start(";");
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::equal => {
                    self.state.start("=");
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::greater => {
                    self.state.start(">");
                    self.state.input_mode = InputMode::Insert;
                    return;
                }
                Keysym::question => {
                    self.state.toggle_help();
                    return;
                }
                Keysym::p => {
                    self.state.toggle_preview();
                    return;
                }
                Keysym::y => {
                    self.state.copy_selected_quick();
                    return;
                }
                Keysym::g if !pending => {
                    self.state.input_mode = InputMode::PendingG;
                    return;
                }
                Keysym::g | Keysym::Home | Keysym::G | Keysym::End => {
                    let last = matches!(cmd_key, Keysym::G | Keysym::End);
                    let count = self
                        .state
                        .panel
                        .as_ref()
                        .map_or(self.state.items.len(), |p| p.len())
                        as isize;
                    self.jump(if last { count } else { -count }, max_rows);
                    return;
                }
                Keysym::H | Keysym::M | Keysym::L if self.state.panel.is_none() => {
                    if !self.state.items.is_empty() {
                        let vis = self
                            .state
                            .items
                            .len()
                            .saturating_sub(self.state.scroll_offset)
                            .min(max_rows);
                        if vis > 0 {
                            let target = match cmd_key {
                                Keysym::H => self.state.scroll_offset,
                                Keysym::M => self.state.scroll_offset + vis / 2,
                                _ => self.state.scroll_offset + vis - 1,
                            };
                            self.state.selected = target.min(self.state.items.len() - 1);
                            self.state.armed.clear();
                            self.state.queue_selected_file_preview();
                        }
                    }
                    return;
                }
                Keysym::j => keysym = Keysym::Down,
                Keysym::k => keysym = Keysym::Up,
                Keysym::h | Keysym::Left => keysym = Keysym::Escape,
                Keysym::l | Keysym::Right => keysym = Keysym::Return,
                Keysym::space => return self.state.toggle_panel(),
                Keysym::q => return self.state.close(),
                Keysym::Escape
                | Keysym::Return
                | Keysym::KP_Enter
                | Keysym::Up
                | Keysym::Down
                | Keysym::Page_Up
                | Keysym::Page_Down
                | Keysym::Tab
                | Keysym::ISO_Left_Tab => {}
                _ => return,
            }
        }

        if ctrl && keysym == Keysym::k {
            self.state.toggle_panel();
        } else if let Some(panel) = &mut self.state.panel {
            match keysym {
                Keysym::Escape => self.state.panel_back(),
                Keysym::Return | Keysym::KP_Enter => {
                    if shift && !panel.confirming {
                        panel.select_alternate();
                    }
                    self.state.run_panel_action();
                }
                Keysym::Up | Keysym::ISO_Left_Tab => panel.step(-1),
                Keysym::Down | Keysym::Tab => panel.step(1),
                Keysym::p if ctrl => panel.step(-1),
                Keysym::j | Keysym::n if ctrl => panel.step(1),
                Keysym::Home => panel.select(0),
                Keysym::End => panel.select(panel.len().saturating_sub(1)),
                Keysym::BackSpace => {
                    if ctrl {
                        panel.query.clear();
                    } else {
                        panel.query.pop();
                    }
                    panel.edit("");
                }
                Keysym::w if ctrl => {
                    let trimmed = panel.query.trim_end();
                    let cut = trimmed
                        .rfind(char::is_whitespace)
                        .map(|i| i + 1)
                        .unwrap_or(0);
                    panel.query.truncate(cut);
                    panel.edit("");
                }
                Keysym::u if ctrl => {
                    panel.query.clear();
                    panel.edit("");
                }
                _ if !ctrl && !alt => {
                    if let Some(text) = utf8 {
                        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                        if !clean.is_empty() {
                            panel.edit(&clean);
                        }
                    }
                }
                _ => {}
            }
        } else {
            self.handle_result_key(keysym, utf8, max_rows);
        }
    }

    fn jump(&mut self, delta: isize, max_rows: usize) {
        if let Some(panel) = &mut self.state.panel {
            let index = panel.selected.saturating_add_signed(delta);
            panel.select(index.min(panel.len().saturating_sub(1)));
        } else {
            self.state.page_selection(delta, max_rows);
        }
    }

    fn handle_result_key(&mut self, keysym: Keysym, utf8: Option<&str>, max_rows: usize) {
        let ctrl = self.modifiers.ctrl;
        let shift = self.modifiers.shift;
        let alt = self.modifiers.alt;
        match keysym {
            Keysym::Escape => {
                self.state.step_back();
            }
            Keysym::Return | Keysym::KP_Enter => {
                let idx = self.state.selected;
                self.state.activate(idx, shift);
            }
            Keysym::Up => {
                self.state.move_selection(-1, max_rows);
            }
            Keysym::Down => {
                self.state.move_selection(1, max_rows);
            }
            Keysym::Page_Up => {
                self.state.page_selection(-(max_rows as isize), max_rows);
            }
            Keysym::Page_Down => {
                self.state.page_selection(max_rows as isize, max_rows);
            }
            Keysym::Tab => {
                if self.state.inbox() && self.state.action_notice.is_none() {
                    self.state.open_notice_actions();
                } else {
                    let comp = self.state.completion();
                    if !comp.is_empty() {
                        self.state.start(&comp);
                    } else if matches!(self.state.mode(), Mode::Search | Mode::Actions) {
                        self.state.toggle_actions();
                    }
                }
            }
            Keysym::ISO_Left_Tab => {
                if self.state.can_step_back() {
                    self.state.step_back();
                }
            }
            Keysym::BackSpace => {
                if ctrl {
                    self.delete_prev_word();
                } else {
                    self.state.backspace();
                }
            }
            Keysym::Delete => {
                if self.state.inbox() && self.state.action_notice.is_none() {
                    self.state.quick_notice_op(false);
                } else if self.state.pending_network.is_none()
                    && self.state.cursor < self.state.input.len()
                {
                    let next = self.state.input[self.state.cursor..]
                        .chars()
                        .next()
                        .map(|c| self.state.cursor + c.len_utf8())
                        .unwrap_or(self.state.input.len());
                    self.state.input.drain(self.state.cursor..next);
                    self.state.rebuild_items();
                }
            }
            Keysym::Left => {
                if self.state.cursor > 0 {
                    self.state.cursor = self.state.input[..self.state.cursor]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                }
            }
            Keysym::Right => {
                if self.state.cursor < self.state.input.len() {
                    if let Some(ch) = self.state.input[self.state.cursor..].chars().next() {
                        self.state.cursor += ch.len_utf8();
                    }
                } else if !self.state.suggestion().is_empty() {
                    let comp = self.state.completion();
                    if !comp.is_empty() {
                        self.state.start(&comp);
                    }
                }
            }
            Keysym::Home => {
                self.state.cursor = 0;
            }
            Keysym::End => {
                self.state.cursor = self.state.input.len();
            }
            Keysym::a if ctrl => {
                self.state.cursor = 0;
            }
            Keysym::e if ctrl => {
                self.state.cursor = self.state.input.len();
            }
            Keysym::w if ctrl => {
                self.delete_prev_word();
            }
            Keysym::p if ctrl => {
                self.state.move_selection(-1, max_rows);
            }
            Keysym::j | Keysym::n if ctrl => {
                self.state.move_selection(1, max_rows);
            }
            Keysym::u if ctrl => {
                self.state.clear_input();
            }
            Keysym::y if ctrl => {
                self.state.copy_selected_quick();
            }
            Keysym::C if ctrl && shift => {
                self.state.copy_selected_quick();
            }
            Keysym::h if ctrl => {
                if self.state.pending_network.is_some() {
                    self.state.show_password = !self.state.show_password;
                }
            }
            Keysym::space if !ctrl && !alt => {
                if self.state.pending_network.is_none()
                    && self.state.mode() == Mode::Controls
                    && self.state.locked_action.is_empty()
                    && !self.state.directory_mode()
                    && !self.state.inbox()
                    && !self.state.input.trim().is_empty()
                {
                    let comp = self.state.completion();
                    if !comp.is_empty() && comp.ends_with(' ') {
                        self.state.start(&comp);
                    } else {
                        self.state.insert_text(" ");
                    }
                } else {
                    self.state.insert_text(" ");
                }
            }
            _ => {
                if !ctrl
                    && !alt
                    && let Some(txt) = utf8
                    && !txt.is_empty()
                    && !txt.chars().all(|c| c.is_control())
                {
                    let clean: String = txt.chars().filter(|c| !c.is_control()).collect();
                    if !clean.is_empty() {
                        self.state.insert_text(&clean);
                    }
                }
            }
        }
    }

    fn delete_prev_word(&mut self) {
        if self.state.pending_network.is_some() {
            self.state.password.clear();
            return;
        }
        if self.state.cursor == 0 {
            self.state.backspace();
            return;
        }
        let mut idx = self.state.cursor;
        let bytes = self.state.input.as_bytes();
        while idx > 0 && bytes[idx - 1].is_ascii_whitespace() {
            idx -= 1;
        }
        while idx > 0 && !bytes[idx - 1].is_ascii_whitespace() {
            idx -= 1;
        }
        while idx > 0 && !self.state.input.is_char_boundary(idx) {
            idx -= 1;
        }
        self.state.input.drain(idx..self.state.cursor);
        self.state.cursor = idx;
        self.state.rebuild_items();
    }

    fn start_repeat(&mut self, event: KeyEvent) {
        let RepeatInfo::Repeat { rate, delay } = self.repeat_info else {
            return;
        };
        let rate_hz = rate.get().max(1) as u64;
        let interval = Duration::from_micros(1_000_000 / rate_hz);
        let initial = Duration::from_millis(delay as u64);
        let KeyEvent {
            raw_code,
            keysym,
            utf8,
            ..
        } = event;

        let in_panel = self.state.panel.is_some();
        let normal = self.state.normal_mode();
        let password = self.state.pending_network.is_some();
        let mode = self.state.mode();
        let ctrl = self.modifiers.ctrl;
        if let Ok(token) = self.loop_handle.insert_source(
            Timer::from_duration(initial),
            move |_, _, app: &mut DaemonApp| {
                if !app.state.open
                    || app.state.panel.is_some() != in_panel
                    || app.state.normal_mode() != normal
                    || app.state.pending_network.is_some() != password
                    || app.state.mode() != mode
                    || app.modifiers.ctrl != ctrl
                {
                    return TimeoutAction::Drop;
                }
                app.handle_key_action(keysym, utf8.as_deref());
                TimeoutAction::ToDuration(interval)
            },
        ) {
            self.repeat_key = Some(RepeatKey { raw_code, token });
        }
    }

    fn cancel_repeat(&mut self) {
        if let Some(rep) = self.repeat_key.take() {
            self.loop_handle.remove(rep.token);
        }
    }

    fn handle_sheet_click(&mut self, x: f32, y: f32) {
        let Some(ref win) = self.window else {
            return;
        };
        let target = win.hit_map.hit(x, y);
        if self.state.show_help
            && !matches!(&target, Some(HitTarget::HelpBody | HitTarget::ToggleHelp))
        {
            self.state.show_help = false;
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
            HitTarget::Breadcrumb(idx) => {
                if self.state.pending_network.is_some() {
                    if idx == 0 {
                        self.state.start("@");
                    } else {
                        self.state.step_back();
                    }
                } else if self.state.action_notice.is_some() {
                    if idx == 0 {
                        self.state.start("@");
                    } else if idx == 1 {
                        self.state.step_back();
                    }
                } else if self.state.mode() == Mode::Controls {
                    if idx == 0 {
                        if self.state.locked_section.is_empty() {
                            self.state.start("");
                        } else {
                            self.state.start("@");
                        }
                    } else if idx == 1 && !self.state.locked_action.is_empty() {
                        let sec = self.state.locked_section.clone();
                        self.state.start(&format!("@{sec} "));
                    }
                } else {
                    self.state.start("");
                }
            }
            HitTarget::ClearInput => self.state.clear_input(),
            HitTarget::TogglePasswordVis => {
                self.state.show_password = !self.state.show_password;
            }
            HitTarget::Row(idx) => self.state.activate(idx, self.modifiers.shift),
            HitTarget::ActivateSelected => {
                if self.state.pending_network.is_some() {
                    self.state.submit_password();
                } else {
                    let sel = self.state.selected;
                    self.state.activate(sel, self.modifiers.shift);
                }
            }
            HitTarget::ToggleActions => self.state.toggle_actions(),
            HitTarget::EscLink => self.state.step_back(),
        }
        self.flush_async_requests();
        if !self.state.open {
            self.close_window();
        } else {
            self.dirty = true;
            self.redraw();
        }
    }

    fn handle_sheet_hover(&mut self, x: f32, y: f32) {
        let Some(ref win) = self.window else {
            return;
        };
        if self.state.normal_mode() {
            return;
        }
        let target = win.hit_map.hit(x, y);
        if let Some(panel) = &mut self.state.panel {
            if let Some(HitTarget::PanelRow(index)) = target
                && panel.selected != index
            {
                panel.select(index);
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
            Some(HitTarget::Row(idx)) => self.state.hovered_row = Some(idx),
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
            self.dirty = true;
            self.redraw();
        }
    }
}

impl CompositorHandler for DaemonApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        new_factor: i32,
    ) {
        if new_factor > 0 && new_factor != self.scale {
            self.scale = new_factor;
            if self.state.open {
                self.dirty = true;
                self.redraw();
            }
        }
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        _new_transform: WlTransform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        _time: u32,
    ) {
        let Some(win) = &mut self.window else { return };
        if win.layer.wl_surface() != _surface {
            return;
        }
        win.pending_frame = false;
        if self.dirty {
            self.redraw();
        }
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        output: &WlOutput,
    ) {
        if let Some(info) = self.output_state.info(output)
            && info.scale_factor > 0
            && info.scale_factor != self.scale
        {
            self.scale = info.scale_factor;
            if self.state.open {
                self.dirty = true;
                self.redraw();
            }
        }
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        _output: &WlOutput,
    ) {
    }
}

impl OutputHandler for DaemonApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
        self.refresh_scale();
    }

    fn update_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
        self.refresh_scale();
    }

    fn output_destroyed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
    }
}

impl LayerShellHandler for DaemonApp {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        if self
            .window
            .as_ref()
            .is_some_and(|w| w.layer.wl_surface() == _layer.wl_surface())
        {
            self.state.close();
            self.cancel_repeat();
            self.destroy_window();
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        if let Some(ref mut win) = self.window {
            if win.layer.wl_surface() != _layer.wl_surface() {
                return;
            }
            if configure.new_size.0 > 0 {
                win.width = configure.new_size.0 as i32;
            }
            if configure.new_size.1 > 0 {
                win.height = configure.new_size.1 as i32;
            }
            win.configured = true;
            win.scrim = None;
        }
        if self.state.open {
            self.redraw();
        }
    }
}

impl SeatHandler for DaemonApp {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: WlSeat) {}

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            self.cancel_repeat();
            if let Some(kb) = self.keyboard.take() {
                kb.release();
            }
        }
        if capability == Capability::Pointer
            && let Some(ptr) = self.pointer.take()
        {
            ptr.release();
        }
    }

    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: WlSeat) {}
}

impl KeyboardHandler for DaemonApp {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _surface: &WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _surface: &WlSurface,
        _serial: u32,
    ) {
        self.cancel_repeat();
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        self.cancel_repeat();
        let before = self.state.mode();
        let normal = self.state.normal_mode();
        let help = self.state.show_help;
        self.handle_key_action(event.keysym, event.utf8.as_deref());
        let cmd_key = normalize_command_keysym(event.keysym);
        let non_repeat_chord = (self.modifiers.ctrl
            && matches!(
                cmd_key,
                Keysym::c
                    | Keysym::C
                    | Keysym::bracketleft
                    | Keysym::k
                    | Keysym::o
                    | Keysym::y
                    | Keysym::slash
                    | Keysym::question
            ))
            || (self.modifiers.alt && cmd_key == Keysym::p);
        if self.state.open
            && !self.state.show_help
            && help == self.state.show_help
            && normal == self.state.normal_mode()
            && (!normal || normal_repeat(cmd_key, self.modifiers.ctrl))
            && !non_repeat_chord
            && is_repeatable(event.keysym, before, self.state.mode())
        {
            self.start_repeat(event);
        }
    }

    fn release_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        // Shift can be released first, changing the symbol from @ to 2.
        if let Some(ref rep) = self.repeat_key
            && rep.raw_code == event.raw_code
        {
            self.cancel_repeat();
        }
    }

    fn update_modifiers(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        _serial: u32,
        modifiers: Modifiers,
        _layout: u32,
    ) {
        self.modifiers = modifiers;
    }

    fn update_repeat_info(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &WlKeyboard,
        info: RepeatInfo,
    ) {
        self.repeat_info = info;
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
                                self.redraw();
                            }
                        }
                    }
                }
                PointerEventKind::Motion { .. } => {
                    self.pointer_on_sheet = on_sheet;
                    if on_sheet {
                        self.handle_sheet_hover(ev.position.0 as f32, ev.position.1 as f32);
                    }
                }
                PointerEventKind::Press { button, .. } if button == BTN_LEFT => {
                    if on_sheet {
                        self.handle_sheet_click(ev.position.0 as f32, ev.position.1 as f32);
                    } else if self.state.show_help {
                        self.state.show_help = false;
                        self.redraw();
                    } else if self.state.panel.take().is_some() {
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
                    let steps = if discrete != 0 {
                        discrete as isize
                    } else {
                        self.scroll_accum += absolute;
                        let s = (self.scroll_accum / 24.0).trunc() as isize;
                        self.scroll_accum -= (s as f64) * 24.0;
                        s
                    };
                    if steps != 0 {
                        let max_rows = self.max_visible_rows();
                        if let Some(panel) = &mut self.state.panel {
                            panel.step(steps);
                        } else {
                            self.state.scroll_wheel(steps, max_rows);
                        }
                        self.redraw();
                    }
                }
                _ => {}
            }
        }
    }
}

impl ShmHandler for DaemonApp {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for DaemonApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

impl Dispatch<WlSubcompositor, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WlSubcompositor,
        _event: <WlSubcompositor as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for DaemonApp {
    fn event(
        app: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: effects::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let effects::Event::Capabilities { flags } = event {
            app.renderer.glass = u32::from(flags) & effects::Capability::Blur.bits() != 0;
            if app.state.open {
                app.redraw();
            }
        }
    }
}

wayland_client::delegate_noop!(DaemonApp: ignore ExtBackgroundEffectSurfaceV1);

impl Dispatch<WlSubsurface, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WlSubsurface,
        _event: <WlSubsurface as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpViewporter, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewporter,
        _event: <WpViewporter as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpViewport, ()> for DaemonApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewport,
        _event: <WpViewport as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

delegate_compositor!(DaemonApp);
delegate_output!(DaemonApp);
delegate_shm!(DaemonApp);
delegate_seat!(DaemonApp);
delegate_keyboard!(DaemonApp);
delegate_pointer!(DaemonApp);
delegate_layer!(DaemonApp);
delegate_registry!(DaemonApp);

fn normalize_command_keysym(ks: Keysym) -> Keysym {
    match ks {
        Keysym::Cyrillic_io | Keysym::Cyrillic_IO => Keysym::asciitilde,
        Keysym::Cyrillic_shorti => Keysym::q,
        Keysym::Cyrillic_SHORTI => Keysym::Q,
        Keysym::Cyrillic_tse => Keysym::w,
        Keysym::Cyrillic_TSE => Keysym::W,
        Keysym::Cyrillic_u => Keysym::e,
        Keysym::Cyrillic_U => Keysym::E,
        Keysym::Cyrillic_ka => Keysym::r,
        Keysym::Cyrillic_KA => Keysym::R,
        Keysym::Cyrillic_ie => Keysym::t,
        Keysym::Cyrillic_IE => Keysym::T,
        Keysym::Cyrillic_en => Keysym::y,
        Keysym::Cyrillic_EN => Keysym::Y,
        Keysym::Cyrillic_ghe => Keysym::u,
        Keysym::Cyrillic_GHE => Keysym::U,
        Keysym::Cyrillic_sha => Keysym::i,
        Keysym::Cyrillic_SHA => Keysym::I,
        Keysym::Cyrillic_shcha => Keysym::o,
        Keysym::Cyrillic_SHCHA => Keysym::O,
        Keysym::Cyrillic_ze => Keysym::p,
        Keysym::Cyrillic_ZE => Keysym::P,
        Keysym::Cyrillic_ha => Keysym::bracketleft,
        Keysym::Cyrillic_hardsign => Keysym::bracketright,
        Keysym::Cyrillic_ef => Keysym::a,
        Keysym::Cyrillic_EF => Keysym::A,
        Keysym::Cyrillic_yeru => Keysym::s,
        Keysym::Cyrillic_YERU => Keysym::S,
        Keysym::Cyrillic_ve => Keysym::d,
        Keysym::Cyrillic_VE => Keysym::D,
        Keysym::Cyrillic_a => Keysym::f,
        Keysym::Cyrillic_A => Keysym::F,
        Keysym::Cyrillic_pe => Keysym::g,
        Keysym::Cyrillic_PE => Keysym::G,
        Keysym::Cyrillic_er => Keysym::h,
        Keysym::Cyrillic_ER => Keysym::H,
        Keysym::Cyrillic_o => Keysym::j,
        Keysym::Cyrillic_O => Keysym::J,
        Keysym::Cyrillic_el => Keysym::k,
        Keysym::Cyrillic_EL => Keysym::K,
        Keysym::Cyrillic_de => Keysym::l,
        Keysym::Cyrillic_DE => Keysym::L,
        Keysym::Cyrillic_zhe => Keysym::semicolon,
        Keysym::Cyrillic_ZHE => Keysym::colon,
        Keysym::Cyrillic_ya => Keysym::z,
        Keysym::Cyrillic_YA => Keysym::Z,
        Keysym::Cyrillic_che => Keysym::x,
        Keysym::Cyrillic_CHE => Keysym::X,
        Keysym::Cyrillic_es => Keysym::c,
        Keysym::Cyrillic_ES => Keysym::C,
        Keysym::Cyrillic_em => Keysym::v,
        Keysym::Cyrillic_EM => Keysym::V,
        Keysym::Cyrillic_i => Keysym::b,
        Keysym::Cyrillic_I => Keysym::B,
        Keysym::Cyrillic_te => Keysym::n,
        Keysym::Cyrillic_TE => Keysym::N,
        Keysym::Cyrillic_softsign => Keysym::m,
        Keysym::Cyrillic_SOFTSIGN => Keysym::M,
        Keysym::Cyrillic_YU => Keysym::greater,
        _ => ks,
    }
}

fn normal_repeat(key: Keysym, ctrl: bool) -> bool {
    match normalize_command_keysym(key) {
        Keysym::Up | Keysym::Down | Keysym::Page_Up | Keysym::Page_Down | Keysym::j => true,
        Keysym::k => !ctrl,
        Keysym::p | Keysym::n | Keysym::u | Keysym::d => ctrl,
        _ => false,
    }
}

fn is_repeatable(ks: Keysym, before: Mode, after: Mode) -> bool {
    // A prefix that opened a mode has already been consumed.
    before == after
        && !matches!(
            ks,
            Keysym::Escape
                | Keysym::Return
                | Keysym::KP_Enter
                | Keysym::Shift_L
                | Keysym::Shift_R
                | Keysym::Control_L
                | Keysym::Control_R
                | Keysym::Alt_L
                | Keysym::Alt_R
                | Keysym::Super_L
                | Keysym::Super_R
        )
}

fn spawn_worker(
    cfg: AppConfig,
    apps: AppStore,
    niri: NiriClient,
    rx: Receiver<AsyncRequest>,
    tx: Sender<WorkerResult>,
    ping: Ping,
    refresh_ping: Ping,
) {
    thread::Builder::new()
        .name("folio-worker".into())
        .spawn(move || {
            for req in rx {
                match req {
                    AsyncRequest::Qalc(expr) => {
                        let res = math::eval_qalc(&cfg.qalc_bin, &expr);
                        let _ = tx.send(WorkerResult::Qalc { expr, res });
                        ping.ping();
                    }
                    AsyncRequest::Cliphist => {
                        let lines = sources::probe_cliphist(&cfg.cliphist_bin);
                        let _ = tx.send(WorkerResult::Cliphist(lines));
                        ping.ping();
                    }
                    AsyncRequest::ClipThumb { clip_id, format } => {
                        let cfg_c = cfg.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let img = sources::decode_clip_thumb(&cfg_c, &clip_id, &format);
                            let _ = tx_c.send(WorkerResult::ClipThumb { clip_id, img });
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::Files => {
                        let fd_bin = cfg.fd_bin.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let entries = sources::probe_files(&fd_bin);
                            let _ = tx_c.send(WorkerResult::Files(entries));
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::FilePreview { path } => {
                        let cfg_c = cfg.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let content = sources::read_file_preview(&cfg_c, &path);
                            let _ = tx_c.send(WorkerResult::FilePreview { path, content });
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::Tmux => {
                        let snap = niri.snapshot();
                        let entries = sources::probe_tmux(&snap);
                        let _ = tx.send(WorkerResult::Tmux(entries));
                        ping.ping();
                    }
                    AsyncRequest::Ssh => {
                        let entries = sources::probe_ssh();
                        let _ = tx.send(WorkerResult::Ssh(entries));
                        ping.ping();
                    }
                    AsyncRequest::QsState => {
                        if let Some(qs) = qs_ipc::fetch_state(&cfg.qs_sock) {
                            let _ = tx.send(WorkerResult::QsState(qs));
                            ping.ping();
                        }
                    }
                    AsyncRequest::RefreshApps => {
                        apps.refresh_if_changed(Some(refresh_ping.clone()));
                    }
                }
            }
        })
        .ok();
}

pub fn run_daemon(cfg: AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    let bench = env::var("FOLIO_LAUNCHER_BENCH").is_ok_and(|v| v == "1" || v == "true");
    let t0 = Instant::now();

    // Prepare control socket before connecting so CLI calls succeed immediately.
    if let Some(parent) = cfg.launcher_sock.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::remove_file(&cfg.launcher_sock);
    let listener = UnixListener::bind(&cfg.launcher_sock)?;
    listener.set_nonblocking(true)?;

    // Connect to Wayland + Niri + scan desktop apps + load emojis + initialize font engine.
    let conn = Connection::connect_to_env()?;
    let (globals, event_queue) = registry_queue_init(&conn)?;
    let qh = event_queue.handle();

    let registry_state = RegistryState::new(&globals);
    let seat_state = SeatState::new(&globals, &qh);
    let output_state = OutputState::new(&globals, &qh);
    let compositor_state = CompositorState::bind(&globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;
    let layer_shell = LayerShell::bind(&globals, &qh)?;
    let subcompositor = globals.bind::<WlSubcompositor, _, _>(&qh, 1..=1, ()).ok();
    let viewporter = globals.bind::<WpViewporter, _, _>(&qh, 1..=1, ()).ok();

    let mut event_loop: EventLoop<DaemonApp> = EventLoop::try_new()?;
    let loop_handle = event_loop.handle();

    let (worker_tx, worker_rx) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    let (ping, ping_source) = make_ping()?;

    let (refresh_ping, refresh_source) = make_ping()?;
    let apps = AppStore::load(cfg.usage_file.clone(), Some(refresh_ping.clone()));
    let niri = NiriClient::start(Some(refresh_ping.clone()));
    let emojis = sources::load_emojis(&cfg.emoji_file);
    let mut renderer = Renderer::new(&cfg);
    let state = LauncherState::new(cfg.clone(), apps.clone(), niri.clone(), emojis);

    // Pre-warm glyph cache with a single offscreen render so the VERY FIRST hotkey press is ~1ms!
    {
        let layout = compute_layout(&state, 1280, 800);
        let _ = renderer.render_sheet(&state, &layout, 2.0);
    }

    // Pre-allocate SHM pools (8 MiB for HiDPI sheet double-buffering, 4 KiB for 1x1 scrim).
    let pool = SlotPool::new(8 * 1024 * 1024, &shm)?;
    let scrim_pool = SlotPool::new(4096, &shm)?;

    spawn_worker(
        cfg.clone(),
        apps,
        niri,
        worker_rx,
        result_tx,
        ping,
        refresh_ping,
    );

    loop_handle.insert_source(ping_source, |_, _, app: &mut DaemonApp| {
        app.drain_worker_results();
    })?;

    loop_handle.insert_source(refresh_source, |_, _, app: &mut DaemonApp| {
        if app.state.open {
            app.state.rebuild_items();
            app.dirty = true;
            app.redraw();
        }
    })?;

    // Register Unix control socket in calloop.
    loop_handle.insert_source(
        Generic::new(listener, Interest::READ, CalloopMode::Level),
        |_, listener, app: &mut DaemonApp| {
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let received_at = Instant::now();
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut line = String::new();
                        let mut reader = BufReader::new(stream);
                        if reader.read_line(&mut line).is_ok() {
                            let trimmed = line.trim();
                            if !trimmed.is_empty()
                                && let Ok(cmd) = serde_json::from_str::<DaemonCmd>(trimmed)
                            {
                                app.open_or_toggle(&cmd.cmd, &cmd.prefix, received_at);
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
            Ok(PostAction::Continue)
        },
    )?;

    // Register Wayland queue in calloop.
    smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource::new(
        conn.clone(),
        event_queue,
    )
    .insert(loop_handle.clone())?;

    let mut app = DaemonApp {
        registry_state,
        seat_state,
        output_state,
        compositor_state,
        shm,
        layer_shell,
        subcompositor,
        viewporter,
        effects: globals.bind(&qh, 1..=1, ()).ok(),
        reduced: env::var("FOLIO_REDUCED_MOTION").is_ok_and(|v| matches!(v.as_str(), "1" | "true")),
        qh,
        loop_handle,
        keyboard: None,
        pointer: None,
        modifiers: Modifiers::default(),
        repeat_info: RepeatInfo::Disable,
        repeat_key: None,
        pool,
        scrim_pool,
        renderer,
        state,
        window: None,
        scale: 2,
        dirty: false,
        bench,
        pointer_on_sheet: false,
        scroll_accum: 0.0,
        worker_tx,
        result_rx,
        exit: false,
    };

    if bench {
        eprintln!(
            "[folio-launcher] daemon ready in {:.1}ms (socket: {})",
            t0.elapsed().as_secs_f64() * 1000.0,
            cfg.launcher_sock.display()
        );
    }

    while !app.exit {
        let timeout = app
            .window
            .as_ref()
            .and_then(|w| w.wake)
            .map(|t| t.saturating_duration_since(Instant::now()));
        event_loop.dispatch(timeout, &mut app)?;
        if app
            .window
            .as_ref()
            .and_then(|w| w.wake)
            .is_some_and(|t| t <= Instant::now())
        {
            if app.state.open {
                app.state.theme.reload_if_changed(&app.state.cfg.theme_file);
            }
            app.redraw();
        }
        let _ = conn.flush();
    }

    let _ = fs::remove_file(&cfg.launcher_sock);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_repeat_only_moves_selection() {
        for key in [
            Keysym::l,
            Keysym::g,
            Keysym::i,
            Keysym::space,
            Keysym::q,
            Keysym::Right,
        ] {
            assert!(!normal_repeat(key, false));
        }
        assert!(normal_repeat(Keysym::k, false));
        assert!(!normal_repeat(Keysym::k, true));
        assert!(normal_repeat(Keysym::d, true));
    }

    #[test]
    fn mode_prefix_is_consumed_once() {
        assert!(!is_repeatable(Keysym::at, Mode::Search, Mode::Controls));
        assert!(is_repeatable(Keysym::at, Mode::Note, Mode::Note));
        assert!(is_repeatable(Keysym::Down, Mode::Controls, Mode::Controls));
        assert!(is_repeatable(Keysym::BackSpace, Mode::Search, Mode::Search));
    }

    #[test]
    fn command_keysym_normalizes_cyrillic() {
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_es), Keysym::c);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_ES), Keysym::C);
        assert_eq!(
            normalize_command_keysym(Keysym::Cyrillic_ha),
            Keysym::bracketleft
        );
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_o), Keysym::j);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_el), Keysym::k);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_pe), Keysym::g);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_PE), Keysym::G);
        assert!(normal_repeat(Keysym::Cyrillic_o, false));
        assert!(normal_repeat(Keysym::Cyrillic_el, false));
        assert!(!normal_repeat(Keysym::Cyrillic_el, true));
    }
}
