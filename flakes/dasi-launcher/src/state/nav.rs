use super::{AsyncRequest, LauncherState, Mode, NavEntry, match_action, match_section};
use crate::math;
use crate::system::{SystemAction, SystemState};
use std::time::{Duration, Instant};

// Keep surviving rows in place and append newcomers in provider order.
fn keep_order<T>(old: &[T], fresh: &mut [T], key: fn(&T) -> &str) {
    let positions: std::collections::HashMap<_, _> = old.iter().map(key).enumerate()
        .map(|(index, id)| (id, index)).collect();
    fresh.sort_by_key(|row| positions.get(key(row)).copied().unwrap_or(usize::MAX));
}

impl LauncherState {
    pub fn open_with(&mut self, prefix: &str) {
        self.effects.interact();
        self.theme.reload_if_changed(&self.cfg.theme_file);
        if self.open && prefix == self.current_prefix_sig() {
            return;
        }
        let was_open = self.open;
        self.show_help = false;
        if !was_open {
            // Layer-shell keyboard focus can make Niri report no focused window.
            self.home_focus = self.niri.snapshot().focused_window_id;
            self.nav_history.clear();
            self.preview_modes.clear();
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
        self.directory_epoch = self.directory_epoch.wrapping_add(1);
        self.file_previews.clear();
        self.preview_epoch = self.preview_epoch.wrapping_add(1);
        self.file_query = None;
        self.file_epoch = self.file_epoch.wrapping_add(1);
        self.loading_files = false;
        if self.file_worker { self.file_entries.clear(); }
        self.items.clear();
        self.clip_epoch = self.clip_epoch.wrapping_add(1);
        self.leave_inbox();
        self.undo_hidden = None;
        self.failed_wifi = None;
        // NetworkManager keeps working after close. Keep the single-flight guard,
        // but don't surface an old session's failure on the next open.
        self.report_wifi_failure = false;
        self.show_help = false;
        self.preview_modes.clear();
        self.preview_path.clear();
        self.preview_line = 0;
        self.nav_history.clear();
        self.panel = None;
        self.set_scan_states(false, false);
        self.open = false;
        self.home_focus = None;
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
        self.hovered_actions = false;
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
        self.keep_search_preview = false;
        self.explicit_selection = false;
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
            self.keep_search_preview = false;
            self.preview_path = prev.preview_path;
            self.preview_line = prev.preview_line;
            // Reuse the ranked batch when returning from Show more files.
            if self.mode() == Mode::Files && prev.prefix_sig.is_empty() && prev.input.trim() == self.arg() {
                self.active_prefix.clear();
                self.panel = None;
                self.hovered_row = None;
            } else {
                self.start_inner(&prev.prefix_sig, false);
            }
            self.input = prev.input;
            self.cursor = prev.cursor;
            self.update_calc();
            self.rebuild_items();
            self.selected = prev.destination.and_then(|id| self.items.iter().position(|row| row.key == id))
                .unwrap_or_else(|| prev.selected.min(self.items.len().saturating_sub(1)));
            self.scroll_offset = prev.scroll_offset.min(self.selected);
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
        } else if self.mode() == Mode::Files && self.nav_history.last().is_some_and(|p| {
            p.prefix_sig.is_empty() && p.input.trim() == self.arg() && !self.arg().is_empty()
        }) {
            self.jump_back();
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
        self.keep_search_preview = false;
        let prev_sec = self.locked_section.clone();
        let prev_act = self.locked_action.clone();
        self.lock_tokens();
        let changed_scope = self.locked_section != prev_sec || self.locked_action != prev_act;
        if changed_scope { self.trigger_probes(); }
        self.armed.clear();
        // Follow a deliberate choice, not the incidental first match of a shorter query.
        let choice = self.items.get(self.selected)
            .filter(|_| self.explicit_selection && !changed_scope && !self.input.is_empty())
            .map(|row| (row.action.clone(), row.key.clone(), row.name.clone(), row.clip_id.clone()));
        self.update_calc();
        self.rebuild_items();
        if let Some((action, key, name, clip_id)) = choice
            && let Some(index) = self.items.iter().position(|row| row.action == action
                && row.key == key && row.name == name && row.clip_id == clip_id)
        {
            self.selected = index;
        } else {
            self.explicit_selection = false;
            self.selected = 0;
            self.scroll_offset = 0;
            self.viewport_y = None;
        }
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

    pub(crate) fn trigger_probes(&mut self) {
        self.directory_epoch = self.directory_epoch.wrapping_add(1);
        self.loading_ssh = false;
        self.loading_tmux = false;
        if self.dashboard() {
            self.set_scan_states(false, false);
            return;
        }
        self.reconcile_scan();

        if self.mode() == Mode::Clip {
            self.request_clips();
        } else if self.mode() == Mode::Controls && self.locked_section == "tmux" {
            if self.tmux_entries.is_empty() {
                self.loading_tmux = true;
            }
            self.pending_requests.push(AsyncRequest::Tmux(self.directory_epoch));
        } else if self.mode() == Mode::Controls && self.locked_section == "rex" {
            if self.rex_entries.is_empty() {
                self.loading_rex = true;
            }
            self.pending_requests.push(AsyncRequest::RexLocal);
            if !self.qs.privacy && !self.rex_hosts.is_empty() {
                self.pending_requests.push(AsyncRequest::RexRemote(self.rex_hosts.clone()));
            }
        } else if self.mode() == Mode::Search {
            if self.tmux_entries.is_empty() {
                self.loading_tmux = true;
            }
            self.pending_requests.push(AsyncRequest::Tmux(self.directory_epoch));
            self.pending_requests.push(AsyncRequest::RexLocal);
            if !self.qs.privacy && self.prefs.needs_ssh() {
                self.pending_requests.push(AsyncRequest::Ssh(self.directory_epoch));
            }
        } else if self.mode() == Mode::Controls && self.locked_section == "ssh" {
            if self.qs.privacy { return; }
            self.loading_ssh = true;
            self.pending_requests.push(AsyncRequest::Ssh(self.directory_epoch));
        } else if self.mode() == Mode::Controls {
            self.pending_requests.push(AsyncRequest::QsState);
            self.pending_requests.push(AsyncRequest::SystemState { epoch: self.effects.system_epoch, wifi_epoch: self.wifi_epoch });
        }
    }

    fn scan_target(&self) -> (bool, bool) {
        let allowed = self.open && !self.qs.privacy && self.mode() == Mode::Controls;
        let wifi = allowed && self.locked_section == "wifi" && self.locked_action == "connect" && self.sys.wifi.enabled;
        let bt = allowed && self.locked_section == "bluetooth" && self.locked_action == "pair" && self.sys.bluetooth.enabled;
        (wifi, bt)
    }

    pub(crate) fn reconcile_scan(&mut self) {
        let (wifi, bt) = self.scan_target();
        self.set_scan_states(wifi, bt);
    }

    pub(super) fn can_rescan(&self) -> bool {
        let (wifi, bt) = self.scan_target();
        !self.scanning_wifi && !self.discovering_bt && self.armed.is_empty()
            && self.pending_network.is_none() && !self.effects.busy(super::effects::Lane::System)
            && (bt || (wifi && self.connecting_wifi.is_none()))
    }

    pub(crate) fn rescan(&mut self) {
        if !self.open || self.qs.privacy || self.pending_network.is_some() || !self.armed.is_empty() { return; }
        if self.mode() == Mode::Files && self.file_worker && !self.loading_files {
            if let Some(query) = self.file_query.clone() {
                self.file_epoch = self.file_epoch.wrapping_add(1);
                self.loading_files = true;
                self.file_warning = None;
                self.file_previews.clear();
                self.preview_epoch = self.preview_epoch.wrapping_add(1);
                self.pending_requests.push(AsyncRequest::Files {
                    epoch: self.file_epoch, query, recent: self.recent_dirs.clone(), refresh: true,
                });
            }
            return;
        }
        if self.mode() == Mode::Controls && matches!(self.locked_section.as_str(), "ssh" | "tmux") {
            if !self.loading_ssh && !self.loading_tmux { self.trigger_probes(); }
            return;
        }
        if !self.can_rescan() { return; }
        let (wifi, bt) = self.scan_target();
        if self.background_scan {
            // F5 adopts the active request instead of restarting discovery.
            self.background_scan = false;
            self.scanning_wifi = wifi;
            self.discovering_bt = bt;
            self.scan_failed = false;
        } else {
            self.queue_scan(wifi, bt, false, Instant::now());
        }
    }

    pub(crate) fn tick_scan(&mut self, now: Instant) -> bool {
        if self.next_scan.is_none_or(|due| now < due) || self.background_scan || !self.can_rescan() {
            return false;
        }
        let (wifi, bt) = self.scan_target();
        self.queue_scan(wifi, bt, true, now);
        true
    }

    // Intent survives completion so routine probe replies cannot restart discovery.
    fn set_scan_states(&mut self, wifi: bool, bt: bool) {
        if self.scan_intent == (wifi, bt) { return; }
        self.queue_scan(wifi, bt, false, Instant::now());
    }

    fn queue_scan(&mut self, wifi: bool, bt: bool, background: bool, now: Instant) {
        self.scan_intent = (wifi, bt);
        self.background_scan = background;
        self.scanning_wifi = wifi && !background;
        self.discovering_bt = bt && !background;
        if !background { self.scan_failed = false; }
        self.next_scan = wifi.then(|| now + Duration::from_secs(15));
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let action = if wifi { Some(SystemAction::WifiScan(true)) }
            else if bt { Some(SystemAction::BtDiscover(true)) } else { None };
        self.pending_requests.push(AsyncRequest::Scan {
            generation: self.scan_generation, action,
            snapshot: self.sys.clone(), wifi_epoch: self.wifi_epoch,
        });
    }

    pub(crate) fn preserve_picker_order(&self, sys: &mut SystemState) {
        if self.scan_intent.0 {
            keep_order(&self.sys.wifi.networks, &mut sys.wifi.networks, |n| &n.name);
        } else if self.scan_intent.1 {
            keep_order(&self.sys.bluetooth.devices, &mut sys.bluetooth.devices, |d| &d.address);
        }
    }

    pub(crate) fn finish_scan(&mut self, generation: u64, wifi_epoch: u64, result: Option<SystemState>) -> bool {
        if self.scan_generation != generation || !(self.scanning_wifi || self.discovering_bt || self.background_scan) {
            return false;
        }
        let (wifi, bt) = self.scan_intent;
        let background = std::mem::take(&mut self.background_scan);
        self.scanning_wifi = false;
        self.discovering_bt = false;
        // Each BlueZ session lasts five seconds. Renew on the next daemon tick,
        // but back off if the adapter refuses discovery.
        if bt {
            self.next_scan = Some(Instant::now() + if result.is_some() { Duration::ZERO } else { Duration::from_secs(5) });
        }
        let Some(mut sys) = result else {
            if !background { self.scan_failed = true; }
            return !background;
        };
        let mut changed = !background || self.scan_failed;
        self.scan_failed = false;
        self.preserve_picker_order(&mut sys);
        if wifi && self.wifi_epoch == wifi_epoch && self.connecting_wifi.is_none() {
            changed |= self.sys.wifi != sys.wifi;
            self.sys.wifi = sys.wifi;
        } else if bt && !self.effects.busy(super::effects::Lane::System) {
            changed |= self.sys.bluetooth != sys.bluetooth;
            self.sys.bluetooth = sys.bluetooth;
        }
        changed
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

    fn begin_selection_move(&mut self) {
        self.armed.clear();
        self.explicit_selection = true;
        // Once a file has opened the split, don't resize on every arrow key.
        if self.mode() == Mode::Search && self.visible_file_path().is_some() {
            self.keep_search_preview = true;
        }
    }

    pub fn move_selection(&mut self, delta: isize, max_visible: usize) {
        if self.screen_policy().stop_at_edges {
            self.page_selection(delta, max_visible);
            return;
        }
        if self.items.is_empty() {
            return;
        }
        self.begin_selection_move();
        let len = self.items.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(len)) as usize;
        self.ensure_selected_visible(max_visible);
    }

    pub fn page_selection(&mut self, delta: isize, max_visible: usize) {
        if self.items.is_empty() {
            return;
        }
        self.begin_selection_move();
        let next = (self.selected as isize + delta).clamp(0, self.items.len() as isize - 1);
        self.selected = next as usize;
        self.ensure_selected_visible(max_visible);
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
            self.begin_selection_move();
            self.selected = selected;
        }
        self.hovered_row = None;
    }
}
