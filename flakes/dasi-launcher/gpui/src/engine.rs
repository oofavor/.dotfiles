//! The same providers, request queue, stale-result checks and key dispatch as the daemon.
use crate::{
    apps::AppStore,
    config::AppConfig,
    layout::{self, HitTarget, SheetLayout},
    levels::LevelKind,
    niri::NiriClient,
    presentation::SheetView,
    sources,
    state::{AsyncRequest, LauncherState},
};
use calloop::{EventLoop, ping::make_ping};
use smithay_client_toolkit::seat::keyboard::{Keysym, Modifiers};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
#[path = "../../src/wayland/files.rs"]
mod files;
#[path = "../../src/wayland/input.rs"]
mod input;
#[path = "../../src/wayland/shortcuts.rs"]
mod shortcuts;
#[path = "../../src/wayland/worker.rs"]
mod worker;

struct Viewport {
    last_layout: Option<SheetLayout>,
    scroll: Option<crate::motion::ListScroll>,
}

pub struct DaemonApp {
    pub state: LauncherState,
    worker_tx: Sender<AsyncRequest>,
    preview_tx: Sender<(u64, String)>,
    previews_in_flight: std::collections::HashSet<String>,
    result_rx: Receiver<worker::WorkerResult>,
    window: Option<Viewport>,
    modifiers: Modifiers,
    dragging_level: Option<(LevelKind, f32, f32)>,
    repeat: Option<Keysym>,
    last_stats: Instant,
    last_hardware: Instant,
    dirty: bool,
}

#[derive(Clone, Copy)]
pub enum Wake {
    Refresh,
    Results,
    Tick,
}

impl DaemonApp {
    pub fn new() -> (Self, async_channel::Receiver<Wake>) {
        let cfg = AppConfig::load();
        let (worker_tx, worker_rx) = mpsc::channel();
        let (result_tx, result_rx) = mpsc::channel();
        let (ping, results) = make_ping().expect("worker wakeup");
        let (refresh, updates) = make_ping().expect("provider wakeup");
        let (tx, rx) = async_channel::unbounded();
        std::thread::Builder::new()
            .name("dasi-gpui-events".into())
            .spawn(move || {
                let mut events = EventLoop::<()>::try_new().expect("worker event loop");
                for (source, event) in [(results, Wake::Results), (updates, Wake::Refresh)] {
                    let tx = tx.clone();
                    events
                        .handle()
                        .insert_source(source, move |_, _, _| {
                            let _ = tx.try_send(event);
                        })
                        .unwrap();
                }
                let mut next = Instant::now() + Duration::from_millis(500);
                while !tx.is_closed() {
                    if events
                        .dispatch(next.saturating_duration_since(Instant::now()), &mut ())
                        .is_err()
                    {
                        break;
                    }
                    if Instant::now() >= next {
                        let _ = tx.try_send(Wake::Tick);
                        next = Instant::now() + Duration::from_millis(500);
                    }
                }
            })
            .unwrap();
        let apps = AppStore::load(cfg.usage_file.clone(), Some(refresh.clone()));
        let niri = NiriClient::start(Some(refresh.clone()));
        let emojis = sources::load_emojis(&cfg.emoji_file);
        let mut state = LauncherState::new(cfg.clone(), apps.clone(), niri.clone(), emojis);
        state.file_worker = true;
        let preview_tx = worker::spawn_previews(&cfg, &result_tx, &ping).expect("preview readers");
        worker::spawn_worker(
            state.prefs.file_roots.clone(),
            state.prefs.file_excludes.clone(),
            cfg,
            apps,
            niri,
            worker_rx,
            result_tx,
            ping,
            refresh,
        );
        (
            Self {
                state,
                worker_tx,
                preview_tx,
                result_rx,
                previews_in_flight: Default::default(),
                window: None,
                modifiers: Default::default(),
                dragging_level: None,
                repeat: None,
                last_stats: Instant::now(),
                last_hardware: Instant::now(),
                dirty: true,
            },
            rx,
        )
    }

    pub fn open(&mut self, prefix: &str) {
        if !self.state.open {
            self.state.qs.privacy = true;
        }
        self.state.open_with(prefix);
        self.last_stats = Instant::now() - Duration::from_secs(2);
        self.flush_async_requests();
    }
    pub fn toggle(&mut self, prefix: &str) {
        if !self.state.open {
            self.open(prefix);
            return;
        }
        self.state.toggle(prefix);
        self.flush_async_requests();
    }
    pub fn close_window(&mut self) {
        if self.state.open {
            self.state.close();
        }
        self.destroy_window();
        self.flush_async_requests();
    }
    fn destroy_window(&mut self) {
        self.window = None;
        self.repeat = None;
        self.release();
    }
    fn cancel_repeat(&mut self) {
        self.repeat = None;
    }
    fn mark_content_dirty(&mut self) {
        self.dirty = true;
    }
    fn redraw(&mut self) {
        self.dirty = true;
    }
    // The compositor centers a GPUI overlay in the remaining work area.
    fn update_bar_offset(&mut self) {}
    pub fn wake(&mut self, event: Wake) -> bool {
        match event {
            Wake::Results => self.drain_worker_results(),
            Wake::Refresh if self.state.open => {
                self.rebuild_preserving_selected();
                self.dirty = true;
            }
            Wake::Tick if self.state.open => {
                let s = &mut self.state;
                s.pending_requests.push(AsyncRequest::QsState);
                if s.dashboard() && self.last_stats.elapsed() >= Duration::from_secs(2) {
                    self.last_stats = Instant::now();
                    s.pending_requests.push(AsyncRequest::DashboardStats);
                    if self.last_hardware.elapsed() >= Duration::from_secs(6) {
                        self.last_hardware = Instant::now();
                        s.pending_requests.extend([
                            AsyncRequest::SystemLevels,
                            AsyncRequest::SystemState {
                                epoch: s.effects.system_epoch,
                                wifi_epoch: s.wifi_epoch,
                            },
                        ]);
                    }
                }
                if s.theme.reload_if_changed(&s.cfg.theme_file) {
                    self.rebuild_preserving_selected();
                    self.dirty = true;
                }
                self.flush_async_requests();
            }
            _ => {}
        }
        std::mem::take(&mut self.dirty)
    }
    pub fn resize(&mut self, w: i32, h: i32) {
        let layout = layout::compute_layout(&SheetView::new(&self.state), w + 32, h + 144);

        self.window = Some(Viewport {
            last_layout: Some(layout),
            scroll: None,
        });
    }
    pub fn viewport(&mut self, w: i32, h: i32) {
        self.resize(w, h);
        self.state
            .queue_thumbnails(self.layout().unwrap().visible_rows);
        self.flush_async_requests();
    }
    pub fn layout(&self) -> Option<&SheetLayout> {
        self.window.as_ref()?.last_layout.as_ref()
    }
    fn max_visible_rows(&self) -> usize {
        self.layout().map_or(8, |l| l.max_rows)
    }
    pub fn scroll_preview(&mut self, step: isize) {
        let Some(layout) = self.layout() else { return };
        let Some(path) = self.state.visible_file_path() else {
            return;
        };
        let Some(content) = self.state.file_previews.get(path) else {
            return;
        };
        let limit = layout.file_scroll_limit(content);
        if self.state.preview_path != path {
            self.state.preview_path = path.to_owned();
            self.state.preview_line = 0;
        }
        self.state.preview_line = self
            .state
            .preview_line
            .saturating_add_signed(step)
            .min(limit);
    }
    pub fn click(&mut self, target: HitTarget, shift: bool, revision: u64) {
        if self.state.revision != revision {
            return;
        }
        self.state.effects.interact();
        crate::controller::dispatch(&mut self.state, target, shift, Some(revision));
        self.flush_async_requests();
    }
    pub fn key(&mut self, event: &gpui::KeyDownEvent) {
        let k = &event.keystroke;
        self.modifiers.ctrl = k.modifiers.control;
        self.modifiers.alt = k.modifiers.alt;
        self.modifiers.shift = k.modifiers.shift;
        let key = match k.key.as_str() {
            "up" => Keysym::Up,
            "down" => Keysym::Down,
            "left" => Keysym::Left,
            "right" => Keysym::Right,
            "home" => Keysym::Home,
            "end" => Keysym::End,
            "pageup" | "page_up" => Keysym::Page_Up,
            "pagedown" | "page_down" => Keysym::Page_Down,
            "kp_enter" => Keysym::KP_Enter,
            "enter" => Keysym::Return,
            "escape" => Keysym::Escape,
            "space" => Keysym::space,
            "backspace" => Keysym::BackSpace,
            "delete" => Keysym::Delete,
            name if name.chars().count() == 1 => {
                let ch = name.chars().next().unwrap();
                Keysym::from_char(if self.modifiers.shift {
                    ch.to_ascii_uppercase()
                } else {
                    ch
                })
            }
            _ if k.key_char.is_some() => Keysym::NoSymbol,
            _ => return,
        };
        if event.is_held && self.repeat != Some(key) {
            return;
        }
        let before = self.state.mode();
        self.handle_key_action(
            key,
            k.key_char
                .as_deref()
                .or((key == Keysym::space).then_some(" ")),
        );
        self.repeat = (input::is_repeatable(key, before, self.state.mode())
            && !(self.state.dashboard() && key == Keysym::space))
            .then_some(key);
    }
}
impl DaemonApp {
    pub fn level(
        &mut self,
        i: usize,
        kind: LevelKind,
        revision: u64,
        x: gpui::Pixels,
        bounds: gpui::Bounds<gpui::Pixels>,
    ) {
        if revision != self.state.revision || bounds.size.width <= gpui::px(0.) {
            return;
        }
        self.state.selected = i;
        self.state.effects.interact();
        self.dragging_level = Some((kind, bounds.origin.x.into(), bounds.size.width.into()));
        self.drag(x);
    }
    pub fn drag(&mut self, x: gpui::Pixels) {
        if let Some((kind, left, width)) = self.dragging_level {
            self.state
                .set_level(kind, ((f32::from(x) - left) * 100. / width).round() as i32);
            self.flush_async_requests();
        }
    }
    pub fn release(&mut self) {
        self.dragging_level = None;
    }
}
