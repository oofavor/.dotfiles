use super::{AsyncRequest, ItemAction, ItemKind, LauncherState, NoticeOp};
use crate::apps::DesktopApp;
use crate::config::Theme;
use crate::levels::{self, LevelKind};
use crate::qs_ipc::{self, QsNotice};
use crate::system::SystemAction;
use std::fs::OpenOptions;
use std::io::Write;
use std::process::{Command, Stdio};

impl LauncherState {
    pub fn submit_password(&mut self) {
        if self.password.is_empty() {
            self.wifi_error = self.pending_network.is_some();
            return;
        }
        let Some(net) = self.pending_network.take() else { return };
        let psk = std::mem::take(&mut self.password);
        self.reset_password();
        self.connect_wifi(net, Some(crate::system::WifiPassword(psk)));
    }

    fn connect_wifi(&mut self, ssid: String, psk: Option<crate::system::WifiPassword>) {
        if self.connecting_wifi.is_some() || !self.sys.wifi.enabled
            || !self.sys.wifi.networks.iter().any(|n| n.name == ssid && !n.connected && !n.changing)
        {
            self.rebuild_items();
            return;
        }
        self.wifi_epoch = self.wifi_epoch.wrapping_add(1);
        self.failed_wifi = None;
        self.connecting_wifi = Some(ssid.clone());
        self.report_wifi_failure = true;
        self.pending_requests.push(AsyncRequest::SystemAction {
            wifi_epoch: self.wifi_epoch,
            action: SystemAction::WifiConnect { ssid, psk },
            snapshot: self.sys.clone(),
        });
        self.rebuild_items();
        // The password editor temporarily empties the list and resets selection.
        if let Some(idx) = self.items.iter().position(|row| self.connecting_wifi.as_ref() == Some(&row.name)) {
            self.selected = idx;
        }
    }

    pub(crate) fn finish_wifi(&mut self, epoch: u64, ok: bool, mut wifi: crate::system::WifiState) -> bool {
        if epoch != self.wifi_epoch {
            return false;
        }
        let Some(ssid) = self.connecting_wifi.take() else { return false };
        self.wifi_epoch = self.wifi_epoch.wrapping_add(1);
        if !wifi.available {
            wifi = self.sys.wifi.clone();
        }
        if !ok && self.report_wifi_failure && wifi.enabled {
            // A final probe can still show the failed association in progress.
            if let Some(net) = wifi.networks.iter_mut().find(|n| n.name == ssid) {
                if net.changing {
                    net.changing = false;
                    net.connected = false;
                    if wifi.active == ssid {
                        wifi.active.clear();
                    }
                }
                if !net.connected {
                    self.failed_wifi = Some(ssid);
                }
            } else if let Some(net) = self.sys.wifi.networks.iter().find(|n| n.name == ssid) {
                wifi.networks.push(net.clone());
                self.failed_wifi = Some(ssid);
            }
        }
        self.sys.wifi = wifi;
        true
    }

    pub fn open_notice_actions(&mut self) {
        if !self.inbox() || self.action_notice.is_some() {
            return;
        }
        if let Some(item) = self.items.get(self.selected)
            && let ItemAction::NoticeOp { notice, .. } = &item.action
        {
            self.notice_index = self.selected;
            self.action_notice = Some(notice.clone());
            self.selected = 0;
            self.scroll_offset = 0;
            self.rebuild_items();
        }
    }

    pub fn quick_notice_op(&mut self, copy: bool) {
        if !self.inbox() {
            return;
        }
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        if let ItemAction::NoticeOp { notice, .. } = item.action.clone() {
            self.perform_notice(&notice, if copy { NoticeOp::Copy } else { NoticeOp::Dismiss });
        }
    }

    pub fn mark_clip(&mut self) {
        if self.qs.privacy || self.mode() != super::Mode::Clip { return; }
        let Some(item) = self.items.get(self.selected) else { return };
        if !item.clip_format.is_empty() || item.clip_id.is_empty() { return; }
        if let Some(i) = self.marked_clips.iter().position(|v| v == &item.clip_id) {
            self.marked_clips.remove(i);
        } else {
            self.marked_clips.push(item.clip_id.clone());
        }
        self.rebuild_items();
    }

    pub fn copy_selected_quick(&mut self) -> bool {
        if self.mode() == super::Mode::Clip && !self.qs.privacy && !self.marked_clips.is_empty() {
            self.pending_requests.push(AsyncRequest::CopyClips(std::mem::take(&mut self.marked_clips)));
            self.close();
            return true;
        }
        if self.inbox() {
            self.quick_notice_op(true);
            return true;
        }
        let Some(item) = self.items.get(self.selected).cloned() else {
            return false;
        };
        if self.qs.privacy && matches!(item.kind, ItemKind::Clip | ItemKind::Notice) {
            return false;
        }
        match &item.action {
            ItemAction::CopyValue(v) => {
                self.wl_copy(v);
                self.close();
                true
            }
            ItemAction::SshConnect { copy_value, .. } => {
                self.wl_copy(copy_value);
                self.close();
                true
            }
            ItemAction::ClipEntry { .. } => {
                self.activate(self.selected, false);
                true
            }
            ItemAction::OpenFile { path, .. } => {
                self.wl_copy(path);
                self.close();
                true
            }
            ItemAction::OpenProject(entry) => {
                let value = if !entry.path.is_empty() {
                    entry.path.as_str()
                } else {
                    entry.name.as_str()
                };
                self.wl_copy(value);
                self.close();
                true
            }
            ItemAction::LaunchApp(app) => {
                let value = app
                    .command
                    .first()
                    .map(String::as_str)
                    .unwrap_or(app.name.as_str());
                self.wl_copy(value);
                self.close();
                true
            }
            ItemAction::FocusWindow { win_id, .. } => {
                let value = if self.qs.privacy {
                    item.name.clone()
                } else {
                    self.niri
                        .snapshot()
                        .windows
                        .get(win_id)
                        .and_then(|w| w.title.clone())
                        .unwrap_or_else(|| item.name.clone())
                };
                self.wl_copy(&value);
                self.close();
                true
            }
            ItemAction::RunShell(cmd) => {
                if cmd.is_empty() {
                    return false;
                }
                self.wl_copy(cmd);
                self.close();
                true
            }
            ItemAction::AppendNote(note) => {
                if note.is_empty() {
                    return false;
                }
                self.wl_copy(note);
                self.close();
                true
            }
            ItemAction::EnterPrefix(pref) => {
                self.wl_copy(pref);
                self.close();
                true
            }
            ItemAction::SetTheme(_) => {
                let value = if let Some(sw) = item.swatch {
                    format!("#{:02X}{:02X}{:02X}", sw.accent.r, sw.accent.g, sw.accent.b)
                } else {
                    item.name.clone()
                };
                self.wl_copy(&value);
                self.close();
                true
            }
            ItemAction::AdjustLevel { value, .. } | ItemAction::SetLevel { value, .. } => {
                self.wl_copy(&format!("{value}%"));
                self.close();
                true
            }
            _ => false,
        }
    }

    pub fn set_level(&mut self, kind: LevelKind, pct: i32, keep_open: bool) -> bool {
        let val = levels::clamp_level(kind, pct);
        let changed = match kind {
            LevelKind::Brightness => {
                let prev = self.levels.brightness;
                self.levels.brightness_available = true;
                self.levels.brightness = val;
                prev != val
            }
            LevelKind::Volume => {
                let prev = (self.levels.volume, self.levels.muted);
                self.levels.volume_available = true;
                self.levels.volume = val;
                if val > 0 {
                    self.levels.muted = false;
                }
                prev != (self.levels.volume, self.levels.muted)
            }
        };
        if changed || !keep_open {
            self.pending_requests.retain(|req| {
                !matches!(req, AsyncRequest::SetLevel { kind: k, .. } if *k == kind)
            });
            self.pending_requests
                .push(AsyncRequest::SetLevel { kind, value: val });
        }
        if keep_open {
            if changed {
                let keep_key = self.items.get(self.selected).map(|i| i.key.clone());
                self.rebuild_items();
                if let Some(key) = keep_key
                    && !key.is_empty()
                    && let Some(pos) = self.items.iter().position(|i| i.key == key)
                {
                    self.selected = pos;
                }
            }
        } else {
            self.close();
        }
        changed
    }

    pub fn step_selected_level(&mut self, delta: i32) -> bool {
        let Some(item) = self.items.get(self.selected) else {
            return false;
        };
        let ItemAction::AdjustLevel { kind, value, .. } = item.action else {
            return false;
        };
        self.set_level(kind, value as i32 + delta, true);
        true
    }

    pub fn toggle_mute(&mut self, mic: bool, keep_open: bool) {
        if mic {
            self.levels.mic_muted = !self.levels.mic_muted;
        } else {
            self.levels.muted = !self.levels.muted;
        }
        self.pending_requests.push(AsyncRequest::ToggleMute { mic });
        if keep_open {
            let keep_key = self.items.get(self.selected).map(|i| i.key.clone());
            self.rebuild_items();
            if let Some(key) = keep_key
                && !key.is_empty()
                && let Some(pos) = self.items.iter().position(|i| i.key == key)
            {
                self.selected = pos;
            }
        } else {
            self.close();
        }
    }

    pub fn activate(&mut self, idx: usize, shift: bool) {
        if self.pending_network.is_some() {
            self.submit_password();
            return;
        }
        let Some(item) = self.items.get(idx).cloned() else {
            return;
        };
        if item.kind == ItemKind::Hint {
            return;
        }
        // Pointer activation can skip the selection movement that disarms a row.
        if self.selected != idx {
            self.armed.clear();
            self.selected = idx;
        }

        if item.kind == ItemKind::Clip && shift && self.armed != "Delete" {
            self.armed = "Delete".into();
            return;
        }
        if item.confirm {
            let token = if !item.verb.is_empty() {
                item.verb.clone()
            } else {
                item.name.clone()
            };
            if self.armed != token {
                self.armed = token;
                return;
            }
        }
        self.armed.clear();
        if !(shift && matches!(item.action, ItemAction::SshConnect { .. })) {
            self.learn_selection(&item);
        }

        match item.action {
            ItemAction::None => {}
            ItemAction::EnterPrefix(pref) => {
                self.start(&pref);
            }
            ItemAction::FocusWindow { win_id, app } => {
                if !shift || app.is_none() {
                    self.niri.focus_window(win_id);
                    self.close();
                } else if let Some(a) = app {
                    self.launch_app(&a);
                    self.close();
                }
            }
            ItemAction::LaunchApp(app) => {
                self.launch_app(&app);
                self.close();
            }
            ItemAction::QsCall {
                target,
                func,
                args,
                keep_open,
            } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let _ = qs_ipc::call_qs(&self.cfg.qs_sock, target, func, &refs);
                if keep_open {
                    self.pending_requests.push(AsyncRequest::QsState);
                } else {
                    self.close();
                }
            }
            ItemAction::System { action, keep_open } => {
                let snapshot = self.sys.clone();
                if matches!(action, SystemAction::WifiToggle | SystemAction::WifiEnable | SystemAction::WifiDisconnect) {
                    self.wifi_epoch = self.wifi_epoch.wrapping_add(1);
                    self.connecting_wifi = None;
                    self.failed_wifi = None;
                }
                match &action {
                    SystemAction::WifiToggle => {
                        self.sys.wifi.enabled = !self.sys.wifi.enabled;
                        if !self.sys.wifi.enabled {
                            self.sys.wifi.active.clear();
                        }
                    }
                    SystemAction::WifiEnable => {
                        self.sys.wifi.enabled = true;
                    }
                    SystemAction::WifiDisconnect => {
                        self.sys.wifi.active.clear();
                        for n in &mut self.sys.wifi.networks {
                            n.connected = false;
                        }
                    }
                    SystemAction::BtToggle => {
                        self.sys.bluetooth.enabled = !self.sys.bluetooth.enabled;
                        self.sys.bluetooth.starting = self.sys.bluetooth.enabled;
                    }
                    SystemAction::BtEnable => {
                        self.sys.bluetooth.enabled = true;
                        self.sys.bluetooth.starting = true;
                    }
                    SystemAction::BtConnect { address } | SystemAction::BtDisconnect { address } => {
                        if let Some(d) = self
                            .sys
                            .bluetooth
                            .devices
                            .iter_mut()
                            .find(|d| d.address == *address || d.name == *address)
                        {
                            d.connecting = true;
                        }
                    }
                    SystemAction::BtPair { address } => {
                        if let Some(d) = self
                            .sys
                            .bluetooth
                            .devices
                            .iter_mut()
                            .find(|d| d.address == *address || d.name == *address)
                        {
                            d.pairing = true;
                        }
                    }
                    SystemAction::PowerSet(key) => {
                        for m in &mut self.sys.power.modes {
                            m.active = m.key == *key;
                            if m.active {
                                self.sys.power.active_name = m.name.clone();
                                self.sys.power.active_icon = m.icon.clone();
                            }
                        }
                    }
                    SystemAction::MediaTogglePlaying => {
                        self.sys.media.playing = !self.sys.media.playing;
                    }
                    _ => {}
                }
                self.pending_requests
                    .push(AsyncRequest::SystemAction { wifi_epoch: self.wifi_epoch, action, snapshot });
                if keep_open {
                    let keep_key = self.items.get(self.selected).map(|i| i.key.clone());
                    self.rebuild_items();
                    if let Some(key) = keep_key
                        && !key.is_empty()
                        && let Some(pos) = self.items.iter().position(|i| i.key == key)
                    {
                        self.selected = pos;
                    }
                } else {
                    self.close();
                }
            }
            ItemAction::SetTheme(id) => {
                let _ = Command::new(&self.cfg.theme_switch_bin)
                    .args([&id, "--quiet"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                self.theme = Theme::preset(&id);
                self.close();
            }
            ItemAction::CopyValue(v) => {
                self.wl_copy(&v);
                self.close();
            }
            ItemAction::ClipEntry { line } => {
                if shift {
                    let _ = Command::new("sh")
                        .args([
                            "-c",
                            r#"printf "%s" "$1" | "$2" delete"#,
                            "sh",
                            &line,
                            &self.cfg.cliphist_bin,
                        ])
                        .spawn();
                    self.marked_clips.retain(|id| id != &item.clip_id);
                    self.clip_entries.retain(|l| l != &line);
                    self.rebuild_items();
                } else {
                    let _ = Command::new("sh")
                        .args([
                            "-c",
                            r#"printf "%s" "$1" | "$2" decode | "$3""#,
                            "sh",
                            &line,
                            &self.cfg.cliphist_bin,
                            &self.cfg.wl_copy_bin,
                        ])
                        .spawn();
                    self.close();
                }
            }
            ItemAction::OpenFile {
                path,
                is_dir,
                is_text,
                ..
            } => {
                if is_dir {
                    if !self.qs.privacy {
                        self.recent_dirs.retain(|p| p != &path);
                        self.recent_dirs.insert(0, path.clone());
                        self.recent_dirs.truncate(8);
                    }
                    if shift {
                        self.niri.spawn(&["xdg-open".into(), path]);
                    } else {
                        self.niri.spawn(&[
                            self.cfg.terminal_bin.clone(),
                            format!("--working-directory={path}"),
                        ]);
                    }
                } else if is_text {
                    if shift {
                        self.niri.spawn(&["xdg-open".into(), path]);
                    } else {
                        self.niri.spawn(&[
                            self.cfg.terminal_bin.clone(),
                            "-e".into(),
                            self.cfg.editor_bin.clone(),
                            path,
                        ]);
                    }
                } else if shift {
                    let parent = std::path::Path::new(&path)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or(path);
                    self.niri.spawn(&[
                        self.cfg.terminal_bin.clone(),
                        format!("--working-directory={parent}"),
                    ]);
                } else {
                    self.niri.spawn(&["xdg-open".into(), path]);
                }
                self.close();
            }
            ItemAction::RunShell(cmd) => {
                if cmd.is_empty() {
                    return;
                }
                if shift {
                    self.niri.spawn(&["sh".into(), "-c".into(), cmd]);
                } else {
                    let shell_cmd = format!(r#"{cmd}; exec "${{SHELL:-sh}}""#);
                    self.niri.spawn(&[
                        self.cfg.terminal_bin.clone(),
                        "-e".into(),
                        "sh".into(),
                        "-c".into(),
                        shell_cmd,
                    ]);
                }
                self.close();
            }
            ItemAction::AppendNote(note) => {
                if !note.is_empty() {
                    if let Some(parent) = self.cfg.notes_file.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Ok(mut f) = OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&self.cfg.notes_file)
                    {
                        let _ = writeln!(f, "- {note}");
                    }
                }
                self.close();
            }
            ItemAction::OpenProject(entry) => {
                let niri = self.niri.snapshot();
                if !shift
                    && let Some(wid) = entry.window_id
                    && niri.windows.contains_key(&wid)
                {
                    self.niri.focus_window(wid);
                    self.close();
                    return;
                }
                if !shift
                    && let Some(ws) = niri
                        .workspaces
                        .iter()
                        .find(|w| w.name.as_deref() == Some("code"))
                {
                    self.niri.focus_workspace(ws.id);
                }
                let mut cmd = vec![
                    self.cfg.terminal_bin.clone(),
                    "--gtk-single-instance=false".into(),
                    "-e".into(),
                    "tmux".into(),
                ];
                if entry.is_session {
                    cmd.extend(["attach-session".into(), "-t".into(), format!("={}", entry.name)]);
                } else {
                    cmd.extend([
                        "new-session".into(),
                        "-As".into(),
                        entry.session_name,
                        "-c".into(),
                        entry.path,
                    ]);
                }
                self.niri.spawn(&cmd);
                self.close();
            }
            ItemAction::SshConnect { host, copy_value } => {
                if shift {
                    self.wl_copy(&copy_value);
                } else {
                    self.niri.spawn(&[
                        self.cfg.terminal_bin.clone(),
                        "-e".into(),
                        "ssh".into(),
                        host,
                    ]);
                }
                self.close();
            }
            ItemAction::ExecDetached(cmd) => {
                if !cmd.is_empty() {
                    let _ = Command::new(&cmd[0])
                        .args(&cmd[1..])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }
                self.close();
            }
            ItemAction::WifiConnect { name, needs_psk } => {
                if self.connecting_wifi.is_some() {
                    return;
                }
                if needs_psk {
                    self.pending_network = Some(name);
                    self.reset_password();
                    self.rebuild_items();
                } else {
                    self.connect_wifi(name, None);
                }
            }
            ItemAction::NoticeOp { notice, op } => {
                self.perform_notice(&notice, op);
            }
            ItemAction::AdjustLevel { kind, value, .. } => match kind {
                LevelKind::Brightness => {
                    let delta = if shift { -5 } else { 5 };
                    self.set_level(LevelKind::Brightness, value as i32 + delta, true);
                }
                LevelKind::Volume => {
                    self.toggle_mute(false, true);
                }
            },
            ItemAction::SetLevel { kind, value } => {
                self.set_level(kind, value as i32, shift);
            }
            ItemAction::AudioToggleMute => {
                self.toggle_mute(false, true);
            }
            ItemAction::AudioToggleMicMute => {
                self.toggle_mute(true, false);
            }
            ItemAction::AudioSelectOutput { id } => {
                for out in &mut self.levels.audio_outputs {
                    out.active = out.id == id;
                    if out.active {
                        self.levels.audio_device_name = out.label.clone();
                    }
                }
                self.pending_requests
                    .push(AsyncRequest::SelectAudioOutput { id });
                self.close();
            }
            ItemAction::DisplaySetRefresh { rate } => {
                self.display.choice = rate;
                self.pending_requests.push(AsyncRequest::SetDisplayRefresh {
                    info: self.display.clone(),
                    rate,
                });
                self.close();
            }
        }
    }

    pub(crate) fn perform_notice(&mut self, notice: &QsNotice, op: NoticeOp) {
        if self.qs.privacy {
            return;
        }
        if self.action_notice.take().is_some() {
            self.selected = self.notice_index;
        }
        match op {
            NoticeOp::Copy => {
                let text = if notice.body.is_empty() {
                    notice.summary.clone()
                } else if notice.summary.is_empty() {
                    notice.body.clone()
                } else {
                    format!("{}\n{}", notice.summary, notice.body)
                };
                self.wl_copy(&text);
                self.close();
            }
            NoticeOp::Dismiss => {
                let id_s = notice.id.to_string();
                let _ = qs_ipc::call_qs(&self.cfg.qs_sock, "notifications", "dismiss", &[&id_s]);
                let inbox = &mut self.qs.notifications;
                if let Some(index) = inbox.items.iter().position(|n| n.id == notice.id) {
                    if inbox.items.remove(index).unread {
                        inbox.unread_count = inbox.unread_count.saturating_sub(1);
                    }
                    inbox.count = inbox.count.saturating_sub(1);
                }
                self.rebuild_items();
            }
            NoticeOp::Invoke(act_id) => {
                let id_s = notice.id.to_string();
                let _ = qs_ipc::call_qs(
                    &self.cfg.qs_sock,
                    "notifications",
                    "invoke",
                    &[&id_s, &act_id],
                );
                self.close();
            }
            NoticeOp::Open => {
                let id_s = notice.id.to_string();
                let _ = qs_ipc::call_qs(&self.cfg.qs_sock, "notifications", "open", &[&id_s]);
                self.close();
            }
        }
    }

    fn launch_app(&self, app: &DesktopApp) {
        if !self.qs.privacy { self.apps.bump_usage(&app.id); }
        if app.terminal {
            let mut cmd = vec![self.cfg.terminal_bin.clone(), "-e".into()];
            cmd.extend(app.command.clone());
            self.niri.spawn(&cmd);
        } else {
            self.niri.spawn(&app.command);
        }
    }

    pub(crate) fn wl_copy(&self, text: &str) {
        if let Ok(mut child) = Command::new(&self.cfg.wl_copy_bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
        }
    }
}
