use crate::icons::{IconLoader, draw_monogram_badge};
use crate::layout::{
    APP_NAME_CY, APP_NAME_X, BODY_CY, COUNT_GAP, FONT_APP_PX, FONT_BODY_PX, FONT_COUNT_PX,
    FONT_TITLE_PX, ICON_SIZE, ICON_X, RIGHT_INSET, SINGLE_LINE_CY, TEXT_X, TITLE_CY,
};
use crate::model::{DisplayLines, Notice};
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap,
};
use std::env;
use std::path::{Path, PathBuf};
use tiny_skia::{Pixmap, PixmapPaint, Transform};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug)]
pub struct Rgba8(pub u8, pub u8, pub u8, pub u8);

impl Rgba8 {
    pub const WHITE: Self = Self(255, 255, 255, 255);
    pub const BODY: Self = Self(239, 239, 242, 255); // #efeff2
    pub const APP_LABEL: Self = Self(245, 245, 250, 255);
    pub const COUNT: Self = Self(194, 185, 245, 255); // #c2b9f5
    pub const URGENT: Self = Self(255, 147, 137, 255); // #ff9389
}

/// Measured bounds of the straddling app identity in front-card-local logical coordinates.
#[derive(Clone, Copy, Debug)]
pub struct IdentityMetrics {
    /// Left edge of icon (`ICON_X`).
    pub left: f32,
    /// Right edge of the rendered app name (including `" · Urgent"` if critical).
    pub right: f32,
    /// Left edge of text (`APP_NAME_X`).
    pub text_left: f32,
}

/// How a card's app identity and text rows are placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityPlacement {
    /// Straddling top border (for Chip or Pill badge boxes).
    Straddling,
    /// Seated slightly higher inside the unified Folio Folder Tab.
    FolderTab,
    /// Absorbed cleanly inside the top of an expanded card.
    InsideCard,
    /// App identity omitted; full-size title & body vertically centered inside the card.
    Hidden,
    /// Smaller fanned-out child card underneath a hovered parent: no app chip, compact 13 px text.
    Child,
}

pub struct TextAndIconRenderer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    icons: IconLoader,
    sans_family: String,
    mono_family: String,
}

impl Default for TextAndIconRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextAndIconRenderer {
    pub fn new() -> Self {
        let mut db = cosmic_text::fontdb::Database::new();

        let mut loaded_any = false;
        let mut loaded_geist = false;
        let mut loaded_mono = false;
        let mut loaded_emoji = false;

        // Fast deterministic NixOS / systemd path: load explicit colon-separated font lists first.
        for (var, flag) in [
            ("FOLIO_SANS_FONT", &mut loaded_geist),
            ("FOLIO_MONO_FONT", &mut loaded_mono),
            ("FOLIO_EMOJI_FONT", &mut loaded_emoji),
        ] {
            if let Ok(paths) = env::var(var) {
                for entry in paths.split(':').filter(|s| !s.is_empty()) {
                    let p = Path::new(entry);
                    if p.is_file() && db.load_font_file(p).is_ok() {
                        *flag = true;
                        loaded_any = true;
                    }
                }
            }
        }

        // Discover NixOS / Home Manager / fontconfig font directories so Geist, Geist Mono,
        // Noto Color Emoji, and RTL scripts resolve cleanly without slow full-store scans.
        let roots = font_search_roots();
        let mut wanted: Vec<&str> = Vec::with_capacity(16);
        if !loaded_geist {
            wanted.extend_from_slice(&[
                "Geist-Regular",
                "Geist-Medium",
                "Geist-SemiBold",
                "Geist-Bold",
            ]);
        }
        if !loaded_mono {
            wanted.extend_from_slice(&[
                "GeistMono-Regular",
                "GeistMono-Medium",
                "GeistMono-SemiBold",
            ]);
        }
        if !loaded_emoji {
            wanted.push("NotoColorEmoji");
        }
        wanted.extend_from_slice(&[
            "NotoSans-Regular",
            "NotoSans-Medium",
            "NotoSans-SemiBold",
            "NotoSansArabic",
            "NotoSansHebrew",
            "NotoSansCJK",
            "DejaVuSans.ttf",
        ]);
        for pat in wanted {
            if let Some(path) = find_font_matching(&roots, pat) {
                let _ = db.load_font_file(&path);
                loaded_any = true;
            }
        }
        if !loaded_any {
            db.load_system_fonts();
        }

        let pick_family = |candidates: &[&str], fallback: &str| -> String {
            for cand in candidates {
                if db
                    .faces()
                    .any(|f| f.families.iter().any(|(name, _)| name == cand))
                {
                    return (*cand).to_string();
                }
            }
            for cand in candidates {
                if let Some(found) = db.faces().find_map(|f| {
                    f.families
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case(cand))
                        .map(|(name, _)| name.clone())
                }) {
                    return found;
                }
            }
            fallback.to_string()
        };

        let sans_family = pick_family(
            &["Geist", "Inter", "Noto Sans", "DejaVu Sans"],
            "sans-serif",
        );
        let mono_family = pick_family(&["Geist Mono", "DejaVu Sans Mono"], "monospace");
        let font_system = FontSystem::new_with_locale_and_db("en-US".into(), db);

        Self {
            font_system,
            swash_cache: SwashCache::new(),
            icons: IconLoader::new(),
            sans_family,
            mono_family,
        }
    }

    pub fn sans_family(&self) -> &str {
        &self.sans_family
    }

    pub fn mono_family(&self) -> &str {
        &self.mono_family
    }

    /// Measure the straddling identity width (so the glass shader knows the exact top-rim cutout
    /// before compositing the foreground overlay).
    pub fn measure_identity(
        &mut self,
        notice: &Notice,
        card_w: f32,
        scale: f32,
    ) -> IdentityMetrics {
        let max_label_w = (card_w - APP_NAME_X - 24.0).max(40.0);
        let app_raw = notice.clean_app_label();
        let urgent_suffix = if notice.urgency.is_critical() {
            " · Urgent"
        } else {
            ""
        };
        let suffix_w = if urgent_suffix.is_empty() {
            0.0
        } else {
            self.measure_line_logical(
                urgent_suffix,
                &self.sans_family.clone(),
                FONT_APP_PX,
                Weight::SEMIBOLD,
                scale,
            )
        };
        let app_avail = (max_label_w - suffix_w).max(24.0);
        let (_, app_w) = self.elide_grapheme(
            &app_raw,
            &self.sans_family.clone(),
            FONT_APP_PX,
            Weight::MEDIUM,
            app_avail,
            scale,
        );
        IdentityMetrics {
            left: ICON_X,
            text_left: APP_NAME_X,
            right: APP_NAME_X + app_w + suffix_w,
        }
    }

    /// Paint a single front card's foreground content (app icon/monogram, app name,
    /// optional Urgent cue, sender/title, body, count) onto a surface-sized premultiplied `Pixmap`.
    /// `front_x`, `front_y`, `card_w` are in logical coordinates inside the surface.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_front_content(
        &mut self,
        pixmap: &mut Pixmap,
        notice: &Notice,
        count: usize,
        front_x: f32,
        front_y: f32,
        card_w: f32,
        scale: f32,
        alpha: f32,
        placement: IdentityPlacement,
        badge_alpha: f32,
    ) -> IdentityMetrics {
        let alpha = alpha.clamp(0.0, 1.0);
        let badge_alpha = badge_alpha.clamp(0.0, 1.0);
        if alpha <= 0.001 {
            return self.measure_identity(notice, card_w, scale);
        }

        let sans = self.sans_family.clone();
        let mono = self.mono_family.clone();
        let app_label = notice.clean_app_label();
        let is_urgent = notice.urgency.is_critical();

        let (show_id, icon_x, icon_cy, app_x_off, app_cy, title_cy, body_cy, single_cy) =
            match placement {
                IdentityPlacement::Straddling => {
                    // Smoothly glide title/body into vertical center if badge fades.
                    let t = badge_alpha;
                    (
                        true,
                        ICON_X,
                        APP_NAME_CY,
                        APP_NAME_X,
                        APP_NAME_CY,
                        22.0 + (TITLE_CY - 22.0) * t,
                        42.5 + (BODY_CY - 42.5) * t,
                        32.0 + (SINGLE_LINE_CY - 32.0) * t,
                    )
                }
                IdentityPlacement::FolderTab => {
                    (true, ICON_X, -1.5, APP_NAME_X, -1.5, 27.5, 48.0, 38.0)
                }
                IdentityPlacement::InsideCard => {
                    (true, TEXT_X, 18.0, TEXT_X + 23.0, 18.0, 40.5, 60.5, 50.0)
                }
                IdentityPlacement::Hidden => (
                    false,
                    ICON_X,
                    APP_NAME_CY,
                    APP_NAME_X,
                    APP_NAME_CY,
                    22.0,
                    42.5,
                    32.0,
                ),
                IdentityPlacement::Child => (
                    false,
                    ICON_X,
                    APP_NAME_CY,
                    APP_NAME_X,
                    APP_NAME_CY,
                    18.5,
                    36.5,
                    27.5,
                ),
            };

        let is_child = placement == IdentityPlacement::Child;
        let text_x_inset = if is_child { 14.0 } else { TEXT_X };
        let right_inset = if is_child { 14.0 } else { RIGHT_INSET };
        let title_px = if is_child { 13.0 } else { FONT_TITLE_PX };
        let body_px = if is_child { 13.0 } else { FONT_BODY_PX };
        let title_color = if is_child {
            Rgba8(244, 244, 249, 255)
        } else {
            Rgba8::WHITE
        };
        let body_color = if is_child {
            Rgba8(222, 222, 230, 255)
        } else {
            Rgba8::BODY
        };

        let id_alpha = alpha * badge_alpha;
        let identity = if show_id && id_alpha > 0.004 {
            // 1. Native app icon centered on `icon_cy`, or crisp monogram fallback.
            let icon_size = if placement == IdentityPlacement::InsideCard {
                16.0
            } else {
                ICON_SIZE
            };
            let icon_px = (icon_size * scale).round().max(14.0) as u32;
            let icon_x_px = ((front_x + icon_x) * scale).round();
            let icon_y_px = ((front_y + icon_cy - icon_size * 0.5) * scale).round();

            let mut icon_keys: Vec<&str> = Vec::with_capacity(4);
            if let Some(k) = notice.icon_key.as_deref() {
                icon_keys.push(k);
            }
            if !notice.app_id.is_empty() {
                icon_keys.push(&notice.app_id);
            }
            icon_keys.push(&app_label);

            if let Some(icon_pm) = self.icons.load_icon(&icon_keys, icon_px) {
                let paint = PixmapPaint {
                    opacity: id_alpha,
                    ..Default::default()
                };
                pixmap.draw_pixmap(
                    icon_x_px as i32,
                    icon_y_px as i32,
                    icon_pm.as_ref(),
                    &paint,
                    Transform::identity(),
                    None,
                );
            } else {
                draw_monogram_badge(pixmap, icon_x_px, icon_y_px, icon_px as f32, is_urgent);
                let initial = app_label
                    .graphemes(true)
                    .next()
                    .unwrap_or("?")
                    .to_uppercase();
                let mono_color = if is_urgent {
                    Rgba8::URGENT
                } else {
                    Rgba8::COUNT
                };
                let w = self.measure_line_logical(&initial, &sans, 10.5, Weight::SEMIBOLD, scale);
                let gx = front_x + icon_x + (icon_size - w) * 0.5;
                let gy = front_y + icon_cy;
                self.draw_line_centered(
                    pixmap,
                    &initial,
                    &sans,
                    10.5,
                    Weight::SEMIBOLD,
                    gx,
                    gy,
                    scale,
                    scale_alpha(mono_color, id_alpha),
                );
            }

            // 2. App name (12 px Geist Medium).
            let max_label_w = (card_w - app_x_off - 24.0).max(40.0);
            let urgent_sep = if is_urgent { " · " } else { "" };
            let urgent_word = if is_urgent { "Urgent" } else { "" };
            let sep_w = if is_urgent {
                self.measure_line_logical(urgent_sep, &sans, FONT_APP_PX, Weight::MEDIUM, scale)
            } else {
                0.0
            };
            let word_w = if is_urgent {
                self.measure_line_logical(urgent_word, &sans, FONT_APP_PX, Weight::SEMIBOLD, scale)
            } else {
                0.0
            };
            let (app_elided, app_w) = self.elide_grapheme(
                &app_label,
                &sans,
                FONT_APP_PX,
                Weight::MEDIUM,
                (max_label_w - sep_w - word_w).max(24.0),
                scale,
            );

            let app_x = front_x + app_x_off;
            let app_y = front_y + app_cy;
            let app_color = if placement == IdentityPlacement::InsideCard {
                Rgba8(215, 214, 228, 220)
            } else {
                Rgba8::APP_LABEL
            };
            self.draw_line_centered(
                pixmap,
                &app_elided,
                &sans,
                FONT_APP_PX,
                Weight::MEDIUM,
                app_x,
                app_y,
                scale,
                scale_alpha(app_color, id_alpha),
            );

            if is_urgent {
                self.draw_line_centered(
                    pixmap,
                    urgent_sep,
                    &sans,
                    FONT_APP_PX,
                    Weight::MEDIUM,
                    app_x + app_w,
                    app_y,
                    scale,
                    scale_alpha(Rgba8(210, 208, 224, 210), id_alpha),
                );
                self.draw_line_centered(
                    pixmap,
                    urgent_word,
                    &sans,
                    FONT_APP_PX,
                    Weight::SEMIBOLD,
                    app_x + app_w + sep_w,
                    app_y,
                    scale,
                    scale_alpha(Rgba8::URGENT, id_alpha),
                );
            }

            IdentityMetrics {
                left: icon_x,
                text_left: app_x_off,
                right: app_x_off + app_w + sep_w + word_w,
            }
        } else {
            self.measure_identity(notice, card_w, scale)
        };

        // 3. Trailing count (12 px Geist Mono, #c2b9f5, only when count > 1).
        let right_edge = front_x + card_w - right_inset;
        let count_str = if count > 1 {
            Some(count.to_string())
        } else {
            None
        };
        let count_w = count_str
            .as_deref()
            .map(|s| self.measure_line_logical(s, &mono, FONT_COUNT_PX, Weight::MEDIUM, scale))
            .unwrap_or(0.0);

        let content_max_w = (card_w - text_x_inset - right_inset).max(40.0);
        let title_max_w = if count_w > 0.0 {
            (content_max_w - count_w - COUNT_GAP).max(32.0)
        } else {
            content_max_w
        };

        // 4. Title / Body (or single vertically centered line).
        match notice.display_lines() {
            DisplayLines::TwoLines { title, body } => {
                let (title_elided, title_w) = self.elide_grapheme(
                    &title,
                    &sans,
                    title_px,
                    Weight::SEMIBOLD,
                    title_max_w,
                    scale,
                );
                let title_x = if is_rtl_first(&title_elided) {
                    (front_x + text_x_inset + title_max_w - title_w).max(front_x + text_x_inset)
                } else {
                    front_x + text_x_inset
                };
                self.draw_line_centered(
                    pixmap,
                    &title_elided,
                    &sans,
                    title_px,
                    Weight::SEMIBOLD,
                    title_x,
                    front_y + title_cy,
                    scale,
                    scale_alpha(title_color, alpha),
                );

                if let Some(ref c) = count_str {
                    let count_cy = if placement == IdentityPlacement::InsideCard {
                        app_cy
                    } else {
                        title_cy
                    };
                    self.draw_line_centered(
                        pixmap,
                        c,
                        &mono,
                        FONT_COUNT_PX,
                        Weight::MEDIUM,
                        right_edge - count_w,
                        front_y + count_cy,
                        scale,
                        scale_alpha(Rgba8::COUNT, alpha),
                    );
                }

                let (body_elided, body_w) = self.elide_grapheme(
                    &body,
                    &sans,
                    body_px,
                    Weight::NORMAL,
                    content_max_w,
                    scale,
                );
                let body_x = if is_rtl_first(&body_elided) {
                    (right_edge - body_w).max(front_x + text_x_inset)
                } else {
                    front_x + text_x_inset
                };
                self.draw_line_centered(
                    pixmap,
                    &body_elided,
                    &sans,
                    body_px,
                    Weight::NORMAL,
                    body_x,
                    front_y + body_cy,
                    scale,
                    scale_alpha(body_color, alpha),
                );
            }
            DisplayLines::SingleLine { text, strong } => {
                let weight = if strong {
                    Weight::SEMIBOLD
                } else {
                    Weight::NORMAL
                };
                let color = if strong { title_color } else { body_color };
                let (line_elided, line_w) =
                    self.elide_grapheme(&text, &sans, body_px, weight, title_max_w, scale);
                let line_x = if is_rtl_first(&line_elided) {
                    (front_x + text_x_inset + title_max_w - line_w).max(front_x + text_x_inset)
                } else {
                    front_x + text_x_inset
                };
                self.draw_line_centered(
                    pixmap,
                    &line_elided,
                    &sans,
                    body_px,
                    weight,
                    line_x,
                    front_y + single_cy,
                    scale,
                    scale_alpha(color, alpha),
                );

                if let Some(ref c) = count_str {
                    self.draw_line_centered(
                        pixmap,
                        c,
                        &mono,
                        FONT_COUNT_PX,
                        Weight::MEDIUM,
                        right_edge - count_w,
                        front_y + single_cy,
                        scale,
                        scale_alpha(Rgba8::COUNT, alpha),
                    );
                }
            }
        }

        identity
    }

    /// Paint a small caption label onto a preview sheet pixmap (for visual exploration comparisons).
    pub fn draw_caption(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x_logical: f32,
        cy_logical: f32,
        scale: f32,
        color: Rgba8,
    ) {
        let sans = self.sans_family.clone();
        self.draw_line_centered(
            pixmap,
            text,
            &sans,
            12.5,
            Weight::SEMIBOLD,
            x_logical,
            cy_logical,
            scale,
            color,
        );
    }

    fn shape_single_line(
        &mut self,
        text: &str,
        family: &str,
        logical_px: f32,
        weight: Weight,
        scale: f32,
    ) -> Buffer {
        let px_size = logical_px * scale;
        let line_h = (px_size * 1.25).ceil();
        let mut buf = Buffer::new(&mut self.font_system, Metrics::new(px_size, line_h));
        buf.set_wrap(&mut self.font_system, Wrap::None);
        buf.set_size(
            &mut self.font_system,
            Some(4096.0 * scale),
            Some(line_h * 2.0),
        );
        let attrs = Attrs::new().family(Family::Name(family)).weight(weight);
        buf.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.font_system, false);
        buf
    }

    fn measure_line_logical(
        &mut self,
        text: &str,
        family: &str,
        logical_px: f32,
        weight: Weight,
        scale: f32,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let buf = self.shape_single_line(text, family, logical_px, weight, scale);
        let px_w = buf.layout_runs().next().map(|r| r.line_w).unwrap_or(0.0);
        px_w / scale
    }

    /// Elide at grapheme-cluster boundaries (`unicode-segmentation`) so emoji sequences,
    /// combining marks, and RTL clusters are never torn apart.
    fn elide_grapheme(
        &mut self,
        text: &str,
        family: &str,
        logical_px: f32,
        weight: Weight,
        max_logical_w: f32,
        scale: f32,
    ) -> (String, f32) {
        let full_w = self.measure_line_logical(text, family, logical_px, weight, scale);
        if full_w <= max_logical_w + 0.25 {
            return (text.to_string(), full_w);
        }

        let graphemes: Vec<&str> = text.graphemes(true).collect();
        if graphemes.is_empty() {
            return (String::new(), 0.0);
        }

        let mut lo = 0usize;
        let mut hi = graphemes.len();
        let mut best = (
            "…".to_string(),
            self.measure_line_logical("…", family, logical_px, weight, scale),
        );

        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let mut candidate: String = graphemes[..mid].concat();
            while candidate.ends_with(' ') {
                candidate.pop();
            }
            candidate.push('…');
            let w = self.measure_line_logical(&candidate, family, logical_px, weight, scale);
            if w <= max_logical_w + 0.25 {
                best = (candidate, w);
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        best
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_line_centered(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        family: &str,
        logical_px: f32,
        weight: Weight,
        logical_x: f32,
        logical_cy: f32,
        scale: f32,
        color: Rgba8,
    ) {
        if text.is_empty() || color.3 == 0 {
            return;
        }
        let buf = self.shape_single_line(text, family, logical_px, weight, scale);
        let Some(run) = buf.layout_runs().next() else {
            return;
        };

        // Vertically center the cap-height / em-box cleanly on `logical_cy` without independent
        // per-line baseline drift across fractional scales.
        // Note: `glyph.physical((x, y), scale)` places the glyph baseline directly at `y`.
        let px_size = logical_px * scale;
        let baseline_y = logical_cy * scale + px_size * 0.36;
        // For RTL paragraphs, cosmic-text right-aligns glyphs against the buffer width (4096*scale).
        // Subtracting `min_x` anchors the shaped run cleanly at `logical_x * scale` while preserving
        // full bidi ordering and Arabic cursive shaping.
        let min_x = run.glyphs.iter().map(|g| g.x).fold(f32::INFINITY, f32::min);
        let base_x = logical_x * scale - if min_x.is_finite() { min_x } else { 0.0 };

        let pm_w = pixmap.width() as i32;
        let pm_h = pixmap.height() as i32;
        let data = pixmap.data_mut();

        for glyph in run.glyphs.iter() {
            let physical = glyph.physical((base_x, baseline_y), 1.0);
            let Some(img) = self
                .swash_cache
                .get_image(&mut self.font_system, physical.cache_key)
            else {
                continue;
            };
            let gw = img.placement.width as i32;
            let gh = img.placement.height as i32;
            if gw <= 0 || gh <= 0 {
                continue;
            }
            let gx0 = physical.x + img.placement.left;
            let gy0 = physical.y - img.placement.top;

            match img.content {
                SwashContent::Mask => {
                    let sr = color.0 as u32;
                    let sg = color.1 as u32;
                    let sb = color.2 as u32;
                    let sa_base = color.3 as u32;
                    for row in 0..gh {
                        let py = gy0 + row;
                        if py < 0 || py >= pm_h {
                            continue;
                        }
                        for col in 0..gw {
                            let px = gx0 + col;
                            if px < 0 || px >= pm_w {
                                continue;
                            }
                            let cov = img.data[(row * gw + col) as usize] as u32;
                            if cov == 0 {
                                continue;
                            }
                            let a = (cov * sa_base + 127) / 255;
                            let sp_r = (sr * a + 127) / 255;
                            let sp_g = (sg * a + 127) / 255;
                            let sp_b = (sb * a + 127) / 255;
                            blend_premul(data, (py * pm_w + px) as usize * 4, sp_r, sp_g, sp_b, a);
                        }
                    }
                }
                SwashContent::Color => {
                    let sa_base = color.3 as u32;
                    for row in 0..gh {
                        let py = gy0 + row;
                        if py < 0 || py >= pm_h {
                            continue;
                        }
                        for col in 0..gw {
                            let px = gx0 + col;
                            if px < 0 || px >= pm_w {
                                continue;
                            }
                            let idx = ((row * gw + col) * 4) as usize;
                            let er = img.data[idx] as u32;
                            let eg = img.data[idx + 1] as u32;
                            let eb = img.data[idx + 2] as u32;
                            let ea = (img.data[idx + 3] as u32 * sa_base + 127) / 255;
                            if ea == 0 {
                                continue;
                            }
                            let sp_r = (er * ea + 127) / 255;
                            let sp_g = (eg * ea + 127) / 255;
                            let sp_b = (eb * ea + 127) / 255;
                            blend_premul(data, (py * pm_w + px) as usize * 4, sp_r, sp_g, sp_b, ea);
                        }
                    }
                }
                SwashContent::SubpixelMask => {}
            }
        }
    }
}

#[inline]
fn blend_premul(data: &mut [u8], idx: usize, sr: u32, sg: u32, sb: u32, sa: u32) {
    let inv = 255 - sa;
    let dr = data[idx] as u32;
    let dg = data[idx + 1] as u32;
    let db = data[idx + 2] as u32;
    let da = data[idx + 3] as u32;
    data[idx] = (sr + (dr * inv + 127) / 255).min(255) as u8;
    data[idx + 1] = (sg + (dg * inv + 127) / 255).min(255) as u8;
    data[idx + 2] = (sb + (db * inv + 127) / 255).min(255) as u8;
    data[idx + 3] = (sa + (da * inv + 127) / 255).min(255) as u8;
}

fn scale_alpha(c: Rgba8, alpha: f32) -> Rgba8 {
    Rgba8(
        c.0,
        c.1,
        c.2,
        ((c.3 as f32) * alpha).round().clamp(0.0, 255.0) as u8,
    )
}

/// Detect whether the first strong directional character is RTL (Arabic, Hebrew, Syriac, Thaana).
fn is_rtl_first(s: &str) -> bool {
    for ch in s.chars() {
        let cp = ch as u32;
        if (0x0590..=0x08FF).contains(&cp)
            || (0xFB1D..=0xFDFF).contains(&cp)
            || (0xFE70..=0xFEFF).contains(&cp)
        {
            return true;
        }
        if ch.is_alphabetic() {
            return false;
        }
    }
    false
}

fn parse_fontconfig_dirs(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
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

fn font_search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut push_if_dir = |p: PathBuf| {
        if p.is_dir() && !roots.contains(&p) {
            roots.push(p);
        }
    };
    if let Ok(home) = env::var("HOME") {
        push_if_dir(PathBuf::from(&home).join(".local/share/fonts"));
        push_if_dir(PathBuf::from(&home).join(".nix-profile/share/fonts"));
        push_if_dir(
            PathBuf::from(&home)
                .join(".local/state/nix/profiles/home-manager/home-path/share/fonts"),
        );
    }
    if let Ok(user) = env::var("USER") {
        push_if_dir(PathBuf::from(format!(
            "/etc/profiles/per-user/{user}/share/fonts"
        )));
    }
    push_if_dir(PathBuf::from("/run/current-system/sw/share/fonts"));
    push_if_dir(PathBuf::from("/usr/share/fonts"));

    parse_fontconfig_dirs(Path::new("/etc/fonts/fonts.conf"), &mut roots);
    if let Ok(entries) = std::fs::read_dir("/etc/fonts/conf.d") {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("conf") {
                parse_fontconfig_dirs(&p, &mut roots);
            }
        }
    }
    roots
}

fn find_font_matching(roots: &[PathBuf], substr: &str) -> Option<PathBuf> {
    let needle = substr.to_ascii_lowercase();
    for root in roots {
        if let Some(found) = walk_for_matching(root, &needle, 4) {
            return Some(found);
        }
    }
    None
}

fn walk_for_matching(dir: &Path, needle: &str, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() && depth > 0 {
            if let Some(found) = walk_for_matching(&p, needle, depth - 1) {
                return Some(found);
            }
        } else if p.is_file()
            && let Some(name) = p.file_name().and_then(|s| s.to_str())
        {
            let lower = name.to_ascii_lowercase();
            if (lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc"))
                && lower.contains(needle)
            {
                return Some(p);
            }
        }
    }
    None
}
