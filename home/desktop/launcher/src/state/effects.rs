//! Track in-flight controls separately from the rows displaying them. Never put
//! device names, network credentials or user input in a status message.
use super::{ItemAction, SystemAction};
use crate::levels::LevelKind;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lane {
    System,
    Volume,
    Brightness,
    Display,
    Shell,
    Clipboard,
    Note,
    Theme,
    Launch,
}

impl From<LevelKind> for Lane {
    fn from(kind: LevelKind) -> Self {
        match kind {
            LevelKind::Volume => Self::Volume,
            LevelKind::Brightness => Self::Brightness,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ticket {
    pub lane: Lane,
    id: u64,
    operation: &'static str,
}

#[derive(Default)]
pub struct Effects {
    serial: u64,
    last_closed: u64,
    pending: HashMap<Lane, Ticket>,
    close_after: Option<Ticket>,
    message: Option<String>,
    pub system_epoch: u64,
}

impl Effects {
    pub fn busy(&self, lane: Lane) -> bool {
        self.pending.contains_key(&lane)
    }

    pub fn begin(&mut self, lane: Lane, operation: &'static str, close: bool) -> Ticket {
        self.serial = self.serial.wrapping_add(1);
        let ticket = Ticket {
            lane,
            id: self.serial,
            operation,
        };
        self.pending.insert(lane, ticket);
        if lane == Lane::System {
            self.system_epoch = self.system_epoch.wrapping_add(1);
        }
        self.close_after = close.then_some(ticket);
        self.message = None;
        ticket
    }

    // New input owns the launcher. Never dismiss it on behalf of an old command.
    pub fn interact(&mut self) {
        self.close_after = None;
        self.message = None;
    }

    // Retain single-flight guards, but a prior session cannot publish feedback
    // or cancel a newer deferred close.
    pub fn end_session(&mut self) {
        self.interact();
        self.last_closed = self.serial;
    }

    pub fn current(&self, ticket: Ticket) -> bool {
        self.pending.get(&ticket.lane) == Some(&ticket)
    }

    pub fn finish(&mut self, ticket: Ticket, ok: bool) -> bool {
        if !self.current(ticket) {
            return false;
        }
        self.pending.remove(&ticket.lane);
        if ticket.lane == Lane::System {
            self.system_epoch = self.system_epoch.wrapping_add(1);
        }
        if ticket.id <= self.last_closed {
            return false;
        }
        let close = self.close_after == Some(ticket);
        if close {
            self.close_after = None;
        }
        if !ok {
            self.message = Some(format!("{} failed. Try again.", ticket.operation));
            self.close_after = None;
        } else if self.message.is_none() {
            self.message = Some(format!("{} complete", ticket.operation));
        }
        close && ok
    }

    pub fn status(&self) -> Option<String> {
        self.pending
            .values()
            .filter(|t| t.id > self.last_closed)
            .max_by_key(|t| t.id)
            .map(|t| format!("{}…", t.operation))
            .or_else(|| self.message.clone())
    }

    pub fn blocks(&self, action: &ItemAction) -> bool {
        match action {
            ItemAction::ClipEntry { .. } | ItemAction::CopyValue(_) => self.busy(Lane::Clipboard),
            ItemAction::AppendNote(_) => self.busy(Lane::Note),
            ItemAction::SetTheme(_) => self.busy(Lane::Theme),
            ItemAction::LaunchApp(_)
            | ItemAction::OpenProject(_)
            | ItemAction::OpenFile { .. }
            | ItemAction::SshConnect { .. }
            | ItemAction::ExecDetached(_)
            | ItemAction::RunShell(_) => self.busy(Lane::Launch),
            ItemAction::System { .. } => self.busy(Lane::System),
            ItemAction::DisplaySetRefresh { .. } => self.busy(Lane::Display),
            ItemAction::AudioToggleMute
            | ItemAction::AudioToggleMicMute
            | ItemAction::AudioSelectOutput { .. } => self.busy(Lane::Volume),
            ItemAction::QsCall { .. } => self.busy(Lane::Shell),
            _ => false,
        }
    }
}

pub(super) fn operation(action: &SystemAction) -> &'static str {
    match action {
        SystemAction::BtConnect { .. } => "Bluetooth connection",
        SystemAction::BtDisconnect { .. } => "Bluetooth disconnect",
        SystemAction::BtPair { .. } => "Bluetooth pairing",
        SystemAction::BtToggle | SystemAction::BtEnable | SystemAction::BtDiscover(_) => {
            "Bluetooth update"
        }
        SystemAction::PowerSet(_) => "Power profile change",
        SystemAction::CopyIp => "Copy IP address",
        SystemAction::MediaPrevious | SystemAction::MediaTogglePlaying | SystemAction::MediaNext => "Playback change",
        _ => "Wi-Fi update",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_results_cannot_finish_a_newer_request() {
        let mut jobs = Effects::default();
        let first = jobs.begin(Lane::Volume, "Volume", true);
        let last = jobs.begin(Lane::Volume, "Volume", true);
        assert!(!jobs.finish(first, false));
        assert!(jobs.current(last));
        assert!(jobs.finish(last, true));
        assert!(!jobs.finish(last, true));
    }
    #[test]
    fn input_or_failure_cancels_deferred_close() {
        let mut jobs = Effects::default();
        let old = jobs.begin(Lane::Display, "Display", true);
        jobs.interact();
        assert!(!jobs.finish(old, true));
        let retry = jobs.begin(Lane::Display, "Display", true);
        assert!(!jobs.finish(retry, false));
        assert!(jobs.status().unwrap().contains("failed"));
        assert!(!jobs.busy(Lane::Display));
    }
    #[test]
    fn previous_session_failure_does_not_cancel_new_launch() {
        let mut jobs = Effects::default();
        let old = jobs.begin(Lane::Clipboard, "Copy", true);
        jobs.end_session();
        assert!(jobs.busy(Lane::Clipboard));
        assert!(jobs.status().is_none());
        let new = jobs.begin(Lane::Launch, "Launch", true);
        assert!(!jobs.finish(old, false));
        assert!(jobs.finish(new, true));
    }
}
