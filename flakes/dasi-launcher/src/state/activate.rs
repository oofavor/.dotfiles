use super::effects::{self, Lane};
use super::{AsyncRequest, ItemAction, ItemKind, LauncherState, NoticeOp};
use crate::apps::DesktopApp;
use crate::levels::{self, LevelKind};
use crate::qs_ipc::QsNotice;
use crate::system::SystemAction;

impl LauncherState {
    pub(crate) fn reveal_file_command(path: &str) -> Vec<String> {
        use std::fmt::Write;
        let mut uri = String::from("file://");
        for byte in path.bytes() {
            if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
                uri.push(byte as char);
            } else {
                write!(uri, "%{byte:02X}").unwrap();
            }
        }
        ["busctl", "--user", "call", "org.freedesktop.FileManager1",
         "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1",
         "ShowItems", "ass", "1", &uri, ""].map(String::from).into()
    }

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
            epoch: self.effects.system_epoch, ticket: None,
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
            self.viewport_y = None;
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
            if !self.effects.busy(Lane::Clipboard) {
                let ticket = self.effects.begin(Lane::Clipboard, "Copy");
                self.pending_requests.push(AsyncRequest::CopyClips(ticket, self.marked_clips.clone()));
            }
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
                true
            }
            ItemAction::SshConnect { copy_value, .. } => {
                self.wl_copy(copy_value);
                true
            }
            ItemAction::Snippet(_) | ItemAction::ClipEntry { .. } => {
                self.activate(self.selected, false);
                true
            }
            ItemAction::OpenFile { path, .. } => {
                self.wl_copy(path);
                true
            }
            ItemAction::OpenProject(entry) => {
                let value = if !entry.path.is_empty() {
                    entry.path.as_str()
                } else {
                    entry.name.as_str()
                };
                self.wl_copy(value);
                true
            }
            ItemAction::RexSession(entry) => {
                self.wl_copy(&entry.label);
                true
            }
            ItemAction::RexCreate {
                host_label,
                endpoint,
                ..
            } => {
                self.wl_copy(endpoint.as_deref().unwrap_or(host_label));
                true
            }
            ItemAction::LaunchApp(app) => {
                let value = app
                    .command
                    .first()
                    .map(String::as_str)
                    .unwrap_or(app.name.as_str());
                self.wl_copy(value);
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
                true
            }
            ItemAction::RunShell(cmd) => {
                if cmd.is_empty() {
                    return false;
                }
                self.wl_copy(cmd);
                true
            }
            ItemAction::AppendNote(note) => {
                if note.is_empty() {
                    return false;
                }
                self.wl_copy(note);
                true
            }
            ItemAction::EnterPrefix(pref) => {
                self.wl_copy(pref);
                true
            }
            ItemAction::SetTheme(_) => {
                let value = if let Some(sw) = item.swatch {
                    format!("#{:02X}{:02X}{:02X}", sw.accent.r, sw.accent.g, sw.accent.b)
                } else {
                    item.name.clone()
                };
                self.wl_copy(&value);
                true
            }
            ItemAction::AdjustLevel { value, .. } | ItemAction::SetLevel { value, .. } => {
                self.wl_copy(&format!("{value}%"));
                true
            }
            _ => false,
        }
    }

    pub fn set_level(&mut self, kind: LevelKind, pct: i32) -> bool {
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
        if changed {
            self.pending_requests.retain(|req| {
                !matches!(req, AsyncRequest::SetLevel { kind: k, .. } if *k == kind)
            });
            let label = if kind == LevelKind::Volume { "Volume change" } else { "Brightness change" };
            let ticket = self.effects.begin_control(kind.into(), label);
            self.pending_requests.push(AsyncRequest::SetLevel { ticket, kind, value: val });

            let keep_key = self.items.get(self.selected).map(|i| i.key.clone());
            self.rebuild_items();
            if let Some(key) = keep_key
                && !key.is_empty()
                && let Some(pos) = self.items.iter().position(|i| i.key == key)
            {
                self.selected = pos;
            }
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
        self.set_level(kind, value as i32 + delta);
        true
    }

    pub fn toggle_mute(&mut self, mic: bool) {
        if self.effects.busy(Lane::Volume) { return; }
        let ticket = self.effects.begin_control(Lane::Volume, if mic { "Microphone change" } else { "Mute change" });
        self.pending_requests.push(AsyncRequest::ToggleMute { ticket, mic });
    }

    pub(super) fn request_system_action(&mut self, action: SystemAction) {
        if self.effects.busy(Lane::System) { return; }
        let snapshot = self.sys.clone();
        if matches!(action, SystemAction::WifiToggle | SystemAction::WifiEnable | SystemAction::WifiDisconnect) {
            self.wifi_epoch = self.wifi_epoch.wrapping_add(1);
            self.connecting_wifi = None;
            self.failed_wifi = None;
        }
        let operation = effects::operation(&action);
        let ticket = match &action {
            SystemAction::PowerSet(_) | SystemAction::WifiToggle | SystemAction::WifiEnable
            | SystemAction::BtToggle | SystemAction::BtEnable | SystemAction::MediaPrevious
            | SystemAction::MediaTogglePlaying | SystemAction::MediaNext => {
                self.effects.begin_control(Lane::System, operation)
            }
            _ => self.effects.begin(Lane::System, operation),
        };
        self.pending_requests.push(AsyncRequest::SystemAction {
            epoch: self.effects.system_epoch, ticket: Some(ticket), wifi_epoch: self.wifi_epoch, action, snapshot,
        });
    }

    pub fn activate(&mut self, idx: usize, shift: bool) {
        if self.pending_network.is_some() {
            self.submit_password();
            return;
        }
        let Some(item) = self.items.get(idx).cloned() else {
            return;
        };
        if item.kind == ItemKind::Hint || self.effects.blocks(&item.action) {
            return;
        }
        // Pointer activation can skip the selection movement that disarms a row.
        if self.selected != idx {
            self.armed.clear();
            self.selected = idx;
        }

        if shift && item.kind == ItemKind::Notice && self.inbox() && self.action_notice.is_none() {
            self.open_notice_actions();
            return;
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
        let selection = if self.dashboard() || (shift && matches!(item.action, ItemAction::SshConnect { .. })) {
            None
        } else {
            self.selection_record(&item)
        };
        let usage = match &item.action {
            ItemAction::LaunchApp(a) if !self.qs.privacy => Some(a.id.clone()),
            ItemAction::FocusWindow { app: Some(a), .. } if shift && !self.qs.privacy => Some(a.id.clone()),
            _ => None,
        };
        let before = self.pending_requests.len();
        self.dispatch_item(item, shift);
        let ticket = self.pending_requests.iter().skip(before).find_map(|request| match request {
            AsyncRequest::Launch(t, ..) | AsyncRequest::FocusWindow(t, _)
            | AsyncRequest::RexCreate { ticket: t, .. } => Some(*t),
            _ => None,
        });
        if let Some(ticket) = ticket {
            self.pending_learning = Some((ticket, selection, usage));
        } else if let Some(record) = selection {
            self.learn_selection(record);
        }
    }

    pub(crate) fn finish_launch(&mut self, ticket: effects::Ticket, ok: bool) {
        if !self.pending_learning.as_ref().is_some_and(|(t, ..)| *t == ticket) { return; }
        let Some((_, selection, usage)) = self.pending_learning.take() else { return };
        if !ok || self.qs.privacy { return; }
        if let Some(id) = usage { self.apps.bump_usage(&id); }
        if let Some(record) = selection { self.learn_selection(record); }
    }

    fn focus_window(&mut self, id: u64) {
        let ticket = self.effects.begin_handoff(Lane::Launch, "Focus window");
        self.pending_requests.push(AsyncRequest::FocusWindow(ticket, id));
    }

    fn dispatch_item(&mut self, item: super::LauncherItem, shift: bool) {
        match item.action {
            ItemAction::None => {}
            ItemAction::EnterPrefix(pref) => {
                self.start(&pref);
            }
            ItemAction::FocusWindow { win_id, app } => {
                if !shift || app.is_none() {
                    self.focus_window(win_id);
                } else if let Some(a) = app {
                    self.launch_app(&a);
                }
            }
            ItemAction::LaunchApp(app) => {
                self.launch_app(&app);
            }
            ItemAction::QsCall { target, func, args } => {
                let ticket = if (target, func) == ("panels", "open") {
                    self.effects.begin_handoff(Lane::Shell, "Open panel")
                } else {
                    self.effects.begin_control(Lane::Shell, "Shell request")
                };
                self.pending_requests.push(AsyncRequest::Shell { ticket, target, func, args });
            }
            ItemAction::System { action } => self.request_system_action(action),
            ItemAction::SetTheme(id) => {
                let ticket = self.effects.begin_control(Lane::Theme, "Theme change");
                self.pending_requests.push(AsyncRequest::Theme(ticket, id));
            }
            ItemAction::Snippet(name) => {
                if !self.qs.privacy && let Some(template) = self.prefs.snippets.get(&name) {
                    let ticket = self.effects.begin(Lane::Clipboard, "Copy");
                    self.pending_requests.push(AsyncRequest::CopySnippet(ticket, template.clone()));
                }
            }
            ItemAction::CopyValue(v) => {
                self.wl_copy(&v);
            }
            ItemAction::ClipEntry { .. } => {
                if self.qs.privacy || item.clip_id.is_empty() { return; }
                let ticket = self.effects.begin(Lane::Clipboard, if shift { "Delete" } else { "Copy" });
                self.pending_requests.push(AsyncRequest::ClipAction { ticket, id: item.clip_id, delete: shift });
            }
            ItemAction::OpenFile {
                path,
                is_dir,
                is_text,
                use_viewer,
                ..
            } => {
                if is_dir && !self.qs.privacy {
                    self.recent_dirs.retain(|p| p != &path);
                    self.recent_dirs.insert(0, path.clone());
                    self.recent_dirs.truncate(8);
                }
                if shift && is_text {
                    self.launch(&[
                        self.cfg.terminal_bin.clone(),
                        "-e".into(),
                        self.cfg.editor_bin.clone(),
                        path,
                    ]);
                } else if shift {
                    let dir = if is_dir {
                        &path
                    } else {
                        std::path::Path::new(&path).parent().and_then(|p| p.to_str()).unwrap_or(&path)
                    };
                    self.launch(&[
                        self.cfg.terminal_bin.clone(),
                        format!("--working-directory={dir}"),
                    ]);
                } else if is_dir || use_viewer {
                    self.launch(&["xdg-open".into(), path]);
                } else {
                    self.launch(&Self::reveal_file_command(&path));
                }
            }
            ItemAction::RunShell(cmd) => {
                if cmd.is_empty() {
                    return;
                }
                if shift {
                    self.launch_background(vec!["sh".into(), "-c".into(), cmd]);
                } else {
                    let shell_cmd = format!(r#"{cmd}; exec "${{SHELL:-sh}}""#);
                    self.launch(&[
                        self.cfg.terminal_bin.clone(),
                        "-e".into(),
                        "sh".into(),
                        "-c".into(),
                        shell_cmd,
                    ]);
                }
            }
            ItemAction::AppendNote(note) => {
                if !note.is_empty() {
                    let ticket = self.effects.begin(Lane::Note, "Save note");
                    self.pending_requests.push(AsyncRequest::Note(ticket, note));
                }
            }
            ItemAction::OpenProject(entry) => {
                let niri = self.niri.snapshot();
                if !shift
                    && let Some(wid) = entry.window_id
                    && niri.windows.contains_key(&wid)
                {
                    self.focus_window(wid);
                    return;
                }
                if !shift
                    && let Some(ws) = niri
                        .workspaces
                        .iter()
                        .find(|w| w.name.as_deref() == Some("code"))
                {
                    self.pending_requests.push(AsyncRequest::PrepareFocus(crate::niri::Focus::Workspace(ws.id)));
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
                self.launch(&cmd);
            }
            ItemAction::RexStartNew { name } => {
                self.rex_new_name = name;
                self.start("@rex new ");
            }
            ItemAction::RexSession(entry) => {
                if !shift {
                    let niri = self.niri.snapshot();
                    if let Some(w) = niri
                        .windows
                        .values()
                        .find(|w| w.app_id.as_deref() == Some("dev.shuv.rex-rune"))
                    {
                        self.pending_requests.push(AsyncRequest::PrepareFocus(crate::niri::Focus::Window(w.id)));
                    } else if let Some(ws) = niri
                        .workspaces
                        .iter()
                        .find(|w| w.name.as_deref() == Some("code"))
                    {
                        self.pending_requests.push(AsyncRequest::PrepareFocus(crate::niri::Focus::Workspace(ws.id)));
                    }
                }
                let mut cmd = vec![self.cfg.rex_rune_bin.clone()];
                if let Some(ep) = entry.endpoint {
                    cmd.push(crate::sources::rex_deep_link(&ep, &entry.session_id));
                } else {
                    cmd.extend(["--session".into(), entry.session_id]);
                }
                self.launch(&cmd);
            }
            ItemAction::RexCreate {
                name,
                host_label,
                endpoint,
            } => {
                if self.effects.busy(Lane::Launch) {
                    return;
                }
                if !shift {
                    let niri = self.niri.snapshot();
                    if let Some(w) = niri
                        .windows
                        .values()
                        .find(|w| w.app_id.as_deref() == Some("dev.shuv.rex-rune"))
                    {
                        self.pending_requests.push(AsyncRequest::PrepareFocus(crate::niri::Focus::Window(w.id)));
                    } else if let Some(ws) = niri
                        .workspaces
                        .iter()
                        .find(|w| w.name.as_deref() == Some("code"))
                    {
                        self.pending_requests.push(AsyncRequest::PrepareFocus(crate::niri::Focus::Workspace(ws.id)));
                    }
                }
                let is_local = host_label == "local";
                let ticket = self.effects.begin_handoff(Lane::Launch, "New Rex session");
                self.pending_requests.push(AsyncRequest::RexCreate {
                    ticket,
                    name,
                    host_label,
                    endpoint,
                    is_local,
                });
            }
            ItemAction::SshConnect { host, copy_value } => {
                if shift {
                    self.wl_copy(&copy_value);
                } else {
                    self.launch(&[
                        self.cfg.terminal_bin.clone(),
                        "-e".into(),
                        "ssh".into(),
                        host,
                    ]);
                }
            }
            ItemAction::ExecDetached(cmd) if matches!(item.key.as_str(), "vault:lock" | "vault:sync") => {
                self.launch_background(cmd);
            }
            ItemAction::WebSearch(term) => self.search_web(0, &term),
            ItemAction::ExecDetached(cmd) => self.queue_launch(&cmd, true),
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
                    self.set_level(LevelKind::Brightness, value as i32 + delta);
                }
                LevelKind::Volume => {
                    self.toggle_mute(false);
                }
            },
            ItemAction::SetLevel { kind, value } => {
                self.set_level(kind, value as i32);
            }
            ItemAction::AudioToggleMute => {
                self.toggle_mute(false);
            }
            ItemAction::AudioToggleMicMute => {
                self.toggle_mute(true);
            }
            ItemAction::AudioSelectOutput { id } => {
                let ticket = self.effects.begin_control(Lane::Volume, "Audio output change");
                self.pending_requests.push(AsyncRequest::SelectAudioOutput { ticket, id });
            }
            ItemAction::DisplaySetRefresh { rate } => {
                let ticket = self.effects.begin_control(Lane::Display, "Refresh rate change");
                self.pending_requests.push(AsyncRequest::SetDisplayRefresh {
                    ticket, info: self.display.clone(), rate,
                });
            }
        }
    }

    pub(crate) fn perform_notice(&mut self, notice: &QsNotice, op: NoticeOp) {
        if self.qs.privacy {
            return;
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
            }
            op => {
                if self.effects.busy(Lane::Shell) { return; }
                let mut args = vec![notice.id.to_string()];
                let (func, ticket) = match op {
                    NoticeOp::Open => ("open", self.effects.begin_handoff(Lane::Shell, "Open notification")),
                    NoticeOp::Dismiss => ("dismiss", self.effects.begin(Lane::Shell, "Dismiss notification")),
                    NoticeOp::Invoke(id) => {
                        args.push(id);
                        ("invoke", self.effects.begin(Lane::Shell, "Notification action"))
                    }
                    NoticeOp::Copy => unreachable!(),
                };
                if self.action_notice.is_some() && func != "open" {
                    self.step_back();
                }
                self.pending_requests.push(AsyncRequest::Shell {
                    ticket, target: "notifications", func, args,
                });
            }
        }
    }

    fn launch_app(&mut self, app: &DesktopApp) {
        if app.terminal {
            let mut cmd = vec![self.cfg.terminal_bin.clone(), "-e".into()];
            cmd.extend(app.command.clone());
            self.launch(&cmd);
        } else {
            self.launch(&app.command);
        }
    }

    pub(crate) fn wl_copy(&mut self, text: &str) {
        if self.effects.busy(Lane::Clipboard) { return; }
        let ticket = self.effects.begin(Lane::Clipboard, "Copy");
        self.pending_requests.push(AsyncRequest::CopyText(ticket, text.into()));
    }

    pub(crate) fn search_web(&mut self, index: usize, term: &str) {
        if let Some(engine) = self.prefs.web_engines.get(index) {
            self.queue_launch(&self.web_command(&engine.url, term), true);
        }
    }

    pub(crate) fn launch(&mut self, cmd: &[String]) { self.queue_launch(cmd, false); }

    fn launch_background(&mut self, cmd: Vec<String>) {
        if self.effects.busy(Lane::Launch) { return; }
        let ticket = self.effects.begin(Lane::Launch, "Background launch");
        self.pending_requests.push(AsyncRequest::Launch(ticket, cmd, true));
    }

    fn queue_launch(&mut self, cmd: &[String], detached: bool) {
        if self.effects.busy(Lane::Launch) { return; }
        let ticket = self.effects.begin_handoff(Lane::Launch, "Launch request");
        self.pending_requests.push(AsyncRequest::Launch(ticket, cmd.to_vec(), detached));
    }
}
