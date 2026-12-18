//! Time-based transitions. Input always updates the model and hit map immediately.
use crate::state::LauncherState;
use std::time::Instant;

fn ease(elapsed: f32, duration: f32) -> f32 {
    1. - (1. - (elapsed / duration).clamp(0., 1.)).powi(3)
}

fn ease_quad(elapsed: f32, duration: f32) -> f32 {
    1. - (1. - (elapsed / duration).clamp(0., 1.)).powi(2)
}

// Accumulate wheel ticks against the destination, but follow finger deltas
// directly (including any kinetic scroll already supplied by the compositor).
pub struct ListScroll {
    from: f32,
    target: f32,
    start: Instant,
}

impl ListScroll {
    pub fn retarget(previous: Option<&Self>, current: f32, delta: f32, limit: f32, smooth: bool, now: Instant) -> Self {
        let base = previous.map_or(current, |s| s.target);
        let target = (base + delta).clamp(0., limit);
        Self { from: if smooth { current } else { target }, target, start: now }
    }

    pub fn sample(&self, now: Instant) -> (f32, bool) {
        let t = ease(now.duration_since(self.start).as_secs_f32(), 0.145);
        (self.from + (self.target - self.from) * t, t < 1. && self.from != self.target)
    }
}

#[derive(Default)]
struct Slide {
    from: f32,
    to: f32,
    start: f32,
}

impl Slide {
    fn sample(&self, ms: f32, duration: f32) -> f32 {
        self.from + (self.to - self.from) * ease(ms - self.start, duration)
    }

    fn sample_quad(&self, ms: f32, duration: f32) -> f32 {
        if ms - self.start >= duration {
            return self.to;
        }
        self.from + (self.to - self.from) * ease_quad(ms - self.start, duration)
    }

    fn update(&mut self, ms: f32, target: f32, duration: f32, snap: bool) -> f32 {
        if snap || (self.to - target).abs() > 0.001 {
            self.from = if snap {
                target
            } else {
                self.sample(ms, duration)
            };
            self.to = target;
            self.start = ms;
        }
        self.sample(ms, duration)
    }

    fn update_quad(&mut self, ms: f32, target: f32, duration: f32, snap: bool) -> f32 {
        if snap || (self.to - target).abs() > 0.001 {
            self.from = if snap {
                target
            } else {
                self.sample_quad(ms, duration)
            };
            self.to = target;
            self.start = ms;
        }
        self.sample_quad(ms, duration)
    }
}

pub struct Frame {
    pub selection: f32,
    pub selection_alpha: f32,
    pub content_alpha: f32,
    pub hover: f32,
    pub clear: f32,
    pub caret: f32,
    pub opacity: f32,
    pub lift: i32,
    pub panel_offset: f32,
    pub panel_alpha: f32,
    pub help_offset: f32,
    pub help_alpha: f32,
    pub vol_level: f32,
    pub bri_level: f32,
    pub offset: f32,
    pub moving: bool,
    pub pulse: bool,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            selection: 0.,
            selection_alpha: 1.,
            content_alpha: 1.,
            hover: 1.,
            clear: 1.,
            caret: 1.,
            opacity: 1.,
            lift: 0,
            panel_offset: 0.,
            panel_alpha: 1.,
            help_offset: 0.,
            help_alpha: 1.,
            vol_level: -1.,
            bri_level: -1.,
            offset: 0.,
            moving: false,
            pulse: false,
        }
    }
}

#[derive(Default)]
pub struct Motion {
    start: Option<Instant>,
    selection: Slide,
    selection_fade: Slide,
    content_fade: Slide,
    hover: Slide,
    clear: Slide,
    vol: Slide,
    bri: Slide,
    hovered: Option<usize>,
    view: String,
    query: String,
    cursor: usize,
    changed: f32,
    distance: f32,
    caret_start: f32,
    panel_start: Option<f32>,
    help_start: Option<f32>,
}

impl Motion {
    pub fn frame(
        &mut self,
        now: Instant,
        state: &LauncherState,
        position: f32,
        reduced: bool,
    ) -> Frame {
        let first = self.start.is_none();
        let ms = now
            .duration_since(*self.start.get_or_insert(now))
            .as_secs_f32()
            * 1000.;
        let mut view = state.current_prefix_sig();
        if state.action_notice.is_some() {
            view.push('!');
        }
        let nav = self.view != view;
        let typing = self.query != state.input;
        let mut f = Frame::default();
        if nav || typing || reduced || !state.armed.is_empty() {
            self.changed = ms;
            self.distance = if first || !nav || reduced || state.pending_network.is_some() {
                0.
            } else if view.len() < self.view.len() {
                -6.
            } else {
                6.
            };
            if nav && !first && !reduced && state.pending_network.is_none() {
                self.content_fade = Slide {
                    from: 0.12,
                    to: 1.0,
                    start: ms,
                };
            }
            self.view = view;
            self.query.clone_from(&state.input);
        }
        let cursor = if let Some(panel) = &state.panel {
            let opened = *self.panel_start.get_or_insert(ms);
            if !reduced {
                let p = ease_quad(ms - opened, 110.);
                f.panel_offset = (6. * (1. - p)).round();
                f.panel_alpha = p;
            }
            panel.query.len()
        } else if state.pending_network.is_some() {
            state.password_cursor
        } else if state.show_help {
            let opened = *self.help_start.get_or_insert(ms);
            if !reduced {
                let p = ease_quad(ms - opened, 110.);
                f.help_offset = (6. * (1. - p)).round();
                f.help_alpha = 0.20 + 0.80 * p;
            }
            state.help_query.len()
        } else {
            state.cursor
        };
        if state.panel.is_none() {
            self.panel_start = None;
        }
        if !state.show_help {
            self.help_start = None;
        }
        if typing
            || nav
            || self.cursor != cursor
            || self.panel_start == Some(ms)
            || self.help_start == Some(ms)
        {
            self.cursor = cursor;
            self.caret_start = ms;
        }
        // Only translate new content. Never resample glyphs or blend two result lists.
        f.offset = (self.distance * (1. - ease_quad(ms - self.changed, 115.))).round();
        f.content_alpha = if first || reduced {
            self.content_fade.update(ms, 1.0, 115., true)
        } else {
            self.content_fade.update_quad(ms, 1.0, 115., false)
        };
        let open = if reduced { 1. } else { ease(ms, 110.) };
        f.opacity = 1. - 0.55 * (1. - open);
        if !reduced {
            f.lift = (5. * (1. - open)).round() as i32;
            // Stop waking a static Wayland surface after five idle cycles.
            f.pulse = ms - self.caret_start < 5000.;
            if f.pulse {
                f.caret =
                    0.58 + 0.42 * ((ms - self.caret_start) * std::f32::consts::TAU / 1050.).cos();
            }
        }
        // Suppress main search caret on Dashboard (focus is on bento controls) and during armed confirmation.
        if (state.dashboard() && state.panel.is_none() && !state.show_help)
            || !state.armed.is_empty()
        {
            f.caret = 0.;
            f.pulse = false;
        }
        let delta = (self.selection.to - position).abs();
        // The palette preview changes immediately; keep its highlight in sync.
        let theme_row = state.items.get(state.selected).is_some_and(|row| row.swatch.is_some());
        let crossed_section = !first && !nav && !typing && !reduced && !theme_row && delta > 96. && delta <= 150.;
        let snap = first
            || nav
            || typing
            || reduced
            || !state.armed.is_empty()
            || theme_row
            || delta > 96.;
        f.selection = self.selection.update_quad(ms, position, 110., snap) - position;
        if crossed_section {
            self.selection_fade = Slide {
                from: 0.45,
                to: 1.0,
                start: ms,
            };
        }
        f.selection_alpha = if first || reduced || theme_row {
            self.selection_fade.update(ms, 1.0, 110., true)
        } else {
            self.selection_fade.update_quad(ms, 1.0, 110., false)
        };
        if self.hovered != state.hovered_row {
            self.hovered = state.hovered_row;
            self.hover = Slide::default();
        }
        f.hover = self
            .hover
            .update(ms, 1., 65., first || reduced || self.hovered.is_none());
        f.clear = self.clear.update(
            ms,
            if state.input.is_empty() { 0. } else { 1. },
            95.,
            first || reduced,
        );
        let vol_target = state.levels.volume as f32;
        let bri_target = state.levels.brightness as f32;
        f.vol_level = self.vol.update_quad(ms, vol_target, 135., first || reduced);
        f.bri_level = self.bri.update_quad(ms, bri_target, 135., first || reduced);
        f.moving = open < 1.
            || f.offset != 0.
            || f.content_alpha < 0.999
            || f.panel_offset != 0.
            || f.panel_alpha < 0.999
            || f.help_offset != 0.
            || f.help_alpha < 0.999
            || f.selection.abs() > 0.01
            || f.selection_alpha < 0.999
            || f.hover < 1.
            || (f.clear - self.clear.to).abs() > 0.001
            || (f.vol_level - vol_target).abs() > 0.05
            || (f.bri_level - bri_target).abs() > 0.05;
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_mid_flight() {
        let mut slide = Slide::default();
        slide.update(0., 40., 85., false);
        let mid = slide.sample(30., 85.);
        assert!(mid > 0. && mid < 40.);
        assert_eq!(slide.update(30., 0., 85., false), mid);
        assert_eq!(slide.sample(115., 85.), 0.);
    }
}
