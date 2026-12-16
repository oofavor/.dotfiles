//! Launcher-only design trials. Keep the desktop palette intact for instant comparison.
use crate::config::{Rgba, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Original,
    Obsidian,
    Crystal,
    Atelier,
}

impl Appearance {
    pub fn trial(self) -> bool {
        self != Self::Original
    }

    // Width, body height, window radius, selection radius, row height, search size.
    pub fn metrics(self) -> Metrics {
        let (width, body, radius, selection, row, search) = match self {
            Self::Original => (840, 442, 28., 13., 40, 20.),
            Self::Obsidian => (760, 372, 20., 10., 42, 21.),
            Self::Crystal => (792, 398, 26., 14., 44, 20.),
            Self::Atelier => (740, 412, 16., 7., 46, 23.),
        };
        Metrics {
            width,
            body,
            radius,
            selection,
            row,
            search,
        }
    }

    pub fn selection(self, t: &Theme) -> Rgba {
        match self {
            Self::Original => t.fg.alpha(if t.is_light { 0.09 } else { 0.11 }),
            Self::Obsidian => t.accent.mix(t.fg, 0.45).alpha(0.13),
            Self::Crystal => t.accent.alpha(0.19),
            Self::Atelier => t.accent.alpha(0.12),
        }
    }

    pub fn apply(self, t: &mut Theme) {
        use Rgba as C;
        let (base, top, surface, ink, muted, accent) = match self {
            Self::Original => return,
            Self::Obsidian => ("0e0e11", "1b1b20", "303036", "f2f1ee", "b1b0bb", "c2b9f5"),
            Self::Crystal => ("101a2d", "26334a", "354760", "f4faff", "c6d6e8", "a5e1ff"),
            Self::Atelier => ("e8e1d5", "fcf9f2", "e7e0d5", "302a24", "665d52", "854a26"),
        };
        t.is_light = self == Self::Atelier;
        t.bg = C::from_hex(base);
        t.panel_bg = C::from_hex(top);
        t.bg_alt = t.panel_bg.mix(C::from_hex(surface), 0.6);
        t.surface = C::from_hex(surface);
        t.fg = C::from_hex(ink);
        t.text_strong = C::from_hex(if t.is_light { "17120f" } else { "ffffff" });
        t.dim = C::from_hex(muted);
        t.accent = C::from_hex(accent);
        t.secondary = C::from_hex(if t.is_light { "266848" } else { "76dcaf" });
        t.bar_alert = C::from_hex(if t.is_light { "a32a24" } else { "ff9389" });
        t.outline = t.fg.alpha(if self == Self::Crystal { 0.29 } else { 0.15 });
        t.hairline = t.fg.alpha(0.10);
        t.scrim = C::new(8, 9, 14, if self == Self::Crystal { 28 } else { 42 });
    }
}

pub struct Metrics {
    pub width: i32,
    pub body: i32,
    pub radius: f32,
    pub selection: f32,
    pub row: i32,
    pub search: f32,
}
