use super::layout::{FOOTER_H, INPUT_H};
use super::primitives::{draw_icon_tile, fill_circle, fill_rounded_rect, semantic_icon_tile};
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
        let narrow = layout.sheet_w < 590;
        let x = SHADOW_PAD_X as f32 + 8.;
        let y = (SHADOW_PAD_TOP + INPUT_H) as f32;
        let w = layout.sheet_w as f32 - 16.;
        let right = x + w - 10.;
        let col = w / 3.;
        let media = state.items.len() > MEDIA;
        // Keep the controls stationary when a player appears or disappears.
        let k = (layout.sheet_h - INPUT_H - FOOTER_H) as f32 / 390.;
        let compact = k < 0.82;
        macro_rules! text {
            ($str:expr,$x:expr,$cy:expr,$width:expr,$sz:expr,$weight:expr,$color:expr) => {{
                let (label, _) = self.elide_text(s, $str, &font, $sz, $weight, $width);
                self.draw_text(
                    pm,
                    s,
                    &label,
                    &font,
                    $sz,
                    $weight,
                    Style::Normal,
                    None,
                    $color,
                    $x,
                    $cy - $sz * 0.625,
                    $width + 1.,
                    true,
                );
            }};
        }
        let row = |pm: &mut Pixmap, hits: &mut HitMap, i: usize, r: LogicalRect| {
            let selected = state.selected == i;
            if selected || state.hovered_row == Some(i) {
                let a = if !selected {
                    0.05
                } else if t.is_light {
                    0.09
                } else {
                    0.11
                };
                let fill = if selected { state.appearance.selection(t) } else { t.fg.alpha(a) };
                fill_rounded_rect(pm, s, r.x, r.y, r.w, r.h, state.appearance.metrics().selection, fill);
            }
            hits.targets.push((r, HitTarget::Row(i)));
        };
        let icon = |renderer: &mut Self, pm: &mut Pixmap, i: usize, left: f32, cy: f32| {
            let item = &state.items[i];
            if state.appearance.trial() {
                renderer.draw_icon_centered(pm, s, item.fallback_icon(), 19., left + 11., cy, t.fg);
                return;
            }
            let (bg, border, color) = semantic_icon_tile(item, t.is_light, false);
            draw_icon_tile(pm, s, left, cy - 11., 22., bg, border);
            renderer.draw_icon_centered(pm, s, item.fallback_icon(), 16., left + 11., cy, color);
        };
        let header = y + 28. * k;
        let stats = &state.stats;
        let clock = if stats.time.is_empty() {
            "Folio"
        } else {
            &stats.time
        };
        self.draw_icon_centered(pm, s, "schedule", 17., x + 21., header, t.dim);
        text!(clock, x + 45., header, 70., 14.5, Weight::MEDIUM, t.fg);
        let mut edge = right;
        if !narrow {
            for (symbol, value, space) in [
                ("thermostat", &stats.temperature, 71.),
                ("storage", &stats.memory, 105.),
                ("memory", &stats.cpu, 70.),
            ] {
                if value.is_empty() && symbol == "thermostat" {
                    continue;
                }
                edge -= space;
                self.draw_icon_centered(pm, s, symbol, 17., edge + 9., header, t.dim);
                text!(
                    if value.is_empty() { "—" } else { value },
                    edge + 24.,
                    header,
                    space - 24.,
                    13.,
                    Weight::NORMAL,
                    t.dim
                );
            }
        }
        text!(
            &stats.date,
            x + 101.,
            header,
            edge - x - 107.,
            13.,
            Weight::NORMAL,
            t.dim
        );
        for (title, offset) in [
            ("Overview", 78.),
            ("Sound & display", 168.),
            ("Quick settings", 268.),
        ] {
            text!(
                title,
                x + 10.,
                y + offset * k,
                w - 20.,
                12.5,
                Weight::MEDIUM,
                t.dim
            );
        }
        for i in 0..3 {
            let item = &state.items[i];
            let r = LogicalRect {
                x: x + i as f32 * col,
                y: y + 91. * k,
                w: col - 2.,
                h: 61. * k,
            };
            row(pm, hits, i, r);
            let cy = r.y + r.h / 2.;
            let mut left = r.x + 10.;
            if !narrow {
                icon(self, pm, i, left, cy);
                left += 35.;
            }
            let mut width = r.x + r.w - 9. - left;
            if !narrow && !compact {
                self.draw_icon_centered(pm, s, "chevron_right", 16., r.x + r.w - 17., cy, t.dim);
                width -= 20.;
            }
            let mut detail = item.detail.clone();
            if i == 2 && !item.badge.is_empty() {
                let pct = item.badge.split(" · ").next().unwrap_or_default();
                detail = if narrow {
                    pct.into()
                } else {
                    format!("{detail} · {pct}")
                };
            }
            if narrow
                && i == 1
                && let Some((name, battery)) = detail.rsplit_once(" · ")
                && battery.ends_with('%')
            {
                detail = name.into();
            }
            if !compact {
                text!(
                    &item.name,
                    left,
                    cy - 10.,
                    width,
                    if narrow { 13. } else { 14.5 },
                    Weight::MEDIUM,
                    t.fg
                );
                let online = match i {
                    0 => state.sys.wifi.enabled && !state.sys.wifi.active.is_empty(),
                    1 => state.sys.bluetooth.devices.iter().any(|d| d.connected),
                    _ => false,
                };
                if online && !narrow {
                    fill_circle(
                        pm,
                        s,
                        left + 3.,
                        cy + 10.,
                        2.6,
                        crate::config::Rgba::from_hex(if t.is_light {
                            "#138047"
                        } else {
                            "#55d995"
                        }),
                    );
                    left += 12.;
                    width -= 12.;
                }
                if i == 0 && !narrow && !item.badge.is_empty() {
                    let tw = self.measure_text(s, &item.badge, &font, 13., Weight::NORMAL, None);
                    if self.measure_text(s, &detail, &font, 13., Weight::NORMAL, None) + tw + 18.
                        < width
                    {
                        detail.push_str(" · ");
                        detail.push_str(&item.badge);
                    }
                }
                text!(&detail, left, cy + 10., width, 13., Weight::NORMAL, t.dim);
            } else {
                text!(
                    if narrow { &item.name } else { &detail },
                    left,
                    cy,
                    width,
                    13.,
                    Weight::MEDIUM,
                    t.fg
                );
            }
        }
        for i in VOLUME..=LIGHT {
            let item = &state.items[i];
            let r = LogicalRect {
                x,
                y: y + (181. + (i - VOLUME) as f32 * 36.) * k,
                w,
                h: 36. * k,
            };
            row(pm, hits, i, r);
            let cy = r.y + r.h / 2.;
            icon(self, pm, i, x + 10., cy);
            let bx = x + if narrow { 45. } else { w * 0.50 };
            let end = right - 58.;
            if !narrow {
                text!(&item.name, x + 45., cy, 108., 14.5, Weight::MEDIUM, t.fg);
                text!(
                    &item.detail,
                    x + 158.,
                    cy,
                    bx - x - 175.,
                    13.,
                    Weight::NORMAL,
                    t.dim
                );
            }
            if let Some((kind, value)) = state.dashboard_level(i) {
                Self::draw_level_track(
                    pm,
                    s,
                    t,
                    bx,
                    r.y,
                    end - bx,
                    r.h,
                    value,
                    i == VOLUME && state.levels.muted,
                    i == state.selected,
                );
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
            let tw = self.measure_text(s, &item.badge, &font, 13., Weight::NORMAL, None);
            text!(
                &item.badge,
                right - tw,
                cy,
                tw + 1.,
                13.,
                Weight::NORMAL,
                t.dim
            );
        }
        for i in 5..MEDIA {
            let item = &state.items[i];
            let r = LogicalRect {
                x: x + (i - 5) as f32 * col,
                y: y + 281. * k,
                w: col - 2.,
                h: 36. * k,
            };
            row(pm, hits, i, r);
            let cy = r.y + r.h / 2.;
            let left = if narrow {
                r.x + 10.
            } else {
                icon(self, pm, i, r.x + 10., cy);
                r.x + 45.
            };
            let name = if narrow {
                ["Quiet", "Night", "Awake"][i - 5]
            } else {
                &item.name
            };
            let on = item.badge == "On";
            let sx = r.x + r.w - if narrow { 19. } else { 36. };
            text!(
                name,
                left,
                cy,
                sx - left - 5.,
                if narrow { 13. } else { 14.5 },
                Weight::MEDIUM,
                t.fg
            );
            if !state.shell_online {
                self.draw_icon_centered(pm, s, "remove", 16., sx + 5., cy, t.dim);
            } else if narrow {
                fill_circle(pm, s, sx + 3., cy, 3., if on { t.accent } else { t.dim });
            } else {
                fill_rounded_rect(
                    pm,
                    s,
                    sx,
                    cy - 7.,
                    26.,
                    14.,
                    7.,
                    if on { t.accent } else { t.fg.alpha(0.19) },
                );
                fill_circle(
                    pm,
                    s,
                    sx + if on { 19. } else { 7. },
                    cy,
                    5.,
                    if on { t.bg } else { t.fg },
                );
            }
        }
        if media {
            let cy = y + 361. * k;
            let start = right - 112.;
            let play = &state.items[MEDIA + 1];
            if !compact {
                text!(
                    "Now playing",
                    x + 10.,
                    y + 332. * k,
                    w - 20.,
                    12.5,
                    Weight::MEDIUM,
                    t.dim
                );
            }
            self.draw_icon_centered(pm, s, "music_note", 18., x + 21., cy, t.dim);
            let title = if play.badge.is_empty() {
                play.detail.clone()
            } else {
                format!("{} · {}", play.detail, play.badge)
            };
            text!(
                &title,
                x + 45.,
                cy,
                start - x - 50.,
                14.,
                Weight::MEDIUM,
                t.fg
            );
            for i in MEDIA..MEDIA + 3 {
                let cx = start + 18. + (i - MEDIA) as f32 * 38.;
                row(
                    pm,
                    hits,
                    i,
                    LogicalRect {
                        x: cx - 18.,
                        y: cy - 16.,
                        w: 36.,
                        h: 32.,
                    },
                );
                self.draw_icon_centered(pm, s, &state.items[i].icon, 20., cx, cy, t.fg);
            }
        }
    }
}
