use crate::layout::{CARD_W, LogicalRect, SURFACE_PAD_RIGHT, SURFACE_PAD_TOP, viewport_limits};
use crate::protocol::{ClientMsg, FrameReader, PROTOCOL_VERSION, verify_peer_uid};
use crate::renderer::{GlassRenderer, blit_premul_rgba_to_wl_shm};
use crate::state::OverlayState;
use calloop::generic::Generic;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction, RegistrationToken};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm, registry_handlers,
};
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::{Transform as WlTransform, WlOutput};
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self as bg_effects, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape as CursorShape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self as frac_scale, WpFractionalScaleV1},
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};

const BACKOFF_MS: &[u64] = &[100, 200, 500, 1000, 2000];

/// Configuration for running the live Wayland notification daemon.
#[derive(Clone, Debug)]
pub struct DaemonConfig {
    pub socket_path: PathBuf,
    /// Optional automatic exit timeout for isolated verification runs.
    pub exit_after_ms: Option<u64>,
    /// Print frame timing and surface lifecycle diagnostics to stderr (never logs message text!).
    pub trace: bool,
}

/// Summary metrics collected during a daemon run (useful for isolated verification & profiling).
#[derive(Clone, Debug, Default)]
pub struct RunStats {
    pub cold_init_ms: f64,
    pub first_frame_ms: Option<f64>,
    pub frames_rendered: u64,
    pub avg_render_ms: f64,
    pub max_render_ms: f64,
    pub maps: u64,
    pub unmaps: u64,
    pub activates_sent: u64,
    pub blur_supported: bool,
    pub fractional_scale_supported: bool,
    pub output_names: Vec<String>,
    pub last_scale: f32,
}

struct ActiveSurface {
    layer: LayerSurface,
    viewport: Option<WpViewport>,
    fractional: Option<WpFractionalScaleV1>,
    effect: Option<ExtBackgroundEffectSurfaceV1>,
    bound_output_name: Option<String>,
    configured: bool,
    pending_frame: bool,
    logical_w: u32,
    logical_h: u32,
    top_margin: i32,
    right_margin: i32,
    last_input_key: Vec<(i32, i32, i32, i32)>,
    last_blur_key: Vec<(i32, i32, i32, i32, i32)>,
    mapped_at: Instant,
}

impl ActiveSurface {
    fn destroy(self) {
        if let Some(effect) = self.effect {
            effect.destroy();
        }
        if let Some(frac) = self.fractional {
            frac.destroy();
        }
        if let Some(vp) = self.viewport {
            vp.destroy();
        }
        drop(self.layer);
    }
}

struct BridgeConn {
    token: RegistrationToken,
    reader: FrameReader,
    write_queue: VecDeque<Vec<u8>>,
    stream_fd: Option<UnixStream>,
}

struct NotifyApp {
    loop_handle: LoopHandle<'static, Self>,
    qh: QueueHandle<Self>,
    start_instant: Instant,
    cfg: DaemonConfig,

    // Wayland globals
    registry_state: RegistryState,
    compositor_state: CompositorState,
    output_state: OutputState,
    seat_state: SeatState,
    layer_shell: LayerShell,
    shm: Shm,
    viewporter: Option<WpViewporter>,
    fractional_mgr: Option<WpFractionalScaleManagerV1>,
    effects_mgr: Option<ExtBackgroundEffectManagerV1>,
    cursor_shape_mgr: Option<WpCursorShapeManagerV1>,
    blur_capable: bool,
    pointer: Option<WlPointer>,
    cursor_shape_device: Option<WpCursorShapeDeviceV1>,
    pointer_enter_serial: Option<u32>,
    last_cursor_shape: Option<CursorShape>,

    // Rendering & SHM buffer pool
    renderer: GlassRenderer,
    pool: Option<SlotPool>,
    surface: Option<ActiveSurface>,
    integer_scale: i32,
    fractional_scale: Option<f32>,

    // Presentation state
    state: OverlayState,
    dirty: bool,
    should_exit: bool,

    // Bridge socket & timers
    bridge: Option<BridgeConn>,
    reconnect_attempt: usize,
    reconnect_timer: Option<RegistrationToken>,
    wake_timer: Option<RegistrationToken>,
    wake_target_ms: Option<u64>,

    // Diagnostics
    stats: RunStats,
    total_render_ms: f64,
}

/// Initialize the GPU renderer, connect to Wayland + bridge socket, and run the event-driven loop.
/// If GPU initialization fails, returns `Err` before connecting or sending `hello`, preserving QML fallback.
pub fn run_daemon(cfg: DaemonConfig) -> Result<RunStats, String> {
    let t_cold = Instant::now();
    // 1. Initialize GPU renderer FIRST — if GPU setup fails, never send `hello` so QML keeps handling previews.
    let renderer = GlassRenderer::new()?;
    let cold_init_ms = t_cold.elapsed().as_secs_f64() * 1000.0;

    // 2. Connect to Wayland compositor and bind required/optional globals.
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("failed to connect to Wayland display: {e}"))?;
    let (globals, event_queue) = registry_queue_init::<NotifyApp>(&conn)
        .map_err(|e| format!("failed to initialize Wayland registry: {e}"))?;
    let qh = event_queue.handle();

    let registry_state = RegistryState::new(&globals);
    let compositor_state = CompositorState::bind(&globals, &qh)
        .map_err(|e| format!("wl_compositor unavailable: {e}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|e| format!("zwlr_layer_shell_v1 unavailable: {e}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm unavailable: {e}"))?;
    let output_state = OutputState::new(&globals, &qh);
    let seat_state = SeatState::new(&globals, &qh);

    let viewporter = globals.bind::<WpViewporter, _, _>(&qh, 1..=1, ()).ok();
    let fractional_mgr = globals
        .bind::<WpFractionalScaleManagerV1, _, _>(&qh, 1..=1, ())
        .ok();
    let effects_mgr = globals
        .bind::<ExtBackgroundEffectManagerV1, _, _>(&qh, 1..=1, ())
        .ok();
    let cursor_shape_mgr = globals
        .bind::<WpCursorShapeManagerV1, _, _>(&qh, 1..=1, ())
        .ok();

    let mut event_loop: EventLoop<'static, NotifyApp> =
        EventLoop::try_new().map_err(|e| format!("failed to create calloop event loop: {e}"))?;
    let loop_handle = event_loop.handle();

    WaylandSource::new(conn.clone(), event_queue)
        .insert(loop_handle.clone())
        .map_err(|e| format!("failed to insert WaylandSource into calloop: {e}"))?;

    if let Some(exit_ms) = cfg.exit_after_ms {
        let _ = loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(exit_ms)),
            |_, _, app| {
                app.should_exit = true;
                TimeoutAction::Drop
            },
        );
    }

    let mut stats = RunStats {
        cold_init_ms,
        fractional_scale_supported: fractional_mgr.is_some() && viewporter.is_some(),
        ..Default::default()
    };

    if cfg.trace {
        eprintln!(
            "[folio-notify] init={:.2}ms adapter='{}' viewporter={} frac_scale={} bg_effect={} cursor_shape={}",
            cold_init_ms,
            renderer.describe_adapter(),
            viewporter.is_some(),
            fractional_mgr.is_some(),
            effects_mgr.is_some(),
            cursor_shape_mgr.is_some(),
        );
    }

    let mut app = NotifyApp {
        loop_handle,
        qh,
        start_instant: Instant::now(),
        cfg,
        registry_state,
        compositor_state,
        output_state,
        seat_state,
        layer_shell,
        shm,
        viewporter,
        fractional_mgr,
        effects_mgr,
        cursor_shape_mgr,
        blur_capable: false,
        pointer: None,
        cursor_shape_device: None,
        pointer_enter_serial: None,
        last_cursor_shape: None,
        renderer,
        pool: None,
        surface: None,
        integer_scale: 1,
        fractional_scale: None,
        state: OverlayState::new(),
        dirty: false,
        should_exit: false,
        bridge: None,
        reconnect_attempt: 0,
        reconnect_timer: None,
        wake_timer: None,
        wake_target_ms: None,
        stats,
        total_render_ms: 0.0,
    };

    // Initial roundtrip so wl_output infos, seat capabilities, and effect capabilities arrive before connecting.
    let _ = event_loop.dispatch(Some(Duration::from_millis(20)), &mut app);
    app.refresh_output_metrics();
    app.connect_bridge();

    while !app.should_exit {
        event_loop
            .dispatch(None, &mut app)
            .map_err(|e| format!("event loop error: {e}"))?;
        if app.dirty && !app.defer_redraw_for_vsync() {
            app.sync_and_redraw();
        }
    }

    app.destroy_surface();
    app.disconnect_bridge(false);

    let last_scale = app.effective_scale();
    let blur_supported = app.blur_capable;
    let total_render_ms = app.total_render_ms;
    let output_names: Vec<String> = app
        .output_state
        .outputs()
        .filter_map(|o| app.output_state.info(&o).and_then(|i| i.name))
        .collect();
    stats = app.stats;
    if stats.frames_rendered > 0 {
        stats.avg_render_ms = total_render_ms / stats.frames_rendered as f64;
    }
    stats.blur_supported = blur_supported;
    stats.last_scale = last_scale;
    stats.output_names = output_names;
    Ok(stats)
}

impl NotifyApp {
    fn now_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    fn effective_scale(&self) -> f32 {
        if self.viewporter.is_some()
            && let Some(fs) = self.fractional_scale
            && fs >= 0.5
        {
            return fs;
        }
        (self.integer_scale.max(1)) as f32
    }

    /// Resolve the `WlOutput` matching `state.focused_output`, or `None` if unavailable.
    fn resolve_target_output(&self) -> (Option<WlOutput>, Option<String>) {
        if let Some(wanted) = self.state.focused_output.as_deref() {
            for out in self.output_state.outputs() {
                if let Some(info) = self.output_state.info(&out)
                    && info.name.as_deref() == Some(wanted)
                {
                    return (Some(out), info.name);
                }
            }
        }
        (None, None)
    }

    /// Query logical viewport size `(w, h)` and integer scale for the active/focused output.
    fn current_output_viewport(&self) -> (f32, f32, i32) {
        let mut best: Option<(f32, f32, i32)> = None;
        for out in self.output_state.outputs() {
            let Some(info) = self.output_state.info(&out) else {
                continue;
            };
            let is_wanted = self
                .state
                .focused_output
                .as_deref()
                .is_some_and(|n| info.name.as_deref() == Some(n));
            let scale = info.scale_factor.max(1);
            let (w, h) = if let Some((lw, lh)) = info.logical_size
                && lw > 0
                && lh > 0
            {
                (lw as f32, lh as f32)
            } else if let Some(mode) = info.modes.iter().find(|m| m.current) {
                (
                    (mode.dimensions.0 as f32 / scale as f32).max(320.0),
                    (mode.dimensions.1 as f32 / scale as f32).max(200.0),
                )
            } else {
                (1440.0, 900.0)
            };
            if is_wanted {
                return (w, h, scale);
            }
            if best.is_none() {
                best = Some((w, h, scale));
            }
        }
        best.unwrap_or((1440.0, 900.0, self.integer_scale.max(1)))
    }

    fn refresh_output_metrics(&mut self) {
        let (out_w, out_h, scale) = self.current_output_viewport();
        if scale != self.integer_scale {
            self.integer_scale = scale;
            self.dirty = true;
        }
        let (_card_w, cap) =
            viewport_limits(out_w, out_h, self.state.top_inset, self.state.right_inset);
        self.state.set_capacity(cap);
    }

    fn connect_bridge(&mut self) {
        if self.bridge.is_some() {
            return;
        }
        if let Some(tok) = self.reconnect_timer.take() {
            self.loop_handle.remove(tok);
        }

        match UnixStream::connect(&self.cfg.socket_path) {
            Ok(stream) => {
                if let Err(e) = verify_peer_uid(&stream) {
                    if self.cfg.trace {
                        eprintln!("[folio-notify] bridge peer check rejected: {e}");
                    }
                    self.schedule_reconnect();
                    return;
                }
                if let Err(e) = stream.set_nonblocking(true) {
                    if self.cfg.trace {
                        eprintln!("[folio-notify] failed to set nonblocking bridge socket: {e}");
                    }
                    self.schedule_reconnect();
                    return;
                }
                let Ok(stream_clone) = stream.try_clone() else {
                    self.schedule_reconnect();
                    return;
                };
                let source = Generic::new(stream, Interest::READ, Mode::Level);
                match self.loop_handle.insert_source(source, |_, stream, app| {
                    app.on_bridge_readable(stream);
                    Ok(PostAction::Continue)
                }) {
                    Ok(token) => {
                        self.reconnect_attempt = 0;
                        self.bridge = Some(BridgeConn {
                            token,
                            reader: FrameReader::new(),
                            write_queue: VecDeque::new(),
                            stream_fd: Some(stream_clone),
                        });
                        if self.cfg.trace {
                            eprintln!(
                                "[folio-notify] connected to bridge {}",
                                self.cfg.socket_path.display()
                            );
                        }
                        self.send_client_msg(&ClientMsg::Hello {
                            v: PROTOCOL_VERSION,
                            ready: true,
                        });
                    }
                    Err(e) => {
                        if self.cfg.trace {
                            eprintln!("[folio-notify] calloop bridge insert failed: {e}");
                        }
                        self.schedule_reconnect();
                    }
                }
            }
            Err(_) => {
                self.schedule_reconnect();
            }
        }
    }

    fn disconnect_bridge(&mut self, schedule_retry: bool) {
        if let Some(conn) = self.bridge.take() {
            self.loop_handle.remove(conn.token);
        }
        self.state.on_disconnect();
        self.destroy_surface();
        self.clear_wake_timer();
        if schedule_retry && !self.should_exit {
            self.schedule_reconnect();
        }
    }

    fn schedule_reconnect(&mut self) {
        if self.reconnect_timer.is_some() || self.should_exit {
            return;
        }
        let delay_ms = BACKOFF_MS[self.reconnect_attempt.min(BACKOFF_MS.len() - 1)];
        self.reconnect_attempt = self.reconnect_attempt.saturating_add(1);
        if let Ok(tok) = self.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(delay_ms)),
            |_, _, app| {
                app.reconnect_timer = None;
                app.connect_bridge();
                TimeoutAction::Drop
            },
        ) {
            self.reconnect_timer = Some(tok);
        }
    }

    fn send_client_msg(&mut self, msg: &ClientMsg) {
        let Ok(bytes) = msg.encode_line() else {
            return;
        };
        if matches!(msg, ClientMsg::Activate { .. }) {
            self.stats.activates_sent += 1;
        }
        let mut disconnect = false;
        if let Some(bridge) = self.bridge.as_mut() {
            bridge.write_queue.push_back(bytes);
            if let Some(stream) = bridge.stream_fd.as_mut() {
                while let Some(front) = bridge.write_queue.front_mut() {
                    match stream.write(front) {
                        Ok(0) => {
                            disconnect = true;
                            break;
                        }
                        Ok(n) if n >= front.len() => {
                            bridge.write_queue.pop_front();
                        }
                        Ok(n) => {
                            front.drain(..n);
                            break;
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                        Err(_) => {
                            disconnect = true;
                            break;
                        }
                    }
                }
            }
        }
        if disconnect {
            self.disconnect_bridge(true);
        }
    }

    fn on_bridge_readable(&mut self, mut stream: &UnixStream) {
        let mut buf = [0u8; 8192];
        let mut chunks = Vec::new();
        let mut eof_or_err = false;
        loop {
            match stream.read(&mut buf) {
                Ok(0) => {
                    eof_or_err = true;
                    break;
                }
                Ok(n) => chunks.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    eof_or_err = true;
                    break;
                }
            }
        }

        if !chunks.is_empty() {
            let parsed = if let Some(bridge) = self.bridge.as_mut() {
                bridge.reader.push_and_drain(&chunks)
            } else {
                return;
            };
            match parsed {
                Ok(msgs) => {
                    let now = self.now_ms();
                    for msg in msgs {
                        if self.state.apply_shell_msg(msg, now) {
                            self.dirty = true;
                        }
                    }
                }
                Err(err) => {
                    if self.cfg.trace {
                        eprintln!("[folio-notify] bridge frame rejected: {err}");
                    }
                    self.disconnect_bridge(true);
                    return;
                }
            }
        }

        if eof_or_err {
            if self.cfg.trace {
                eprintln!("[folio-notify] bridge disconnected; clearing surfaces");
            }
            self.disconnect_bridge(true);
            return;
        }

        if self.dirty {
            self.sync_and_redraw();
        }
    }

    fn ensure_surface(&mut self, logical_w: u32, logical_h: u32) {
        let (target_out, target_name) = self.resolve_target_output();
        let top_margin = (self.state.top_inset - SURFACE_PAD_TOP).round().max(0.0) as i32;
        let right_margin = (self.state.right_inset - SURFACE_PAD_RIGHT)
            .round()
            .max(0.0) as i32;

        // If the focused output changed, recreate the layer surface on the newly focused output.
        if let Some(ref surf) = self.surface
            && surf.bound_output_name != target_name
        {
            self.destroy_surface();
        }

        if let Some(ref mut surf) = self.surface {
            let mut changed = false;
            if surf.logical_w != logical_w || surf.logical_h != logical_h {
                surf.logical_w = logical_w;
                surf.logical_h = logical_h;
                surf.layer.set_size(logical_w, logical_h);
                changed = true;
            }
            if surf.top_margin != top_margin || surf.right_margin != right_margin {
                surf.top_margin = top_margin;
                surf.right_margin = right_margin;
                surf.layer.set_margin(top_margin, right_margin, 0, 0);
                changed = true;
            }
            // Only commit here if awaiting initial configure; once configured, `sync_and_redraw`
            // commits size/margin atomically alongside the new buffer, viewport, and regions.
            if changed && !surf.configured {
                surf.layer.commit();
            }
            return;
        }

        let wl_surface = self.compositor_state.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl_surface,
            Layer::Overlay,
            Some("folio-notify"),
            target_out.as_ref(),
        );
        layer.set_anchor(Anchor::TOP | Anchor::RIGHT);
        layer.set_exclusive_zone(0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_margin(top_margin, right_margin, 0, 0);
        layer.set_size(logical_w, logical_h);

        let viewport = self
            .viewporter
            .as_ref()
            .map(|vp| vp.get_viewport(layer.wl_surface(), &self.qh, ()));
        let fractional = self
            .fractional_mgr
            .as_ref()
            .map(|fm| fm.get_fractional_scale(layer.wl_surface(), &self.qh, ()));
        let effect = self
            .effects_mgr
            .as_ref()
            .map(|em| em.get_background_effect(layer.wl_surface(), &self.qh, ()));

        layer.commit();
        self.stats.maps += 1;
        if self.cfg.trace {
            eprintln!(
                "[folio-notify] mapped layer surface {}x{} margin=({},{}) output={:?}",
                logical_w, logical_h, top_margin, right_margin, target_name
            );
        }

        self.surface = Some(ActiveSurface {
            layer,
            viewport,
            fractional,
            effect,
            bound_output_name: target_name,
            configured: false,
            pending_frame: false,
            logical_w,
            logical_h,
            top_margin,
            right_margin,
            last_input_key: Vec::new(),
            last_blur_key: Vec::new(),
            mapped_at: Instant::now(),
        });
    }

    fn destroy_surface(&mut self) {
        if let Some(surf) = self.surface.take() {
            surf.destroy();
            self.stats.unmaps += 1;
            if self.cfg.trace {
                eprintln!(
                    "[folio-notify] unmapped layer surface (total_frames={})",
                    self.stats.frames_rendered
                );
            }
        }
        self.pool = None;
        self.fractional_scale = None;
        self.pointer_enter_serial = None;
        self.last_cursor_shape = None;
        self.renderer.release_frame_cache();
        self.dirty = false;
    }

    fn sync_cursor_shape(&mut self) {
        let (Some(dev), Some(serial)) = (&self.cursor_shape_device, self.pointer_enter_serial)
        else {
            return;
        };
        let desired = if self.state.is_pointer_over_clickable_card() {
            CursorShape::Pointer
        } else {
            CursorShape::Default
        };
        if self.last_cursor_shape != Some(desired) {
            dev.set_shape(serial, desired);
            self.last_cursor_shape = Some(desired);
        }
    }

    fn clear_wake_timer(&mut self) {
        if let Some(tok) = self.wake_timer.take() {
            self.loop_handle.remove(tok);
        }
        self.wake_target_ms = None;
    }

    fn schedule_wake(&mut self, next_wake_ms: Option<u64>, now_ms: u64) {
        if next_wake_ms == self.wake_target_ms {
            return;
        }
        self.clear_wake_timer();
        if let Some(target) = next_wake_ms {
            let delay = target.saturating_sub(now_ms).max(1);
            if let Ok(tok) = self.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(delay)),
                |_, _, app| {
                    app.wake_timer = None;
                    app.wake_target_ms = None;
                    app.dirty = true;
                    app.sync_and_redraw();
                    TimeoutAction::Drop
                },
            ) {
                self.wake_timer = Some(tok);
                self.wake_target_ms = Some(target);
            }
        }
    }

    /// True when a frame is already in flight on a configured non-empty surface, so rapid
    /// pointer-motion bursts coalesce cleanly onto the compositor's next VSync frame callback.
    /// Never defers when empty/suppressed so privacy clears unmap immediately.
    fn defer_redraw_for_vsync(&self) -> bool {
        !self.state.is_empty()
            && self
                .surface
                .as_ref()
                .is_some_and(|s| s.configured && s.pending_frame)
    }

    fn sync_and_redraw(&mut self) {
        self.dirty = false;
        let now = self.now_ms();
        let tick = self.state.tick(now);

        if self.state.is_empty() {
            self.destroy_surface();
            self.clear_wake_timer();
            return;
        }

        let (out_w, out_h, _) = self.current_output_viewport();
        let (card_w, cap) =
            viewport_limits(out_w, out_h, self.state.top_inset, self.state.right_inset);
        self.state.set_capacity(cap);
        if self.state.is_empty() {
            self.destroy_surface();
            self.clear_wake_timer();
            return;
        }

        let scale = self.effective_scale();
        let layout = self.state.compute_live_layout(card_w, scale, now);
        self.sync_cursor_shape();
        let logical_w = layout.surface_w.ceil().max(1.0) as u32;
        let logical_h = layout.surface_h.ceil().max(1.0) as u32;

        self.ensure_surface(logical_w, logical_h);

        let is_configured = self.surface.as_ref().is_some_and(|s| s.configured);
        self.schedule_wake(tick.next_wake_ms, now);
        if !is_configured {
            // Wait for compositor's initial layer configure before attaching our first buffer.
            return;
        }

        // Render frame on GPU -> premultiplied RGBA8.
        let t_frame = Instant::now();
        let rendered = match self.renderer.render_animated_premul(
            &layout.decks,
            layout.surface_w,
            layout.surface_h,
            scale,
        ) {
            Ok(f) => f,
            Err(e) => {
                if self.cfg.trace {
                    eprintln!("[folio-notify] GPU render failed, clearing surface: {e}");
                }
                self.destroy_surface();
                self.disconnect_bridge(true);
                return;
            }
        };

        let px_w = rendered.width as i32;
        let px_h = rendered.height as i32;
        let stride = px_w * 4;
        let needed_bytes = (stride * px_h) as usize;
        if self.pool.is_none() {
            match SlotPool::new(needed_bytes.max(64 * 1024) * 2, &self.shm) {
                Ok(p) => self.pool = Some(p),
                Err(_) => return,
            }
        }
        let use_abgr = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
        let fmt = if use_abgr {
            wl_shm::Format::Abgr8888
        } else {
            wl_shm::Format::Argb8888
        };

        let Some(pool) = self.pool.as_mut() else {
            return;
        };
        let Ok((buffer, canvas)) = pool.create_buffer(px_w, px_h, stride, fmt) else {
            return;
        };
        blit_premul_rgba_to_wl_shm(&rendered.rgba, canvas, use_abgr);

        let animating = layout.animating || tick.animating;
        let Some(surf) = self.surface.as_mut() else {
            return;
        };
        let wl_surface = surf.layer.wl_surface();

        if let Some(vp) = &surf.viewport {
            wl_surface.set_buffer_scale(1);
            vp.set_destination(logical_w as i32, logical_h as i32);
        } else {
            wl_surface.set_buffer_scale(self.integer_scale.max(1));
        }

        // Update Wayland input region (only interactive cards / hover proximity box; gaps pass through!).
        let input_key =
            quantize_input_rects(&layout.input_rects, logical_w as i32, logical_h as i32);
        if surf.last_input_key != input_key
            && let Ok(region) = Region::new(&self.compositor_state)
        {
            for &(x, y, w, h) in &input_key {
                region.add(x, y, w, h);
            }
            wl_surface.set_input_region(Some(region.wl_region()));
            surf.last_input_key = input_key;
        }

        // Update per-card rounded compositor blur region when `ext-background-effect-v1` supports blur.
        if self.blur_capable
            && let Some(effect) = &surf.effect
        {
            let blur_key = quantize_blur_cards(&layout.blur_cards);
            if surf.last_blur_key != blur_key
                && let Ok(region) = Region::new(&self.compositor_state)
            {
                for &(x, y, w, h, r) in &blur_key {
                    add_rounded_rect_to_region(&region, x, y, w, h, r);
                }
                effect.set_blur_region(Some(region.wl_region()));
                surf.last_blur_key = blur_key;
            }
        }

        // Request next compositor frame callback ONLY while an animation is actively running!
        if animating && !surf.pending_frame {
            wl_surface.frame(&self.qh, wl_surface.clone());
            surf.pending_frame = true;
        }

        let _ = buffer.attach_to(wl_surface);
        wl_surface.damage_buffer(0, 0, px_w, px_h);
        wl_surface.commit();

        let total_ms = t_frame.elapsed().as_secs_f64() * 1000.0;
        self.stats.frames_rendered += 1;
        self.total_render_ms += total_ms;
        if total_ms > self.stats.max_render_ms {
            self.stats.max_render_ms = total_ms;
        }
        if self.stats.first_frame_ms.is_none() {
            let first = surf.mapped_at.elapsed().as_secs_f64() * 1000.0;
            self.stats.first_frame_ms = Some(first);
            if self.cfg.trace {
                eprintln!(
                    "[folio-notify] first-frame={:.2}ms (text={:.2}ms gpu={:.2}ms total={:.2}ms px={}x{} scale={:.2})",
                    first, rendered.text_ms, rendered.gpu_ms, total_ms, px_w, px_h, scale
                );
            }
        }
    }
}

fn quantize_input_rects(
    rects: &[LogicalRect],
    max_w: i32,
    max_h: i32,
) -> Vec<(i32, i32, i32, i32)> {
    rects
        .iter()
        .filter_map(|r| {
            let x0 = (r.x.floor() as i32).clamp(0, max_w);
            let y0 = (r.y.floor() as i32).clamp(0, max_h);
            let x1 = ((r.x + r.w).ceil() as i32).clamp(0, max_w);
            let y1 = ((r.y + r.h).ceil() as i32).clamp(0, max_h);
            let w = x1 - x0;
            let h = y1 - y0;
            if w > 0 && h > 0 {
                Some((x0, y0, w, h))
            } else {
                None
            }
        })
        .collect()
}

fn quantize_blur_cards(cards: &[(LogicalRect, f32)]) -> Vec<(i32, i32, i32, i32, i32)> {
    cards
        .iter()
        .filter_map(|(r, rad)| {
            let x = r.x.round() as i32 + 1;
            let y = r.y.round() as i32 + 1;
            let w = r.w.round() as i32 - 2;
            let h = r.h.round() as i32 - 2;
            let rr = (rad.round() as i32 - 1).max(0).min(w / 2).min(h / 2);
            if w > 2 && h > 2 {
                Some((x, y, w, h, rr))
            } else {
                None
            }
        })
        .collect()
}

/// Scanline-rasterize a rounded rectangle into a Wayland `wl_region` so compositor blur
/// strictly follows each card's rounded silhouette with zero rectangular bleed behind gaps.
fn add_rounded_rect_to_region(region: &Region, x: i32, y: i32, w: i32, h: i32, r: i32) {
    if r <= 0 {
        region.add(x, y, w, h);
        return;
    }
    region.add(x, y + r, w, (h - 2 * r).max(0));
    for i in 0..r {
        let dy = (r - i) as f32 - 0.5;
        let dx = r - ((r * r) as f32 - dy * dy).max(0.0).sqrt().round() as i32;
        let span = (w - 2 * dx).max(0);
        if span > 0 {
            region.add(x + dx, y + i, span, 1);
            region.add(x + dx, y + h - i - 1, span, 1);
        }
    }
}

// ── Wayland / SCTK Handler Implementations ───────────────────────────────────

impl CompositorHandler for NotifyApp {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &WlSurface,
        new_factor: i32,
    ) {
        if new_factor > 0 && new_factor != self.integer_scale {
            self.integer_scale = new_factor;
            self.dirty = true;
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
        surface: &WlSurface,
        _time: u32,
    ) {
        let Some(surf) = self.surface.as_mut() else {
            return;
        };
        if surf.layer.wl_surface() != surface {
            return;
        }
        surf.pending_frame = false;
        self.dirty = true;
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
            && info.scale_factor != self.integer_scale
        {
            self.integer_scale = info.scale_factor;
            self.dirty = true;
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

impl OutputHandler for NotifyApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
        self.refresh_output_metrics();
    }

    fn update_output(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _output: WlOutput) {
        self.refresh_output_metrics();
    }

    fn output_destroyed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, output: WlOutput) {
        let lost_name = self.output_state.info(&output).and_then(|i| i.name);
        if self
            .surface
            .as_ref()
            .is_some_and(|s| s.bound_output_name.is_some() && s.bound_output_name == lost_name)
        {
            self.destroy_surface();
            if !self.state.is_empty() {
                self.dirty = true;
            }
        }
        self.refresh_output_metrics();
    }
}

impl LayerShellHandler for NotifyApp {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, layer: &LayerSurface) {
        if self
            .surface
            .as_ref()
            .is_some_and(|s| s.layer.wl_surface() == layer.wl_surface())
        {
            self.destroy_surface();
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        if let Some(surf) = self.surface.as_mut()
            && surf.layer.wl_surface() == layer.wl_surface()
        {
            if configure.new_size.0 > 0 {
                surf.logical_w = configure.new_size.0;
            }
            if configure.new_size.1 > 0 {
                surf.logical_h = configure.new_size.1;
            }
            surf.configured = true;
            self.dirty = true;
        }
    }
}

impl SeatHandler for NotifyApp {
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
        // Deliberately only request Pointer — never bind Keyboard (never steals focus).
        if capability == Capability::Pointer
            && self.pointer.is_none()
            && let Ok(ptr) = self.seat_state.get_pointer(qh, &seat)
        {
            self.cursor_shape_device = self
                .cursor_shape_mgr
                .as_ref()
                .map(|mgr| mgr.get_pointer(&ptr, qh, ()));
            self.pointer = Some(ptr);
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            if let Some(dev) = self.cursor_shape_device.take() {
                dev.destroy();
            }
            self.pointer_enter_serial = None;
            self.last_cursor_shape = None;
            if let Some(ptr) = self.pointer.take() {
                ptr.release();
            }
        }
    }

    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: WlSeat) {}
}

impl PointerHandler for NotifyApp {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &WlPointer,
        events: &[PointerEvent],
    ) {
        let now = self.now_ms();
        let mut to_send = Vec::new();
        for ev in events {
            let (x, y) = (ev.position.0 as f32, ev.position.1 as f32);
            match ev.kind {
                PointerEventKind::Enter { serial } => {
                    self.pointer_enter_serial = Some(serial);
                    self.last_cursor_shape = None;
                    if self.state.on_pointer_motion(x, y, now) {
                        self.dirty = true;
                    }
                }
                PointerEventKind::Motion { .. } => {
                    if self.state.on_pointer_motion(x, y, now) {
                        self.dirty = true;
                    }
                }
                PointerEventKind::Leave { .. } => {
                    self.pointer_enter_serial = None;
                    self.last_cursor_shape = None;
                    if self.state.on_pointer_leave(now) {
                        self.dirty = true;
                    }
                }
                PointerEventKind::Press { button, .. } => {
                    if self.state.on_pointer_motion(x, y, now) {
                        self.dirty = true;
                    }
                    let (changed, msg) = self.state.on_pointer_button(button, true, now);
                    if changed {
                        self.dirty = true;
                    }
                    if let Some(m) = msg {
                        to_send.push(m);
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    if self.state.on_pointer_motion(x, y, now) {
                        self.dirty = true;
                    }
                    let (changed, msg) = self.state.on_pointer_button(button, false, now);
                    if changed {
                        self.dirty = true;
                    }
                    if let Some(m) = msg {
                        to_send.push(m);
                    }
                }
                PointerEventKind::Axis { .. } => {}
            }
        }
        self.sync_cursor_shape();
        for msg in to_send {
            self.send_client_msg(&msg);
        }
    }
}

impl ShmHandler for NotifyApp {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for NotifyApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

impl Dispatch<WpViewporter, ()> for NotifyApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewporter,
        _event: <WpViewporter as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpViewport, ()> for NotifyApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpViewport,
        _event: <WpViewport as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpFractionalScaleManagerV1, ()> for NotifyApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpFractionalScaleManagerV1,
        _event: <WpFractionalScaleManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpFractionalScaleV1, ()> for NotifyApp {
    fn event(
        state: &mut Self,
        _proxy: &WpFractionalScaleV1,
        event: frac_scale::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        if let frac_scale::Event::PreferredScale { scale } = event
            && scale > 0
        {
            let new_scale = (scale as f32) / 120.0;
            if state
                .fractional_scale
                .is_none_or(|old| (old - new_scale).abs() > 0.001)
            {
                state.fractional_scale = Some(new_scale);
                state.dirty = true;
            }
        }
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for NotifyApp {
    fn event(
        state: &mut Self,
        _proxy: &ExtBackgroundEffectManagerV1,
        event: bg_effects::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        if let bg_effects::Event::Capabilities { flags } = event {
            state.blur_capable = flags
                .into_result()
                .is_ok_and(|f| f.contains(bg_effects::Capability::Blur));
        }
    }
}

impl Dispatch<ExtBackgroundEffectSurfaceV1, ()> for NotifyApp {
    fn event(
        _state: &mut Self,
        _proxy: &ExtBackgroundEffectSurfaceV1,
        _event: <ExtBackgroundEffectSurfaceV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpCursorShapeManagerV1, ()> for NotifyApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpCursorShapeManagerV1,
        _event: <WpCursorShapeManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpCursorShapeDeviceV1, ()> for NotifyApp {
    fn event(
        _state: &mut Self,
        _proxy: &WpCursorShapeDeviceV1,
        _event: <WpCursorShapeDeviceV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

delegate_compositor!(NotifyApp);
delegate_output!(NotifyApp);
delegate_shm!(NotifyApp);
delegate_seat!(NotifyApp);
delegate_pointer!(NotifyApp);
delegate_layer!(NotifyApp);
delegate_registry!(NotifyApp);

/// Helper used by tests/verifiers to compute card width safely.
pub fn default_live_card_w() -> f32 {
    CARD_W
}
