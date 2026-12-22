use super::{AsyncRequest, LauncherState, Mode, NavEntry, match_action, match_section};
use crate::math;
use crate::system::SystemAction;

impl LauncherState {
    pub fn open_with(&mut self, prefix: &str) {
        self.effects.interact();
        self.theme.reload_if_changed(&self.cfg.theme_file);
        if self.open && prefix == self.current_prefix_sig() {
            self.close();
            return;
        }
        let was_open = self.open;
        self.show_help = false;
        if !was_open {
            self.nav_history.clear();
            self.preview_override = None;
            self.pending_requests.push(AsyncRequest::RefreshApps);
        }
        self.open = true;
        self.pending_requests.push(AsyncRequest::QsState);
        self.pending_requests.push(AsyncRequest::SystemState { epoch: self.effects.system_epoch, wifi_epoch: self.wifi_epoch });
        self.pending_requests.push(AsyncRequest::SystemLevels);
        self.pending_requests.push(AsyncRequest::DisplayInfo {
            prev_choice: self.display.choice,
        });
        // An explicit switch to Home isn't a search launched from Dashboard.
        if was_open && self.dashboard() && prefix.is_empty() {
            self.nav_history.clear();
            self.start_inner(prefix, false);
        } else {
            self.start_inner(prefix, was_open);
        }
    }

    pub fn toggle(&mut self, prefix: &str) {
        if self.open && ((prefix.is_empty() && !self.dashboard()) || prefix == self.current_prefix_sig()) {
            self.close();
        } else {
            self.open_with(prefix);
        }
    }

    // Acknowledge only IDs from the visible snapshot. New arrivals stay unread.
    pub(super) fn leave_inbox(&mut self) {
        if !self.inbox() || self.qs.privacy { return; }
        let ids: Vec<_> = self.qs.notifications.items.iter().filter(|n| n.unread)
            .map(|n| n.id.to_string()).collect();
        if !ids.is_empty() {
            self.pending_requests.push(AsyncRequest::ReadNotices(ids.join(",")));
            self.pending_requests.push(AsyncRequest::QsState);
        }
    }

    pub fn close(&mut self) {
        self.effects.end_session();
        self.items.clear();
        self.clip_epoch = self.clip_epoch.wrapping_add(1);
        self.leave_inbox();
        self.undo_hidden = None;
        self.failed_wifi = None;
        // NetworkManager keeps working after close. Keep the single-flight guard,
        // but don't surface an old session's failure on the next open.
        self.report_wifi_failure = false;
        self.show_help = false;
        self.preview_override = None;
        self.preview_path.clear();
        self.preview_line = 0;
        self.nav_history.clear();
        self.panel = None;
        self.set_scan_states(false, false);
        self.open = false;
        self.armed.clear();
        self.pending_network = None;
        self.reset_password();
        self.action_notice = None;
        self.active_prefix.clear();
        self.locked_section.clear();
        self.locked_action.clear();
        self.input.clear();
        self.cursor = 0;
        self.hovered_row = None;
        self.hovered_back = false;
        self.hovered_clear = false;
        self.hovered_eye = false;
        self.marked_clips.clear();
        self.clip_entries.clear();
        self.clip_preview = None;
        self.clip_thumbs.clear();
        self.clip_thumb_requested.clear();
    }

    pub fn start(&mut self, pref: &str) {
        self.start_inner(pref, true);
    }

    pub(super) fn start_inner(&mut self, pref: &str, record_history: bool) {
        // Older launcher bindings may still request the former command list.
        let pref = if pref == "actions" { "@" } else { pref };
        self.leave_inbox();
        self.marked_clips.clear();
        let prev_entry = if record_history && self.open {
            Some(NavEntry {
                prefix_sig: self.current_prefix_sig(),
                input: self.input.clone(),
                cursor: self.cursor,
                destination: self.items.get(self.selected).and_then(|row| row.destination()).map(|c| c.id),
                selected: self.selected,
                scroll_offset: self.scroll_offset,
                preview_override: self.preview_override,
                preview_line: self.preview_line,
                preview_path: self.preview_path.clone(),
            })
        } else {
            None
        };
        self.show_help = false;
        self.panel = None;
        // Ctrl+H, Backspace and breadcrumb clicks all return through here.
        let return_key = if pref == "@" {
            super::section(&self.locked_section).map_or_else(String::new, |c| c.id.to_owned())
        } else if !self.locked_action.is_empty() && pref == self.parent_controls_query() {
            self.locked_action.clone()
        } else {
            String::new()
        };
        self.hovered_row = None;
        self.action_notice = None;
        self.pending_network = None;
        self.reset_password();
        self.armed.clear();

        let prefix = if matches!(pref, "windows" | "dashboard") {
            pref
        } else if let Some(first) = pref.chars().next()
            && matches!(first, '=' | '>' | '+' | ':' | ';' | '@' | '?')
        {
            &pref[..first.len_utf8()]
        } else {
            ""
        };

        self.locked_section.clear();
        self.locked_action.clear();
        self.active_prefix = prefix.to_string();
        self.input = pref[prefix.len()..].to_string();
        self.cursor = self.input.len();
        self.lock_tokens();
        if self.locked_section != "rex" || self.locked_action != "new" {
            self.rex_new_name.clear();
        }
        let next_sig = self.current_prefix_sig();
        if let Some(prev) = prev_entry
            && prev.prefix_sig != next_sig
            && self.nav_history.last() != Some(&prev)
        {
            if self.nav_history.len() >= 32 {
                self.nav_history.remove(0);
            }
            self.nav_history.push(prev);
        }
        self.selected = 0;
        self.scroll_offset = 0;
        self.viewport_y = None;
        self.trigger_probes();
        self.update_calc();
        self.rebuild_items();
        if !return_key.is_empty()
            && let Some(index) = self.items.iter().position(|item| item.key == return_key)
        {
            self.selected = index;
        }
    }

    pub fn jump_back(&mut self) -> bool {
        if self.show_help {
            self.show_help = false;
            return true;
        }
        if self.panel.is_some() {
            self.panel_back();
            return true;
        }
        if let Some(prev) = self.nav_history.pop() {
            self.preview_override = prev.preview_override;
            self.preview_path = prev.preview_path;
            self.preview_line = prev.preview_line;
            self.start_inner(&prev.prefix_sig, false);
            self.input = prev.input;
            self.cursor = prev.cursor;
            self.update_calc();
            self.rebuild_items();
            self.selected = prev.destination.and_then(|id| self.items.iter().position(|row| row.key == id))
                .unwrap_or_else(|| prev.selected.min(self.items.len().saturating_sub(1)));
            self.scroll_offset = prev.scroll_offset.min(self.selected);
            self.queue_selected_file_preview();
            return true;
        }
        if self.can_step_back() {
            self.step_back();
            return true;
        }
        false
    }

    pub fn step_back(&mut self) {
        if !self.armed.is_empty() {
            self.armed.clear();
        } else if let Some(ssid) = self.pending_network.take() {
            self.reset_password();
            self.rebuild_items();
            self.selected = self.items.iter().position(|row| row.name == ssid).unwrap_or(0);
        } else if self.inbox() && let Some(previous) = self.action_notice.take() {
            self.rebuild_items();
            self.selected = self.items.iter().position(|row| {
                matches!(&row.action, super::ItemAction::NoticeOp { notice, .. } if notice.id == previous.id)
            }).unwrap_or_else(|| self.notice_index.min(self.items.len().saturating_sub(1)));
        } else if self.nav_history.last().is_some_and(|p| p.prefix_sig == "dashboard") && self.locked_action.is_empty() {
            self.jump_back();
        } else if self.dashboard() && !self.nav_history.is_empty() {
            self.jump_back();
        } else if self.mode() == Mode::Controls {
            // Return to the query that opened a control, even if learning moved
            // its row on Home. Direct @ paths still return to their parent.
            if self.locked_action.is_empty()
                && let Some(section) = super::section(&self.locked_section)
                && self.nav_history.last().is_some_and(|prev| {
                    prev.destination == Some(section.id) && !prev.input.starts_with('@')
                })
            {
                self.jump_back();
            } else {
                let parent = self.parent_controls_query();
                if self.nav_history.last().is_some_and(|prev| prev.prefix_sig == parent) {
                    self.jump_back();
                } else {
                    self.start_inner(&parent, false);
                }
            }
        } else if !self.active_prefix.is_empty() {
            self.start("");
        } else {
            self.close();
        }
    }

    pub(crate) fn reset_password(&mut self) {
        self.password.clear();
        self.password_cursor = 0;
        self.show_password = false;
        self.wifi_error = false;
    }

    pub(crate) fn editor(&mut self) -> (&mut String, &mut usize) {
        if self.pending_network.is_some() {
            (&mut self.password, &mut self.password_cursor)
        } else {
            (&mut self.input, &mut self.cursor)
        }
    }

    pub(crate) fn delete_text(&mut self, previous_word: bool) {
        if self.action_notice.is_some() { return; }
        let (text, cursor) = self.editor();
        if previous_word {
            let end = *cursor;
            let prefix = text[..end].trim_end();
            *cursor = prefix.trim_end_matches(|c: char| !c.is_whitespace()).len();
            if end == *cursor { return; }
            text.drain(*cursor..end);
        } else if *cursor < text.len() {
            text.remove(*cursor);
        } else { return; }
        if self.pending_network.is_none() { self.on_input_edited(); }
    }

    pub fn insert_text(&mut self, text: &str) {
        if self.pending_network.is_some() {
            self.password.insert_str(self.password_cursor, text);
            self.password_cursor += text.len();
            self.wifi_error = false;
            return;
        }
        if self.action_notice.is_some() {
            return;
        }
        if text == "#" && self.input.is_empty() && (self.active_prefix.is_empty() || self.dashboard()) {
            if !self.dashboard() {
                self.start("dashboard");
            }
            return;
        }
        if self.dashboard() {
            // Enter a prefixed mode directly so Back has no phantom search to visit.
            if text.starts_with(['=', '>', '+', ':', ';', '@', '?']) {
                self.start(text);
                return;
            }
            self.start("");
        }
        self.armed.clear();
        self.input.insert_str(self.cursor, text);
        self.cursor += text.len();
        self.on_input_edited();
    }

    pub fn backspace(&mut self) {
        if self.pending_network.is_some() {
            let end = self.password_cursor;
            if let Some((start, _)) = self.password[..end].char_indices().next_back() {
                self.password.drain(start..end);
                self.password_cursor = start;
            }
            return;
        }
        if self.action_notice.is_some() {
            self.step_back();
            return;
        }
        if self.dashboard() {
            if !self.nav_history.is_empty() {
                self.jump_back();
            }
            return;
        }
        if self.input.is_empty() && !self.active_prefix.is_empty() {
            self.step_back();
            return;
        }
        if self.cursor > 0 {
            let prev = self.input[..self.cursor]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.input.drain(prev..self.cursor);
            self.cursor = prev;
            self.armed.clear();
            self.on_input_edited();
        }
    }

    pub fn clear_input(&mut self) {
        if self.pending_network.is_some() {
            self.reset_password();
            return;
        }
        if !self.input.is_empty() {
            self.input.clear();
            self.cursor = 0;
            self.armed.clear();
            self.on_input_edited();
        } else if !self.active_prefix.is_empty() {
            self.start("");
        }
    }

    pub(crate) fn on_input_edited(&mut self) {
        // Dashboard is the empty state only for a search that began there.
        if self.active_prefix.is_empty() && self.input.is_empty()
            && self.nav_history.last().is_some_and(|p| p.prefix_sig == "dashboard")
        {
            self.jump_back();
            return;
        }
        if self.active_prefix.is_empty()
            && let Some(first) = self.input.chars().next()
            && matches!(first, '=' | '>' | '+' | ':' | ';' | '@' | '?')
        {
            // The prefix belongs to the new mode, not the Search history entry.
            let full = std::mem::take(&mut self.input);
            self.cursor = 0;
            self.start(&full);
            return;
        }
        let prev_sec = self.locked_section.clone();
        let prev_act = self.locked_action.clone();
        self.lock_tokens();
        if self.locked_section != prev_sec || self.locked_action != prev_act {
            self.trigger_probes();
        }
        self.selected = 0;
        self.scroll_offset = 0;
        self.viewport_y = None;
        self.update_calc();
        self.rebuild_items();
    }

    pub(super) fn lock_tokens(&mut self) {
        if self.mode() != Mode::Controls {
            return;
        }
        let mut rest = self.input.trim_start().to_string();
        let mut section = self.locked_section.clone();
        let mut action = self.locked_action.clone();

        if section.is_empty()
            && let Some(ws_idx) = rest.find(char::is_whitespace)
        {
            let tok = &rest[..ws_idx];
            if let Some(matched) = match_section(tok) {
                section = matched.to_string();
                rest = rest[ws_idx..].trim_start().to_string();
            }
        }
        if !section.is_empty()
            && action.is_empty()
            && !matches!(section.as_str(), "theme" | "tmux" | "ssh" | "notifications")
            && let Some(ws_idx) = rest.find(char::is_whitespace)
        {
            let tok = &rest[..ws_idx];
            if let Some(matched) = match_action(&section, tok) {
                action = matched.to_string();
                rest = rest[ws_idx..].trim_start().to_string();
            }
        }

        self.locked_section = section;
        self.locked_action = action;
        if self.input != rest {
            self.input = rest;
            self.cursor = self.input.len();
        }
    }

    pub fn accept_clip(&self, epoch: u64) -> bool {
        self.open && !self.qs.privacy && self.mode() == Mode::Clip && self.clip_epoch == epoch
    }

    pub fn request_clips(&mut self) {
        self.clip_entries.clear();
        self.clip_preview = None;
        self.clip_thumbs.clear();
        self.clip_thumb_requested.clear();
        self.clip_epoch = self.clip_epoch.wrapping_add(1);
        self.loading_clip = !self.qs.privacy;
        if self.loading_clip {
            self.pending_requests.push(AsyncRequest::Cliphist(self.clip_epoch));
        }
    }

    pub(super) fn trigger_probes(&mut self) {
        if self.dashboard() {
            self.set_scan_states(false, false);
            return;
        }
        let want_wifi_scan =
            self.mode() == Mode::Controls && self.locked_section == "wifi" && self.locked_action == "connect" && self.sys.wifi.enabled;
        let want_bt_disc =
            self.mode() == Mode::Controls && self.locked_section == "bluetooth" && self.locked_action == "pair" && self.sys.bluetooth.enabled;
        self.set_scan_states(want_wifi_scan, want_bt_disc);

        if self.mode() == Mode::Clip {
            self.request_clips();
        } else if self.mode() == Mode::Files {
            let stale = self
                .files_loaded_at
                .is_none_or(|t| t.elapsed().as_secs() >= 30);
            if (self.file_entries.is_empty() || stale) && !self.loading_files {
                self.loading_files = true;
                self.pending_requests.push(AsyncRequest::Files);
            }
        } else if self.mode() == Mode::Controls && self.locked_section == "tmux" {
            if self.tmux_entries.is_empty() {
                self.loading_tmux = true;
            }
            self.pending_requests.push(AsyncRequest::Tmux);
        } else if self.mode() == Mode::Controls && self.locked_section == "rex" {
            if self.rex_entries.is_empty() {
                self.loading_rex = true;
            }
            self.pending_requests.push(AsyncRequest::RexLocal);
            if !self.rex_hosts.is_empty() {
                self.pending_requests.push(AsyncRequest::RexRemote(self.rex_hosts.clone()));
            }
        } else if self.mode() == Mode::Search {
            if self.tmux_entries.is_empty() {
                self.loading_tmux = true;
            }
            self.pending_requests.push(AsyncRequest::Tmux);
            self.pending_requests.push(AsyncRequest::RexLocal);
            if !self.qs.privacy && self.prefs.needs_ssh() {
                self.pending_requests.push(AsyncRequest::Ssh);
            }
        } else if self.mode() == Mode::Controls && self.locked_section == "ssh" {
            self.loading_ssh = true;
            self.pending_requests.push(AsyncRequest::Ssh);
        } else if self.mode() == Mode::Controls {
            self.pending_requests.push(AsyncRequest::QsState);
            self.pending_requests.push(AsyncRequest::SystemState { epoch: self.effects.system_epoch, wifi_epoch: self.wifi_epoch });
        }
    }

    pub(super) fn set_scan_states(&mut self, wifi: bool, bt: bool) {
        if self.scanning_wifi != wifi {
            self.scanning_wifi = wifi;
            self.pending_requests.push(AsyncRequest::SystemAction {
                epoch: self.effects.system_epoch, ticket: None,
                wifi_epoch: self.wifi_epoch,
                action: SystemAction::WifiScan(wifi),
                snapshot: self.sys.clone(),
            });
        }
        if self.discovering_bt != bt {
            self.discovering_bt = bt;
            self.pending_requests.push(AsyncRequest::SystemAction {
                epoch: self.effects.system_epoch, ticket: None,
                wifi_epoch: self.wifi_epoch,
                action: SystemAction::BtDiscover(bt),
                snapshot: self.sys.clone(),
            });
        }
    }

    pub(super) fn update_calc(&mut self) {
        if !self.calc_active() || self.arg().is_empty() {
            return;
        }
        let expr = self.arg().to_string();
        if let Some(res) = math::eval_fast(&expr) {
            self.calc_for = expr;
            self.calc_result = res;
        } else if self.calc_for != expr {
            self.pending_requests.push(AsyncRequest::Qalc(expr));
        }
    }

    pub fn apply_qalc_result(&mut self, expr: String, res: Option<String>) {
        if self.arg() == expr {
            self.calc_for = expr;
            self.calc_result = res.unwrap_or_default();
            self.rebuild_items();
        }
    }

    pub fn move_selection(&mut self, delta: isize, max_visible: usize) {
        if self.items.is_empty() {
            return;
        }
        self.armed.clear();
        let len = self.items.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(len)) as usize;
        self.ensure_selected_visible(max_visible);
        self.queue_selected_file_preview();
    }

    pub fn page_selection(&mut self, delta: isize, max_visible: usize) {
        if self.items.is_empty() {
            return;
        }
        self.armed.clear();
        let next = (self.selected as isize + delta).clamp(0, self.items.len() as isize - 1);
        self.selected = next as usize;
        self.ensure_selected_visible(max_visible);
        self.queue_selected_file_preview();
    }

    pub fn ensure_selected_visible(&mut self, max_visible: usize) {
        if max_visible == 0 {
            return;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + max_visible {
            self.scroll_offset = self.selected + 1 - max_visible;
        }
        let max_off = self.items.len().saturating_sub(max_visible);
        self.scroll_offset = self.scroll_offset.min(max_off);
    }

    pub fn follow_viewport(&mut self, first: usize, count: usize) {
        if self.items.is_empty() || count == 0 { return; }
        self.scroll_offset = first;
        let selected = self.selected.clamp(first, first + count - 1);
        if self.selected != selected {
            self.armed.clear();
            self.selected = selected;
            self.queue_selected_file_preview();
        }
        self.hovered_row = None;
    }
}
