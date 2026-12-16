use super::primitives::{fill_circle, fill_rounded_rect, stroke_rounded_rect};
use super::{HitMap, HitTarget, LogicalRect, Renderer, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout};
use crate::state::{
    LauncherState,
    dashboard::{LIGHT, MEDIA, VOLUME},
};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

impl Renderer {
    pub(super) fn draw_dashboard(
        &mut self,
        pm: &mut Pixmap,
        hits: &mut HitMap,
        state: &LauncherState,
        layout: &SheetLayout,
        s: f32,
    ) {
        let t = &state.theme;
        let font = self.sans_family.clone();
        let narrow = layout.sheet_w < 570;
        let compact = layout.sheet_h < 400;
        let pad = if narrow { 12. } else { 22. };
        let gap = if narrow || compact { 6. } else { 10. };
        let x = SHADOW_PAD_X as f32 + pad;
        let y = SHADOW_PAD_TOP as f32;
        let w = layout.sheet_w as f32 - 2. * pad;
        let h = layout.sheet_h as f32;
        let right = x + w;
        let col = (w - 2. * gap) / 3.;
        let media = state.items.len() > MEDIA;
        let k = h / if media { 512. } else { 432. };
        let muted = t.dim.mix(t.fg, 0.22);
        let ink = t.text_strong;
        let accent = t.accent;
        let stats = &state.stats;
        macro_rules! text {
            ($str:expr,$x:expr,$cy:expr,$width:expr,$sz:expr,$weight:expr,$color:expr) => {{
                self.draw_text(
                    pm,
                    s,
                    $str,
                    &font,
                    $sz,
                    $weight,
                    Style::Normal,
                    None,
                    $color,
                    $x,
                    $cy - $sz * 0.61,
                    $width,
                    true,
                );
            }};
        }
        let tile = |pm: &mut Pixmap, hits: &mut HitMap, i: usize, r: LogicalRect, active: bool| {
            let focus = state.selected == i;
            let hover = state.hovered_row == Some(i);
            let radius = if narrow { 12. } else { 16. };
            let bg = if focus {
                accent.alpha(0.16)
            } else if hover {
                t.fg.alpha(0.115)
            } else if active {
                accent.alpha(0.09)
            } else {
                t.fg.alpha(if t.is_light { 0.055 } else { 0.065 })
            };
            fill_rounded_rect(pm, s, r.x, r.y, r.w, r.h, radius, bg);
            if focus {
                stroke_rounded_rect(
                    pm,
                    s,
                    r.x + 0.75,
                    r.y + 0.75,
                    r.w - 1.5,
                    r.h - 1.5,
                    radius - 0.75,
                    1.5,
                    accent,
                );
            }
            hits.targets.push((r, HitTarget::Row(i)));
        };
        let header = y + 43. * k;
        let clock_size = if compact { 23. } else { 34. };
        let clock = if stats.time.is_empty() {
            "Folio"
        } else {
            &stats.time
        };
        text!(
            clock,
            x + 4.,
            header,
            120.,
            clock_size,
            Weight::SEMIBOLD,
            ink
        );
        let dx = x + if compact { 85. } else { 118. };
        let metrics = if narrow {
            0.
        } else if w < 630. || stats.temperature.is_empty() {
            196.
        } else {
            268.
        };
        text!(
            &stats.date,
            dx,
            header + 2.,
            right - dx - metrics,
            14.,
            Weight::MEDIUM,
            muted
        );
        if !narrow {
            let mut mx = right - metrics;
            for (icon, value, space) in [
                ("memory", &stats.cpu, 76.),
                ("storage", &stats.memory, 116.),
                ("thermostat", &stats.temperature, 76.),
            ] {
                if mx + space > right + 1. {
                    break;
                }
                self.draw_icon_centered(pm, s, icon, 18., mx + 10., header, muted);
                text!(
                    if value.is_empty() { "—" } else { value },
                    mx + 26.,
                    header,
                    space - 27.,
                    13.,
                    Weight::MEDIUM,
                    t.fg
                );
                mx += space;
            }
        }
        for i in 0..3 {
            let item = &state.items[i];
            let r = LogicalRect {
                x: x + i as f32 * (col + gap),
                y: y + 84. * k,
                w: col,
                h: 110. * k - gap,
            };
            let active = match i {
                0 => state.sys.wifi.enabled,
                1 => state.sys.bluetooth.enabled,
                _ => !state.sys.battery.is_empty(),
            };
            tile(pm, hits, i, r, false);
            let left = r.x + if narrow { 9. } else { 16. };
            let cy = r.y + r.h * 0.33;
            let color = if active { accent } else { muted };
            if narrow {
                text!(&item.name, left, cy, col - 15., 13., Weight::MEDIUM, muted);
            } else {
                let size = if compact { 20. } else { 32. };
                fill_circle(pm, s, left + size / 2., cy, size / 2., color.alpha(0.16));
                self.draw_icon_centered(
                    pm,
                    s,
                    &item.icon,
                    if compact { 16. } else { 19. },
                    left + size / 2.,
                    cy,
                    color,
                );
                text!(
                    &item.name,
                    left + size + 9.,
                    cy,
                    col - size - 56.,
                    14.,
                    Weight::MEDIUM,
                    t.fg
                );
                self.draw_icon_centered(pm, s, "chevron_right", 18., r.x + col - 19., cy, muted);
            }
            let mut width = col - 2. * (left - r.x);
            let baseline = r.y + r.h * 0.73;
            if i == 0
                && !narrow
                && let Some(net) = state.sys.wifi.networks.iter().find(|n| n.connected)
                && state.sys.wifi.enabled
            {
                width -= 30.;
                for j in 0..4 {
                    let height = 5. + j as f32 * 3.;
                    let tone = if net.signal > j * 25 {
                        accent
                    } else {
                        t.fg.alpha(0.2)
                    };
                    fill_rounded_rect(
                        pm,
                        s,
                        left + width + 9. + j as f32 * 5.,
                        baseline + 7. - height,
                        3.,
                        height,
                        1.5,
                        tone,
                    );
                }
            }
            let mut detail = if i == 2 && !item.badge.is_empty() {
                let pct = item.badge.split(" · ").next().unwrap_or_default();
                if narrow {
                    pct.to_string()
                } else {
                    format!("{} · {pct}", item.detail)
                }
            } else {
                item.detail.clone()
            };
            let size = if narrow || compact { 13. } else { 17. };
            if i == 1
                && self.measure_text(s, &detail, &font, size, Weight::SEMIBOLD, None) > width
                && let Some((name, suffix)) = detail.rsplit_once(" · ")
                && suffix.ends_with('%')
            {
                detail = name.to_string();
            }
            text!(&detail, left, baseline, width, size, Weight::SEMIBOLD, ink);
        }
        for i in VOLUME..=LIGHT {
            let item = &state.items[i];
            let r = LogicalRect {
                x,
                y: y + (194. + (i - VOLUME) as f32 * 64.) * k,
                w,
                h: 64. * k - gap,
            };
            tile(pm, hits, i, r, false);
            let cy = r.y + r.h * 0.5;
            let cx = x + if narrow { 20. } else { 30. };
            self.draw_icon_centered(pm, s, &item.icon, 20., cx, cy, accent);
            let bx = x + if narrow { 42. } else { 205. };
            let end = right - 72.;
            if !narrow {
                let subtitle =
                    !item.detail.is_empty() && !compact && state.dashboard_level(i).is_some();
                text!(
                    &item.name,
                    x + 53.,
                    cy - if subtitle { 9. } else { 0. },
                    144.,
                    14.,
                    Weight::MEDIUM,
                    t.fg
                );
                if subtitle {
                    text!(
                        &item.detail,
                        x + 53.,
                        cy + 10.,
                        144.,
                        12.,
                        Weight::NORMAL,
                        muted
                    );
                }
            }
            if let Some((kind, value)) = state.dashboard_level(i) {
                let fill = (end - bx) * value.min(100) as f32 / 100.;
                let color = if i == VOLUME && state.levels.muted {
                    muted
                } else {
                    accent
                };
                fill_rounded_rect(pm, s, bx, cy - 3., end - bx, 6., 3., t.fg.alpha(0.15));
                if fill > 0. {
                    fill_rounded_rect(pm, s, bx, cy - 3., fill, 6., 3., color);
                }
                fill_circle(pm, s, bx + fill, cy, 8., color);
                hits.targets.push((
                    LogicalRect {
                        x: bx - 8.,
                        y: r.y,
                        w: end - bx + 16.,
                        h: r.h,
                    },
                    HitTarget::LevelBar {
                        row: i,
                        kind,
                        x: bx,
                        w: end - bx,
                    },
                ));
            }
            let tw = self.measure_text(s, &item.badge, &font, 13., Weight::MEDIUM, None);
            text!(
                &item.badge,
                right - 16. - tw,
                cy,
                tw + 2.,
                13.,
                Weight::MEDIUM,
                t.fg
            );
        }
        for i in 5..MEDIA {
            let item = &state.items[i];
            let r = LogicalRect {
                x: x + (i - 5) as f32 * (col + gap),
                y: y + 322. * k,
                w: col,
                h: 66. * k - gap,
            };
            let on = item.badge == "On";
            tile(pm, hits, i, r, on);
            let cy = r.y + r.h * 0.5;
            if narrow {
                let name = ["Quiet", "Night", "Awake"][i - 5];
                text!(name, r.x + 9., cy, col - 30., 13., Weight::MEDIUM, t.fg);
            } else {
                self.draw_icon_centered(
                    pm,
                    s,
                    &item.icon,
                    19.,
                    r.x + 25.,
                    cy,
                    if on { accent } else { muted },
                );
                text!(
                    &item.name,
                    r.x + 44.,
                    cy,
                    col - 96.,
                    14.,
                    Weight::MEDIUM,
                    t.fg
                );
            }
            let sx = r.x + col - if narrow { 25. } else { 46. };
            if !state.shell_online {
                self.draw_icon_centered(pm, s, "remove", 16., sx + 8., cy, muted);
            } else if narrow {
                fill_circle(pm, s, sx + 8., cy, 5., if on { accent } else { muted });
            } else {
                fill_rounded_rect(
                    pm,
                    s,
                    sx,
                    cy - 9.,
                    32.,
                    18.,
                    9.,
                    if on { accent } else { t.fg.alpha(0.19) },
                );
                fill_circle(
                    pm,
                    s,
                    sx + if on { 23. } else { 9. },
                    cy,
                    6.,
                    if on { t.bg } else { t.fg },
                );
            }
        }
        if media {
            let cy = y + 423. * k;
            let start = right - if narrow { 116. } else { 152. };
            let left = if narrow { x + 8. } else { x + 66. };
            if !narrow {
                // A quiet, static waveform instead of downloading remote cover art.
                for (j, height) in [10., 20., 32., 16., 24., 12., 6.].iter().enumerate() {
                    let height = height * k;
                    fill_rounded_rect(
                        pm,
                        s,
                        x + 15. + j as f32 * 5.,
                        cy - height / 2.,
                        3.,
                        height,
                        1.5,
                        accent,
                    );
                }
            }
            let play = &state.items[MEDIA + 1];
            text!(
                &play.detail,
                left,
                cy - if compact { 0. } else { 10. },
                start - left - 5.,
                15.,
                Weight::SEMIBOLD,
                ink
            );
            if !compact {
                text!(
                    &play.badge,
                    left,
                    cy + 11.,
                    start - left - 5.,
                    13.,
                    Weight::NORMAL,
                    muted
                );
            }
            for i in MEDIA..MEDIA + 3 {
                let size = if narrow || compact { 32. } else { 40. };
                let cx = start + size / 2. + (i - MEDIA) as f32 * (size + 6.);
                let primary = i == MEDIA + 1;
                let selected = i == state.selected;
                let hover = state.hovered_row == Some(i);
                if selected {
                    fill_circle(pm, s, cx, cy, size / 2. + 3., accent);
                    fill_circle(pm, s, cx, cy, size / 2. + 1.5, t.bg);
                }
                if primary || hover {
                    fill_circle(
                        pm,
                        s,
                        cx,
                        cy,
                        size / 2.,
                        if primary { accent } else { t.fg.alpha(0.11) },
                    );
                }
                self.draw_icon_centered(
                    pm,
                    s,
                    &state.items[i].icon,
                    22.,
                    cx,
                    cy,
                    if primary { t.bg } else { t.fg },
                );
                hits.targets.push((
                    LogicalRect {
                        x: cx - size / 2.,
                        y: cy - size / 2.,
                        w: size,
                        h: size,
                    },
                    HitTarget::Row(i),
                ));
            }
        }
        let cy = y + h - 24. * k;
        let hint = match state.selected {
            0 if !state.sys.wifi.available => "Enter for Wi-Fi settings",
            1 if !state.sys.bluetooth.available => "Enter for Bluetooth settings",
            0 | 1 => "Space to toggle",
            VOLUME if !state.levels.volume_available => "Enter for audio settings",
            LIGHT if !state.levels.brightness_available => "Enter for display settings",
            VOLUME => "← → Adjust   ·   Space to mute",
            LIGHT => "← → Adjust brightness",
            5..=7 if !state.shell_online => "Shell unavailable",
            _ => "Enter to activate",
        };
        let status = state.effects.status();
        let label = status.as_deref().unwrap_or(hint);
        let tone = if status.is_some() { ink } else { muted };
        if !narrow {
            self.draw_icon_centered(pm, s, "search", 17., x + 12., cy, muted);
            text!(
                "Type to search",
                x + 29.,
                cy,
                146.,
                13.,
                Weight::NORMAL,
                muted
            );
        }
        let available = if narrow { w - 40. } else { w - 200. };
        let tw = self
            .measure_text(s, label, &font, 13., Weight::MEDIUM, None)
            .min(available);
        text!(
            label,
            right - 41. - tw,
            cy,
            tw + 1.,
            13.,
            Weight::MEDIUM,
            tone
        );
        self.draw_icon_centered(pm, s, "keyboard", 20., right - 15., cy, muted);
        hits.targets.push((
            LogicalRect {
                x: right - 32.,
                y: cy - 15.,
                w: 32.,
                h: 30.,
            },
            HitTarget::ToggleHelp,
        ));
    }
}
