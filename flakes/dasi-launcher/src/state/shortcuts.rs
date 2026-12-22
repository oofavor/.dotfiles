//! Navigation chords shared by the search sheet, dashboard and overlays.
use smithay_client_toolkit::seat::keyboard::Keysym;

pub const ACTIONS: &str = "Ctrl+O";
pub const HISTORY: &str = "Ctrl+Shift+O";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Navigation {
    Back,
    Next,
    Previous,
    Open,
    Actions,
    History,
}

impl Navigation {
    pub fn translated(nav: Option<Self>, key: Keysym) -> Keysym {
        match nav {
            Some(Self::Next) => Keysym::Down,
            Some(Self::Previous) => Keysym::Up,
            Some(Self::Open) => Keysym::Return,
            _ => key,
        }
    }
}

pub fn navigation(key: Keysym, ctrl: bool, alt: bool, shift: bool) -> Option<Navigation> {
    use Navigation::*;
    if alt && !ctrl && matches!(key, Keysym::Return | Keysym::KP_Enter) {
        return Some(Actions);
    }
    if !ctrl || alt {
        return None;
    }
    Some(match key {
        Keysym::h => Back,
        Keysym::j | Keysym::n => Next,
        Keysym::k | Keysym::p => Previous,
        Keysym::l => Open,
        Keysym::o | Keysym::O if shift => History,
        Keysym::o | Keysym::O => Actions,
        _ => return None,
    })
}
