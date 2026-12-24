use super::primitives::div255;
use super::{
    CachedGlyph, CachedRun, Renderer, ShapeCacheEntry, ShapeKey, ShapeKeyLike, ShapeKeyRef,
    WrapCacheEntry, WrapKey, WrappedLine,
};
use crate::config::Rgba;
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, LayoutRun, Metrics, Shaping, Style, SwashCache,
    SwashContent, Weight, Wrap,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia::Pixmap;

fn run_to_cached(r: &LayoutRun<'_>) -> CachedRun {
    let baseline = r.line_y - r.line_top;
    let glyphs = r
        .glyphs
        .iter()
        .map(|g| {
            let p = g.physical((0.0, baseline), 1.0);
            CachedGlyph {
                cache_key: p.cache_key,
                x: p.x,
                y: p.y,
                end_byte: g.end as u32,
                right_px: g.x + g.w,
            }
        })
        .collect();
    CachedRun {
        line_w: r.line_w,
        glyphs,
    }
}

impl Renderer {
    fn mono_metrics(&mut self, px_size: f32, px_lh: f32, weight: Weight) -> (f32, f32) {
        let key = ((px_size * 10.0).round() as u32, weight.0);
        if let Some(&m) = self.mono_metrics_cache.get(&key) {
            return m;
        }
        let fam = self.mono_code_family.clone();
        let sample = self.shape_cached("abcdefghij", &fam, px_size, px_lh, weight, Style::Normal);
        let char_adv = (sample.line_w / 10.0).max(1.0);
        let ell = self.shape_cached("…", &fam, px_size, px_lh, weight, Style::Normal);
        let metrics = (char_adv, ell.line_w);
        self.mono_metrics_cache.insert(key, metrics);
        metrics
    }

    /// Word-wraps multi-line text inside a bounded width using cosmic-text single-pass wrapping,
    /// cached across frames, returning the final logical y coordinate.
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
        y: f32,
        max_w: f32,
        max_lines: usize,
    ) -> f32 {
        self.draw_wrapped_lines(pm, scale, text, family, size, color, x, y, max_w, max_lines, false)
    }

    /// Center each shaped line independently, keeping the same wrapping and ellipsis cache.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_wrapped_lines(
        &mut self, pm: &mut Pixmap, scale: f32, text: &str, family: &str, size: f32,
        color: Rgba, x: f32, y: f32, max_w: f32, max_lines: usize, centered: bool,
    ) -> f32 {
        if text.is_empty() || max_w <= 1.0 || max_lines == 0 {
            return y;
        }
        let lh = (size * 1.48).round();
        let px_size = size * scale;
        let px_lh = lh * scale;

        // Bound huge clipboard strings before hashing/shaping so pathological inputs stay sub-ms.
        let max_bytes = max_lines.saturating_mul(512).max(256);
        let clipped_text = if text.len() > max_bytes {
            let mut end = max_bytes;
            while end > 0 && !text.is_char_boundary(end) {
                end -= 1;
            }
            &text[..end]
        } else {
            text
        };

        let key = WrapKey {
            text: clipped_text.to_string(),
            family: family.to_string(),
            px_size_10: (px_size * 10.0).round() as u32,
            px_lh_10: (px_lh * 10.0).round() as u32,
            max_w_10: (max_w * scale * 10.0).round() as u32,
            max_lines,
        };

        self.wrap_gen = self.wrap_gen.wrapping_add(1);
        let cur_gen = self.wrap_gen;

        let (lines, end_y_offset) = if let Some(entry) = self.wrap_cache.get_mut(&key) {
            entry.last_used = cur_gen;
            (Arc::clone(&entry.lines), entry.end_y_offset)
        } else {
            if self.wrap_cache.len() >= 512 {
                let cutoff = cur_gen.saturating_sub(256);
                self.wrap_cache.retain(|_, e| e.last_used >= cutoff);
                if self.wrap_cache.len() >= 512 {
                    self.wrap_cache.clear();
                }
            }

            let mut buf = Buffer::new(&mut self.font_system, Metrics::new(px_size, px_lh));
            buf.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
            buf.set_size(&mut self.font_system, Some(max_w * scale), None);
            let attrs = Attrs::new()
                .family(Family::Name(family))
                .weight(Weight::NORMAL)
                .style(Style::Normal);
            buf.set_text(&mut self.font_system, clipped_text, attrs, Shaping::Advanced);
            buf.shape_until_scroll(&mut self.font_system, false);

            let mut out: Vec<WrappedLine> = Vec::with_capacity(max_lines.min(16));
            let mut cur_y = 0.0_f32;
            let mut overflowed = false;
            let mut last_line_text: Option<String> = None;

            for run in buf.layout_runs() {
                if out.len() >= max_lines {
                    overflowed = true;
                    break;
                }
                if run.text.trim().is_empty() && run.glyphs.is_empty() {
                    cur_y += lh * 0.6;
                    out.push(WrappedLine {
                        y_offset: cur_y,
                        run: CachedRun {
                            line_w: 0.0,
                            glyphs: Vec::new(),
                        },
                    });
                    continue;
                }
                if out.len() + 1 == max_lines {
                    let start = run.glyphs.first().map(|g| g.start).unwrap_or(0);
                    let end = run.glyphs.last().map(|g| g.end).unwrap_or(0);
                    if start <= end && end <= run.text.len() {
                        last_line_text = Some(run.text[start..end].to_string());
                    }
                }
                out.push(WrappedLine {
                    y_offset: cur_y,
                    run: run_to_cached(&run),
                });
                cur_y += lh;
            }

            if (overflowed || clipped_text.len() < text.len())
                && let Some(last) = out.last_mut()
                && let Some(raw_last) = last_line_text
            {
                let trimmed = raw_last.trim_end();
                let cand = format!("{trimmed} …");
                let (elided, _) = self.elide_text(scale, &cand, family, size, Weight::NORMAL, max_w);
                let run = self.shape_cached(&elided, family, px_size, px_lh, Weight::NORMAL, Style::Normal);
                last.run = CachedRun {
                    line_w: run.line_w,
                    glyphs: run.glyphs.clone(),
                };
            }

            let arc = Arc::new(out);
            self.wrap_cache.insert(
                key,
                WrapCacheEntry {
                    last_used: cur_gen,
                    end_y_offset: cur_y,
                    lines: Arc::clone(&arc),
                },
            );
            (arc, cur_y)
        };

        let left = if centered { (x * scale).round() as i32 } else { 0 };
        let clip_x = Some(left..((x + max_w) * scale).round() as i32);
        for line in lines.iter() {
            if !line.run.glyphs.is_empty() {
                let inset = if centered { (max_w * scale - line.run.line_w).max(0.) * 0.5 } else { 0. };
                let draw_x = (x * scale + inset).round() as i32;
                draw_cached_run(
                    &mut self.font_system,
                    &mut self.swash_cache,
                    pm,
                    &line.run,
                    draw_x,
                    ((y + line.y_offset) * scale).round() as i32,
                    color,
                    clip_x.clone(),
                    0.0,
                );
            }
        }
        y + end_y_offset
    }

    #[allow(clippy::too_many_arguments, dead_code)]
    pub(super) fn measure_wrapped_height(
        &mut self,
        scale: f32,
        text: &str,
        family: &str,
        size: f32,
        max_w: f32,
        max_lines: usize,
    ) -> f32 {
        if text.is_empty() || max_w <= 4.0 || max_lines == 0 {
            return 0.0;
        }
        let max_chars = max_lines.saturating_mul(200).max(512);
        let clipped_text = if text.len() > max_chars {
            match text.char_indices().nth(max_chars) {
                Some((idx, _)) => &text[..idx],
                None => text,
            }
        } else {
            text
        };
        let px_size = size * scale;
        let lh = (size * 1.48).round();
        let px_lh = lh * scale;
        let key = WrapKey {
            text: clipped_text.to_string(),
            family: family.to_string(),
            px_size_10: (px_size * 10.0).round() as u32,
            px_lh_10: (px_lh * 10.0).round() as u32,
            max_w_10: (max_w * 10.0).round() as u32,
            max_lines,
        };
        if let Some(entry) = self.wrap_cache.get(&key) {
            return entry.end_y_offset;
        }
        let mut buf = Buffer::new(&mut self.font_system, Metrics::new(px_size, px_lh));
        buf.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
        buf.set_size(&mut self.font_system, Some(max_w * scale), None);
        let attrs = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight::NORMAL)
            .style(Style::Normal);
        buf.set_text(&mut self.font_system, clipped_text, attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.font_system, false);
        let mut cur_y = 0.0_f32;
        let mut count = 0usize;
        for run in buf.layout_runs() {
            if count >= max_lines {
                break;
            }
            if run.text.trim().is_empty() && run.glyphs.is_empty() {
                cur_y += lh * 0.6;
            } else {
                cur_y += lh;
            }
            count += 1;
        }
        cur_y
    }

    pub(super) fn shape_cached(
        &mut self,
        text: &str,
        family: &str,
        px_size: f32,
        px_lh: f32,
        weight: Weight,
        style: Style,
    ) -> Arc<CachedRun> {
        let px_size_10 = (px_size * 10.0).round() as u32;
        let px_lh_10 = (px_lh * 10.0).round() as u32;
        let italic = matches!(style, Style::Italic | Style::Oblique);

        self.shape_gen = self.shape_gen.wrapping_add(1);
        let cur_gen = self.shape_gen;

        let lookup = ShapeKeyRef {
            text,
            family,
            px_size_10,
            px_lh_10,
            weight: weight.0,
            italic,
        };
        if let Some(hit) = self.shape_cache.get_mut(&lookup as &dyn ShapeKeyLike) {
            hit.last_used = cur_gen;
            return Arc::clone(&hit.run);
        }
        if self.shape_cache.len() >= 8192 {
            let cutoff = cur_gen.saturating_sub(4096);
            self.shape_cache.retain(|_, e| e.last_used >= cutoff);
            if self.shape_cache.len() >= 8192 {
                self.shape_cache.clear();
            }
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
            run_to_cached(&r)
        } else {
            CachedRun {
                line_w: 0.0,
                glyphs: Vec::new(),
            }
        };
        let arc = Arc::new(run);
        let key = ShapeKey {
            text: text.to_string(),
            family: family.to_string(),
            px_size_10,
            px_lh_10,
            weight: weight.0,
            italic,
        };
        self.shape_cache.insert(
            key,
            ShapeCacheEntry {
                last_used: cur_gen,
                run: Arc::clone(&arc),
            },
        );
        arc
    }

    pub(super) fn measure_text(
        &mut self,
        scale: f32,
        text: &str,
        family: &str,
        size: f32,
        weight: Weight,
        letter_spacing: Option<f32>,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let px_size = size * scale;
        let px_lh = (size * 1.25).round() * scale;
        let run = self.shape_cached(text, family, px_size, px_lh, weight, Style::Normal);
        let extra_px = letter_spacing.unwrap_or(0.0) * scale;
        (run.line_w + (run.glyphs.len().saturating_sub(1) as f32) * extra_px) / scale
    }

    pub(super) fn elide_text(
        &mut self,
        scale: f32,
        text: &str,
        family: &str,
        size: f32,
        weight: Weight,
        max_w: f32,
    ) -> (String, f32) {
        if text.is_empty() || max_w <= 0.0 {
            return (String::new(), 0.0);
        }
        let px_size = size * scale;
        let px_lh = (size * 1.25).round() * scale;

        // O(1) fast path for printable ASCII in our monospace font: 0 HarfBuzz calls.
        if family == self.mono_code_family && text.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
            let (char_adv, ell_w) = self.mono_metrics(px_size, px_lh, weight);
            let max_px = max_w * scale;
            let full_px = text.len() as f32 * char_adv;
            if full_px <= max_px + 0.5 {
                return (text.to_string(), full_px / scale);
            }
            let avail_px = (max_px - ell_w).max(0.0);
            let keep = ((avail_px / char_adv).floor() as usize).min(text.len());
            let trimmed = text[..keep].trim_end_matches(' ');
            let mut out = String::with_capacity(trimmed.len() + '…'.len_utf8());
            out.push_str(trimmed);
            out.push('…');
            let w_px = trimmed.len() as f32 * char_adv + ell_w;
            return (out, w_px / scale);
        }

        // Pre-cap pathologically long strings before shaping so HarfBuzz never shapes megabytes.
        let max_chars = ((max_w / (size * 0.18).max(1.0)).ceil() as usize).saturating_add(16);
        let (candidate, forced_trunc) = if text.len() > max_chars {
            match text.char_indices().nth(max_chars) {
                Some((idx, _)) => (&text[..idx], true),
                None => (text, false),
            }
        } else {
            (text, false)
        };

        let run = self.shape_cached(candidate, family, px_size, px_lh, weight, Style::Normal);
        let max_px = max_w * scale;
        if !forced_trunc && run.line_w <= max_px + 0.25 {
            return (text.to_string(), run.line_w / scale);
        }

        let ell_w = self
            .shape_cached("…", family, px_size, px_lh, weight, Style::Normal)
            .line_w;
        let budget_px = (max_px - ell_w).max(0.0);

        let mut cut = 0usize;
        for g in &run.glyphs {
            if g.right_px <= budget_px {
                let eb = g.end_byte as usize;
                if eb <= candidate.len() && candidate.is_char_boundary(eb) {
                    cut = cut.max(eb);
                }
            }
        }

        loop {
            let trimmed = candidate[..cut].trim_end_matches(' ');
            let mut out = String::with_capacity(trimmed.len() + '…'.len_utf8());
            out.push_str(trimmed);
            out.push('…');
            let w = self.measure_text(scale, &out, family, size, weight, None);
            if w <= max_w + 0.25 || cut == 0 {
                return (out, w);
            }
            // Back off one Unicode scalar value if kerning/ligature pushed it slightly over.
            cut = candidate[..cut]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(0);
        }
    }

    /// Keep the extension visible when the basename doesn't fit the file list.
    pub(super) fn elide_filename(
        &mut self, scale: f32, name: &str, size: f32, weight: Weight, max_w: f32,
    ) -> (String, f32) {
        let family = self.sans_family.clone();
        let full = self.elide_text(scale, name, &family, size, weight, max_w);
        if full.0 == name { return full; }
        let Some(dot) = name.rfind('.') else { return full };
        let (stem, suffix) = name.split_at(dot);
        if stem.is_empty() || suffix.len() == 1 { return full; }
        let suffix_w = self.measure_text(scale, suffix, &family, size, weight, None);
        if suffix_w > max_w * 0.4 { return full; }
        let (mut text, _) = self.elide_text(scale, stem, &family, size, weight, max_w - suffix_w);
        text.push_str(suffix);
        let width = self.measure_text(scale, &text, &family, size, weight, None);
        if width <= max_w { (text, width) } else { full }
    }

    /// Middle-elide file paths (`~/…/launcher/src`) and URLs (`github.com/…/repo`)
    /// so the distinguishing parent directory or repository suffix stays readable.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn elide_middle_path(
        &mut self,
        scale: f32,
        text: &str,
        family: &str,
        size: f32,
        weight: Weight,
        max_w: f32,
    ) -> (String, f32) {
        let full_w = self.measure_text(scale, text, family, size, weight, None);
        if full_w <= max_w + 0.25 {
            return (text.to_string(), full_w);
        }
        // Strip redundant scheme prefix for cleaner URL scanning when truncating.
        let clean = text
            .strip_prefix("https://")
            .or_else(|| text.strip_prefix("http://"))
            .unwrap_or(text);
        let clean_w = self.measure_text(scale, clean, family, size, weight, None);
        if clean_w <= max_w + 0.25 {
            return (clean.to_string(), clean_w);
        }
        let parts: Vec<&str> = clean.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 3 {
            let lead = if clean.starts_with('/') {
                format!("/{}", parts[0])
            } else {
                parts[0].to_string()
            };
            // Try preserving as many trailing path segments as fit alongside the leading root/host.
            for tail_n in (1..parts.len()).rev() {
                let tail = parts[parts.len() - tail_n..].join("/");
                let cand = format!("{lead}/…/{tail}");
                let w = self.measure_text(scale, &cand, family, size, weight, None);
                if w <= max_w + 0.25 {
                    return (cand, w);
                }
            }
            // If even lead + last segment is too wide, show `…/<tail>` preserving the final directory/repo.
            for tail_n in [2usize, 1].into_iter().filter(|&n| n < parts.len()) {
                let tail = parts[parts.len() - tail_n..].join("/");
                let cand = format!("…/{tail}");
                let w = self.measure_text(scale, &cand, family, size, weight, None);
                if w <= max_w + 0.25 {
                    return (cand, w);
                }
            }
        }
        self.elide_text(scale, clean, family, size, weight, max_w)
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
        let font = self.sans_family.clone();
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
    if min_x >= max_x {
        return;
    }
    let data = pixmap.data_mut();
    let pw_u = pw as usize;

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
        let col_start = (min_x - gx).max(0);
        let col_end = (max_x - gx).min(gw);
        if col_start >= col_end {
            continue;
        }
        let gy = origin_y + glyph.y - img.placement.top;
        let row_start = (-gy).max(0);
        let row_end = (ph - gy).min(gh);
        if row_start >= row_end {
            continue;
        }

        match img.content {
            SwashContent::Mask => {
                let sr = color.r as u32;
                let sg = color.g as u32;
                let sb = color.b as u32;
                let base_a = color.a as u32;
                if base_a == 0 {
                    continue;
                }
                let gw_u = gw as usize;
                let c0 = col_start as usize;
                let c1 = col_end as usize;
                if base_a == 255 {
                    for row in row_start..row_end {
                        let src_row = row as usize * gw_u;
                        let dst_row = (gy + row) as usize * pw_u;
                        let src_slice = &img.data[src_row + c0..src_row + c1];
                        let mut off = (dst_row + (gx + col_start) as usize) * 4;
                        for &mask_u8 in src_slice {
                            if mask_u8 == 0 {
                                off += 4;
                                continue;
                            }
                            if mask_u8 == 255 {
                                data[off] = color.r;
                                data[off + 1] = color.g;
                                data[off + 2] = color.b;
                                data[off + 3] = 255;
                                off += 4;
                                continue;
                            }
                            let sa = mask_u8 as u32;
                            let inv_a = 255 - sa;
                            let sr_p = div255(sr * sa);
                            let sg_p = div255(sg * sa);
                            let sb_p = div255(sb * sa);
                            data[off] = (sr_p + div255(data[off] as u32 * inv_a)).min(255) as u8;
                            data[off + 1] =
                                (sg_p + div255(data[off + 1] as u32 * inv_a)).min(255) as u8;
                            data[off + 2] =
                                (sb_p + div255(data[off + 2] as u32 * inv_a)).min(255) as u8;
                            data[off + 3] =
                                (sa + div255(data[off + 3] as u32 * inv_a)).min(255) as u8;
                            off += 4;
                        }
                    }
                } else {
                    for row in row_start..row_end {
                        let src_row = row as usize * gw_u;
                        let dst_row = (gy + row) as usize * pw_u;
                        let src_slice = &img.data[src_row + c0..src_row + c1];
                        let mut off = (dst_row + (gx + col_start) as usize) * 4;
                        for &mask_u8 in src_slice {
                            if mask_u8 == 0 {
                                off += 4;
                                continue;
                            }
                            let sa = div255(mask_u8 as u32 * base_a);
                            if sa == 0 {
                                off += 4;
                                continue;
                            }
                            let inv_a = 255 - sa;
                            let sr_p = div255(sr * sa);
                            let sg_p = div255(sg * sa);
                            let sb_p = div255(sb * sa);
                            data[off] = (sr_p + div255(data[off] as u32 * inv_a)).min(255) as u8;
                            data[off + 1] =
                                (sg_p + div255(data[off + 1] as u32 * inv_a)).min(255) as u8;
                            data[off + 2] =
                                (sb_p + div255(data[off + 2] as u32 * inv_a)).min(255) as u8;
                            data[off + 3] =
                                (sa + div255(data[off + 3] as u32 * inv_a)).min(255) as u8;
                            off += 4;
                        }
                    }
                }
            }
            SwashContent::Color => {
                let gw_u = gw as usize;
                for row in row_start..row_end {
                    let src_row = row as usize * gw_u * 4;
                    let dst_row = (gy + row) as usize * pw_u;
                    for col in col_start..col_end {
                        let soff = src_row + col as usize * 4;
                        let sa = img.data[soff + 3] as u32;
                        if sa == 0 {
                            continue;
                        }
                        let sr_p = div255(img.data[soff] as u32 * sa);
                        let sg_p = div255(img.data[soff + 1] as u32 * sa);
                        let sb_p = div255(img.data[soff + 2] as u32 * sa);
                        let inv_a = 255 - sa;
                        let off = (dst_row + (gx + col) as usize) * 4;
                        data[off] = (sr_p + div255(data[off] as u32 * inv_a)).min(255) as u8;
                        data[off + 1] =
                            (sg_p + div255(data[off + 1] as u32 * inv_a)).min(255) as u8;
                        data[off + 2] =
                            (sb_p + div255(data[off + 2] as u32 * inv_a)).min(255) as u8;
                        data[off + 3] =
                            (sa + div255(data[off + 3] as u32 * inv_a)).min(255) as u8;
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
