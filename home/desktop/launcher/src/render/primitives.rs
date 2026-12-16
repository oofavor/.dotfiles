use super::Renderer;
use super::layout::{SHADOW_PAD_TOP, SHADOW_PAD_X, compute_layout, sheet_top};
use crate::apps::DecodedImage;
use crate::config::Rgba;
use crate::state::{ItemKind, LauncherItem, LauncherState};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path as SkiaPath, PathBuilder, Pixmap, PixmapPaint,
    PixmapRef, Stroke, Transform,
};

pub(super) fn semantic_icon_tile(
    item: &LauncherItem,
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
    if item.kind == ItemKind::Mode && item.key == "wifi" {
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
        "content_paste" | "content_copy" | "edit_note" | "link" | "image" => {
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
            ItemKind::Ssh | ItemKind::Tailnet => glass_tile("#69b1ff", "#1c64c7"),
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

/// Crisp anti-aliased vector return arrow `↵` centered inside the primary footer keycap.
pub(super) fn draw_return_glyph(pixmap: &mut Pixmap, scale: f32, cx: f32, cy: f32, color: Rgba) {
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    paint.anti_alias = true;

    let mut stroke = Stroke::default();
    stroke.width = 1.35 * scale;
    stroke.line_cap = LineCap::Round;
    stroke.line_join = LineJoin::Round;

    // Right vertical stem down -> left horizontal bar
    let mut pb = PathBuilder::new();
    pb.move_to((cx + 4.2) * scale, (cy - 3.2) * scale);
    pb.line_to((cx + 4.2) * scale, (cy + 1.4) * scale);
    pb.line_to((cx - 3.8) * scale, (cy + 1.4) * scale);
    if let Some(path) = pb.finish() {
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    // Left arrowhead
    let mut ah = PathBuilder::new();
    ah.move_to((cx - 1.4) * scale, (cy - 1.1) * scale);
    ah.line_to((cx - 4.0) * scale, (cy + 1.4) * scale);
    ah.line_to((cx - 1.4) * scale, (cy + 3.9) * scale);
    if let Some(path) = ah.finish() {
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

pub(super) fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<SkiaPath> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    // Cubic Bezier circle quarter approximation constant k = 0.55228475
    let k = r * 0.55228475;
    let x2 = x + w;
    let y2 = y + h;

    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x2 - r, y);
    pb.cubic_to(x2 - r + k, y, x2, y + r - k, x2, y + r);
    pb.line_to(x2, y2 - r);
    pb.cubic_to(x2, y2 - r + k, x2 - r + k, y2, x2 - r, y2);
    pb.line_to(x + r, y2);
    pb.cubic_to(x + r - k, y2, x, y2 - r + k, x, y2 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn bottom_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<SkiaPath> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w * 0.5).min(h).max(0.0);
    let k = r * 0.55228475;
    let x2 = x + w;
    let y2 = y + h;

    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x2, y);
    pb.line_to(x2, y2 - r);
    pb.cubic_to(x2, y2 - r + k, x2 - r + k, y2, x2 - r, y2);
    pb.line_to(x + r, y2);
    pb.cubic_to(x + r - k, y2, x, y2 - r + k, x, y2 - r);
    pb.close();
    pb.finish()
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
    if color.a == 0 {
        return;
    }
    if let Some(path) = rounded_rect_path(x * scale, y * scale, w * scale, h * scale, r * scale) {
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

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_bottom_rounded_rect(
    pixmap: &mut Pixmap,
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: Rgba,
) {
    if color.a == 0 {
        return;
    }
    if let Some(path) =
        bottom_rounded_rect_path(x * scale, y * scale, w * scale, h * scale, r * scale)
    {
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
    if color.a == 0 {
        return;
    }
    if let Some(path) = rounded_rect_path(x * scale, y * scale, w * scale, h * scale, r * scale) {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let mut stroke = Stroke::default();
        stroke.width = width * scale;
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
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
    if w <= 0.0 || h <= 0.0 || color.a == 0 {
        return;
    }
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let x0 = ((x * scale).round() as i32).clamp(0, pw);
    let y0 = ((y * scale).round() as i32).clamp(0, ph);
    let x1 = (((x + w) * scale).round() as i32).max(x0 + 1).clamp(0, pw);
    let y1 = (((y + h) * scale).round() as i32).max(y0 + 1).clamp(0, ph);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let data = pixmap.data_mut();
    let span = (x1 - x0) as usize;
    if color.a == 255 {
        let px = [color.r, color.g, color.b, 255];
        for row in y0..y1 {
            let start = (row as usize * pw as usize + x0 as usize) * 4;
            let slice = &mut data[start..start + span * 4];
            for chunk in slice.chunks_exact_mut(4) {
                chunk.copy_from_slice(&px);
            }
        }
    } else {
        let sa = color.a as u32;
        let inv_a = 255 - sa;
        let sr_p = (color.r as u32 * sa + 127) / 255;
        let sg_p = (color.g as u32 * sa + 127) / 255;
        let sb_p = (color.b as u32 * sa + 127) / 255;
        for row in y0..y1 {
            let start = (row as usize * pw as usize + x0 as usize) * 4;
            let slice = &mut data[start..start + span * 4];
            for d in slice.chunks_exact_mut(4) {
                d[0] = (sr_p + (d[0] as u32 * inv_a + 127) / 255).min(255) as u8;
                d[1] = (sg_p + (d[1] as u32 * inv_a + 127) / 255).min(255) as u8;
                d[2] = (sb_p + (d[2] as u32 * inv_a + 127) / 255).min(255) as u8;
                d[3] = (sa + (d[3] as u32 * inv_a + 127) / 255).min(255) as u8;
            }
        }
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
    if opacity < 1. {
        let factor = (opacity * 256.).round() as u16;
        for (s, d) in src.data().chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            let scaled = |c: u8| ((c as u16 * factor) >> 8) as u8;
            d.copy_from_slice(&[scaled(s[2]), scaled(s[1]), scaled(s[0]), scaled(s[3])]);
        }
        return;
    }
    for (s, d) in src.data().chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }
}

/// Helper for render-test: composes the sheet onto a full 1280x800 preview canvas with scrim.
pub fn render_full_preview(
    renderer: &mut Renderer,
    state: &LauncherState,
    width: i32,
    height: i32,
    scale: f32,
) -> Pixmap {
    let mut canvas = Pixmap::new(
        (width as f32 * scale) as u32,
        (height as f32 * scale) as u32,
    )
    .expect("preview canvas");
    canvas.fill(Color::from_rgba8(
        state.theme.bg.r,
        state.theme.bg.g,
        state.theme.bg.b,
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

    let layout = compute_layout(state, width, height);
    let (sheet_pm, _) = renderer.render_sheet(state, &layout, scale);
    let top_y = sheet_top(state, height);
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
