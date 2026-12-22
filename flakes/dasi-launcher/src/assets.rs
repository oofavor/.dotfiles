//! Image decoding is shared by application icons, clipboard and file previews.
use std::{fs, path::Path, sync::Arc};

#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8888 pixels (matches tiny_skia::Pixmap directly).
    pub data: Arc<Vec<u8>>,
}

pub fn decode_svg(path: &Path, target_size: u32) -> Option<DecodedImage> {
    let bytes = fs::read(path).ok()?;
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&bytes, &opt).ok()?;
    let size = tree.size();
    if size.width() <= 0.0 || size.height() <= 0.0 {
        return None;
    }
    let mut pixmap = tiny_skia::Pixmap::new(target_size, target_size)?;
    let scale = (target_size as f32 / size.width()).min(target_size as f32 / size.height());
    let dx = (target_size as f32 - size.width() * scale) * 0.5;
    let dy = (target_size as f32 - size.height() * scale) * 0.5;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(DecodedImage {
        width: target_size,
        height: target_size,
        data: Arc::new(pixmap.take()),
    })
}

pub fn decode_png_bytes(bytes: &[u8], max_w: u32, max_h: u32) -> Option<DecodedImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let w = info.width;
    let h = info.height;
    if w == 0 || h == 0 {
        return None;
    }

    // Convert to premultiplied RGBA8888.
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    match info.color_type {
        png::ColorType::Rgba => {
            for (src, dst) in raw.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                let a = src[3] as u16;
                dst[0] = ((src[0] as u16 * a + 127) / 255) as u8;
                dst[1] = ((src[1] as u16 * a + 127) / 255) as u8;
                dst[2] = ((src[2] as u16 * a + 127) / 255) as u8;
                dst[3] = src[3];
            }
        }
        png::ColorType::Rgb => {
            for (src, dst) in raw.chunks_exact(3).zip(rgba.chunks_exact_mut(4)) {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (src, dst) in raw.chunks_exact(2).zip(rgba.chunks_exact_mut(4)) {
                let a = src[1] as u16;
                let g = ((src[0] as u16 * a + 127) / 255) as u8;
                dst[0] = g;
                dst[1] = g;
                dst[2] = g;
                dst[3] = src[1];
            }
        }
        png::ColorType::Grayscale => {
            for (&g, dst) in raw.iter().zip(rgba.chunks_exact_mut(4)) {
                dst[0] = g;
                dst[1] = g;
                dst[2] = g;
                dst[3] = 255;
            }
        }
        _ => return None,
    }

    if w <= max_w && h <= max_h {
        return Some(DecodedImage {
            width: w,
            height: h,
            data: Arc::new(rgba),
        });
    }

    let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    let tw = ((w as f32 * scale).round() as u32).max(1);
    let th = ((h as f32 * scale).round() as u32).max(1);
    let src_pixmap = tiny_skia::PixmapRef::from_bytes(&rgba, w, h)?;
    let mut dst_pixmap = tiny_skia::Pixmap::new(tw, th)?;
    let paint = tiny_skia::PixmapPaint {
        opacity: 1.0,
        blend_mode: tiny_skia::BlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Bilinear,
    };
    dst_pixmap.draw_pixmap(
        0,
        0,
        src_pixmap,
        &paint,
        tiny_skia::Transform::from_scale(tw as f32 / w as f32, th as f32 / h as f32),
        None,
    );
    Some(DecodedImage {
        width: tw,
        height: th,
        data: Arc::new(dst_pixmap.take()),
    })
}

pub fn decode_png_file(path: &Path, target_size: u32) -> Option<DecodedImage> {
    let bytes = fs::read(path).ok()?;
    decode_png_bytes(&bytes, target_size, target_size)
}
