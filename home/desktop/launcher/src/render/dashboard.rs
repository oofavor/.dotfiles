use super::layout::{FOOTER_H, INPUT_H};
use super::primitives::{draw_media_glyph, fill_circle, fill_rounded_rect, stroke_rounded_rect};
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
        let right = x + w;
        let inner_right = right - 12.;
        let gap = 6.;
        let col = (w - gap * 2.) / 3.;
        let media = state.items.len() > MEDIA;
        // Keep the controls stationary when a player appears or disappears.
        let k = (layout.sheet_h - INPUT_H - FOOTER_H) as f32 / 390.;
        let compact = k < 0.82;
        let card_bg = t.fg.alpha(if t.is_light { 0.028 } else { 0.032 });
        let card_border = t.fg.alpha(if t.is_light { 0.065 } else { 0.055 });
        let focus_fill = t.selection().mix(t.accent, 0.05);
        let focus_border = t.accent.alpha(0.55);
        let switch_off_fill = t.fg.alpha(0.24);
        let switch_off_border = t.fg.alpha(0.32);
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
        // Calm 2-signal card focus (tinted fill + crisp 1.5px accent border) matching macOS/Linear bento cards.
        let card = |pm: &mut Pixmap, hits: &mut HitMap, i: usize, r: LogicalRect, bordered: bool| {
            let selected = state.selected == i;
            let hovered = state.hovered_row == Some(i);
            let fill = if selected {
                focus_fill
            } else if hovered {
                t.fg.alpha(0.06)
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
                    1.5,
                    focus_border,
                );
            } else if bordered {
                stroke_rounded_rect(pm, s, r.x + 0.5, r.y + 0.5, r.w - 1., r.h - 1., 8.5, 1., card_border);
            }
            hits.targets.push((r, HitTarget::Row(i)));
        };
        let icon = |renderer: &mut Self, pm: &mut Pixmap, i: usize, left: f32, cy: f32| {
            let item = &state.items[i];
            let sym = item.fallback_icon();
            let color = if state.selected == i {
                t.accent
            } else {
                t.fg.alpha(0.84)
            };
            // Optically balance speaker glyph (smaller inner bbox in Material Symbols) against sun glyph.
            let icon_sz = if matches!(sym, "volume_up" | "volume_down" | "volume_off" | "volume_mute") {
                20.5
            } else {
                18.0
            };
            renderer.draw_icon_centered(pm, s, sym, icon_sz, left + 10., cy, color);
        };
        let header = y + 30. * k;
        let stats = &state.stats;
        let clock = if stats.time.is_empty() {
            "Folio"
        } else {
            &stats.time
        };
        let clock_sz = if narrow { 19.5 } else { 22. };
        let clock_w = self.measure_text(s, clock, &font, clock_sz, Weight::MEDIUM, None);
        text!(clock, x, header, clock_w + 4., clock_sz, Weight::MEDIUM, t.text_strong);
        // Align date and stat readouts onto the clock's typographic baseline rather than geometric center.
        let baseline_cy = header + if narrow { 2.5 } else { 3.0 };
        let mut edge = right;
        if !narrow {
            // Lay out stats right-to-left using measured widths for uniform 16px rhythm flush with x + w.
            for (symbol, value) in [
                ("thermostat", &stats.temperature),
                ("storage", &stats.memory),
                ("memory", &stats.cpu),
            ] {
                if value.is_empty() && symbol == "thermostat" {
                    continue;
                }
                let val_str = if value.is_empty() { "-" } else { value.as_str() };
                let vw = self.measure_text(s, val_str, &font, 12.5, Weight::NORMAL, None);
                let item_w = 15.5 + 5. + vw;
                edge -= item_w;
                self.draw_icon_centered(pm, s, symbol, 15.5, edge + 7.75, baseline_cy, t.dim.mix(t.fg, 0.22));
                text!(
                    val_str,
                    edge + 20.5,
                    baseline_cy,
                    vw + 2.,
                    12.5,
                    Weight::NORMAL,
                    t.dim.mix(t.fg, 0.22)
                );
                edge -= 16.;
            }
        } else {
            // Preserve live system metrics WITH their identifying icons on narrow viewports.
            let mem_short = stats.memory.replace(" GiB", "G").replace(" MiB", "M");
            let narrow_stats = [
                ("thermostat", stats.temperature.as_str()),
                ("storage", mem_short.as_str()),
                ("memory", stats.cpu.as_str()),
            ];
            for (symbol, val) in narrow_stats {
                if val.is_empty() {
                    continue;
                }
                let vw = self.measure_text(s, val, &font, 11.0, Weight::NORMAL, None);
                let item_w = 12.5 + 3. + vw;
                if edge - item_w < x + clock_w + 78. {
                    break;
                }
                edge -= item_w;
                self.draw_icon_centered(pm, s, symbol, 12.5, edge + 6.25, baseline_cy, t.dim.mix(t.fg, 0.22));
                text!(
                    val,
                    edge + 15.5,
                    baseline_cy,
                    vw + 2.,
                    11.0,
                    Weight::NORMAL,
                    t.dim.mix(t.fg, 0.22)
                );
                edge -= 8.;
            }
        }
        let date_str = if narrow {
            compact_date(&stats.date)
        } else {
            stats.date.clone()
        };
        let date_x = x + clock_w + (if narrow { 8. } else { 12. });
        text!(
            &date_str,
            date_x,
            baseline_cy,
            (edge - date_x - 4.).max(36.),
            if narrow { 11.5 } else { 13. },
            Weight::NORMAL,
            t.dim.mix(t.fg, 0.22)
        );
        // Drop the generic "Overview" heading — top status tiles are self-evident.
        let sound_lbl_y = y + 144. * k;
        let quick_lbl_y = y + 250. * k;
        for (title, ly) in [
            ("Sound & display", sound_lbl_y),
            ("Quick settings", quick_lbl_y),
        ] {
            text!(
                title,
                x,
                ly,
                w,
                12.,
                Weight::SEMIBOLD,
                t.dim.mix(t.fg, 0.36)
            );
        }
        for i in 0..3 {
            let item = &state.items[i];
            let r = LogicalRect {
                x: x + i as f32 * (col + gap),
                y: y + 60. * k,
                w: col,
                h: 60. * k,
            };
            card(pm, hits, i, r, true);
            let cy = r.y + r.h / 2.;
            let mut left = r.x + 12.;
            if !narrow {
                icon(self, pm, i, left, cy);
                left += 30.;
            }
            let mut width = r.x + r.w - 10. - left;
            if !compact {
                if !narrow {
                    self.draw_icon_centered(
                        pm,
                        s,
                        "chevron_right",
                        15.,
                        r.x + r.w - 15.,
                        cy,
                        t.dim.alpha(0.8),
                    );
                    width -= 18.;
                } else {
                    self.draw_icon_centered(
                        pm,
                        s,
                        "chevron_right",
                        13.,
                        r.x + r.w - 11.,
                        cy - 10.,
                        t.dim.alpha(0.68),
                    );
                }
            }
            let mut detail = item.detail.clone();
            if i == 2 && !item.badge.is_empty() {
                let pct = item.badge.split(" · ").next().unwrap_or_default();
                let full_power = format!("{detail} · {pct}");
                if !narrow
                    || self.measure_text(s, &full_power, &font, 11.5, Weight::NORMAL, None)
                        <= width - 4.
                {
                    detail = full_power;
                } else {
                    detail = pct.into();
                }
            }
            if !compact {
                if narrow {
                    let sym = item.fallback_icon();
                    let icon_col = if state.selected == i { t.accent } else { t.fg.alpha(0.82) };
                    self.draw_icon_centered(pm, s, sym, 13.5, left + 6.5, cy - 10., icon_col);
                    let title_w = (width - 28.).max(24.);
                    text!(
                        &item.name,
                        left + 17.,
                        cy - 10.,
                        title_w,
                        12.5,
                        Weight::MEDIUM,
                        if state.selected == i { t.text_strong } else { t.fg }
                    );
                } else {
                    text!(
                        &item.name,
                        left,
                        cy - 10.,
                        width.max(24.),
                        14.,
                        Weight::MEDIUM,
                        if state.selected == i { t.text_strong } else { t.fg }
                    );
                }
                let online = match i {
                    0 => state.sys.wifi.enabled && !state.sys.wifi.active.is_empty(),
                    1 => state.sys.bluetooth.devices.iter().any(|d| d.connected),
                    _ => false,
                };
                if online {
                    let dot_r = if narrow { 2.2 } else { 2.6 };
                    let dot_step = if narrow { 8. } else { 11. };
                    fill_circle(
                        pm,
                        s,
                        left + dot_r,
                        cy + 10.,
                        dot_r,
                        t.secondary,
                    );
                    left += dot_step;
                    width -= dot_step;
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
                if narrow
                    && i == 1
                    && self.measure_text(s, &detail, &font, 11.5, Weight::NORMAL, None) > width
                    && let Some((head, _)) = detail.split_once(" · ")
                {
                    detail = head.to_string();
                }
                text!(
                    &detail,
                    left,
                    cy + 10.,
                    width,
                    if narrow { 11.5 } else { 12.5 },
                    Weight::NORMAL,
                    t.dim.mix(t.fg, 0.14)
                );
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
        let slider_y0 = y + 158. * k;
        let slider_row_h = 36. * k;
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
            t.fg.alpha(0.06),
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
                fill_rounded_rect(pm, s, r.x + 1., r.y + 1., r.w - 2., r.h - 2., 8., focus_fill);
                stroke_rounded_rect(
                    pm,
                    s,
                    r.x + 0.75,
                    r.y + 0.75,
                    r.w - 1.5,
                    r.h - 1.5,
                    8.0,
                    1.5,
                    focus_border,
                );
            } else if hovered {
                fill_rounded_rect(pm, s, r.x + 1., r.y + 1., r.w - 2., r.h - 2., 8., t.fg.alpha(0.05));
            }
            hits.targets.push((r, HitTarget::Row(i)));
            let cy = r.y + r.h / 2.;
            icon(self, pm, i, x + 12., cy);
            let bx = x + if narrow { 112. } else { w * 0.48 };
            let end = inner_right - 46.;
            if narrow {
                // Keep slider identity explicit on narrow layouts.
                text!(
                    &item.name,
                    x + 38.,
                    cy,
                    68.,
                    12.5,
                    Weight::MEDIUM,
                    if selected { t.text_strong } else { t.fg }
                );
            } else {
                text!(
                    &item.name,
                    x + 42.,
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
                    t.dim.mix(t.fg, 0.14)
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
                inner_right - tw,
                cy,
                tw + 1.,
                12.5,
                Weight::NORMAL,
                if selected { t.text_strong } else { t.dim.mix(t.fg, 0.16) }
            );
        }
        let quick_h = if narrow { 52. * k } else { 40. * k };
        let quick_y = y + 264. * k;
        for i in 5..MEDIA {
            let item = &state.items[i];
            let on = item.badge == "On" && state.shell_online;
            let r = LogicalRect {
                x: x + (i - 5) as f32 * (col + gap),
                y: quick_y,
                w: col,
                h: quick_h,
            };
            card(pm, hits, i, r, false);
            if narrow {
                // Two-row narrow Quick Settings tile: recognizable pill switch on top right,
                // clear icon on top left, and unabbreviated label along the bottom.
                let top_cy = r.y + r.h * 0.34;
                let bot_cy = r.y + r.h * 0.74;
                let icon_col = if state.selected == i {
                    t.accent
                } else if on {
                    t.fg
                } else {
                    t.dim.mix(t.fg, 0.22)
                };
                self.draw_icon_centered(pm, s, item.fallback_icon(), 16.5, r.x + 20., top_cy, icon_col);
                let sw_w = 24.;
                let sw_h = 14.;
                let sx = r.x + r.w - sw_w - 10.;
                if !state.shell_online {
                    self.draw_icon_centered(pm, s, "remove", 14., sx + 10., top_cy, t.dim);
                } else {
                    fill_rounded_rect(
                        pm,
                        s,
                        sx,
                        top_cy - sw_h * 0.5,
                        sw_w,
                        sw_h,
                        sw_h * 0.5,
                        if on { t.accent } else { switch_off_fill },
                    );
                    if !on {
                        stroke_rounded_rect(
                            pm,
                            s,
                            sx + 0.5,
                            top_cy - sw_h * 0.5 + 0.5,
                            sw_w - 1.0,
                            sw_h - 1.0,
                            sw_h * 0.5 - 0.5,
                            1.0,
                            switch_off_border,
                        );
                    }
                    fill_circle(
                        pm,
                        s,
                        sx + if on { sw_w - 7. } else { 7. },
                        top_cy,
                        4.8,
                        if on { t.bg } else { t.fg },
                    );
                }
                let label = ["Do not disturb", "Night light", "Keep awake"][i - 5];
                text!(
                    label,
                    r.x + 12.,
                    bot_cy,
                    r.w - 22.,
                    11.5,
                    Weight::MEDIUM,
                    if state.selected == i { t.text_strong } else { t.fg }
                );
            } else {
                let cy = r.y + r.h / 2.;
                icon(self, pm, i, r.x + 12., cy);
                let left = r.x + 42.;
                let sx = r.x + r.w - 38.;
                text!(
                    &item.name,
                    left,
                    cy,
                    (sx - left - 6.).max(20.),
                    14.,
                    Weight::MEDIUM,
                    if state.selected == i { t.text_strong } else { t.fg }
                );
                if !state.shell_online {
                    self.draw_icon_centered(pm, s, "remove", 15., sx + 5., cy, t.dim);
                } else {
                    fill_rounded_rect(
                        pm,
                        s,
                        sx,
                        cy - 7.,
                        26.,
                        14.,
                        7.,
                        if on { t.accent } else { switch_off_fill },
                    );
                    if !on {
                        stroke_rounded_rect(
                            pm,
                            s,
                            sx + 0.5,
                            cy - 6.5,
                            25.0,
                            13.0,
                            6.5,
                            1.0,
                            switch_off_border,
                        );
                    }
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
        }
        if media {
            // Frame Now Playing inside a calm matching card aligned to x..x+w so its left edge
            // and icon center match every tile above it.
            let media_y = quick_y + quick_h + (if narrow { 12. } else { 14. }) * k;
            let media_h = (if narrow { 40. } else { 42. }) * k;
            fill_rounded_rect(pm, s, x, media_y, w, media_h, 9., card_bg);
            stroke_rounded_rect(
                pm,
                s,
                x + 0.5,
                media_y + 0.5,
                w - 1.0,
                media_h - 1.0,
                8.5,
                1.0,
                card_border,
            );
            let cy = media_y + media_h * 0.5;
            let start = inner_right - 104.;
            let play = &state.items[MEDIA + 1];
            self.draw_icon_centered(pm, s, "music_note", 18., x + 22., cy, t.dim.mix(t.fg, 0.18));
            let text_x = x + 42.;
            let avail = (start - text_x - 10.).max(40.);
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
                text_x,
                cy - 13.5 * 0.625,
                avail + 1.,
                true,
            );
            if !play.badge.is_empty() && track_w + 26. < avail {
                let artist_text = format!(" · {}", play.badge);
                let artist_avail = avail - track_w;
                text!(
                    &artist_text,
                    text_x + track_w,
                    cy,
                    artist_avail,
                    12.5,
                    Weight::NORMAL,
                    t.dim.mix(t.fg, 0.14)
                );
            }
            for i in MEDIA..MEDIA + 3 {
                let cx = start + 16. + (i - MEDIA) as f32 * 36.;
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
                        if selected { focus_fill } else { t.fg.alpha(0.06) },
                    );
                }
                if selected {
                    stroke_rounded_rect(
                        pm,
                        s,
                        btn.x + 0.5,
                        btn.y + 0.5,
                        btn.w - 1.0,
                        btn.h - 1.0,
                        6.5,
                        1.0,
                        focus_border,
                    );
                }
                hits.targets.push((btn, HitTarget::Row(i)));
                let col = if selected { t.accent } else { t.fg };
                if !draw_media_glyph(pm, s, &state.items[i].icon, cx, cy, col) {
                    self.draw_icon_centered(
                        pm,
                        s,
                        &state.items[i].icon,
                        18.,
                        cx,
                        cy,
                        col,
                    );
                }
            }
        }
    }
}

fn compact_date(date: &str) -> String {
    let Some((weekday, rest)) = date.split_once(", ") else {
        return date.to_string();
    };
    let short_day: String = weekday.chars().take(3).collect();
    if let Some((month, day)) = rest.split_once(' ') {
        let short_mon: String = month.chars().take(3).collect();
        format!("{short_day}, {short_mon} {day}")
    } else {
        format!("{short_day}, {rest}")
    }
}
