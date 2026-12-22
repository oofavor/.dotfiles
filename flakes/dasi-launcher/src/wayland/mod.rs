use crate::presentation::LauncherView;
mod accessibility;
mod input;
mod pointer;
mod protocol;
mod shortcuts;
mod window;
mod worker;

use crate::apps::AppStore;
use crate::config::AppConfig;
use crate::levels::LevelKind;
use crate::niri::NiriClient;
use crate::render::Renderer;
use crate::layout::compute_layout;
use crate::sources;
use crate::state::{AsyncRequest, LauncherState};

use calloop::generic::Generic;
use calloop::ping::make_ping;
use calloop::{
    EventLoop, Interest, LoopHandle, Mode as CalloopMode, PostAction, RegistrationToken,
};
use serde::Deserialize;
use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::seat::keyboard::{Modifiers, RepeatInfo};
use smithay_client_toolkit::shell::wlr_layer::LayerShell;
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::SlotPool;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixListener;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_subcompositor::WlSubcompositor;
use wayland_client::{Connection, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

use window::ActiveWindow;
use worker::{WorkerResult, spawn_worker};

#[derive(Debug, Deserialize)]
struct DaemonCmd {
    cmd: String,
    #[serde(default)]
    prefix: String,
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
    access: accessibility::Surface,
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
    last_theme_check: Instant,
    pointer_on_sheet: bool,
    scroll_accum: f64,
    dragging_level: Option<(LevelKind, f32, f32)>,

    worker_tx: Sender<AsyncRequest>,
    result_rx: Receiver<WorkerResult>,
    exit: bool,
}

pub fn run_daemon(cfg: AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    let bench = env::var("DASI_LAUNCHER_BENCH").is_ok_and(|v| v == "1" || v == "true");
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

    let (access_tx, access_rx) = calloop::channel::channel();
    let access = accessibility::Surface::new(access_tx);
    loop_handle.insert_source(access_rx, |event, _, app: &mut DaemonApp| {
        if !app.state.open { return; }
        if let calloop::channel::Event::Msg(event) = event {
            match event {
                accessibility::Event::Refresh => {
                    app.mark_content_dirty();
                    app.redraw();
                }
                accessibility::Event::Click(id) => {
                    if let Some(target) = app.access.target(id) {
                        app.activate_target(target);
                    }
                }
            }
        }
    })?;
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
        let view = LauncherView::new(&state);
        let layout = compute_layout(&view.sheet, 1280, 800);
        let _ = renderer.render_sheet(&view, &layout, 2.0);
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
    // Pre-warm file index in the background so `?` file search is immediately populated.
    let _ = worker_tx.send(AsyncRequest::Files);

    loop_handle.insert_source(ping_source, |_, _, app: &mut DaemonApp| {
        app.drain_worker_results();
    })?;

    loop_handle.insert_source(refresh_source, |_, _, app: &mut DaemonApp| {
        if app.state.open {
            app.state.rebuild_items();
            app.mark_content_dirty();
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
        access,
        reduced: env::var("DASI_REDUCED_MOTION").is_ok_and(|v| matches!(v.as_str(), "1" | "true")),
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
        last_theme_check: Instant::now(),
        pointer_on_sheet: false,
        scroll_accum: 0.0,
        dragging_level: None,
        worker_tx,
        result_rx,
        exit: false,
    };

    if bench {
        eprintln!(
            "[dasi-launcher] daemon ready in {:.1}ms (socket: {})",
            t0.elapsed().as_secs_f64() * 1000.0,
            cfg.launcher_sock.display()
        );
    }

    let mut dashboard_tick = None::<Instant>;
    let mut hardware_tick = None::<Instant>;
    while !app.exit {
        let now = Instant::now();
        if app.state.dashboard() && app.state.open && !app.state.show_help {
            if dashboard_tick.is_none_or(|t| t <= now) {
                app.state.pending_requests.push(AsyncRequest::DashboardStats);
                dashboard_tick = Some(now + Duration::from_secs(2));
                // Opening already queued a hardware probe. Avoid running one for each stats sample.
                if hardware_tick.is_some_and(|t| t <= now) {
                    app.state.pending_requests.extend([
                        AsyncRequest::QsState,
                        AsyncRequest::SystemLevels,
                        AsyncRequest::SystemState { epoch: app.state.effects.system_epoch, wifi_epoch: app.state.wifi_epoch },
                    ]);
                }
                if hardware_tick.is_none_or(|t| t <= now) {
                    hardware_tick = Some(now + Duration::from_secs(6));
                }
                app.flush_async_requests();
            }
        } else {
            dashboard_tick = None;
            hardware_tick = None;
        }
        let timeout = app
            .window
            .as_ref()
            .and_then(|w| w.wake)
            .into_iter().chain(dashboard_tick).min()
            .map(|t| t.saturating_duration_since(Instant::now()));
        event_loop.dispatch(timeout, &mut app)?;
        if app
            .window
            .as_ref()
            .and_then(|w| w.wake)
            .is_some_and(|t| t <= Instant::now())
        {
            // The palette file is published before the switcher finishes updating apps.
            let theme_interval = if app.state.effects.busy(crate::state::effects::Lane::Theme) {
                Duration::from_millis(50)
            } else {
                Duration::from_millis(500)
            };
            if app.state.open && app.last_theme_check.elapsed() >= theme_interval {
                app.last_theme_check = Instant::now();
                if app.state.theme.reload_if_changed(&app.state.cfg.theme_file) {
                    app.rebuild_preserving_selected();
                    app.mark_content_dirty();
                }
            }
            app.redraw();
        }
        let _ = conn.flush();
    }

    let _ = fs::remove_file(&cfg.launcher_sock);
    Ok(())
}
