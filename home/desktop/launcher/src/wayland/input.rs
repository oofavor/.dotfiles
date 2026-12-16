use super::{DaemonApp, RepeatKey};
use crate::state::Mode;
use calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym, RepeatInfo};
use std::time::Duration;

use crate::state::shortcuts::{Navigation, navigation};

impl DaemonApp {
    pub(super) fn handle_key_action(&mut self, keysym: Keysym, utf8: Option<&str>) {
        if !self.state.open {
            return;
        }
        let ctrl = self.modifiers.ctrl;
        let alt = self.modifiers.alt;
        let shift = self.modifiers.shift;
        if closes_launcher(keysym, ctrl, alt, shift) {
            let is_ctrl_c = ctrl && !alt && !shift && normalize_command_keysym(keysym) == Keysym::c;
            if !is_ctrl_c && keysym == Keysym::Escape {
                // Smart Escape Ladder: dismiss active overlay/confirm/password first;
                // from any top-level or drilled view, Esc closes the launcher immediately.
                if self.state.show_help {
                    self.state.show_help = false;
                    self.mark_content_dirty();
                    self.redraw();
                    return;
                }
                if self.state.panel.is_some() {
                    self.state.panel_back();
                    self.flush_async_requests();
                    self.mark_content_dirty();
                    self.redraw();
                    return;
                }
                if !self.state.armed.is_empty() || self.state.pending_network.is_some() {
                    self.state.step_back();
                    self.flush_async_requests();
                    self.mark_content_dirty();
                    self.redraw();
                    return;
                }
            }
            self.cancel_repeat();
            self.destroy_window();
            self.state.close();
            self.flush_async_requests();
            return;
        }
        let max_rows = self.max_visible_rows();
        self.dragging_level = None;
        self.state.hovered_row = None;
        self.state.effects.interact();
        self.dispatch_key(keysym, utf8, max_rows);
        self.flush_async_requests();
        if !self.state.open {
            self.close_window();
        } else {
            self.mark_content_dirty();
            self.redraw();
        }
    }

    fn dispatch_key(&mut self, keysym: Keysym, utf8: Option<&str>, max_rows: usize) {
        let ctrl = self.modifiers.ctrl;
        let alt = self.modifiers.alt;
        let shift = self.modifiers.shift;
        let cmd_key = normalize_command_keysym(keysym);

        let keysym = if ctrl || alt { cmd_key } else { keysym };
        if ctrl && !alt && matches!(cmd_key, Keysym::slash | Keysym::question) {
            self.state.toggle_help();
            return;
        }
        if self.state.pending_network.is_none() && self.state.panel.is_none() && !self.state.show_help {
            // Direct keyboard mode switching: Alt+1 Search, Alt+2 Commands, Alt+3 Dashboard,
            // plus Ctrl+Tab cycling Search -> Commands -> Dashboard.
            if alt && !ctrl {
                match cmd_key {
                    Keysym::_1 => {
                        self.state.start("");
                        return;
                    }
                    Keysym::_2 => {
                        self.state.start("@");
                        return;
                    }
                    Keysym::_3 => {
                        self.state.start("dashboard");
                        return;
                    }
                    _ => {}
                }
            }
            if ctrl && !alt && matches!(cmd_key, Keysym::Tab | Keysym::ISO_Left_Tab) {
                let next = match (self.state.dashboard(), self.state.controls_root(), shift) {
                    (false, false, false) => "@",
                    (false, true, false) => "dashboard",
                    (true, _, false) => "",
                    (false, false, true) => "dashboard",
                    (true, _, true) => "@",
                    (false, true, true) => "",
                };
                self.state.start(next);
                return;
            }
        }
        let nav = navigation(cmd_key, ctrl, alt, shift);
        if self.state.show_help {
            if matches!(nav, Some(Navigation::Back | Navigation::History)) {
                self.state.show_help = false;
            } else {
                match Navigation::translated(nav, keysym) {
                    Keysym::Up => self.state.scroll_help(-1),
                    Keysym::Down => self.state.scroll_help(1),
                    Keysym::Page_Up | Keysym::Page_Down => {
                        let page = self.window.as_ref().and_then(|w| w.last_layout.as_ref())
                            .map_or(1, |layout| {
                                let (rows, columns) = layout.help_grid();
                                (rows * columns) as isize
                            });
                        self.state.scroll_help(if keysym == Keysym::Page_Up { -page } else { page });
                    }
                    Keysym::Home => self.state.help_offset = 0,
                    Keysym::End => self.state.scroll_help(isize::MAX),
                    Keysym::BackSpace => {
                        if ctrl { self.state.help_query.clear(); } else { self.state.help_query.pop(); }
                        self.state.help_offset = 0;
                    }
                    _ if !ctrl && !alt => {
                        let query = &mut self.state.help_query;
                        let before = query.len();
                        query.extend(utf8.unwrap_or_default().chars().filter(|c| !c.is_control()));
                        if query.len() != before {
                            self.state.help_offset = 0;
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        if nav == Some(Navigation::Back) {
            if self.state.panel.is_some() {
                self.state.panel_back();
            } else {
                self.state.step_back();
            }
            return;
        }
        if nav == Some(Navigation::Actions) {
            self.state.toggle_panel();
            return;
        }
        if nav == Some(Navigation::History) {
            if self.state.pending_network.is_none() {
                self.state.jump_back();
            }
            return;
        }
        if self.state.dashboard() && self.state.panel.is_none() {
            let i = self.state.selected;
            let count = self.state.items.len();
            match keysym {
                _ if nav == Some(Navigation::Next) => self.state.selected = (i + 1) % count,
                _ if nav == Some(Navigation::Previous) => self.state.selected = (i + count - 1) % count,
                _ if nav == Some(Navigation::Open) => self.state.activate(i, false),
                _ if ctrl || alt => {}
                Keysym::Return | Keysym::KP_Enter => self.state.activate(i, false),
                Keysym::space => self.state.dashboard_toggle(),
                Keysym::Tab | Keysym::ISO_Left_Tab => {
                    self.state.selected = (i + if shift { count - 1 } else { 1 }) % count;
                }
                Keysym::Left | Keysym::Right => {
                    let right = keysym == Keysym::Right;
                    if matches!(i, 3 | 4) {
                        let step = if shift { 1 } else { 5 };
                        self.state.dashboard_step(i, if right { step } else { -step });
                    } else {
                        let start = if i < 3 { 0 } else if i < 8 { 5 } else { 8 };
                        self.state.selected = start + (i - start + if right { 1 } else { 2 }) % 3;
                    }
                }
                Keysym::Up => self.state.selected = match i { 0..=2 => i, 3 => 1, 4 => 3, 5..=7 => 4, _ => i - 3 },
                Keysym::Down => self.state.selected = match i { 0..=2 => 3, 3 => 4, 4 => 6, 5..=7 if count > 8 => i+3, _ => i },
                _ => {
                    let text: String = utf8.unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
                    if !text.is_empty() { self.state.insert_text(&text); }
                }
            }
            return;
        }
        if self.state.pending_network.is_none() {
            if alt && !ctrl && cmd_key == Keysym::p && self.state.panel.is_none() {
                if self.state.can_preview() && self.window.as_ref().and_then(|w| w.last_layout.as_ref())
                    .is_some_and(|l| l.sheet_w >= crate::render::MIN_PREVIEW_WIDTH) {
                    self.state.toggle_preview();
                }
                return;
            }
            if ctrl && !alt && cmd_key == Keysym::z && self.state.panel.is_none() {
                self.state.undo_hide();
                return;
            }
            if self.state.mode() == Mode::Search
                && ((ctrl && !alt && cmd_key == Keysym::r)
                    || (alt && !ctrl && cmd_key == Keysym::h))
            {
                self.state.open_search_list(cmd_key == Keysym::r);
                return;
            }
            if ctrl && !alt {
                match cmd_key {
                    Keysym::u | Keysym::d => {
                        let rows = if self.state.panel.is_some() {
                            self.window.as_ref().and_then(|w| w.last_layout.as_ref())
                                .map_or(1, |layout| layout.panel_capacity())
                        } else {
                            max_rows
                        };
                        let half = (rows / 2).max(1) as isize;
                        self.jump(if cmd_key == Keysym::u { -half } else { half }, max_rows);
                        return;
                    }
                    _ => {}
                }
            }
        }
        let keysym = Navigation::translated(nav, keysym);
        if keysym == Keysym::BackSpace && !ctrl && !alt
            && self.state.panel.as_ref().is_some_and(|p| p.query.is_empty() || p.confirming)
        {
            self.state.panel_back();
        } else if let Some(panel) = &mut self.state.panel {
            match keysym {
                Keysym::Return | Keysym::KP_Enter => {
                    if shift && !panel.confirming {
                        panel.select_alternate();
                    }
                    self.state.run_panel_action();
                }
                Keysym::Up | Keysym::ISO_Left_Tab => panel.step(-1),
                Keysym::Down | Keysym::Tab => panel.step(1),
                Keysym::Page_Up | Keysym::Page_Down => {
                    let page = self.window.as_ref().and_then(|w| w.last_layout.as_ref())
                        .map_or(1, |layout| layout.panel_capacity());
                    let next = if keysym == Keysym::Page_Up {
                        panel.selected.saturating_sub(page)
                    } else {
                        (panel.selected + page).min(panel.len().saturating_sub(1))
                    };
                    panel.select(next);
                }
                Keysym::Home => panel.select(0),
                Keysym::End => panel.select(panel.len().saturating_sub(1)),
                Keysym::BackSpace => {
                    if ctrl {
                        panel.query.clear();
                    } else {
                        panel.query.pop();
                    }
                    panel.edit("");
                }
                Keysym::w if ctrl => {
                    let trimmed = panel.query.trim_end();
                    let cut = trimmed
                        .rfind(char::is_whitespace)
                        .map(|i| i + 1)
                        .unwrap_or(0);
                    panel.query.truncate(cut);
                    panel.edit("");
                }
                _ if !ctrl && !alt => {
                    if let Some(text) = utf8 {
                        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                        if !clean.is_empty() {
                            panel.edit(&clean);
                        }
                    }
                }
                _ => {}
            }
        } else {
            self.handle_result_key(keysym, utf8, max_rows);
        }
    }

    fn jump(&mut self, delta: isize, max_rows: usize) {
        if let Some(panel) = &mut self.state.panel {
            let index = panel.selected.saturating_add_signed(delta);
            panel.select(index.min(panel.len().saturating_sub(1)));
        } else {
            self.state.page_selection(delta, max_rows);
        }
    }

    fn handle_result_key(&mut self, keysym: Keysym, utf8: Option<&str>, max_rows: usize) {
        let ctrl = self.modifiers.ctrl;
        let shift = self.modifiers.shift;
        let alt = self.modifiers.alt;
        match keysym {
            Keysym::Return | Keysym::KP_Enter => {
                let idx = self.state.selected;
                self.state.activate(idx, shift);
            }
            Keysym::Up | Keysym::Down if alt && self.state.mode() == Mode::Files && self.state.preview_visible() => {
                self.scroll_preview(if keysym == Keysym::Up { -1 } else { 1 });
            }
            Keysym::Up => {
                self.state.move_selection(-1, max_rows);
            }
            Keysym::Down => {
                self.state.move_selection(1, max_rows);
            }
            Keysym::Page_Up => {
                self.state.page_selection(-(max_rows as isize), max_rows);
            }
            Keysym::Page_Down => {
                self.state.page_selection(max_rows as isize, max_rows);
            }
            Keysym::Tab | Keysym::y if self.state.pending_network.is_some() && (ctrl || keysym == Keysym::Tab) => {},
            Keysym::Tab => {
                if self.state.inbox() && self.state.action_notice.is_none() {
                    self.state.open_notice_actions();
                } else if self.state.mode() == Mode::Search || self.state.controls_root() {
                    self.state.toggle_actions();
                } else {
                    let comp = self.state.completion();
                    if !comp.is_empty() {
                        self.state.start(&comp);
                    }
                }
            }
            Keysym::ISO_Left_Tab => {
                if self.state.can_step_back() {
                    self.state.step_back();
                }
            }
            Keysym::BackSpace => {
                if ctrl {
                    self.state.delete_text(true);
                } else {
                    self.state.backspace();
                }
            }
            Keysym::Delete => {
                if self.state.inbox() && self.state.items.get(self.state.selected)
                    .is_some_and(|row| row.kind == crate::state::ItemKind::Notice)
                {
                    self.state.quick_notice_op(false);
                } else {
                    self.state.delete_text(false);
                }
            }
            Keysym::Left | Keysym::Right if self.state.pending_network.is_some() => {
                let (text, cursor) = self.state.editor();
                if keysym == Keysym::Left {
                    *cursor = text[..*cursor].char_indices().next_back().map_or(0, |(i, _)| i);
                } else if let Some(ch) = text[*cursor..].chars().next() {
                    *cursor += ch.len_utf8();
                }
            }
            Keysym::Left => {
                let step = if shift { -1 } else { -5 };
                if (alt || (self.state.input.is_empty() && !ctrl))
                    && self.state.step_selected_level(step)
                {
                } else if self.state.cursor > 0 {
                    self.state.cursor = self.state.input[..self.state.cursor]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                }
            }
            Keysym::Right => {
                let step = if shift { 1 } else { 5 };
                if (alt || (self.state.input.is_empty() && !ctrl))
                    && self.state.step_selected_level(step)
                {
                } else if self.state.cursor < self.state.input.len() {
                    if let Some(ch) = self.state.input[self.state.cursor..].chars().next() {
                        self.state.cursor += ch.len_utf8();
                    }
                } else if !self.state.suggestion().is_empty() {
                    let comp = self.state.completion();
                    if !comp.is_empty() {
                        self.state.start(&comp);
                    }
                }
            }
            Keysym::Home | Keysym::End => {
                let (text, cursor) = self.state.editor();
                *cursor = if keysym == Keysym::Home { 0 } else { text.len() };
            }
            Keysym::a if ctrl => *self.state.editor().1 = 0,
            Keysym::e if ctrl => {
                let (text, cursor) = self.state.editor();
                *cursor = text.len();
            }
            Keysym::w if ctrl => {
                self.state.delete_text(true);
            }
            Keysym::y if ctrl && !alt => {
                self.state.copy_selected_quick();
            }
            Keysym::C if ctrl && shift && !alt && self.state.pending_network.is_none() => {
                self.state.copy_selected_quick();
            }
            Keysym::v | Keysym::h if alt && !ctrl => {
                if self.state.pending_network.is_some() {
                    self.state.show_password = !self.state.show_password;
                }
            }
            Keysym::space if ctrl && !alt && self.state.mode() == Mode::Clip => self.state.mark_clip(),
            Keysym::space if !ctrl && !alt => {
                if self.state.pending_network.is_none()
                    && self.state.mode() == Mode::Controls
                    && self.state.locked_action.is_empty()
                    && !self.state.directory_mode()
                    && !self.state.inbox()
                    && self.state.cursor == self.state.input.len()
                    && !self.state.input.trim().is_empty()
                {
                    let comp = self.state.completion();
                    if !comp.is_empty() && comp.ends_with(' ') {
                        self.state.start(&comp);
                    } else {
                        self.state.insert_text(" ");
                    }
                } else {
                    self.state.insert_text(" ");
                }
            }
            _ => {
                if !ctrl
                    && !alt
                    && let Some(txt) = utf8
                    && !txt.is_empty()
                    && !txt.chars().all(|c| c.is_control())
                {
                    let clean: String = txt.chars().filter(|c| !c.is_control()).collect();
                    if !clean.is_empty() {
                        self.state.insert_text(&clean);
                    }
                }
            }
        }
    }

    pub(super) fn start_repeat(&mut self, event: KeyEvent) {
        let RepeatInfo::Repeat { rate, delay } = self.repeat_info else {
            return;
        };
        let rate_hz = rate.get().max(1) as u64;
        let interval = Duration::from_micros(1_000_000 / rate_hz);
        let initial = Duration::from_millis(delay as u64);
        let KeyEvent {
            raw_code,
            keysym,
            utf8,
            ..
        } = event;

        let dashboard = self.state.dashboard();
        if dashboard && keysym == Keysym::space { return; }
        let help = self.state.show_help;
        let in_panel = self.state.panel.is_some();
        let password = self.state.pending_network.is_some();
        let mode = self.state.mode();
        let ctrl = self.modifiers.ctrl;
        let alt = self.modifiers.alt;
        if let Ok(token) = self.loop_handle.insert_source(
            Timer::from_duration(initial),
            move |_, _, app: &mut DaemonApp| {
                if !app.state.open
                    || app.state.dashboard() != dashboard
                    || app.state.show_help != help
                    || app.state.panel.is_some() != in_panel
                    || app.state.pending_network.is_some() != password
                    || app.state.mode() != mode
                    || app.modifiers.ctrl != ctrl
                    || app.modifiers.alt != alt
                {
                    return TimeoutAction::Drop;
                }
                app.handle_key_action(keysym, utf8.as_deref());
                TimeoutAction::ToDuration(interval)
            },
        ) {
            self.repeat_key = Some(RepeatKey { raw_code, token });
        }
    }

    pub(super) fn cancel_repeat(&mut self) {
        if let Some(rep) = self.repeat_key.take() {
            self.loop_handle.remove(rep.token);
        }
    }
}

pub(super) fn normalize_command_keysym(ks: Keysym) -> Keysym {
    match ks {
        Keysym::Cyrillic_io | Keysym::Cyrillic_IO => Keysym::asciitilde,
        Keysym::Cyrillic_shorti => Keysym::q,
        Keysym::Cyrillic_SHORTI => Keysym::Q,
        Keysym::Cyrillic_tse => Keysym::w,
        Keysym::Cyrillic_TSE => Keysym::W,
        Keysym::Cyrillic_u => Keysym::e,
        Keysym::Cyrillic_U => Keysym::E,
        Keysym::Cyrillic_ka => Keysym::r,
        Keysym::Cyrillic_KA => Keysym::R,
        Keysym::Cyrillic_ie => Keysym::t,
        Keysym::Cyrillic_IE => Keysym::T,
        Keysym::Cyrillic_en => Keysym::y,
        Keysym::Cyrillic_EN => Keysym::Y,
        Keysym::Cyrillic_ghe => Keysym::u,
        Keysym::Cyrillic_GHE => Keysym::U,
        Keysym::Cyrillic_sha => Keysym::i,
        Keysym::Cyrillic_SHA => Keysym::I,
        Keysym::Cyrillic_shcha => Keysym::o,
        Keysym::Cyrillic_SHCHA => Keysym::O,
        Keysym::Cyrillic_ze => Keysym::p,
        Keysym::Cyrillic_ZE => Keysym::P,
        Keysym::Cyrillic_ha => Keysym::bracketleft,
        Keysym::Cyrillic_hardsign => Keysym::bracketright,
        Keysym::Cyrillic_ef => Keysym::a,
        Keysym::Cyrillic_EF => Keysym::A,
        Keysym::Cyrillic_yeru => Keysym::s,
        Keysym::Cyrillic_YERU => Keysym::S,
        Keysym::Cyrillic_ve => Keysym::d,
        Keysym::Cyrillic_VE => Keysym::D,
        Keysym::Cyrillic_a => Keysym::f,
        Keysym::Cyrillic_A => Keysym::F,
        Keysym::Cyrillic_pe => Keysym::g,
        Keysym::Cyrillic_PE => Keysym::G,
        Keysym::Cyrillic_er => Keysym::h,
        Keysym::Cyrillic_ER => Keysym::H,
        Keysym::Cyrillic_o => Keysym::j,
        Keysym::Cyrillic_O => Keysym::J,
        Keysym::Cyrillic_el => Keysym::k,
        Keysym::Cyrillic_EL => Keysym::K,
        Keysym::Cyrillic_de => Keysym::l,
        Keysym::Cyrillic_DE => Keysym::L,
        Keysym::Cyrillic_zhe => Keysym::semicolon,
        Keysym::Cyrillic_ZHE => Keysym::colon,
        Keysym::Cyrillic_ya => Keysym::z,
        Keysym::Cyrillic_YA => Keysym::Z,
        Keysym::Cyrillic_che => Keysym::x,
        Keysym::Cyrillic_CHE => Keysym::X,
        Keysym::Cyrillic_es => Keysym::c,
        Keysym::Cyrillic_ES => Keysym::C,
        Keysym::Cyrillic_em => Keysym::v,
        Keysym::Cyrillic_EM => Keysym::V,
        Keysym::Cyrillic_i => Keysym::b,
        Keysym::Cyrillic_I => Keysym::B,
        Keysym::Cyrillic_te => Keysym::n,
        Keysym::Cyrillic_TE => Keysym::N,
        Keysym::Cyrillic_softsign => Keysym::m,
        Keysym::Cyrillic_SOFTSIGN => Keysym::M,
        Keysym::Cyrillic_YU => Keysym::greater,
        _ => ks,
    }
}

fn closes_launcher(key: Keysym, ctrl: bool, alt: bool, shift: bool) -> bool {
    key == Keysym::Escape || (ctrl && !alt && !shift && normalize_command_keysym(key) == Keysym::c)
}

pub(super) fn is_repeatable(ks: Keysym, before: Mode, after: Mode) -> bool {
    // A prefix that opened a mode has already been consumed.
    before == after
        && !matches!(
            ks,
            Keysym::Escape
                | Keysym::Tab
                | Keysym::ISO_Left_Tab
                | Keysym::Return
                | Keysym::KP_Enter
                | Keysym::Shift_L
                | Keysym::Shift_R
                | Keysym::Control_L
                | Keysym::Control_R
                | Keysym::Alt_L
                | Keysym::Alt_R
                | Keysym::Super_L
                | Keysym::Super_R
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_is_layout_independent_and_preserves_copy() {
        assert!(closes_launcher(Keysym::Escape, false, false, false));
        assert!(closes_launcher(Keysym::c, true, false, false));
        assert!(closes_launcher(Keysym::Cyrillic_es, true, false, false));
        assert!(!closes_launcher(Keysym::c, false, false, false));
        assert!(!closes_launcher(Keysym::C, true, false, true));
    }

    #[test]
    fn navigation_chords_do_not_capture_plain_typing() {
        use Navigation::*;
        for (key, action) in [
            (Keysym::o, Actions), (Keysym::Cyrillic_shcha, Actions),
            (Keysym::h, Back), (Keysym::j, Next), (Keysym::k, Previous), (Keysym::l, Open),
        ] {
            let key = normalize_command_keysym(key);
            assert_eq!(navigation(key, true, false, false), Some(action));
            assert_eq!(navigation(key, false, false, false), None);
            assert_eq!(navigation(key, true, true, false), None);
        }
        assert_eq!(navigation(Keysym::O, true, false, true), Some(History));
        assert_eq!(navigation(Keysym::Return, false, true, false), Some(Actions));
    }

    #[test]
    fn mode_prefix_is_consumed_once() {
        assert!(!is_repeatable(Keysym::question, Mode::Search, Mode::Files));
        assert!(!is_repeatable(Keysym::at, Mode::Search, Mode::Controls));
        assert!(!is_repeatable(Keysym::Tab, Mode::Controls, Mode::Controls));
        assert!(!is_repeatable(Keysym::ISO_Left_Tab, Mode::Controls, Mode::Controls));
        assert!(is_repeatable(Keysym::at, Mode::Note, Mode::Note));
        assert!(is_repeatable(Keysym::Down, Mode::Controls, Mode::Controls));
        assert!(is_repeatable(Keysym::BackSpace, Mode::Search, Mode::Search));
    }

    #[test]
    fn command_keysym_normalizes_cyrillic() {
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_es), Keysym::c);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_ES), Keysym::C);
        assert_eq!(
            normalize_command_keysym(Keysym::Cyrillic_ha),
            Keysym::bracketleft
        );
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_o), Keysym::j);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_el), Keysym::k);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_pe), Keysym::g);
        assert_eq!(normalize_command_keysym(Keysym::Cyrillic_PE), Keysym::G);
    }
}
