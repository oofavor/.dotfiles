use super::layout::{FOOTER_H, INPUT_H};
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
        frame: &crate::motion::Frame,
    ) {
        let t = &state.theme;
        let font = self.sans_family.clone();
        let narrow = layout.sheet_w < 590;
        let x = SHADOW_PAD_X as f32 + 12.;
        let y = (SHADOW_PAD_TOP + INPUT_H) as f32;
        let w = layout.sheet_w as f32 - 24.;
        let right = x + w - 10.;
        let gap = 6.;
        let col = (w - gap * 2.) / 3.;
        let media = state.items.len() > MEDIA;
        // Keep the controls stationary when a player appears or disappears.
        let k = (layout.sheet_h - INPUT_H - FOOTER_H) as f32 / 390.;
        let compact = k < 0.82;
        let card_bg = t.fg.alpha(if t.is_light { 0.028 } else { 0.032 });
        let card_border = t.fg.alpha(if t.is_light { 0.065 } else { 0.055 });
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
        // Strictly separate keyboard focus (accent outline + subtle tint) from enabled state
        // (neutral elevated surface + accented switch/checkmark) so only ONE control looks focused.
        let card = |pm: &mut Pixmap, hits: &mut HitMap, i: usize, r: LogicalRect, enabled: bool| {
            let selected = state.selected == i;
            let hovered = state.hovered_row == Some(i);
            let fill = if selected {
                t.selection()
            } else if hovered {
                t.fg.alpha(0.06)
            } else if enabled {
                t.fg.alpha(if t.is_light { 0.05 } else { 0.052 })
            } else {
                card_bg
            };
            fill_rounded_rect(pm, s, r.x, r.y, r.w, r.h, 9., fill);
            if selected {
                stroke_rounded_rect(
                    pm,
                    s,
                    r.x + 0.75,
                    r.y + 0.75,
                    r.w - 1.5,
                    r.h - 1.5,
                    8.25,
                    1.4,
                    t.accent.alpha(0.58),
                );
            } else {
                let border = if enabled {
                    t.fg.alpha(if t.is_light { 0.11 } else { 0.095 })
                } else {
                    card_border
                };
                stroke_rounded_rect(pm, s, r.x + 0.5, r.y + 0.5, r.w - 1., r.h - 1., 8.5, 1., border);
            }
            hits.targets.push((r, HitTarget::Row(i)));
        };
        let icon = |renderer: &mut Self, pm: &mut Pixmap, i: usize, left: f32, cy: f32| {
            let item = &state.items[i];
            let color = if state.selected == i {
                t.accent
            } else {
                t.fg.alpha(0.84)
            };
            renderer.draw_icon_centered(pm, s, item.fallback_icon(), 18., left + 10., cy, color);
        };
        let header = y + 32. * k;
        let stats = &state.stats;
        let clock = if stats.time.is_empty() {
            "Folio"
        } else {
            &stats.time
        };
        text!(clock, x + 6., header, 82., 22., Weight::MEDIUM, t.text_strong);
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
                self.draw_icon_centered(pm, s, symbol, 15.5, edge + 9., header, t.dim);
                text!(
                    if value.is_empty() { "-" } else { value },
                    edge + 24.,
                    header,
                    space - 24.,
                    12.5,
                    Weight::NORMAL,
                    t.dim
                );
            }
        }
        text!(
            &stats.date,
            x + 88.,
            header,
            (edge - x - 94.).max(40.),
            13.,
            Weight::NORMAL,
            t.dim
        );
        for (title, offset) in [
            ("Overview", 72.),
            ("Sound & display", 164.),
            ("Quick settings", 266.),
        ] {
            text!(
                title,
                x + 4.,
                y + offset * k,
                w - 8.,
                12.,
                Weight::MEDIUM,
                t.dim
            );
        }
        for i in 0..3 {
            let item = &state.items[i];
            let r = LogicalRect {
                x: x + i as f32 * (col + gap),
                y: y + 86. * k,
                w: col,
                h: 58. * k,
            };
            card(pm, hits, i, r, false);
            let cy = r.y + r.h / 2.;
            let mut left = r.x + 11.;
            if !narrow {
                icon(self, pm, i, left, cy);
                left += 32.;
            }
            let mut width = r.x + r.w - 10. - left;
            if !narrow && !compact {
                self.draw_icon_centered(pm, s, "chevron_right", 15., r.x + r.w - 15., cy, t.dim.alpha(0.8));
                width -= 18.;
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
                    if narrow { 13. } else { 14. },
                    Weight::MEDIUM,
                    if state.selected == i { t.text_strong } else { t.fg }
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
                        t.secondary,
                    );
                    left += 11.;
                    width -= 11.;
                }
                if i == 0 && !narrow && !item.badge.is_empty() {
                    let tw = self.measure_text(s, &item.badge, &font, 12.5, Weight::NORMAL, None);
                    if self.measure_text(s, &detail, &font, 12.5, Weight::NORMAL, None) + tw + 16.
                        < width
                    {
                        detail.push_str(" · ");
                        detail.push_str(&item.badge);
                    }
                }
                text!(&detail, left, cy + 10., width, 12.5, Weight::NORMAL, t.dim);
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
        // Group Volume and Brightness inside one calm shared surface with an inner hairline
        // to cut box-border density while preserving full keyboard focus clarity per row.
        let slider_y0 = y + 178. * k;
        let slider_row_h = 34. * k;
        let slider_box = LogicalRect {
            x,
            y: slider_y0,
            w,
            h: slider_row_h * 2.,
        };
        fill_rounded_rect(pm, s, slider_box.x, slider_box.y, slider_box.w, slider_box.h, 9., card_bg);
        stroke_rounded_rect(
            pm,
            s,
            slider_box.x + 0.5,
            slider_box.y + 0.5,
            slider_box.w - 1.,
            slider_box.h - 1.,
            8.5,
            1.,
            card_border,
        );
        super::primitives::fill_rect(
            pm,
            s,
            slider_box.x + 12.,
            slider_y0 + slider_row_h,
            slider_box.w - 24.,
            1.,
            t.fg.alpha(0.055),
        );
        for i in VOLUME..=LIGHT {
            let item = &state.items[i];
            let r = LogicalRect {
                x,
                y: slider_y0 + (i - VOLUME) as f32 * slider_row_h,
                w,
                h: slider_row_h,
            };
            let selected = state.selected == i;
            let hovered = state.hovered_row == Some(i);
            if selected {
                fill_rounded_rect(pm, s, r.x + 1., r.y + 1., r.w - 2., r.h - 2., 8., t.selection());
                stroke_rounded_rect(
                    pm,
                    s,
                    r.x + 1.,
                    r.y + 1.,
                    r.w - 2.,
                    r.h - 2.,
                    7.5,
                    1.4,
                    t.accent.alpha(0.58),
                );
            } else if hovered {
                fill_rounded_rect(pm, s, r.x + 1., r.y + 1., r.w - 2., r.h - 2., 8., t.fg.alpha(0.05));
            }
            hits.targets.push((r, HitTarget::Row(i)));
            let cy = r.y + r.h / 2.;
            icon(self, pm, i, x + 11., cy);
            let bx = x + if narrow { 44. } else { w * 0.48 };
            let end = right - 54.;
            if !narrow {
                text!(
                    &item.name,
                    x + 43.,
                    cy,
                    102.,
                    14.,
                    Weight::MEDIUM,
                    if selected { t.text_strong } else { t.fg }
                );
                text!(
                    &item.detail,
                    x + 150.,
                    cy,
                    (bx - x - 166.).max(20.),
                    12.5,
                    Weight::NORMAL,
                    t.dim
                );
            }
            let mut badge_label = item.badge.clone();
            if let Some((kind, value)) = state.dashboard_level(i) {
                let anim_val = if i == VOLUME && frame.vol_level >= 0.0 {
                    frame.vol_level
                } else if i == LIGHT && frame.bri_level >= 0.0 {
                    frame.bri_level
                } else {
                    value as f32
                };
                if !(i == VOLUME && state.levels.muted) {
                    badge_label = format!("{}%", anim_val.round().clamp(0., 100.) as i32);
                }
                Self::draw_level_track(
                    pm,
                    s,
                    t,
                    bx,
                    r.y,
                    end - bx,
                    r.h,
                    anim_val,
                    i == VOLUME && state.levels.muted,
                    selected,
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
            let tw = self.measure_text(s, &badge_label, &font, 12.5, Weight::NORMAL, None);
            text!(
                &badge_label,
                right - tw,
                cy,
                tw + 1.,
                12.5,
                Weight::NORMAL,
                if selected { t.fg } else { t.dim }
            );
        }
        for i in 5..MEDIA {
            let item = &state.items[i];
            let on = item.badge == "On" && state.shell_online;
            let r = LogicalRect {
                x: x + (i - 5) as f32 * (col + gap),
                y: y + 280. * k,
                w: col,
                h: 36. * k,
            };
            card(pm, hits, i, r, on);
            let cy = r.y + r.h / 2.;
            let left = if narrow {
                r.x + 10.
            } else {
                icon(self, pm, i, r.x + 11., cy);
                r.x + 43.
            };
            let name = if narrow {
                ["DND", "Night", "Awake"][i - 5]
            } else {
                &item.name
            };
            let sx = r.x + r.w - if narrow { 22. } else { 37. };
            text!(
                name,
                left,
                cy,
                (sx - left - 6.).max(20.),
                if narrow { 12.5 } else { 14. },
                Weight::MEDIUM,
                if state.selected == i {
                    t.text_strong
                } else {
                    t.fg
                }
            );
            if !state.shell_online {
                self.draw_icon_centered(pm, s, "remove", 15., sx + 5., cy, t.dim);
            } else if narrow {
                if on {
                    self.draw_icon_centered(pm, s, "check", 14.5, sx + 8., cy, t.accent);
                } else {
                    stroke_rounded_rect(
                        pm,
                        s,
                        sx + 4.5,
                        cy - 4.5,
                        9.,
                        9.,
                        4.5,
                        1.1,
                        t.dim.alpha(0.55),
                    );
                }
            } else {
                fill_rounded_rect(
                    pm,
                    s,
                    sx,
                    cy - 7.,
                    26.,
                    14.,
                    7.,
                    if on { t.accent } else { t.fg.alpha(0.18) },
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
            let cy = y + 362. * k;
            let start = right - 108.;
            let play = &state.items[MEDIA + 1];
            if !compact {
                text!(
                    "Now playing",
                    x + 4.,
                    y + 332. * k,
                    w - 8.,
                    12.,
                    Weight::MEDIUM,
                    t.dim
                );
            }
            let mr = LogicalRect {
                x,
                y: cy - 18. * k,
                w,
                h: 36. * k,
            };
            fill_rounded_rect(pm, s, mr.x, mr.y, mr.w, mr.h, 9., card_bg);
            stroke_rounded_rect(
                pm,
                s,
                mr.x + 0.5,
                mr.y + 0.5,
                mr.w - 1.,
                mr.h - 1.,
                8.5,
                1.,
                card_border,
            );
            self.draw_icon_centered(pm, s, "music_note", 18., x + 21., cy, t.dim);
            let avail = (start - x - 50.).max(40.);
            let (track, track_w) =
                self.elide_text(s, &play.detail, &font, 13.5, Weight::MEDIUM, avail);
            self.draw_text(
                pm,
                s,
                &track,
                &font,
                13.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.fg,
                x + 43.,
                cy - 13.5 * 0.625,
                avail + 1.,
                true,
            );
            if !play.badge.is_empty() && track_w + 26. < avail {
                let artist_text = format!(" · {}", play.badge);
                let artist_avail = avail - track_w;
                text!(
                    &artist_text,
                    x + 43. + track_w,
                    cy,
                    artist_avail,
                    12.5,
                    Weight::NORMAL,
                    t.dim
                );
            }
            for i in MEDIA..MEDIA + 3 {
                let cx = start + 18. + (i - MEDIA) as f32 * 36.;
                let btn = LogicalRect {
                    x: cx - 16.,
                    y: cy - 14.,
                    w: 32.,
                    h: 28.,
                };
                let selected = state.selected == i;
                let hovered = state.hovered_row == Some(i);
                if selected || hovered {
                    fill_rounded_rect(
                        pm,
                        s,
                        btn.x,
                        btn.y,
                        btn.w,
                        btn.h,
                        7.,
                        if selected { t.selection() } else { t.fg.alpha(0.06) },
                    );
                }
                hits.targets.push((btn, HitTarget::Row(i)));
                self.draw_icon_centered(
                    pm,
                    s,
                    &state.items[i].icon,
                    18.,
                    cx,
                    cy,
                    if selected { t.accent } else { t.fg },
                );
            }
        }
    }
}
