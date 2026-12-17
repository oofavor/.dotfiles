use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Maximum allowed decoded source bitmap dimension (guards against oversized/malformed PNGs).
const MAX_DECODED_ICON_DIM: u32 = 512;

/// Local themed icon resolver & rasterizer.
/// Never fetches network URLs; resolves only trusted local filesystem paths and icon themes.
pub struct IconLoader {
    roots: Vec<PathBuf>,
    cache: HashMap<(String, u32), Option<Pixmap>>,
}

impl Default for IconLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl IconLoader {
    pub fn new() -> Self {
        Self {
            roots: icon_search_roots(),
            cache: HashMap::new(),
        }
    }

    /// Resolve and rasterize an icon to `target_px × target_px` (premultiplied RGBA).
    pub fn load_icon(&mut self, keys: &[&str], target_px: u32) -> Option<Pixmap> {
        let size = target_px.clamp(16, 128);
        for raw_key in keys {
            let key = raw_key.trim();
            if key.is_empty() {
                continue;
            }
            // Reject URLs and path traversal — only trusted local metadata or icon theme names allowed.
            if key.contains("://") || key.contains("..") {
                continue;
            }
            let cache_key = (key.to_string(), size);
            if let Some(cached) = self.cache.get(&cache_key) {
                if let Some(pm) = cached {
                    return Some(pm.clone());
                }
                continue;
            }

            let resolved = self
                .find_icon_file(key)
                .and_then(|path| rasterize_icon_file(&path, size));
            self.cache.insert(cache_key, resolved.clone());
            if let Some(pm) = resolved {
                return Some(pm);
            }
        }
        None
    }

    fn find_icon_file(&self, key: &str) -> Option<PathBuf> {
        let p = Path::new(key);
        if p.is_absolute() {
            if is_trusted_icon_path(p) && p.is_file() {
                return Some(p.to_path_buf());
            }
            return None;
        }
        if key.contains('/') || key.contains('\\') {
            return None;
        }

        // Theme priority matching Folio desktop (Papirus -> Papirus-Dark -> breeze -> hicolor).
        const THEMES: &[&str] = &[
            "Papirus",
            "Papirus-Dark",
            "breeze-dark",
            "breeze",
            "hicolor",
        ];
        const SUBDIRS: &[&str] = &[
            "48x48/apps",
            "64x64/apps",
            "scalable/apps",
            "32x32/apps",
            "apps/48",
            "apps/64",
            "apps/scalable",
            "48x48/status",
            "scalable/status",
        ];
        const EXTS: &[&str] = &["svg", "png"];

        let candidates: Vec<String> = {
            let mut v = vec![key.to_string()];
            let lower = key.to_ascii_lowercase();
            if lower != key {
                v.push(lower.clone());
            }
            if let Some(stem) = lower.rsplit('.').next()
                && stem != lower
            {
                v.push(stem.to_string());
            }
            v
        };

        for root in &self.roots {
            for theme in THEMES {
                let theme_dir = root.join(theme);
                if !theme_dir.is_dir() {
                    continue;
                }
                for sub in SUBDIRS {
                    let dir = theme_dir.join(sub);
                    if !dir.is_dir() {
                        continue;
                    }
                    for cand in &candidates {
                        for ext in EXTS {
                            let file = dir.join(format!("{cand}.{ext}"));
                            if file.is_file() {
                                return Some(file);
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

fn icon_search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if p.is_dir() && !roots.contains(&p) {
            roots.push(p);
        }
    };

    if let Ok(home) = env::var("HOME") {
        push_unique(PathBuf::from(&home).join(".local/share/icons"));
        push_unique(PathBuf::from(&home).join(".nix-profile/share/icons"));
    }
    if let Ok(user) = env::var("USER") {
        push_unique(PathBuf::from(format!(
            "/etc/profiles/per-user/{user}/share/icons"
        )));
    }
    if let Ok(xdg) = env::var("XDG_DATA_DIRS") {
        for dir in xdg.split(':').filter(|s| !s.is_empty()) {
            push_unique(PathBuf::from(dir).join("icons"));
        }
    }
    push_unique(PathBuf::from("/run/current-system/sw/share/icons"));
    push_unique(PathBuf::from("/usr/share/icons"));
    roots
}

fn rasterize_icon_file(path: &Path, target_px: u32) -> Option<Pixmap> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)?;

    match ext.as_str() {
        "svg" => rasterize_svg(path, target_px),
        "png" => rasterize_png(path, target_px),
        _ => None,
    }
}

fn rasterize_svg(path: &Path, target_px: u32) -> Option<Pixmap> {
    let data = fs::read(path).ok()?;
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&data, &opt).ok()?;
    let src_size = tree.size();
    if src_size.width() <= 0.0 || src_size.height() <= 0.0 {
        return None;
    }

    let mut pm = Pixmap::new(target_px, target_px)?;
    let sx = target_px as f32 / src_size.width();
    let sy = target_px as f32 / src_size.height();
    let s = sx.min(sy);
    let tx = (target_px as f32 - src_size.width() * s) * 0.5;
    let ty = (target_px as f32 - src_size.height() * s) * 0.5;
    let xform = Transform::from_scale(s, s).post_translate(tx, ty);
    resvg::render(&tree, xform, &mut pm.as_mut());
    Some(pm)
}

fn rasterize_png(path: &Path, target_px: u32) -> Option<Pixmap> {
    let file = fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.width == 0
        || info.height == 0
        || info.width > MAX_DECODED_ICON_DIM
        || info.height > MAX_DECODED_ICON_DIM
    {
        return None;
    }
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let out_info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..out_info.buffer_size()];

    let mut src_pm = Pixmap::new(out_info.width, out_info.height)?;
    let dst = src_pm.data_mut();
    match out_info.color_type {
        png::ColorType::Rgba => {
            for (s, d) in raw
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst.as_chunks_mut::<4>().0.iter_mut())
            {
                let a = s[3] as u16;
                d[0] = ((s[0] as u16 * a + 127) / 255) as u8;
                d[1] = ((s[1] as u16 * a + 127) / 255) as u8;
                d[2] = ((s[2] as u16 * a + 127) / 255) as u8;
                d[3] = s[3];
            }
        }
        png::ColorType::Rgb => {
            for (s, d) in raw
                .as_chunks::<3>()
                .0
                .iter()
                .zip(dst.as_chunks_mut::<4>().0.iter_mut())
            {
                d[0] = s[0];
                d[1] = s[1];
                d[2] = s[2];
                d[3] = 255;
            }
        }
        _ => return None,
    }

    if out_info.width == target_px && out_info.height == target_px {
        return Some(src_pm);
    }

    let mut out = Pixmap::new(target_px, target_px)?;
    let sx = target_px as f32 / out_info.width as f32;
    let sy = target_px as f32 / out_info.height as f32;
    let s = sx.min(sy);
    let tx = (target_px as f32 - out_info.width as f32 * s) * 0.5;
    let ty = (target_px as f32 - out_info.height as f32 * s) * 0.5;
    let paint = tiny_skia::PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear,
        ..Default::default()
    };
    out.draw_pixmap(
        0,
        0,
        src_pm.as_ref(),
        &paint,
        Transform::from_scale(s, s).post_translate(tx, ty),
        None,
    );
    Some(out)
}

/// Draw the circular/squircle monogram plate background for apps without a themed icon.
/// The letter glyph itself is drawn by `TextRenderer` centered inside this plate.
pub fn draw_monogram_badge(pixmap: &mut Pixmap, x: f32, y: f32, size: f32, urgent: bool) {
    let r = size * 0.5;
    let cx = x + r;
    let cy = y + r;

    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r - 0.5);
    let Some(path) = pb.finish() else { return };

    // Obsidian-harmonized dark indigo or soft coral base so the monogram reads cleanly
    // straddling both dark and pure white wallpapers.
    let mut fill = Paint {
        anti_alias: true,
        ..Default::default()
    };
    fill.set_color(if urgent {
        Color::from_rgba8(64, 34, 38, 245)
    } else {
        Color::from_rgba8(44, 42, 62, 245)
    });
    pixmap.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);

    let mut border = Paint {
        anti_alias: true,
        ..Default::default()
    };
    border.set_color(if urgent {
        Color::from_rgba8(255, 147, 137, 140)
    } else {
        Color::from_rgba8(194, 185, 245, 115)
    });
    let stroke = Stroke {
        width: (size / 24.0).max(1.0),
        ..Default::default()
    };
    pixmap.stroke_path(&path, &border, &stroke, Transform::identity(), None);
}

fn is_trusted_icon_path(path: &Path) -> bool {
    let Ok(canon) = fs::canonicalize(path) else {
        return false;
    };
    const SYSTEM_PREFIXES: &[&str] = &[
        "/nix/store",
        "/run/current-system/sw/share",
        "/etc/profiles",
        "/usr/share/icons",
        "/usr/share/pixmaps",
    ];
    if SYSTEM_PREFIXES.iter().any(|p| canon.starts_with(p)) {
        return true;
    }
    if let Ok(home) = env::var("HOME") {
        let h = PathBuf::from(home);
        for sub in [
            ".local/share/icons",
            ".local/share/pixmaps",
            ".nix-profile/share/icons",
            ".nix-profile/share/pixmaps",
        ] {
            if let Ok(root) = fs::canonicalize(h.join(sub))
                && canon.starts_with(root)
            {
                return true;
            }
        }
    }
    if let Ok(xdg) = env::var("XDG_DATA_DIRS") {
        for dir in xdg.split(':').filter(|s| !s.is_empty()) {
            let base = PathBuf::from(dir);
            for sub in ["icons", "pixmaps"] {
                if let Ok(root) = fs::canonicalize(base.join(sub))
                    && canon.starts_with(root)
                {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_urls_traversal_and_untrusted_paths() {
        let mut loader = IconLoader::new();
        assert!(
            loader
                .load_icon(&["https://example.com/icon.png"], 32)
                .is_none()
        );
        assert!(loader.load_icon(&["file:///etc/passwd"], 32).is_none());
        assert!(loader.load_icon(&["../../../etc/passwd"], 32).is_none());
        assert!(loader.load_icon(&["/etc/passwd"], 32).is_none());
        assert!(loader.load_icon(&["subdir/evil"], 32).is_none());
    }
}
