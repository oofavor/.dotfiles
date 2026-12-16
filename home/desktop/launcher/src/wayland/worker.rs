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
    Cliphist(Vec<String>),
    ClipThumb {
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
    QsState(QsState),
    SystemState { wifi_epoch: u64, sys: SystemState },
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
                WorkerResult::Cliphist(lines) => {
                    let was_loading = std::mem::replace(&mut self.state.loading_clip, false);
                    if self.state.clip_entries != lines || was_loading {
                        self.state.clip_entries = lines;
                        if self.state.mode() == Mode::Clip {
                            self.state.rebuild_items();
                            changed = true;
                        }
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
                WorkerResult::QsState(qs) => {
                    if self.state.qs != qs {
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
                WorkerResult::WifiResult { wifi_epoch, ok, wifi } => {
                    if self.state.finish_wifi(wifi_epoch, ok, wifi) && self.state.open {
                        self.rebuild_preserving_selected();
                        changed = true;
                    }
                }
                WorkerResult::SystemState { wifi_epoch, mut sys } => {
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
                WorkerResult::SystemLevels(levels) => {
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

    fn rebuild_preserving_selected(&mut self) {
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
                    AsyncRequest::CopyClips(ids) => {
                        let cfg = cfg.clone();
                        thread::spawn(move || {
                            if let Err(e) = sources::copy_clips(&cfg, &ids) {
                                eprintln!("Folio could not copy the selected entries: {}", e.kind());
                            }
                        });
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
                    AsyncRequest::ReadNotices(ids) => {
                        let _ = qs_ipc::call_qs(&cfg.qs_sock, "notifications", "markRead", &[&ids]);
                    }
                    AsyncRequest::QsState => {
                        if let Some(qs) = qs_ipc::fetch_state(&cfg.qs_sock) {
                            let _ = tx.send(WorkerResult::QsState(qs));
                            ping.ping();
                        }
                    }
                    AsyncRequest::SystemState { wifi_epoch } => {
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let sys = system::probe_all();
                            let _ = tx_c.send(WorkerResult::SystemState { wifi_epoch, sys });
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::SystemAction { wifi_epoch, action, snapshot } => {
                        let cfg_c = cfg.clone();
                        let tx_c = tx.clone();
                        let ping_c = ping.clone();
                        thread::spawn(move || {
                            let result = match system::execute(&action, &cfg_c, &snapshot) {
                                Err(()) => WorkerResult::WifiResult { wifi_epoch, ok: false, wifi: system::probe_wifi() },
                                Ok(Some(sys)) => match action {
                                    system::SystemAction::WifiConnect { .. } =>
                                        WorkerResult::WifiResult { wifi_epoch, ok: true, wifi: sys.wifi },
                                    _ => WorkerResult::SystemState { wifi_epoch, sys },
                                },
                                Ok(None) => return,
                            };
                            let _ = tx_c.send(result);
                            ping_c.ping();
                        });
                    }
                    AsyncRequest::SystemLevels => {
                        let levels = levels::probe_all(&cfg.wpctl_bin);
                        let _ = tx.send(WorkerResult::SystemLevels(levels));
                        ping.ping();
                    }
                    AsyncRequest::SetLevel { kind, value } => {
                        levels::apply_level(&cfg, kind, value);
                    }
                    AsyncRequest::ToggleMute { mic } => {
                        levels::toggle_mute(&cfg, mic);
                    }
                    AsyncRequest::SelectAudioOutput { id } => {
                        levels::select_audio_output(&cfg, id);
                        let levels = levels::probe_all(&cfg.wpctl_bin);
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
                    AsyncRequest::SetDisplayRefresh { info, rate } => {
                        niri.set_refresh_rate(&info, rate);
                    }
                    AsyncRequest::RefreshApps => {
                        apps.refresh_if_changed(Some(refresh_ping.clone()));
                    }
                }
            }
        })
        .ok();
}
