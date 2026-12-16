use super::{CachedGlyph, CachedRun, Renderer, ShapeKey};
use crate::config::Rgba;
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
    Wrap,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

impl Renderer {
    /// Word-wraps multi-line text inside a bounded width, returning the final y coordinate.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_wrapped_text(
        &mut self,
        pm: &mut Pixmap,
        scale: f32,
        text: &str,
        family: &str,
        size: f32,
        color: Rgba,
        x: f32,
        mut y: f32,
        max_w: f32,
        max_lines: usize,
    ) -> f32 {
        let lh = (size * 1.38).round();
        let mut lines_drawn = 0usize;
        for raw_line in text.lines() {
            if lines_drawn >= max_lines {
                break;
            }
            if raw_line.trim().is_empty() {
                y += lh * 0.6;
                lines_drawn += 1;
                continue;
            }
            let mut cur = String::new();
            for word in raw_line.split_whitespace() {
                let candidate = if cur.is_empty() {
                    word.to_string()
                } else {
                    format!("{cur} {word}")
                };
                if self.measure_text(&candidate, family, size, Weight::NORMAL, None) <= max_w {
                    cur = candidate;
                } else {
                    if !cur.is_empty() {
                        let is_last = lines_drawn + 1 >= max_lines;
                        let line = if is_last {
                            self.elide_text(
                                &format!("{cur} …"),
                                family,
                                size,
                                Weight::NORMAL,
                                max_w,
                            )
                            .0
                        } else {
                            cur.clone()
                        };
                        self.draw_text(
                            pm,
                            scale,
                            &line,
                            family,
                            size,
                            Weight::NORMAL,
                            Style::Normal,
                            None,
                            color,
                            x,
                            y,
                            max_w,
                            true,
                        );
                        y += lh;
                        lines_drawn += 1;
                        if is_last {
                            return y;
                        }
                        cur.clear();
                    }
                    // Handle single long token (e.g. URL or path)
                    if self.measure_text(word, family, size, Weight::NORMAL, None) > max_w {
                        let (elided, _) =
                            self.elide_text(word, family, size, Weight::NORMAL, max_w);
                        self.draw_text(
                            pm,
                            scale,
                            &elided,
                            family,
                            size,
                            Weight::NORMAL,
                            Style::Normal,
                            None,
                            color,
                            x,
                            y,
                            max_w,
                            true,
                        );
                        y += lh;
                        lines_drawn += 1;
                        if lines_drawn >= max_lines {
                            return y;
                        }
                    } else {
                        cur = word.to_string();
                    }
                }
            }
            if !cur.is_empty() && lines_drawn < max_lines {
                self.draw_text(
                    pm,
                    scale,
                    &cur,
                    family,
                    size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    color,
                    x,
                    y,
                    max_w,
                    true,
                );
                y += lh;
                lines_drawn += 1;
            }
        }
        y
    }

    pub(super) fn shape_cached(
        &mut self,
        text: &str,
        family: &str,
        px_size: f32,
        px_lh: f32,
        weight: Weight,
        style: Style,
    ) -> CachedRun {
        let key = ShapeKey {
            text: text.to_string(),
            family: family.to_string(),
            px_size_10: (px_size * 10.0).round() as u32,
            px_lh_10: (px_lh * 10.0).round() as u32,
            weight: weight.0,
            italic: matches!(style, Style::Italic | Style::Oblique),
        };
        if let Some(hit) = self.shape_cache.get(&key) {
            return hit.clone();
        }
        if self.shape_cache.len() >= 4096 {
            self.shape_cache.clear();
        }

        let metrics = Metrics::new(px_size, px_lh);
        let mut buf = Buffer::new(&mut self.font_system, metrics);
        buf.set_wrap(&mut self.font_system, Wrap::None);
        let attrs = Attrs::new()
            .family(Family::Name(family))
            .weight(weight)
            .style(style);
        buf.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.font_system, false);

        let run = if let Some(r) = buf.layout_runs().next() {
            let glyphs = r
                .glyphs
                .iter()
                .map(|g| {
                    let p = g.physical((0.0, r.line_y), 1.0);
                    CachedGlyph {
                        cache_key: p.cache_key,
                        x: p.x,
                        y: p.y,
                    }
                })
                .collect();
            CachedRun {
                line_w: r.line_w,
                glyphs,
            }
        } else {
            CachedRun {
                line_w: 0.0,
                glyphs: Vec::new(),
            }
        };
        self.shape_cache.insert(key, run.clone());
        run
    }

    pub(super) fn measure_text(
        &mut self,
        text: &str,
        family: &str,
        size: f32,
        weight: Weight,
        letter_spacing: Option<f32>,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = self.shape_cached(
            text,
            family,
            size,
            (size * 1.25).round(),
            weight,
            Style::Normal,
        );
        let extra = letter_spacing.unwrap_or(0.0);
        run.line_w + (run.glyphs.len().saturating_sub(1) as f32) * extra
    }

    pub(super) fn elide_text(
        &mut self,
        text: &str,
        family: &str,
        size: f32,
        weight: Weight,
        max_w: f32,
    ) -> (String, f32) {
        let full_w = self.measure_text(text, family, size, weight, None);
        if full_w <= max_w || text.is_empty() {
            return (text.to_string(), full_w);
        }
        let chars: Vec<char> = text.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        let mut best = String::from("…");
        let mut best_w = self.measure_text("…", family, size, weight, None);
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let mut cand: String = chars[..mid].iter().collect();
            while cand.ends_with(' ') {
                cand.pop();
            }
            cand.push('…');
            let w = self.measure_text(&cand, family, size, weight, None);
            if w <= max_w {
                best = cand;
                best_w = w;
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        (best, best_w)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_icon_centered(
        &mut self,
        pixmap: &mut Pixmap,
        scale: f32,
        icon_name: &str,
        size: f32,
        cx: f32,
        cy: f32,
        color: Rgba,
    ) {
        let fam = self.icon_family.clone();
        let px_size = size * scale;
        let run = self.shape_cached(
            icon_name,
            &fam,
            px_size,
            px_size,
            Weight::NORMAL,
            Style::Normal,
        );
        if !run.glyphs.is_empty() {
            let draw_x = (cx * scale - run.line_w * 0.5).round() as i32;
            let draw_y = (cy * scale - px_size * 0.5).round() as i32;
            draw_cached_run(
                &mut self.font_system,
                &mut self.swash_cache,
                pixmap,
                &run,
                draw_x,
                draw_y,
                color,
                None,
                0.0,
            );
        }
    }

    // Scroll the shaped run in device pixels so the caret stays visible at either edge.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_input(
        &mut self,
        pm: &mut Pixmap,
        scale: f32,
        text: &str,
        cursor: usize,
        size: f32,
        color: Rgba,
        x: f32,
        y: f32,
        width: f32,
    ) -> f32 {
        let font = self.mono_code_family.clone();
        let px = size * scale;
        let lh = (size * 1.25).round() * scale;
        let run = self.shape_cached(text, &font, px, lh, Weight::NORMAL, Style::Normal);
        let advance = if cursor == text.len() {
            run.line_w
        } else {
            self.shape_cached(
                text.get(..cursor).unwrap_or(""),
                &font,
                px,
                lh,
                Weight::NORMAL,
                Style::Normal,
            )
            .line_w
        };
        let left = (x * scale).round() as i32;
        let right = ((x + width) * scale).round() as i32;
        let scroll = input_scroll(advance, run.line_w, width * scale, px);
        draw_cached_run(
            &mut self.font_system,
            &mut self.swash_cache,
            pm,
            &run,
            left - scroll,
            (y * scale).round() as i32,
            color,
            Some(left..right),
            0.,
        );
        if cursor == 0 {
            x - 2.
        } else {
            x + (advance - scroll as f32) / scale + 1.
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        scale: f32,
        text: &str,
        family: &str,
        size: f32,
        weight: Weight,
        style: Style,
        letter_spacing: Option<f32>,
        color: Rgba,
        x: f32,
        y: f32,
        max_w: f32,
        clip_right: bool,
    ) -> f32 {
        if text.is_empty() || max_w <= 1.0 {
            return 0.0;
        }
        let px_size = size * scale;
        let px_lh = (size * 1.25).round() * scale;
        let run = self.shape_cached(text, family, px_size, px_lh, weight, style);

        let draw_x = (x * scale).round() as i32;
        let draw_y = (y * scale).round() as i32;
        let clip_x = if clip_right {
            Some(0..((x + max_w) * scale).round() as i32)
        } else {
            None
        };
        let extra_px = letter_spacing.unwrap_or(0.0) * scale;

        if !run.glyphs.is_empty() {
            draw_cached_run(
                &mut self.font_system,
                &mut self.swash_cache,
                pixmap,
                &run,
                draw_x,
                draw_y,
                color,
                clip_x,
                extra_px,
            );
            (run.line_w + (run.glyphs.len().saturating_sub(1) as f32) * extra_px) / scale
        } else {
            0.0
        }
    }
}

fn input_scroll(advance: f32, total: f32, width: f32, em: f32) -> i32 {
    let overflow = (total + em * 0.35 - width).max(0.);
    (advance + em * 2. - width).clamp(0., overflow).ceil() as i32
}

#[cfg(test)]
#[test]
fn long_input_tracks_the_cursor() {
    for scale in [1., 1.5, 2.] {
        let width = 300. * scale;
        let em = 15. * scale;
        let total = 900. * scale;
        assert_eq!(input_scroll(0., total, width, em), 0);
        assert_eq!(input_scroll(40., 40., width, em), 0);
        for advance in [width, total * 0.6, total] {
            let caret = advance - input_scroll(advance, total, width, em) as f32;
            assert!(caret > 0. && caret + 3. * scale <= width);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cached_run(
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    pixmap: &mut Pixmap,
    run: &CachedRun,
    origin_x: i32,
    origin_y: i32,
    color: Rgba,
    clip_x: Option<std::ops::Range<i32>>,
    extra_px: f32,
) {
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let clip = clip_x.unwrap_or(0..pw);
    let min_x = clip.start.max(0);
    let max_x = clip.end.min(pw);
    let data = pixmap.data_mut();

    for (idx, glyph) in run.glyphs.iter().enumerate() {
        let Some(img) = swash_cache.get_image(font_system, glyph.cache_key) else {
            continue;
        };
        let gw = img.placement.width as i32;
        let gh = img.placement.height as i32;
        if gw == 0 || gh == 0 {
            continue;
        }
        let extra = if extra_px != 0.0 {
            (idx as f32 * extra_px).round() as i32
        } else {
            0
        };
        let gx = origin_x + extra + glyph.x + img.placement.left;
        if gx >= max_x || gx + gw <= min_x {
            continue;
        }
        let gy = origin_y + glyph.y - img.placement.top;

        match img.content {
            SwashContent::Mask => {
                let sr = color.r as u32;
                let sg = color.g as u32;
                let sb = color.b as u32;
                let base_a = color.a as u32;
                for row in 0..gh {
                    let dy = gy + row;
                    if dy < 0 || dy >= ph {
                        continue;
                    }
                    let src_row = (row * gw) as usize;
                    let dst_row = (dy * pw) as usize;
                    for col in 0..gw {
                        let dx = gx + col;
                        if dx < min_x || dx >= max_x {
                            continue;
                        }
                        let mask = img.data[src_row + col as usize] as u32;
                        if mask == 0 {
                            continue;
                        }
                        let sa = (mask * base_a + 127) / 255;
                        if sa == 0 {
                            continue;
                        }
                        let off = (dst_row + dx as usize) * 4;
                        let inv_a = 255 - sa;
                        let sr_p = (sr * sa + 127) / 255;
                        let sg_p = (sg * sa + 127) / 255;
                        let sb_p = (sb * sa + 127) / 255;
                        data[off] = (sr_p + (data[off] as u32 * inv_a + 127) / 255).min(255) as u8;
                        data[off + 1] =
                            (sg_p + (data[off + 1] as u32 * inv_a + 127) / 255).min(255) as u8;
                        data[off + 2] =
                            (sb_p + (data[off + 2] as u32 * inv_a + 127) / 255).min(255) as u8;
                        data[off + 3] =
                            (sa + (data[off + 3] as u32 * inv_a + 127) / 255).min(255) as u8;
                    }
                }
            }
            SwashContent::Color => {
                for row in 0..gh {
                    let dy = gy + row;
                    if dy < 0 || dy >= ph {
                        continue;
                    }
                    let src_row = (row * gw * 4) as usize;
                    let dst_row = (dy * pw) as usize;
                    for col in 0..gw {
                        let dx = gx + col;
                        if dx < min_x || dx >= max_x {
                            continue;
                        }
                        let soff = src_row + (col as usize) * 4;
                        let sa = img.data[soff + 3] as u32;
                        if sa == 0 {
                            continue;
                        }
                        let sr_p = (img.data[soff] as u32 * sa + 127) / 255;
                        let sg_p = (img.data[soff + 1] as u32 * sa + 127) / 255;
                        let sb_p = (img.data[soff + 2] as u32 * sa + 127) / 255;
                        let inv_a = 255 - sa;
                        let off = (dst_row + dx as usize) * 4;
                        data[off] = (sr_p + (data[off] as u32 * inv_a + 127) / 255).min(255) as u8;
                        data[off + 1] =
                            (sg_p + (data[off + 1] as u32 * inv_a + 127) / 255).min(255) as u8;
                        data[off + 2] =
                            (sb_p + (data[off + 2] as u32 * inv_a + 127) / 255).min(255) as u8;
                        data[off + 3] =
                            (sa + (data[off + 3] as u32 * inv_a + 127) / 255).min(255) as u8;
                    }
                }
            }
            SwashContent::SubpixelMask => {}
        }
    }
}

fn parse_fontconfig_dirs(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let mut rest = raw.as_str();
    while let Some(start) = rest.find("<dir") {
        let after_tag = &rest[start + 4..];
        let Some(gt) = after_tag.find('>') else {
            break;
        };
        let body = &after_tag[gt + 1..];
        let Some(end) = body.find("</dir>") else {
            break;
        };
        let dir = body[..end].trim();
        if !dir.is_empty() && dir.starts_with('/') {
            let p = PathBuf::from(dir);
            if p.is_dir() && !out.contains(&p) {
                out.push(p);
            }
        }
        rest = &body[end + 6..];
    }
}

pub(super) fn system_font_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(home) = env::var("HOME") {
        roots.push(PathBuf::from(&home).join(".local/share/fonts"));
        roots.push(PathBuf::from(&home).join(".nix-profile/share/fonts"));
        roots.push(
            PathBuf::from(&home)
                .join(".local/state/nix/profiles/home-manager/home-path/share/fonts"),
        );
    }
    if let Ok(user) = env::var("USER") {
        roots.push(PathBuf::from(format!(
            "/etc/profiles/per-user/{user}/share/fonts"
        )));
    }
    roots.push(PathBuf::from("/run/current-system/sw/share/fonts"));
    roots.push(PathBuf::from("/usr/share/fonts"));

    parse_fontconfig_dirs(Path::new("/etc/fonts/fonts.conf"), &mut roots);
    if let Ok(entries) = fs::read_dir("/etc/fonts/conf.d") {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("conf") {
                parse_fontconfig_dirs(&p, &mut roots);
            }
        }
    }
    roots
}

pub(super) fn find_font_matching(roots: &[PathBuf], substr: &str) -> Option<PathBuf> {
    let needle = substr.to_lowercase();
    for root in roots {
        if let Some(found) = walk_font_dir(root, &needle, 4) {
            return Some(found);
        }
    }
    None
}

fn walk_font_dir(dir: &Path, needle: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 || !dir.is_dir() {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(f) = walk_font_dir(&path, needle, depth - 1) {
                return Some(f);
            }
        } else if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            let lower = name.to_lowercase();
            if (lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc"))
                && lower.contains(needle)
            {
                return Some(path);
            }
        }
    }
    None
}
