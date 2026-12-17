use crate::state::effects::{Lane, Ticket};
use super::DaemonApp;
use crate::apps::{AppStore, DecodedImage};
use crate::config::AppConfig;
use crate::levels::{self, SystemLevels};
use crate::math;
use crate::niri::{DisplayInfo, NiriClient};
use crate::qs_ipc::{self, QsState};
use crate::sources::{self, FileEntry, FilePreviewContent, SshEntry, TmuxEntry};
use crate::state::{AsyncRequest, Mode};
use crate::system::{self, SystemState};
use calloop::ping::Ping;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::Instant;

pub(super) enum WorkerResult {
    Qalc {
        expr: String,
        res: Option<String>,
    },
    Cliphist(u64, Vec<String>),
    ClipThumb {
        epoch: u64,
        clip_id: String,
        img: Option<DecodedImage>,
    },
    Files(Vec<FileEntry>),
    FilePreview {
        path: String,
        content: Option<FilePreviewContent>,
    },
    Tmux(Vec<TmuxEntry>),
    Ssh(Vec<SshEntry>),
    DashboardStats(crate::state::dashboard::Stats),
    ShellOffline,
    QsState(QsState),
    Done(Ticket, bool),
    Deleted(String),
    SystemState { epoch: u64, wifi_epoch: u64, part: Option<system::Subsystem>, sys: SystemState },
    WifiResult { wifi_epoch: u64, ok: bool, wifi: system::WifiState },
    SystemLevels(SystemLevels),
    DisplayInfo(DisplayInfo),
}

impl DaemonApp {
    pub(super) fn flush_async_requests(&mut self) {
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
                            self.state.rebuild_items();
                            changed = true;
                        }
                    }
                }
                WorkerResult::ClipThumb { epoch, clip_id, img } => {
                    if !self.state.accept_clip(epoch) { continue; }
                    if let Some(im) = img {
                        self.state.clip_thumbs.insert(clip_id, im);
                        if self.state.mode() == Mode::Clip {
                            changed = true;
                        }
                    }
                }
                WorkerResult::Files(entries) => {
                    let was_loading = std::mem::replace(&mut self.state.loading_files, false);
                    self.state.files_loaded_at = Some(Instant::now());
                    if self.state.file_entries != entries || was_loading {
                        self.state.file_entries = entries;
                        if self.state.open && self.state.mode() == Mode::Files {
                            self.state.rebuild_items();
                            changed = true;
                        }
                    }
                }
                WorkerResult::FilePreview { path, content } => {
                    self.state.file_preview_requested.remove(&path);
                    if self.state.file_previews.len() >= 64 {
                        self.state.file_previews.clear();
                    }
                    self.state.file_previews.insert(path, content.unwrap_or(FilePreviewContent::Unavailable));
                    if self.state.open && self.state.mode() == Mode::Files {
                        // Eviction may have removed the current row's preview.
                        self.state.queue_selected_file_preview();
                        changed = true;
                    }
                }
                WorkerResult::Tmux(entries) => {
                    let was_loading = std::mem::replace(&mut self.state.loading_tmux, false);
                    if self.state.tmux_entries != entries || was_loading {
                        self.state.tmux_entries = entries;
                        if self.state.open
                            && (self.state.mode() == Mode::Search
                                || self.state.locked_section == "tms")
                        {
                            self.state.rebuild_items();
                            changed = true;
                        }
                    }
                }
                WorkerResult::Ssh(entries) => {
                    let was_loading = std::mem::replace(&mut self.state.loading_ssh, false);
                    if self.state.ssh_entries != entries || was_loading {
                        self.state.ssh_entries = entries;
                        if self.state.open
                            && (self.state.locked_section == "ssh"
                                || self.state.mode() == Mode::Search)
                        {
                            self.state.rebuild_items();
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
                    self.state.shell_online = false;
                    if self.state.dashboard() {
                        self.state.rebuild_items();
                        changed = true;
                    }
                }
                WorkerResult::QsState(qs) => {
                    if !self.state.shell_online || self.state.qs != qs {
                        self.state.shell_online = true;
                        let bar_changed = self.state.qs.bar_hidden != qs.bar_hidden;
                        let reload_clip = self.state.qs.privacy && !qs.privacy;
                        self.state.qs = qs;
                        if reload_clip && self.state.open && self.state.mode() == Mode::Clip {
                            self.state.request_clips();
                        }
                        if self.state.open {
                            self.rebuild_preserving_selected();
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
                WorkerResult::SystemState { epoch, wifi_epoch, part, mut sys } => {
                    if epoch != self.state.effects.system_epoch { continue; }
                    if let Some(part) = part { sys = part.merge(&self.state.sys, sys); }
                    if wifi_epoch != self.state.wifi_epoch || self.state.connecting_wifi.is_some() {
                        sys.wifi = self.state.sys.wifi.clone();
                    } else if !sys.wifi.enabled || self.state.failed_wifi.as_deref() == Some(sys.wifi.active.as_str()) {
                        self.state.failed_wifi = None;
                    }
                    if self.state.sys != sys {
                        self.state.sys = sys;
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
        // Network names are transient, never preference keys. Follow the selected
        // network when signal strength or connection status reorders the list.
        let network = (self.state.locked_section == "wifi" && self.state.locked_action == "connect")
            .then(|| self.state.items.get(self.state.selected).map(|i| i.name.clone())).flatten();
        let previous = self.state.items.get(self.state.selected)
            .map(|i| (i.key.clone(), i.action.clone()));
        self.state.rebuild_items();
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
            && !key.is_empty()
            && let Some(pos) = self.state.items.iter()
                .position(|i| i.key == key && i.action == action)
                .or_else(|| self.state.items.iter().position(|i| i.key == key))
        {
            self.state.selected = pos;
        }
    }
}

pub(super) fn spawn_worker(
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
            // Coalesce consecutive calculator requests or same-slider updates. Never reorder effects or
            // skip a file preview, whose request ID remains marked in state.
            let mut queue = std::collections::VecDeque::new();
            let mut last_cpu = None;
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
                            eprintln!("Folio cannot save search preferences: {e}");
                        }
                    }
                    AsyncRequest::Qalc(expr) => {
                        let res = math::eval_qalc(&cfg.qalc_bin, &expr);
                        let _ = tx.send(WorkerResult::Qalc { expr, res });
                        ping.ping();
                    }
                    AsyncRequest::Launch(ticket, cmd, detached) => {
                        let ok = niri.spawn(&cmd, detached);
                        let _ = tx.send(WorkerResult::Done(ticket, ok));
                        ping.ping();
                    }
                    job @ (AsyncRequest::CopyClips(..) | AsyncRequest::CopyText(..) | AsyncRequest::ClipAction { .. }
                        | AsyncRequest::Theme(..) | AsyncRequest::Note(..)) => {
                        let (cfg, tx, ping) = (cfg.clone(), tx.clone(), ping.clone());
                        thread::spawn(move || {
                            let (ticket, ok) = match job {
                                AsyncRequest::Note(t, text) => (t, sources::append_note(&cfg.notes_file, &text).is_ok()),
                                AsyncRequest::Theme(t, id) => (t, system::run(&cfg.theme_switch_bin, &[&id, "--quiet"], 15).is_ok()),
                                AsyncRequest::CopyClips(t, ids) => (t, sources::copy_clips(&cfg, &ids).is_ok()),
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
                    AsyncRequest::Cliphist(epoch) => {
                        let lines = sources::probe_cliphist(&cfg.cliphist_bin);
                        let _ = tx.send(WorkerResult::Cliphist(epoch, lines));
                        ping.ping();
                    }
                    AsyncRequest::ClipThumb { epoch, clip_id, format } => {
                        let cfg_c = cfg.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let img = sources::decode_clip_thumb(&cfg_c, &clip_id, &format);
                            let _ = tx_c.send(WorkerResult::ClipThumb { epoch, clip_id, img });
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
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let sys = system::probe_all();
                            let _ = tx_c.send(WorkerResult::SystemState { epoch, wifi_epoch, part: None, sys });
                            ping_c.ping();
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
                    AsyncRequest::SystemAction { epoch, ticket, wifi_epoch, action, snapshot } => {
                        let cfg = cfg.clone();
                        let tx = tx.clone();
                        let ping = ping.clone();
                        thread::spawn(move || {
                            let part = action.subsystem();
                            let result = system::execute(&action, &cfg, &snapshot);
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
