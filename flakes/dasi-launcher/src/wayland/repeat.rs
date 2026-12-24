use super::{DaemonApp, RepeatKey};
use calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym, RepeatInfo};
use std::time::Duration;

impl DaemonApp {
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
