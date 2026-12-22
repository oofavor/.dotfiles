use crate::presentation::DecodedImage;
use crate::config::Rgba;
use crate::presentation::{ItemKind, RowView};
#[cfg(feature="render-test")]
use crate::{layout::{SHADOW_PAD_TOP, SHADOW_PAD_X, compute_layout, sheet_top}, presentation::LauncherView, render::Renderer};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint, PixmapRef, Stroke,
    Transform,
};

#[allow(dead_code)]
pub(super) fn semantic_icon_tile(
    item: &RowView,
    is_light: bool,
    is_danger: bool,
) -> (Rgba, Option<Rgba>, Rgba) {
    let glass_tile = |dark_fg: &str, light_fg: &str| {
        let fg = Rgba::from_hex(if is_light { light_fg } else { dark_fg });
        let bg = fg.alpha(if is_light { 0.12 } else { 0.15 });
        let border = fg.alpha(if is_light { 0.24 } else { 0.26 });
        (bg, Some(border), fg)
    };
    if is_danger || item.confirm {
        return glass_tile("#ff6b6b", "#c92a2a");
    }
    if item.kind == ItemKind::Mode && item.connector() == Some("wifi") {
        return glass_tile("#69b1ff", "#1c64c7");
    }
    match item.fallback_icon() {
        "timer" | "play_arrow" | "pause" | "skip_next" | "energy_savings_leaf" => {
            glass_tile("#55d995", "#138047")
        }
        "wifi" | "wifi_off" | "wifi_1_bar" | "wifi_2_bar" | "wifi_lock" | "dns" | "lan" => {
            glass_tile("#69b1ff", "#1c64c7")
        }
        "bluetooth" | "bluetooth_connected" | "bluetooth_disabled" | "headphones" | "keyboard" => {
            glass_tile("#7aa2ff", "#2b56c5")
        }
        "palette" | "dark_mode" | "contrast" => glass_tile("#b6a0ff", "#6538d4"),
        "calculate" | "speed" | "bolt" => glass_tile("#ffaa66", "#c25114"),
        "notifications" | "mark_email_unread" | "drafts" | "do_not_disturb_on" | "delete"
        | "delete_sweep" => glass_tile("#ff7a93", "#be2847"),
        "content_paste" | "content_copy" | "edit_note" | "link" | "image" | "add" => {
            glass_tile("#56d6c4", "#127d6e")
        }
        "folder" if item.kind == ItemKind::File => glass_tile("#f0b36a", "#b86b15"),
        "terminal" | "code" | "folder" => {
            if is_light {
                (
                    Rgba::new(0, 0, 0, 14),
                    Some(Rgba::new(0, 0, 0, 28)),
                    Rgba::from_hex("#2d2c29"),
                )
            } else {
                (
                    Rgba::new(255, 255, 255, 16),
                    Some(Rgba::new(255, 255, 255, 32)),
                    Rgba::from_hex("#d4d4dc"),
                )
            }
        }
        _ => match item.kind {
            ItemKind::Window => glass_tile("#69b1ff", "#1c64c7"),
            ItemKind::Command => glass_tile("#ff8a75", "#c63b2b"),
            ItemKind::Scheme => glass_tile("#b6a0ff", "#6538d4"),
            ItemKind::Sum => glass_tile("#ffaa66", "#c25114"),
            ItemKind::Clip | ItemKind::Note => glass_tile("#56d6c4", "#127d6e"),
            ItemKind::Ssh | ItemKind::Tailnet | ItemKind::RexHost => glass_tile("#69b1ff", "#1c64c7"),
            _ => {
                if is_light {
                    (
                        Rgba::new(0, 0, 0, 14),
                        Some(Rgba::new(0, 0, 0, 26)),
                        Rgba::from_hex("#3a3834"),
                    )
                } else {
                    (
                        Rgba::new(255, 255, 255, 15),
                        Some(Rgba::new(255, 255, 255, 30)),
                        Rgba::from_hex("#c8c8d2"),
                    )
                }
            }
        },
    }
}

pub(super) fn draw_icon_tile(
    pixmap: &mut Pixmap,
    scale: f32,
    x: f32,
    y: f32,
    size: f32,
    bg: Rgba,
    border: Option<Rgba>,
) {
    let radius = (size * 0.25).round();
    fill_rounded_rect(pixmap, scale, x, y, size, size, radius, bg);
    if let Some(b) = border {
        stroke_rounded_rect(
            pixmap,
            scale,
            x + 0.5,
            y + 0.5,
            size - 1.0,
            size - 1.0,
            radius - 0.5,
            1.0,
            b,
        );
    }
}

/// Crisp anti-aliased 4-level outline Wi-Fi signal arcs matching the outline `wifi` glyph,
/// lighting `bars` (1..=4) in `active` and remaining upper arcs in `inactive`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_wifi_signal_arcs(
    pixmap: &mut Pixmap,
    scale: f32,
    cx: f32,
    cy: f32,
    size: f32,
    bars: u8,
    active: Rgba,
    inactive: Rgba,
) {
    let bx = cx * scale;
    let by = (cy + size * 0.28) * scale;
    // Bottom dot (bar 1)
    fill_circle(
        pixmap,
        scale,
        cx,
        cy + size * 0.28,
        (size * 0.085).max(1.2),
        if bars >= 1 { active } else { inactive },
    );
    let mut stroke = Stroke {
        width: (size * 0.095).max(1.3) * scale,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    stroke.width = stroke.width.max(1.3);
    // Three concentric 90-degree upper arcs (bars 2, 3, 4)
    for (idx, r_frac) in [(2u8, 0.24_f32), (3, 0.44), (4, 0.64)] {
        let r = size * r_frac * scale;
        let col = if bars >= idx { active } else { inactive };
        let mut paint = Paint::default();
        paint.set_color(col.to_skia());
        paint.anti_alias = true;
        let mut pb = PathBuilder::new();
        let steps = 16;
        let start_ang = -3.0 * std::f32::consts::FRAC_PI_4; // -135 deg
        let end_ang = -std::f32::consts::FRAC_PI_4; // -45 deg
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = start_ang + (end_ang - start_ang) * t;
            let px = bx + r * a.cos();
            let py = by + r * a.sin();
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        if let Some(path) = pb.finish() {
            pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
}

/// Crisp matching solid media transport glyphs (`skip_previous`, `pause`, `play_arrow`, `skip_next`)
/// so all three Dashboard transport buttons share identical optical weight and fill style.
pub(super) fn draw_media_glyph(
    pixmap: &mut Pixmap,
    scale: f32,
    icon: &str,
    cx: f32,
    cy: f32,
    color: Rgba,
) -> bool {
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    paint.anti_alias = true;
    let s = scale;
    match icon {
        "pause" => {
            fill_rounded_rect(pixmap, s, cx - 4.5, cy - 5.5, 3.2, 11.0, 1.0, color);
            fill_rounded_rect(pixmap, s, cx + 1.3, cy - 5.5, 3.2, 11.0, 1.0, color);
            true
        }
        "play_arrow" => {
            let mut pb = PathBuilder::new();
            pb.move_to((cx - 3.5) * s, (cy - 5.5) * s);
            pb.line_to((cx + 5.5) * s, cy * s);
            pb.line_to((cx - 3.5) * s, (cy + 5.5) * s);
            pb.close();
            if let Some(path) = pb.finish() {
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
            true
        }
        "skip_previous" => {
            fill_rounded_rect(pixmap, s, cx - 5.5, cy - 5.0, 2.0, 10.0, 0.8, color);
            let mut pb = PathBuilder::new();
            pb.move_to((cx + 5.0) * s, (cy - 5.0) * s);
            pb.line_to((cx - 2.5) * s, cy * s);
            pb.line_to((cx + 5.0) * s, (cy + 5.0) * s);
            pb.close();
            if let Some(path) = pb.finish() {
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
            true
        }
        "skip_next" => {
            let mut pb = PathBuilder::new();
            pb.move_to((cx - 5.0) * s, (cy - 5.0) * s);
            pb.line_to((cx + 2.5) * s, cy * s);
            pb.line_to((cx - 5.0) * s, (cy + 5.0) * s);
            pb.close();
            if let Some(path) = pb.finish() {
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
            fill_rounded_rect(pixmap, s, cx + 3.5, cy - 5.0, 2.0, 10.0, 0.8, color);
            true
        }
        _ => false,
    }
}

#[inline(always)]
pub(super) fn div255(x: u32) -> u32 {
    let t = x + 128;
    (t + (t >> 8)) >> 8
}

#[inline(always)]
fn blend_premul_pixel(dst: &mut [u8], sr_p: u32, sg_p: u32, sb_p: u32, sa: u32) {
    if sa == 0 {
        return;
    }
    if sa == 255 {
        dst[0] = sr_p as u8;
        dst[1] = sg_p as u8;
        dst[2] = sb_p as u8;
        dst[3] = 255;
        return;
    }
    let inv_a = 255 - sa;
    let d = u32::from_ne_bytes([dst[0], dst[1], dst[2], dst[3]]);
    let d_rb = d & 0x00FF_00FF;
    let d_ga = (d >> 8) & 0x00FF_00FF;
    let t_rb = d_rb * inv_a + 0x0080_0080;
    let t_ga = d_ga * inv_a + 0x0080_0080;
    let out_rb = (((t_rb + ((t_rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF) + (sr_p | (sb_p << 16));
    let out_ga = (((t_ga + ((t_ga >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF) + (sg_p | (sa << 16));
    let packed = (out_rb & 0x00FF_00FF) | ((out_ga & 0x00FF_00FF) << 8);
    dst[..4].copy_from_slice(&packed.to_ne_bytes());
}

#[inline(always)]
fn blend_color_cov(dst: &mut [u8], color: Rgba, cov: f32) {
    let cov_u8 = (cov * 255.0 + 0.5) as u32;
    if cov_u8 == 0 {
        return;
    }
    let sa = div255(color.a as u32 * cov_u8);
    if sa == 0 {
        return;
    }
    let sr_p = div255(color.r as u32 * sa);
    let sg_p = div255(color.g as u32 * sa);
    let sb_p = div255(color.b as u32 * sa);
    blend_premul_pixel(dst, sr_p, sg_p, sb_p, sa);
}

#[inline(always)]
fn rrect_sdf(px: f32, py: f32, mid_x: f32, mid_y: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - mid_x).abs() - hx;
    let qy = (py - mid_y).abs() - hy;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_rounded_rect(
    pixmap: &mut Pixmap,
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: Rgba,
) {
    if color.a == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let fx = x * scale;
    let fy = y * scale;
    let fw = w * scale;
    let fh = h * scale;
    let fr = (r * scale).min(fw * 0.5).min(fh * 0.5).max(0.0);

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let x0 = (fx.floor() as i32).clamp(0, pw);
    let y0 = (fy.floor() as i32).clamp(0, ph);
    let x1 = ((fx + fw).ceil() as i32).clamp(x0, pw);
    let y1 = ((fy + fh).ceil() as i32).clamp(y0, ph);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let mid_x = fx + fw * 0.5;
    let mid_y = fy + fh * 0.5;
    let hx = fw * 0.5 - fr;
    let hy = fh * 0.5 - fr;

    let ix0 = (fx.ceil() as i32).clamp(x0, x1);
    let ix1 = ((fx + fw).floor() as i32).clamp(ix0, x1);
    let iy0 = (fy.ceil() as i32).clamp(y0, y1);
    let iy1 = ((fy + fh).floor() as i32).clamp(iy0, y1);

    let cx0 = ((fx + fr).ceil() as i32).clamp(ix0, ix1);
    let cx1 = ((fx + fw - fr).floor() as i32).clamp(cx0, ix1);
    let y_mid0 = ((fy + fr).ceil() as i32).clamp(iy0, iy1);
    let y_mid1 = ((fy + fh - fr).floor() as i32).clamp(y_mid0, iy1);

    // 1. Interior solid rectangles via fast SWAR fill_rect_px (~98% of pixels).
    if y_mid0 < y_mid1 && ix0 < ix1 {
        fill_rect_px(pixmap, ix0, y_mid0, ix1, y_mid1, color);
    }
    if cx0 < cx1 {
        if iy0 < y_mid0 {
            fill_rect_px(pixmap, cx0, iy0, cx1, y_mid0, color);
        }
        if y_mid1 < iy1 {
            fill_rect_px(pixmap, cx0, y_mid1, cx1, iy1, color);
        }
    }

    // 2. Anti-aliased corners and fractional edge rows/columns.
    let pw_u = pixmap.width() as usize;
    let data = pixmap.data_mut();

    let mut blend_row_span = |row: i32, sx0: i32, sx1: i32| {
        if sx0 >= sx1 {
            return;
        }
        let py = row as f32 + 0.5;
        let row_off = row as usize * pw_u;
        for px_i in sx0..sx1 {
            let dist = rrect_sdf(px_i as f32 + 0.5, py, mid_x, mid_y, hx, hy, fr);
            if dist < 0.5 {
                let cov = (0.5 - dist).min(1.0);
                let off = (row_off + px_i as usize) * 4;
                blend_color_cov(&mut data[off..off + 4], color, cov);
            }
        }
    };

    for row in y0..y_mid0 {
        if row >= iy0 && cx0 < cx1 {
            blend_row_span(row, x0, cx0);
            blend_row_span(row, cx1, x1);
        } else {
            blend_row_span(row, x0, x1);
        }
    }
    if x0 < ix0 || ix1 < x1 {
        for row in y_mid0..y_mid1 {
            blend_row_span(row, x0, ix0);
            blend_row_span(row, ix1, x1);
        }
    }
    for row in y_mid1..y1 {
        if row < iy1 && cx0 < cx1 {
            blend_row_span(row, x0, cx0);
            blend_row_span(row, cx1, x1);
        } else {
            blend_row_span(row, x0, x1);
        }
    }
}

/// Fast multi-layer drop shadow for the sheet chrome: skips the interior cutout completely,
/// computes 1D alpha profiles for straight edges, and evaluates the 12-layer SDF only on the 4 corners.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_chrome_shadow(
    pixmap: &mut Pixmap,
    scale: f32,
    ox: f32,
    oy: f32,
    sw: f32,
    sh: f32,
    corner_radius: f32,
    cut_inset: f32,
    shadow_alpha_scale: f32,
    layers: &[(f32, f32, f32)],
) {
    struct ShadowLayer {
        mid_x: f32,
        mid_y: f32,
        hx: f32,
        hy: f32,
        r: f32,
        alpha: f32,
    }
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let mut flat_x0 = 0i32;
    let mut flat_x1 = pw;
    let mut flat_y0 = 0i32;
    let mut flat_y1 = ph;

    let mut pre = Vec::with_capacity(layers.len());
    for &(spread, dy, alpha) in layers {
        let lx = (ox - spread) * scale;
        let ly = (oy - spread * 0.45 + dy) * scale;
        let lw = (sw + spread * 2.0) * scale;
        let lh = (sh + spread * 1.35) * scale;
        let lr = ((corner_radius + spread * 0.65) * scale)
            .min(lw * 0.5)
            .min(lh * 0.5)
            .max(0.0);
        let a_u8 = ((alpha * shadow_alpha_scale * 255.0).round() as u8).max(1);
        flat_x0 = flat_x0.max((lx + lr).ceil() as i32);
        flat_x1 = flat_x1.min((lx + lw - lr).floor() as i32);
        flat_y0 = flat_y0.max((ly + lr).ceil() as i32);
        flat_y1 = flat_y1.min((ly + lh - lr).floor() as i32);
        pre.push(ShadowLayer {
            mid_x: lx + lw * 0.5,
            mid_y: ly + lh * 0.5,
            hx: lw * 0.5 - lr,
            hy: lh * 0.5 - lr,
            r: lr,
            alpha: a_u8 as f32 / 255.0,
        });
    }

    let cut_x0 = ((ox + cut_inset) * scale).ceil().clamp(0.0, pw as f32) as i32;
    let cut_x1 = ((ox + sw - cut_inset) * scale).floor().clamp(cut_x0 as f32, pw as f32) as i32;
    let cut_y0 = ((oy + cut_inset) * scale).ceil().clamp(0.0, ph as f32) as i32;
    let cut_y1 = ((oy + sh - cut_inset) * scale).floor().clamp(cut_y0 as f32, ph as f32) as i32;

    flat_x0 = flat_x0.clamp(cut_x0, cut_x1);
    flat_x1 = flat_x1.clamp(flat_x0, cut_x1);
    flat_y0 = flat_y0.clamp(cut_y0, cut_y1);
    flat_y1 = flat_y1.clamp(flat_y0, cut_y1);

    let eval_alpha = |px: f32, py: f32| -> u8 {
        let mut trans = 1.0_f32;
        for l in &pre {
            let dist = rrect_sdf(px, py, l.mid_x, l.mid_y, l.hx, l.hy, l.r);
            if dist < 0.5 {
                let cov = (0.5 - dist).min(1.0);
                trans *= 1.0 - l.alpha * cov;
            }
        }
        ((1.0 - trans) * 255.0 + 0.5).clamp(0.0, 255.0) as u8
    };

    let pw_u = pixmap.width() as usize;
    let data = pixmap.data_mut();

    // 1. Top and bottom straight horizontal bands (1D function of y).
    if flat_x0 < flat_x1 {
        let mid_sample_x = (flat_x0 + flat_x1) as f32 * 0.5;
        let span = (flat_x1 - flat_x0) as usize;
        for row in (0..cut_y0).chain(cut_y1..ph) {
            let a = eval_alpha(mid_sample_x, row as f32 + 0.5);
            if a == 0 {
                continue;
            }
            let px = [0u8, 0, 0, a];
            let start = (row as usize * pw_u + flat_x0 as usize) * 4;
            for chunk in data[start..start + span * 4].chunks_exact_mut(4) {
                chunk.copy_from_slice(&px);
            }
        }
    }

    // 2. Left and right straight vertical bands (1D function of x).
    if flat_y0 < flat_y1 {
        let mid_sample_y = (flat_y0 + flat_y1) as f32 * 0.5;
        let mut left_row = vec![0u8; cut_x0 as usize * 4];
        for x in 0..cut_x0 as usize {
            left_row[x * 4 + 3] = eval_alpha(x as f32 + 0.5, mid_sample_y);
        }
        let right_len = (pw - cut_x1) as usize;
        let mut right_row = vec![0u8; right_len * 4];
        for i in 0..right_len {
            let x = cut_x1 as usize + i;
            right_row[i * 4 + 3] = eval_alpha(x as f32 + 0.5, mid_sample_y);
        }
        for row in flat_y0..flat_y1 {
            let row_off = row as usize * pw_u * 4;
            if !left_row.is_empty() {
                data[row_off..row_off + left_row.len()].copy_from_slice(&left_row);
            }
            if !right_row.is_empty() {
                let r_start = row_off + cut_x1 as usize * 4;
                data[r_start..r_start + right_row.len()].copy_from_slice(&right_row);
            }
        }
    }

    // 3. The 4 corner rectangles (only remaining pixels outside the cutout).
    let mut eval_rect = |rx0: i32, ry0: i32, rx1: i32, ry1: i32| {
        for row in ry0..ry1 {
            let py = row as f32 + 0.5;
            let row_off = row as usize * pw_u;
            for col in rx0..rx1 {
                if col >= cut_x0 && col < cut_x1 && row >= cut_y0 && row < cut_y1 {
                    continue;
                }
                let a = eval_alpha(col as f32 + 0.5, py);
                if a != 0 {
                    let off = (row_off + col as usize) * 4;
                    data[off] = 0;
                    data[off + 1] = 0;
                    data[off + 2] = 0;
                    data[off + 3] = a;
                }
            }
        }
    };
    // Top-left, top-right, bottom-left, bottom-right
    eval_rect(0, 0, flat_x0, flat_y0);
    eval_rect(flat_x1, 0, pw, flat_y0);
    eval_rect(0, flat_y1, flat_x0, ph);
    eval_rect(flat_x1, flat_y1, pw, ph);
}

/// Fill a rounded rect with a vertical linear gradient using Skia's `BlendMode::Source` semantics
/// (`dst = src * cov + dst * (1 - cov)`), replacing any underlying shadow inside the glass panel.
#[allow(clippy::too_many_arguments)]
pub(super) fn fill_rounded_rect_vgrad_source(
    pixmap: &mut Pixmap,
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    top: Rgba,
    bottom: Rgba,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let fx = x * scale;
    let fy = y * scale;
    let fw = w * scale;
    let fh = h * scale;
    let fr = (r * scale).min(fw * 0.5).min(fh * 0.5).max(0.0);

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let x0 = (fx.floor() as i32).clamp(0, pw);
    let y0 = (fy.floor() as i32).clamp(0, ph);
    let x1 = ((fx + fw).ceil() as i32).clamp(x0, pw);
    let y1 = ((fy + fh).ceil() as i32).clamp(y0, ph);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let mid_x = fx + fw * 0.5;
    let mid_y = fy + fh * 0.5;
    let hx = fw * 0.5 - fr;
    let hy = fh * 0.5 - fr;

    let ix0 = (fx.ceil() as i32).clamp(x0, x1);
    let ix1 = ((fx + fw).floor() as i32).clamp(ix0, x1);
    let iy0 = (fy.ceil() as i32).clamp(y0, y1);
    let iy1 = ((fy + fh).floor() as i32).clamp(iy0, y1);

    let cx0 = ((fx + fr).ceil() as i32).clamp(ix0, ix1);
    let cx1 = ((fx + fw - fr).floor() as i32).clamp(cx0, ix1);
    let y_mid0 = ((fy + fr).ceil() as i32).clamp(iy0, iy1);
    let y_mid1 = ((fy + fh - fr).floor() as i32).clamp(y_mid0, iy1);

    // Pre-convert top/bottom to premultiplied f32 for exact linear gradient interpolation
    let top_a = top.a as f32 / 255.0;
    let top_r = top.r as f32 * top_a;
    let top_g = top.g as f32 * top_a;
    let top_b = top.b as f32 * top_a;
    let bot_a = bottom.a as f32 / 255.0;
    let bot_r = bottom.r as f32 * bot_a;
    let bot_g = bottom.g as f32 * bot_a;
    let bot_b = bottom.b as f32 * bot_a;
    let inv_fh = 1.0 / fh.max(1.0);

    let pw_u = pixmap.width() as usize;
    let data = pixmap.data_mut();

    let lerp_source_px = |dst: &mut [u8], src: [u8; 4], cov: f32| {
        let c = (cov * 255.0 + 0.5) as u32;
        if c == 0 {
            return;
        }
        if c == 255 {
            dst[..4].copy_from_slice(&src);
            return;
        }
        let inv = 255 - c;
        dst[0] = (div255(src[0] as u32 * c) + div255(dst[0] as u32 * inv)) as u8;
        dst[1] = (div255(src[1] as u32 * c) + div255(dst[1] as u32 * inv)) as u8;
        dst[2] = (div255(src[2] as u32 * c) + div255(dst[2] as u32 * inv)) as u8;
        dst[3] = (div255(src[3] as u32 * c) + div255(dst[3] as u32 * inv)) as u8;
    };

    for row in y0..y1 {
        let py = row as f32 + 0.5;
        let t = ((py - fy) * inv_fh).clamp(0.0, 1.0);
        let sr = (top_r + (bot_r - top_r) * t + 0.5).clamp(0.0, 255.0) as u8;
        let sg = (top_g + (bot_g - top_g) * t + 0.5).clamp(0.0, 255.0) as u8;
        let sb = (top_b + (bot_b - top_b) * t + 0.5).clamp(0.0, 255.0) as u8;
        let sa = ((top_a + (bot_a - top_a) * t) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        let src = [sr, sg, sb, sa];
        let row_off = row as usize * pw_u;

        let (solid_l, solid_r) = if row >= y_mid0 && row < y_mid1 {
            (ix0, ix1)
        } else if row >= iy0 && row < iy1 && cx0 < cx1 {
            (cx0, cx1)
        } else {
            (x0, x0)
        };

        if solid_l < solid_r {
            let start = (row_off + solid_l as usize) * 4;
            let len = (solid_r - solid_l) as usize * 4;
            for chunk in data[start..start + len].chunks_exact_mut(4) {
                chunk.copy_from_slice(&src);
            }
            for col in x0..solid_l {
                let dist = rrect_sdf(col as f32 + 0.5, py, mid_x, mid_y, hx, hy, fr);
                if dist < 0.5 {
                    let off = (row_off + col as usize) * 4;
                    lerp_source_px(&mut data[off..off + 4], src, (0.5 - dist).min(1.0));
                }
            }
            for col in solid_r..x1 {
                let dist = rrect_sdf(col as f32 + 0.5, py, mid_x, mid_y, hx, hy, fr);
                if dist < 0.5 {
                    let off = (row_off + col as usize) * 4;
                    lerp_source_px(&mut data[off..off + 4], src, (0.5 - dist).min(1.0));
                }
            }
        } else {
            for col in x0..x1 {
                let dist = rrect_sdf(col as f32 + 0.5, py, mid_x, mid_y, hx, hy, fr);
                if dist < 0.5 {
                    let off = (row_off + col as usize) * 4;
                    lerp_source_px(&mut data[off..off + 4], src, (0.5 - dist).min(1.0));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn stroke_rounded_rect(
    pixmap: &mut Pixmap,
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    width: f32,
    color: Rgba,
) {
    if color.a == 0 || w <= 0.0 || h <= 0.0 || width <= 0.0 {
        return;
    }
    let fx = x * scale;
    let fy = y * scale;
    let fw = w * scale;
    let fh = h * scale;
    let fr = (r * scale).min(fw * 0.5).min(fh * 0.5).max(0.0);
    let half_sw = (width * scale) * 0.5;
    let pad = half_sw + 1.0;

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let x0 = ((fx - pad).floor() as i32).clamp(0, pw);
    let y0 = ((fy - pad).floor() as i32).clamp(0, ph);
    let x1 = ((fx + fw + pad).ceil() as i32).clamp(x0, pw);
    let y1 = ((fy + fh + pad).ceil() as i32).clamp(y0, ph);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let mid_x = fx + fw * 0.5;
    let mid_y = fy + fh * 0.5;
    let hx = fw * 0.5 - fr;
    let hy = fh * 0.5 - fr;

    let cx0 = ((fx + fr).ceil() as i32).clamp(x0, x1);
    let cx1 = ((fx + fw - fr).floor() as i32).clamp(cx0, x1);
    let in_x0 = ((fx + pad).ceil() as i32).clamp(x0, x1);
    let in_x1 = ((fx + fw - pad).floor() as i32).clamp(in_x0, x1);
    let in_y0 = ((fy + pad).ceil() as i32).clamp(y0, y1);
    let in_y1 = ((fy + fh - pad).floor() as i32).clamp(in_y0, y1);
    let y_mid0 = ((fy + fr).ceil() as i32).clamp(in_y0, in_y1);
    let y_mid1 = ((fy + fh - fr).floor() as i32).clamp(y_mid0, in_y1);

    // 1. Straight horizontal top/bottom border spans (constant coverage per row).
    if cx0 < cx1 {
        for row in (y0..in_y0).chain(in_y1..y1) {
            let py = row as f32 + 0.5;
            let dist = rrect_sdf(mid_x, py, mid_x, mid_y, hx, hy, fr);
            let d = dist.abs() - half_sw;
            if d < 0.5 {
                let cov = (0.5 - d).min(1.0);
                let a = div255(color.a as u32 * ((cov * 255.0 + 0.5) as u32)) as u8;
                if a > 0 {
                    fill_rect_px(
                        pixmap,
                        cx0,
                        row,
                        cx1,
                        row + 1,
                        Rgba::new(color.r, color.g, color.b, a),
                    );
                }
            }
        }
    }

    // 2. Straight vertical left/right border strips (constant coverage per column) + 4 corners.
    let pw_u = pixmap.width() as usize;
    let data = pixmap.data_mut();

    let mut stroke_span = |row: i32, sx0: i32, sx1: i32| {
        if sx0 >= sx1 {
            return;
        }
        let py = row as f32 + 0.5;
        let row_off = row as usize * pw_u;
        for col in sx0..sx1 {
            let dist = rrect_sdf(col as f32 + 0.5, py, mid_x, mid_y, hx, hy, fr);
            let d = dist.abs() - half_sw;
            if d < 0.5 {
                let off = (row_off + col as usize) * 4;
                blend_color_cov(&mut data[off..off + 4], color, (0.5 - d).min(1.0));
            }
        }
    };

    for row in y0..y_mid0 {
        if cx0 < cx1 {
            stroke_span(row, x0, cx0);
            stroke_span(row, cx1, x1);
        } else {
            stroke_span(row, x0, x1);
        }
    }
    for row in y_mid0..y_mid1 {
        stroke_span(row, x0, in_x0);
        stroke_span(row, in_x1, x1);
    }
    for row in y_mid1..y1 {
        if cx0 < cx1 {
            stroke_span(row, x0, cx0);
            stroke_span(row, cx1, x1);
        } else {
            stroke_span(row, x0, x1);
        }
    }
}

pub(super) fn rect_pixel_bounds(
    pixmap: &Pixmap,
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Option<(i32, i32, i32, i32)> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let x0 = ((x * scale).round() as i32).clamp(0, pw);
    let y0 = ((y * scale).round() as i32).clamp(0, ph);
    let x1 = (((x + w) * scale).round() as i32).max(x0 + 1).clamp(0, pw);
    let y1 = (((y + h) * scale).round() as i32).max(y0 + 1).clamp(0, ph);
    if x0 >= x1 || y0 >= y1 {
        None
    } else {
        Some((x0, y0, x1, y1))
    }
}

pub(super) fn fill_rect_px(pixmap: &mut Pixmap, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba) {
    if color.a == 0 || x0 >= x1 || y0 >= y1 {
        return;
    }
    let pw = pixmap.width() as usize;
    let data = pixmap.data_mut();
    let span = (x1 - x0) as usize;
    if color.a == 255 {
        let px = [color.r, color.g, color.b, 255];
        for row in y0..y1 {
            let start = (row as usize * pw + x0 as usize) * 4;
            let slice = &mut data[start..start + span * 4];
            for chunk in slice.chunks_exact_mut(4) {
                chunk.copy_from_slice(&px);
            }
        }
    } else {
        let sa = color.a as u32;
        let inv_a = 255 - sa;
        let sr_p = div255(color.r as u32 * sa);
        let sg_p = div255(color.g as u32 * sa);
        let sb_p = div255(color.b as u32 * sa);
        let src_rb = sr_p | (sb_p << 16);
        let src_ga = sg_p | (sa << 16);
        for row in y0..y1 {
            let start = (row as usize * pw + x0 as usize) * 4;
            let slice = &mut data[start..start + span * 4];
            for d in slice.chunks_exact_mut(4) {
                let px = u32::from_ne_bytes([d[0], d[1], d[2], d[3]]);
                let d_rb = px & 0x00FF_00FF;
                let d_ga = (px >> 8) & 0x00FF_00FF;
                let t_rb = d_rb * inv_a + 0x0080_0080;
                let t_ga = d_ga * inv_a + 0x0080_0080;
                let out_rb = (((t_rb + ((t_rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF) + src_rb;
                let out_ga = (((t_ga + ((t_ga >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF) + src_ga;
                let packed = (out_rb & 0x00FF_00FF) | ((out_ga & 0x00FF_00FF) << 8);
                d.copy_from_slice(&packed.to_ne_bytes());
            }
        }
    }
}

pub(super) fn fill_rect(
    pixmap: &mut Pixmap,
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: Rgba,
) {
    if color.a == 0 {
        return;
    }
    if let Some((x0, y0, x1, y1)) = rect_pixel_bounds(pixmap, scale, x, y, w, h) {
        fill_rect_px(pixmap, x0, y0, x1, y1, color);
    }
}

pub(super) fn fill_circle(pixmap: &mut Pixmap, scale: f32, cx: f32, cy: f32, r: f32, color: Rgba) {
    if let Some(path) = PathBuilder::from_circle(cx * scale, cy * scale, r * scale) {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// Crop square list thumbnails, but preserve the entire image in the detail pane.
pub(super) fn draw_preview_image(
    pm: &mut Pixmap, scale: f32, img: &DecodedImage,
    x: f32, y: f32, w: f32, h: f32, thumbnail: bool,
) {
    use tiny_skia::{FilterQuality, Pattern, SpreadMode};
    let Some(src) = PixmapRef::from_bytes(&img.data, img.width, img.height) else { return };
    let (iw, ih) = (img.width as f32, img.height as f32);
    // Align to device pixels. In particular, a centered odd-sized screenshot
    // must not be sampled half a pixel off on every row or column.
    let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
    let ratio = if thumbnail {
        (w / iw).max(h / ih)
    } else {
        (w / iw).min(h / ih).min(1.0)
    };
    let (dw, dh) = ((iw * ratio).round().max(1.0), (ih * ratio).round().max(1.0));
    let dx = (x + (w - dw) * 0.5).round();
    let dy = (y + (h - dh) * 0.5).round();
    let (left, top) = (x.max(dx), y.max(dy));
    let (right, bottom) = ((x + w).min(dx + dw), (y + h).min(dy + dh));
    let radius = if thumbnail { 6.0 } else { 12.0 };
    let r = (radius * scale).min((right - left).min(bottom - top) * 0.5);
    let mut path = PathBuilder::new();
    path.move_to(left + r, top);
    path.line_to(right - r, top);
    path.quad_to(right, top, right, top + r);
    path.line_to(right, bottom - r);
    path.quad_to(right, bottom, right - r, bottom);
    path.line_to(left + r, bottom);
    path.quad_to(left, bottom, left, bottom - r);
    path.line_to(left, top + r);
    path.quad_to(left, top, left + r, top);
    path.close();
    let Some(path) = path.finish() else { return };
    let paint = Paint {
        shader: Pattern::new(
            src, SpreadMode::Pad,
            if thumbnail { FilterQuality::Bilinear } else { FilterQuality::Bicubic },
            1.0, Transform::from_scale(dw / iw, dh / ih).post_translate(dx, dy),
        ),
        ..Paint::default()
    };
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

pub(super) fn blit_image_fit(
    pixmap: &mut Pixmap,
    scale: f32,
    img: &DecodedImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    let Some(src) = PixmapRef::from_bytes(&img.data, img.width, img.height) else {
        return;
    };
    let tw = w * scale;
    let th = h * scale;
    let s = (tw / img.width as f32).min(th / img.height as f32);
    let dx = x * scale + (tw - img.width as f32 * s) * 0.5;
    let dy = y * scale + (th - img.height as f32 * s) * 0.5;
    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: tiny_skia::BlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Bilinear,
    };
    pixmap.draw_pixmap(
        0,
        0,
        src,
        &paint,
        Transform::from_scale(s, s).post_translate(dx, dy),
        None,
    );
}

/// Convert premultiplied RGBA8888 (tiny-skia) to premultiplied ARGB8888 LE (wl_shm BGRA).
pub fn copy_pixmap_to_wl_argb8888(src: &Pixmap, dst: &mut [u8], opacity: f32) {
    let src_bytes = src.data();
    let len = src_bytes.len().min(dst.len());
    if opacity < 1. {
        let factor = (opacity.clamp(0.0, 1.0) * 256.0).round() as u32;
        for (s, d) in src_bytes[..len]
            .chunks_exact(4)
            .zip(dst[..len].chunks_exact_mut(4))
        {
            let p = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
            let rb = (((p & 0x00FF_00FF) * factor) >> 8) & 0x00FF_00FF;
            let ga = (((p >> 8) & 0x00FF_00FF) * factor) & 0xFF00_FF00;
            let bgra = ga | ((rb & 0x0000_00FF) << 16) | (rb >> 16);
            d.copy_from_slice(&bgra.to_le_bytes());
        }
        return;
    }
    for (s, d) in src_bytes[..len]
        .chunks_exact(4)
        .zip(dst[..len].chunks_exact_mut(4))
    {
        let p = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let bgra = (p & 0xFF00_FF00) | ((p & 0x00FF_0000) >> 16) | ((p & 0x0000_00FF) << 16);
        d.copy_from_slice(&bgra.to_le_bytes());
    }
}

/// Copy premultiplied RGBA8888 (tiny-skia) directly to premultiplied ABGR8888 LE (wl_shm RGBA).
pub fn copy_pixmap_to_wl_abgr8888(src: &Pixmap, dst: &mut [u8], opacity: f32) {
    let src_bytes = src.data();
    let len = src_bytes.len().min(dst.len());
    if opacity >= 1.0 {
        dst[..len].copy_from_slice(&src_bytes[..len]);
        return;
    }
    let factor = (opacity.clamp(0.0, 1.0) * 256.0).round() as u32;
    for (s, d) in src_bytes[..len]
        .chunks_exact(4)
        .zip(dst[..len].chunks_exact_mut(4))
    {
        let p = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let rb = (((p & 0x00FF_00FF) * factor) >> 8) & 0x00FF_00FF;
        let ga = (((p >> 8) & 0x00FF_00FF) * factor) & 0xFF00_FF00;
        d.copy_from_slice(&(rb | ga).to_le_bytes());
    }
}

/// Helper for render-test: composes the sheet onto a full 1280x800 preview canvas with scrim.
#[cfg(feature="render-test")]
pub fn render_full_preview(
    renderer: &mut Renderer,
    state: &LauncherView,
    width: i32,
    height: i32,
    scale: f32,
    backdrop: Rgba,
) -> Pixmap {
    let mut canvas = Pixmap::new(
        (width as f32 * scale) as u32,
        (height as f32 * scale) as u32,
    )
    .expect("preview canvas");
    canvas.fill(tiny_skia::Color::from_rgba8(
        backdrop.r,
        backdrop.g,
        backdrop.b,
        255,
    ));

    // Scrim
    fill_rect(
        &mut canvas,
        scale,
        0.0,
        0.0,
        width as f32,
        height as f32,
        state.theme.scrim,
    );

    let layout = compute_layout(&state.sheet, width, height);
    let sheet_pm = renderer.render_sheet(state, &layout, scale);
    let top_y = sheet_top(state.sheet.bar_offset, height);
    let sheet_x = (width - layout.sheet_w) / 2 - SHADOW_PAD_X;
    let sheet_y = top_y - SHADOW_PAD_TOP;

    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: tiny_skia::BlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Nearest,
    };
    canvas.draw_pixmap(
        (sheet_x as f32 * scale).round() as i32,
        (sheet_y as f32 * scale).round() as i32,
        sheet_pm.as_ref(),
        &paint,
        Transform::identity(),
        None,
    );
    canvas
}

#[test]
fn centered_preview_preserves_single_pixel_lines() {
    let mut pixels = Vec::new();
    for _ in 0..41 {
        for x in 0..61 {
            let value = if x % 2 == 0 { 0 } else { 255 };
            pixels.extend_from_slice(&[value, value, value, 255]);
        }
    }
    let image = DecodedImage {
        width: 61,
        height: 41,
        data: std::sync::Arc::new(pixels),
    };
    let mut pm = Pixmap::new(80, 60).unwrap();
    draw_preview_image(&mut pm, 2.0, &image, 0.0, 0.0, 40.0, 30.0, false);
    // The 9.5 px inset rounds to 10, without a half-pixel blend or upscaling.
    for x in 20..60 {
        let pixel = pm.pixel(x, 30).unwrap();
        assert_eq!(pixel.alpha(), 255);
        assert_eq!(pixel.red(), if x % 2 == 0 { 0 } else { 255 });
    }
}
