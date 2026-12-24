use crate::state::effects::{Lane, Ticket};
use super::DaemonApp;
use crate::apps::AppStore;
use crate::assets::DecodedImage;
use crate::config::AppConfig;
use crate::levels::{self, SystemLevels};
use crate::math;
use crate::niri::{DisplayInfo, NiriClient};
use crate::qs_ipc::{self, QsState};
use crate::files::FileEntry;
use crate::sources::{self, FilePreviewContent, SshEntry, TmuxEntry};
use crate::state::{AsyncRequest, Mode};
use crate::system::{self, SystemState};
use calloop::ping::Ping;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

pub(super) enum WorkerResult {
    Qalc {
        expr: String,
        res: Option<String>,
    },
    Cliphist(u64, Vec<String>),
    ThumbDropped(u64, String),
    ClipThumb {
        epoch: u64,
        clip_id: String,
        preview: bool,
        img: Option<DecodedImage>,
    },
    Files { epoch: u64, entries: Vec<FileEntry>, warning: Option<&'static str>, refreshing: bool },
    FilePreview {
        epoch: u64,
        path: String,
        content: Option<FilePreviewContent>,
    },
    Tmux(u64, Vec<TmuxEntry>),
    RexLocal {
        sessions: Vec<sources::RexEntry>,
        hosts: Vec<sources::RexHost>,
    },
    RexRemote {
        host: String,
        endpoint: Option<String>,
        sessions: Vec<sources::RexEntry>,
        ok: bool,
    },
    Ssh(u64, Vec<SshEntry>),
    DashboardStats(crate::state::dashboard::Stats),
    ShellOffline,
    QsState(QsState),
    Done(Ticket, bool),
    Deleted(String),
    Scan(u64, u64, Option<SystemState>),
    SystemState { epoch: u64, wifi_epoch: u64, part: Option<system::Subsystem>, sys: SystemState },
    WifiResult { wifi_epoch: u64, ok: bool, wifi: system::WifiState },
    SystemLevels(SystemLevels),
    DisplayInfo(DisplayInfo),
}

impl DaemonApp {
    pub(super) fn flush_async_requests(&mut self) {
        self.state.queue_clip_preview();
        // When both readers are busy, the next completion picks up the latest selection.
        if self.state.open && self.previews_in_flight.len() < PREVIEW_READERS
            && let Some(path) = self.state.visible_file_path()
            && !self.state.file_previews.contains_key(path)
            && !self.previews_in_flight.contains(path)
            && self.preview_tx.send((self.state.preview_epoch, path.to_owned())).is_ok()
        {
            self.previews_in_flight.insert(path.to_owned());
        }
        if self.state.pending_requests.is_empty() {
            return;
        }
        let reqs = std::mem::take(&mut self.state.pending_requests);
        for req in reqs {
            let _ = self.worker_tx.send(req);
        }
    }

    pub(super) fn drain_worker_results(&mut self) {
        let mut changed = false;
        while let Ok(res) = self.result_rx.try_recv() {
            if matches!(&res, WorkerResult::QsState(_) | WorkerResult::ShellOffline)
                && let Some(win) = &mut self.window
                && win.home_deadline.take().is_some()
            {
                // An unchanged privacy-on snapshot is also a complete response.
                changed = true;
            }
            match res {
                WorkerResult::Qalc { expr, res } => {
                    self.state.apply_qalc_result(expr, res);
                    changed = true;
                }
                WorkerResult::Cliphist(epoch, lines) => {
                    if !self.state.accept_clip(epoch) { continue; }
                    let was_loading = std::mem::replace(&mut self.state.loading_clip, false);
                    if self.state.clip_entries != lines || was_loading {
                        self.state.clip_entries = lines;
                        if self.state.mode() == Mode::Clip {
                            self.rebuild_preserving_selected();
                            changed = true;
                        }
                    }
                }
                WorkerResult::ThumbDropped(epoch, id) => {
                    if self.state.accept_clip(epoch) {
                        self.state.clip_thumb_requested.remove(&id);
                        changed = true;
                    }
                }
                WorkerResult::ClipThumb { epoch, clip_id, preview, img } => {
                    if !self.state.accept_clip(epoch) { continue; }
                    if preview {
                        if let Some((id, slot)) = &mut self.state.clip_preview && *id == clip_id {
                            *slot = img;
                            changed = true;
                        }
                    } else if let Some(im) = img {
                        self.state.clip_thumbs.insert(clip_id, im);
                        changed = true;
                    }
                }
                WorkerResult::Files { epoch, entries, warning, refreshing } => {
                    if !self.state.accept_files(epoch) { continue; }
                    // A cached reply can be followed by one fresh reply for the same epoch.
                    self.state.loading_files = refreshing;
                    if self.state.file_entries == entries && self.state.file_warning == warning && refreshing {
                        continue;
                    }
                    self.state.file_warning = warning;
                    self.state.file_entries = entries;
                    self.rebuild_preserving_selected();
                    changed = true;
                }
                WorkerResult::FilePreview { epoch, path, content } => {
                    self.previews_in_flight.remove(&path);
                    if epoch != self.state.preview_epoch || !self.state.open || self.state.qs.privacy { continue; }
                    let selected = self.state.visible_file_path();
                    changed |= selected == Some(path.as_str());
                    let cache = &self.state.file_previews;
                    // Keep the visible entry even when a previous selection finishes late.
                    let image = matches!(&content, Some(FilePreviewContent::Image { .. }));
                    let images = cache.iter().filter(|(_, v)| matches!(v, FilePreviewContent::Image { .. }));
                    let evict = if image && images.clone().count() >= 8 {
                        images.map(|(key, _)| key).find(|key| Some(key.as_str()) != selected)
                    } else if cache.len() >= 64 {
                        cache.keys().find(|key| Some(key.as_str()) != selected)
                    } else {
                        None
                    };
                    if let Some(old) = evict.cloned() {
                        self.state.file_previews.remove(&old);
                    }
                    self.state.file_previews.insert(path, content.unwrap_or(FilePreviewContent::Unavailable));
                }
                WorkerResult::Tmux(epoch, entries) => {
                    if epoch != self.state.directory_epoch || !self.state.open { continue; }
                    let was_loading = std::mem::replace(&mut self.state.loading_tmux, false);
                    if self.state.tmux_entries != entries || was_loading {
                        self.state.tmux_entries = entries;
                        if self.state.open
                            && (self.state.mode() == Mode::Search
                                || self.state.locked_section == "tmux")
                        {
                            self.rebuild_preserving_selected();
                            changed = true;
                        }
                    }
                }
                WorkerResult::RexLocal { sessions, hosts } => {
                    let was_loading = std::mem::replace(&mut self.state.loading_rex, false);
                    let prev_hosts = self.state.rex_hosts.clone();
                    let mut next_hosts = hosts;
                    let mut remote_changed = false;
                    for h in &mut next_hosts {
                        if !h.is_local {
                            match prev_hosts.iter().find(|o| o.label == h.label) {
                                Some(old) if old.endpoint == h.endpoint => {
                                    h.reachable = old.reachable;
                                }
                                _ => {
                                    remote_changed = true;
                                }
                            }
                        }
                    }
                    let mut next_entries = sessions;
                    next_entries.extend(
                        self.state
                            .rex_entries
                            .iter()
                            .filter(|e| !e.is_local && next_hosts.iter().any(|h| !h.is_local && h.label == e.host_label && h.endpoint == e.endpoint))
                            .cloned(),
                    );
                    let hosts_changed = self.state.rex_hosts != next_hosts;
                    let entries_changed = self.state.rex_entries != next_entries;
                    self.state.rex_hosts = next_hosts;
                    self.state.rex_entries = next_entries;
                    if self.state.open
                        && self.state.locked_section == "rex"
                        && !self.state.qs.privacy
                        && remote_changed
                        && self.state.rex_hosts.iter().any(|h| !h.is_local)
                    {
                        self.state
                            .pending_requests
                            .push(AsyncRequest::RexRemote(self.state.rex_hosts.clone()));
                    }
                    if (entries_changed || hosts_changed || was_loading)
                        && self.state.open
                        && (self.state.mode() == Mode::Search
                            || self.state.locked_section == "rex")
                    {
                        self.rebuild_preserving_selected();
                        changed = true;
                    }
                }
                WorkerResult::RexRemote { host, endpoint, sessions, ok } => {
                    if self.state.qs.privacy || !self.state.rex_hosts.iter().any(|h|
                        !h.is_local && h.label == host && h.endpoint == endpoint) { continue; }
                    let mut hosts_changed = false;
                    if let Some(h) = self.state.rex_hosts.iter_mut().find(|h| h.label == host)
                        && h.reachable != Some(ok)
                    {
                        h.reachable = Some(ok);
                        hosts_changed = true;
                    }
                    let prev_len = self.state.rex_entries.len();
                    self.state.rex_entries.retain(|e| e.host_label != host);
                    let removed = self.state.rex_entries.len() != prev_len;
                    let added = !sessions.is_empty();
                    self.state.rex_entries.extend(sessions);
                    if (hosts_changed || removed || added)
                        && self.state.open
                        && (self.state.mode() == Mode::Search
                            || self.state.locked_section == "rex")
                    {
                        self.rebuild_preserving_selected();
                        changed = true;
                    }
                }
                WorkerResult::Ssh(epoch, entries) => {
                    if epoch != self.state.directory_epoch || !self.state.open { continue; }
                    let was_loading = std::mem::replace(&mut self.state.loading_ssh, false);
                    if self.state.ssh_entries != entries || was_loading {
                        self.state.ssh_entries = entries;
                        if self.state.open
                            && (self.state.locked_section == "ssh"
                                || self.state.mode() == Mode::Search)
                        {
                            self.rebuild_preserving_selected();
                            changed = true;
                        }
                    }
                }
                WorkerResult::DashboardStats(stats) => {
                    if self.state.stats != stats && self.state.dashboard() {
                        self.state.stats = stats;
                        changed = true;
                    }
                }
                WorkerResult::ShellOffline => {
                    if !self.state.shell_online && self.state.qs.privacy { continue; }
                    self.state.shell_online = false;
                    self.state.qs.privacy = true;
                    if self.state.open {
                        self.state.trigger_probes();
                        self.state.rebuild_items();
                        changed = true;
                    }
                }
                WorkerResult::QsState(qs) => {
                    if !self.state.shell_online || self.state.qs != qs {
                        self.state.shell_online = true;
                        let bar_changed = self.state.qs.bar_hidden != qs.bar_hidden;
                        let privacy_changed = self.state.qs.privacy != qs.privacy;
                        self.state.qs = qs;
                        if privacy_changed && self.state.open {
                            self.state.trigger_probes();
                        }
                        if self.state.open {
                            self.rebuild_preserving_selected();
                            if bar_changed { self.update_bar_offset(); }
                            changed = true;
                        }
                    }
                }
                WorkerResult::WifiResult { wifi_epoch, ok, wifi } => {
                    if self.state.finish_wifi(wifi_epoch, ok, wifi) && self.state.open {
                        self.rebuild_preserving_selected();
                        changed = true;
                    }
                }
                WorkerResult::Deleted(id) => {
                    self.state.marked_clips.retain(|v| v != &id);
                    self.state.clip_entries.retain(|line| !line.split_once('\t').is_some_and(|(key, _)| key == id));
                    if self.state.open && self.state.mode() == Mode::Clip && self.state.loading_clip {
                        self.state.request_clips();
                    }
                }
                WorkerResult::Done(ticket, ok) => {
                    if ok && ticket.lane == Lane::Theme {
                        self.state.theme.reload_if_changed(&self.state.cfg.theme_file);
                    }
                    if !self.state.effects.current(ticket) { continue; }
                    if ticket.lane == Lane::Launch { self.state.finish_launch(ticket, ok); }
                    // A completed append must not clear edits made while saving.
                    if ok && ticket.lane == Lane::Note && self.state.mode() == Mode::Note
                        && self.state.effects.uninterrupted(ticket)
                    {
                        self.state.input.clear();
                        self.state.cursor = 0;
                    }
                    if self.state.effects.finish(ticket, ok) && self.state.open {
                        self.close_window();
                    } else if self.state.open {
                        self.rebuild_preserving_selected();
                        changed = true;
                    }
                }
                WorkerResult::Scan(generation, wifi_epoch, result) => {
                    if self.state.finish_scan(generation, wifi_epoch, result) && self.state.open {
                        self.rebuild_preserving_selected();
                        changed = true;
                    }
                }
                WorkerResult::SystemState { epoch, wifi_epoch, part, mut sys } => {
                    if epoch != self.state.effects.system_epoch { continue; }
                    if let Some(part) = part { sys = part.merge(&self.state.sys, sys); }
                    if wifi_epoch != self.state.wifi_epoch || self.state.connecting_wifi.is_some() {
                        sys.wifi = self.state.sys.wifi.clone();
                    } else if !sys.wifi.enabled || self.state.failed_wifi.as_deref() == Some(sys.wifi.active.as_str()) {
                        self.state.failed_wifi = None;
                    }
                    self.state.preserve_picker_order(&mut sys);
                    if self.state.sys != sys {
                        self.state.sys = sys;
                        self.state.reconcile_scan();
                        if self.state.open {
                            self.rebuild_preserving_selected();
                            changed = true;
                        }
                    }
                }
                WorkerResult::SystemLevels(mut levels) => {
                    if self.state.effects.busy(Lane::Volume) {
                        let (bright, available) = (levels.brightness, levels.brightness_available);
                        levels = self.state.levels.clone();
                        levels.brightness = bright;
                        levels.brightness_available = available;
                    }
                    if self.state.effects.busy(Lane::Brightness) {
                        levels.brightness = self.state.levels.brightness;
                        levels.brightness_available = self.state.levels.brightness_available;
                    }
                    if self.state.levels != levels {
                        self.state.levels = levels;
                        if self.state.open {
                            self.rebuild_preserving_selected();
                            changed = true;
                        }
                    }
                }
                WorkerResult::DisplayInfo(display) => {
                    if self.state.display != display {
                        self.state.display = display;
                        if self.state.open {
                            self.rebuild_preserving_selected();
                            changed = true;
                        }
                    }
                }
            }
        }
        self.flush_async_requests();
        if changed && self.state.open {
            self.mark_content_dirty();
            self.redraw();
        }
    }

    pub(super) fn rebuild_preserving_selected(&mut self) {
        // The temporary privacy-filtered Home may start with a window that belongs
        // below the favorites. Do not follow it before the user has seen the sheet.
        if self.window.as_ref().is_some_and(|win| win.last_layout.is_none())
            && self.state.mode() == Mode::Search && self.state.input.is_empty()
            && self.state.selected == 0 && self.state.panel.is_none()
        {
            self.state.rebuild_items();
            return;
        }
        // Network names are transient, never preference keys. Follow the selected
        // network when signal strength or connection status reorders the list.
        let network = (self.state.locked_section == "wifi" && self.state.locked_action == "connect")
            .then(|| self.state.items.get(self.state.selected).map(|i| i.name.clone())).flatten();
        let previous = self.state.items.get(self.state.selected)
            .map(|i| (i.key.clone(), i.action.clone()));
        self.state.rebuild_items();
        if !self.state.armed.is_empty() { return; }
        if self.state.panel.is_none()
            && let Some(name) = network
            && let Some(pos) = self.state.items.iter().position(|i| i.name == name)
        {
            self.state.selected = pos;
            return;
        }
        // Multiple windows can share an app key. Prefer the actual window,
        // falling back to the key for controls whose action changes with state.
        if self.state.panel.is_none()
            && let Some((key, action)) = previous
            && let Some(pos) = self.state.items.iter()
                .position(|i| i.key == key && i.action == action)
                .or_else(|| self.state.items.iter().position(|i| !key.is_empty() && i.key == key))
        {
            self.state.selected = pos;
        }
    }
}

const PREVIEW_READERS: usize = 2;

pub(super) fn spawn_previews(
    cfg: &AppConfig, tx: &Sender<WorkerResult>, ping: &Ping,
) -> std::io::Result<Sender<(u64, String)>> {
    let (requests, rx) = std::sync::mpsc::channel::<(u64, String)>();
    let rx = Arc::new(Mutex::new(rx));
    for i in 0..PREVIEW_READERS {
        let (rx, cfg, tx, ping) = (rx.clone(), cfg.clone(), tx.clone(), ping.clone());
        thread::Builder::new().name(format!("dasi-preview-{i}")).spawn(move || {
            loop {
                let request = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                let Ok((epoch, path)) = request else { break };
                let content = sources::read_file_preview(&cfg, &path);
                if tx.send(WorkerResult::FilePreview { epoch, path, content }).is_err() { break; }
                ping.ping();
            }
        })?;
    }
    Ok(requests)
}

// One reader per source: a slow subprocess cannot stall effects or other
// sources. While it runs, only the newest pending query matters.
fn latest_probe<T: Send + 'static>(
    name: &str, tx: &Sender<WorkerResult>, ping: &Ping,
    probe: impl Fn(T) -> WorkerResult + Send + 'static,
) -> Sender<T> {
    let (submit, rx) = std::sync::mpsc::channel::<T>();
    let (tx, ping) = (tx.clone(), ping.clone());
    thread::Builder::new().name(name.into()).spawn(move || {
        while let Ok(first) = rx.recv() {
            let job = rx.try_iter().last().unwrap_or(first);
            if tx.send(probe(job)).is_err() { break; }
            ping.ping();
        }
    }).expect("start launcher probe");
    submit
}

pub(super) fn spawn_worker(
    roots: Vec<String>, excludes: Vec<String>,
    cfg: AppConfig,
    apps: AppStore,
    niri: NiriClient,
    rx: Receiver<AsyncRequest>,
    tx: Sender<WorkerResult>,
    ping: Ping,
    refresh_ping: Ping,
) {
    thread::Builder::new()
        .name("dasi-worker".into())
        .spawn(move || {
            // Coalesce consecutive calculator requests or same-slider updates without reordering effects.
            let mut queue = VecDeque::new();
            let mut last_cpu = None;

            // Bounded 2-thread pool for clipboard image thumbnails; skips stale epochs.
            let latest_clip_epoch = Arc::new(AtomicU64::new(0));
            let thumb_queue: Arc<(Mutex<VecDeque<(u64, String, String, bool)>>, Condvar)> = Arc::default();
            for i in 0..2 {
                let q = Arc::clone(&thumb_queue);
                let epoch_ref = Arc::clone(&latest_clip_epoch);
                let (cfg, tx, ping) = (cfg.clone(), tx.clone(), ping.clone());
                let _ = thread::Builder::new().name(format!("dasi-thumb-{i}")).spawn(move || {
                    loop {
                        let (epoch, clip_id, format, preview) = {
                            let mut guard = q.0.lock().unwrap_or_else(|e| e.into_inner());
                            loop {
                                if let Some(job) = guard.pop_front() {
                                    break job;
                                }
                                guard = q.1.wait(guard).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        if epoch < epoch_ref.load(Ordering::Relaxed) {
                            continue;
                        }
                        let img = sources::decode_clip_thumb(&cfg, &clip_id, &format, preview);
                        let _ = tx.send(WorkerResult::ClipThumb { epoch, clip_id, preview, img });
                        ping.ping();
                    }
                });
            }

            let file_slot = Arc::new(super::files::Inbox::default());
            let file_thread = {
                let slot = file_slot.clone();
                let (tx, ping) = (tx.clone(), ping.clone());
                thread::Builder::new().name("dasi-files".into()).spawn(move || {
                    slot.run(
                        move || crate::files::probe_files(&roots, &excludes),
                        Duration::from_secs(30),
                        |epoch, entries, warning, refreshing| {
                            if tx.send(WorkerResult::Files { epoch, entries, warning, refreshing }).is_err() {
                                return false;
                            }
                            ping.ping();
                            true
                        },
                    );
                })
            };
            let qalc_bin = cfg.qalc_bin.clone();
            let calc = latest_probe("dasi-calc", &tx, &ping, move |expr: String| {
                let res = math::eval_qalc(&qalc_bin, &expr);
                WorkerResult::Qalc { expr, res }
            });
            let cliphist_bin = cfg.cliphist_bin.clone();
            let clips = latest_probe("dasi-clip", &tx, &ping, move |epoch| {
                WorkerResult::Cliphist(epoch, sources::probe_cliphist(&cliphist_bin))
            });
            let windows = niri.clone();
            let projects = latest_probe("dasi-projects", &tx, &ping, move |epoch| {
                WorkerResult::Tmux(epoch, sources::probe_tmux(&windows.snapshot()))
            });
            let ssh = latest_probe("dasi-ssh", &tx, &ping, |epoch| {
                WorkerResult::Ssh(epoch, sources::probe_ssh())
            });
            let rex_local_in_flight = Arc::new(AtomicBool::new(false));
            let rex_remote_in_flight: Arc<Mutex<std::collections::HashSet<(String, Option<String>)>>> = Arc::default();
            let current_scan = Arc::new(AtomicU64::new(0));
            let sys_in_flight = Arc::new(AtomicBool::new(false));
            let sys_pending: Arc<Mutex<Option<(u64, u64)>>> = Arc::default();
            while let Some(mut req) = queue.pop_front().or_else(|| rx.recv().ok()) {
                if matches!(req, AsyncRequest::Qalc(_) | AsyncRequest::SetLevel { .. }) {
                    for next in rx.try_iter().take(64) {
                        match (&req, &next) {
                            (AsyncRequest::Qalc(_), AsyncRequest::Qalc(_)) => {},
                            (AsyncRequest::SetLevel { kind: a, .. }, AsyncRequest::SetLevel { kind: b, .. }) if a == b => {},
                            _ => { queue.push_back(next); break; }
                        }
                        req = next;
                    }
                }
                match req {
                    AsyncRequest::DashboardStats => {
                        let stats = crate::state::dashboard::Stats::sample(&mut last_cpu);
                        let _ = tx.send(WorkerResult::DashboardStats(stats));
                        ping.ping();
                    }
                    AsyncRequest::SavePreferences(prefs) => {
                        if let Err(e) = prefs.save(&cfg.usage_file) {
                            eprintln!("Dasi cannot save search preferences: {e}");
                        }
                    }
                    AsyncRequest::Qalc(expr) => { let _ = calc.send(expr); }
                    AsyncRequest::WindowAction(payload) => {
                        let _ = niri.request_json(&payload.to_string());
                    }
                    AsyncRequest::PrepareFocus(target) => {
                        // Best effort, ordered before the subsequent spawn.
                        let _ = niri.focus(target);
                    }
                    AsyncRequest::FocusWindow(ticket, id) => {
                        let ok = niri.focus(crate::niri::Focus::Window(id));
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        ping.ping();
                    }
                    AsyncRequest::Launch(ticket, cmd, detached) => {
                        let ok = niri.spawn(&cmd, detached);
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        ping.ping();
                    }
                    job @ (AsyncRequest::CopySnippet(..) | AsyncRequest::CopyClips(..) | AsyncRequest::CopyText(..) | AsyncRequest::ClipAction { .. }
                        | AsyncRequest::Theme(..) | AsyncRequest::Note(..)) => {
                        let (cfg, tx, ping) = (cfg.clone(), tx.clone(), ping.clone());
                        thread::spawn(move || {
                            let (ticket, ok) = match job {
                                AsyncRequest::Note(t, text) => (t, sources::append_note(&cfg.notes_file, &text).is_ok()),
                                AsyncRequest::Theme(t, id) => (t, system::run(&cfg.theme_switch_bin, &[&id, "--quiet"], 15).is_ok()),
                                AsyncRequest::CopyClips(t, ids) => (t, sources::copy_clips(&cfg, &ids).is_ok()),
                                AsyncRequest::CopySnippet(t, template) => (t, sources::expand_snippet(template)
                                    .and_then(|text| sources::copy_bytes(&cfg.wl_copy_bin, text.into_bytes())).is_ok()),
                                AsyncRequest::CopyText(t, text) => (t, sources::copy_bytes(&cfg.wl_copy_bin, text.into_bytes()).is_ok()),
                                AsyncRequest::ClipAction { ticket, id, delete: true } => {
                                    let ok = system::clip_command(&cfg.cliphist_bin, "delete", &id).is_ok();
                                    if ok { let _ = tx.send(WorkerResult::Deleted(id)); }
                                    (ticket, ok)
                                }
                                AsyncRequest::ClipAction { ticket, id, delete: false } => {
                                    let ok = system::clip_command(&cfg.cliphist_bin, "decode", &id)
                                        .and_then(|bytes| sources::copy_bytes(&cfg.wl_copy_bin, bytes)).is_ok();
                                    (ticket, ok)
                                }
                                _ => unreachable!(),
                            };
                            let _ = tx.send(WorkerResult::Done(ticket, ok));
                            ping.ping();
                        });
                    }
                    AsyncRequest::Cliphist(epoch) => { let _ = clips.send(epoch); }
                    AsyncRequest::ClipThumb { epoch, clip_id, format, preview } => {
                        latest_clip_epoch.fetch_max(epoch, Ordering::Relaxed);
                        let mut guard = thumb_queue.0.lock().unwrap_or_else(|e| e.into_inner());
                        // Coalesce rapid selection changes ahead of the thumbnail backlog.
                        guard.retain(|(e, _, _, large)| *e >= epoch && !(preview && *large));
                        if preview {
                            guard.push_front((epoch, clip_id, format, true));
                        } else {
                            guard.push_back((epoch, clip_id, format, false));
                        }
                        if guard.len() > 24 && let Some(index) = guard.iter().position(|job| !job.3)
                            && let Some((epoch, id, _, _)) = guard.remove(index)
                        {
                            let _ = tx.send(WorkerResult::ThumbDropped(epoch, id));
                            ping.ping();
                        }
                        thumb_queue.1.notify_one();
                    }
                    AsyncRequest::WarmFiles => file_slot.warm(),
                    AsyncRequest::Files { epoch, query, recent, refresh } => {
                        if file_thread.is_err() {
                            let _ = tx.send(WorkerResult::Files {
                                epoch, entries: vec![], refreshing: false,
                                warning: Some("File search unavailable. Restart Dasi."),
                            });
                            ping.ping();
                        } else {
                            file_slot.submit(super::files::Query { epoch, text: query, recent }, refresh);
                        }
                    }
                    AsyncRequest::Tmux(epoch) => { let _ = projects.send(epoch); }
                    AsyncRequest::RexLocal => {
                        if rex_local_in_flight.swap(true, Ordering::AcqRel) {
                            continue;
                        }
                        let rex_bin = cfg.rex_bin.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        let busy = Arc::clone(&rex_local_in_flight);
                        thread::spawn(move || {
                            let (sessions, hosts) = sources::probe_rex_local(&rex_bin);
                            busy.store(false, Ordering::Release);
                            let _ = tx_c.send(WorkerResult::RexLocal { sessions, hosts });
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::RexRemote(hosts) => {
                        for host in hosts.into_iter().filter(|h| !h.is_local) {
                            {
                                let mut guard = rex_remote_in_flight
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                if !guard.insert((host.label.clone(), host.endpoint.clone())) {
                                    continue;
                                }
                            }
                            let rex_bin = cfg.rex_bin.clone();
                            let tx_c = tx.clone();
                            let ping_c = ping.clone();
                            let inflight = Arc::clone(&rex_remote_in_flight);
                            thread::spawn(move || {
                                let (sessions, ok) = sources::probe_rex_remote(&rex_bin, &host);
                                inflight
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .remove(&(host.label.clone(), host.endpoint.clone()));
                                let _ = tx_c.send(WorkerResult::RexRemote {
                                    endpoint: host.endpoint, host: host.label,
                                    sessions,
                                    ok,
                                });
                                ping_c.ping();
                            });
                        }
                    }
                    AsyncRequest::RexCreate {
                        ticket,
                        name,
                        host_label,
                        endpoint,
                        is_local,
                    } => {
                        let rex_bin = cfg.rex_bin.clone();
                        let rex_rune_bin = cfg.rex_rune_bin.clone();
                        let niri_c = niri.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let server = (!is_local).then_some(host_label.as_str());
                            let created = sources::create_rex_session(&rex_bin, &name, server);
                            let mut cmd = vec![rex_rune_bin];
                            match (created.as_deref(), endpoint.as_deref()) {
                                (Some(session_id), Some(ep)) => {
                                    cmd.push(sources::rex_deep_link(ep, session_id));
                                }
                                (Some(session_id), None) => {
                                    cmd.extend(["--session".into(), session_id.to_string()]);
                                }
                                (None, ep) => {
                                    if let Some(ep) = ep {
                                        cmd.extend(["--endpoint".into(), ep.to_string()]);
                                    }
                                    if !name.is_empty() {
                                        cmd.extend(["--new".into(), name]);
                                    }
                                }
                            }
                            let ok = niri_c.spawn(&cmd, false);
                            let _ = tx_c.send(WorkerResult::Done(ticket, ok));
                            if created.is_some() {
                                let (sessions, hosts) = sources::probe_rex_local(&rex_bin);
                                let target_remote = server.and_then(|label| {
                                    hosts.iter().find(|h| !h.is_local && h.label == label).cloned()
                                });
                                let _ = tx_c.send(WorkerResult::RexLocal { sessions, hosts });
                                if let Some(host) = target_remote {
                                    let (sessions, ok) = sources::probe_rex_remote(&rex_bin, &host);
                                    let _ = tx_c.send(WorkerResult::RexRemote {
                                        endpoint: host.endpoint, host: host.label,
                                        sessions,
                                        ok,
                                    });
                                }
                            }
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::RexKill {
                        ticket,
                        session_id,
                        server,
                    } => {
                        let rex_bin = cfg.rex_bin.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let ok =
                                sources::kill_rex_session(&rex_bin, &session_id, server.as_deref());
                            let _ = tx_c.send(WorkerResult::Done(ticket, ok));
                            if ok {
                                let (sessions, hosts) = sources::probe_rex_local(&rex_bin);
                                let target_remote = server.as_deref().and_then(|label| {
                                    hosts.iter().find(|h| !h.is_local && h.label == label).cloned()
                                });
                                let _ = tx_c.send(WorkerResult::RexLocal { sessions, hosts });
                                if let Some(host) = target_remote {
                                    let (sessions, ok) = sources::probe_rex_remote(&rex_bin, &host);
                                    let _ = tx_c.send(WorkerResult::RexRemote {
                                        endpoint: host.endpoint, host: host.label,
                                        sessions,
                                        ok,
                                    });
                                }
                            }
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::Ssh(epoch) => { let _ = ssh.send(epoch); }
                    AsyncRequest::ReadNotices(ids) => {
                        let _ = qs_ipc::call_qs(&cfg.qs_sock, "notifications", "markRead", &[&ids]);
                    }
                    AsyncRequest::QsState => {
                        let result = qs_ipc::fetch_state(&cfg.qs_sock)
                            .map_or(WorkerResult::ShellOffline, WorkerResult::QsState);
                        let _ = tx.send(result);
                        ping.ping();
                    }
                    AsyncRequest::SystemState { epoch, wifi_epoch } => {
                        *sys_pending.lock().unwrap_or_else(|e| e.into_inner()) = Some((epoch, wifi_epoch));
                        if sys_in_flight.swap(true, Ordering::AcqRel) {
                            continue;
                        }
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        let busy = Arc::clone(&sys_in_flight);
                        let pending = Arc::clone(&sys_pending);
                        thread::spawn(move || {
                            loop {
                                let next = pending.lock().unwrap_or_else(|e| e.into_inner()).take();
                                let Some((ep, wep)) = next else {
                                    busy.store(false, Ordering::Release);
                                    if pending.lock().unwrap_or_else(|e| e.into_inner()).is_some()
                                        && !busy.swap(true, Ordering::AcqRel)
                                    {
                                        continue;
                                    }
                                    break;
                                };
                                let sys = system::probe_all();
                                let _ = tx_c.send(WorkerResult::SystemState {
                                    epoch: ep,
                                    wifi_epoch: wep,
                                    part: None,
                                    sys,
                                });
                                ping_c.ping();
                            }
                        });
                    }
                    AsyncRequest::Shell { ticket, target, func, args } => {
                        let refs: Vec<_> = args.iter().map(String::as_str).collect();
                        let ok = qs_ipc::call_qs(&cfg.qs_sock, target, func, &refs).as_deref() == Ok("ok");
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        if let Some(qs) = qs_ipc::fetch_state(&cfg.qs_sock) {
                            let _ = tx.send(WorkerResult::QsState(qs));
                        }
                        ping.ping();
                    }
                    AsyncRequest::Scan { generation, action, snapshot, wifi_epoch } => {
                        // Publish cancellation in FIFO order before any new thread can run.
                        current_scan.store(generation, Ordering::Release);
                        let Some(action) = action else { continue };
                        let current = Arc::clone(&current_scan);
                        let (cfg, tx, ping) = (cfg.clone(), tx.clone(), ping.clone());
                        thread::spawn(move || {
                            let cancelled = || current.load(Ordering::Acquire) != generation;
                            if cancelled() { return; }
                            let result = system::execute(&action, &cfg, &snapshot, &cancelled);
                            if !cancelled() {
                                let _ = tx.send(WorkerResult::Scan(generation, wifi_epoch, result.ok().flatten()));
                                ping.ping();
                            }
                        });
                    }
                    AsyncRequest::SystemAction { epoch, ticket, wifi_epoch, action, snapshot } => {
                        let cfg = cfg.clone();
                        let tx = tx.clone();
                        let ping = ping.clone();
                        thread::spawn(move || {
                            let part = action.subsystem();
                            let result = system::execute(&action, &cfg, &snapshot, || false);
                            let ok = result.is_ok();
                            if matches!(action, system::SystemAction::WifiConnect { .. }) {
                                let wifi = result.ok().flatten().map(|sys| sys.wifi).unwrap_or_else(system::probe_wifi);
                                let _ = tx.send(WorkerResult::WifiResult { wifi_epoch, ok, wifi });
                            } else if let Ok(Some(sys)) = result {
                                let _ = tx.send(WorkerResult::SystemState { epoch, wifi_epoch, part: Some(part), sys });
                            } else if !ok && ticket.is_some() {
                                let sys = part.refresh(snapshot);
                                let _ = tx.send(WorkerResult::SystemState { epoch, wifi_epoch, part: Some(part), sys });
                            }
                            if let Some(ticket) = ticket {
                                let _ = tx.send(WorkerResult::Done(ticket, ok));
                            }
                            ping.ping();
                        });
                    }
                    AsyncRequest::SystemLevels => {
                        let levels = levels::probe_all(&cfg.wpctl_bin);
                        let _ = tx.send(WorkerResult::SystemLevels(levels));
                        ping.ping();
                    }
                    AsyncRequest::SetLevel { ticket, kind, value } => {
                        let applied = levels::apply_level(&cfg, kind, value);
                        let levels = levels::probe_all(&cfg.wpctl_bin);
                        let ok = applied && match kind {
                            levels::LevelKind::Brightness => levels.brightness_available && levels.brightness.abs_diff(value) <= 1,
                            levels::LevelKind::Volume => levels.volume_available && levels.volume.abs_diff(value) <= 1 && (value == 0 || !levels.muted),
                        };
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        let _ = tx.send(WorkerResult::SystemLevels(levels));
                        ping.ping();
                    }
                    AsyncRequest::ToggleMute { ticket, mic } => {
                        let ok = levels::toggle_mute(&cfg, mic);
                        let levels = levels::probe_all(&cfg.wpctl_bin);
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        let _ = tx.send(WorkerResult::SystemLevels(levels));
                        ping.ping();
                    }
                    AsyncRequest::SelectAudioOutput { ticket, id } => {
                        let applied = levels::select_audio_output(&cfg, id);
                        let mut levels = levels::probe_all(&cfg.wpctl_bin);
                        for _ in 0..3 {
                            if !applied || levels.audio_outputs.iter().any(|o| o.active && o.id == id) { break; }
                            thread::sleep(std::time::Duration::from_millis(60));
                            levels = levels::probe_all(&cfg.wpctl_bin);
                        }
                        let ok = applied && levels.audio_outputs.iter().any(|o| o.active && o.id == id);
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        let _ = tx.send(WorkerResult::SystemLevels(levels));
                        ping.ping();
                    }
                    AsyncRequest::DisplayInfo { prev_choice } => {
                        if let Some(display) = niri.probe_display(&cfg.internal_output, prev_choice)
                        {
                            let _ = tx.send(WorkerResult::DisplayInfo(display));
                            ping.ping();
                        }
                    }
                    AsyncRequest::SetDisplayRefresh { ticket, info, rate } => {
                        let applied = niri.set_refresh_rate(&info, rate);
                        let mut display = None;
                        let mut ok = false;
                        for _ in 0..4 {
                            display = niri.probe_display(&info.output, if applied { rate } else { info.choice });
                            ok = applied && display.as_ref().is_some_and(|d| d.output == info.output && d.choice == rate);
                            if ok || !applied { break; }
                            thread::sleep(std::time::Duration::from_millis(50));
                        }
                        let _ = tx.send(WorkerResult::DisplayInfo(display.unwrap_or_default()));
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        ping.ping();
                    }
                    AsyncRequest::RefreshApps => {
                        apps.refresh_if_changed(Some(refresh_ping.clone()));
                    }
                }
            }
        })
        .ok();
}
