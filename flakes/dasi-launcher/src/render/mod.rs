mod dashboard;
mod footer;
mod header;
mod overlays;
mod preview;
mod preview_file;
mod primitives;
mod rows;
mod text;

use crate::layout;
use layout::{CORNER_RADIUS, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X, SheetLayout};
#[cfg(feature = "render-test")]
pub use primitives::render_full_preview;
pub use primitives::{copy_pixmap_to_wl_abgr8888, copy_pixmap_to_wl_argb8888};

use crate::config::{AppConfig, Rgba};
use crate::presentation::LauncherView;
use cosmic_text::{CacheKey, FontSystem, SwashCache};
use layout::INPUT_H;
use primitives::{
    draw_chrome_shadow, fill_rect, fill_rect_px, fill_rounded_rect, fill_rounded_rect_vgrad_source,
    rect_pixel_bounds, stroke_rounded_rect,
};
use std::borrow::Borrow;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use text::{find_font_matching, system_font_roots};
use tiny_skia::Pixmap;

pub(super) trait ShapeKeyLike {
    fn fields(&self) -> (&str, &str, u32, u32, u16, bool);
}

impl Hash for dyn ShapeKeyLike + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.fields().hash(state);
    }
}

impl PartialEq for dyn ShapeKeyLike + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.fields() == other.fields()
    }
}

impl Eq for dyn ShapeKeyLike + '_ {}

#[derive(Clone)]
struct ShapeKey {
    text: String,
    family: String,
    px_size_10: u32,
    px_lh_10: u32,
    weight: u16,
    italic: bool,
}

impl ShapeKeyLike for ShapeKey {
    #[inline]
    fn fields(&self) -> (&str, &str, u32, u32, u16, bool) {
        (
            &self.text,
            &self.family,
            self.px_size_10,
            self.px_lh_10,
            self.weight,
            self.italic,
        )
    }
}

impl Hash for ShapeKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.fields().hash(state);
    }
}

impl PartialEq for ShapeKey {
    fn eq(&self, other: &Self) -> bool {
        self.fields() == other.fields()
    }
}

impl Eq for ShapeKey {}

impl<'a> Borrow<dyn ShapeKeyLike + 'a> for ShapeKey {
    fn borrow(&self) -> &(dyn ShapeKeyLike + 'a) {
        self
    }
}

pub(super) struct ShapeKeyRef<'a> {
    pub text: &'a str,
    pub family: &'a str,
    pub px_size_10: u32,
    pub px_lh_10: u32,
    pub weight: u16,
    pub italic: bool,
}

impl ShapeKeyLike for ShapeKeyRef<'_> {
    #[inline]
    fn fields(&self) -> (&str, &str, u32, u32, u16, bool) {
        (
            self.text,
            self.family,
            self.px_size_10,
            self.px_lh_10,
            self.weight,
            self.italic,
        )
    }
}

#[derive(Clone)]
pub(super) struct CachedGlyph {
    pub(super) cache_key: CacheKey,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) end_byte: u32,
    pub(super) right_px: f32,
}

pub(super) struct CachedRun {
    pub(super) line_w: f32,
    pub(super) glyphs: Vec<CachedGlyph>,
}

struct ShapeCacheEntry {
    last_used: u64,
    run: Arc<CachedRun>,
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct WrapKey {
    text: String,
    family: String,
    px_size_10: u32,
    px_lh_10: u32,
    max_w_10: u32,
    max_lines: usize,
}

pub(super) struct WrappedLine {
    pub(super) y_offset: f32,
    pub(super) run: CachedRun,
}

struct WrapCacheEntry {
    last_used: u64,
    end_y_offset: f32,
    lines: Arc<Vec<WrappedLine>>,
}

#[derive(PartialEq, Eq, Clone)]
struct ChromeKey {
    pw: u32,
    ph: u32,
    scale_100: u32,
    sheet_w: i32,
    sheet_h: i32,
    is_light: bool,
    glass: bool,
    bg: Rgba,
    panel_bg: Rgba,
    outline: Rgba,
}

struct CaretBackup {
    pw: u32,
    ph: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    bg: Vec<u8>,
    last_color: Rgba,
}

pub struct Renderer {
    pub glass: bool,
    font_system: FontSystem,
    swash_cache: SwashCache,
    shape_cache: HashMap<ShapeKey, ShapeCacheEntry>,
    shape_gen: u64,
    mono_metrics_cache: HashMap<(u32, u16), (f32, f32)>,
    wrap_cache: HashMap<WrapKey, WrapCacheEntry>,
    wrap_gen: u64,
    chrome_cache: Vec<(ChromeKey, Pixmap)>,
    scratch: Option<Pixmap>,
    panel_backdrop: Option<Pixmap>,
    caret_backup: Option<CaretBackup>,
    sans_family: String,
    mono_code_family: String,
    icon_family: String,
    emoji_family: String,
}

impl Renderer {
    pub fn new(cfg: &AppConfig) -> Self {
        let mut db = cosmic_text::fontdb::Database::new();

        // 1. Optional bundled fonts directory
        if let Ok(entries) = fs::read_dir(&cfg.fonts_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(ext) = p.extension().and_then(|s| s.to_str())
                    && matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc")
                {
                    let _ = db.load_font_file(&p);
                }
            }
        }

        // 2. Explicit env fonts or discovered system fonts (Geist, Geist Mono, Material Symbols, Noto Color Emoji)
        let search_roots = system_font_roots();
        for (env_var, patterns) in [
            (
                "DASI_SANS_FONT",
                &[
                    "Geist-Regular",
                    "Geist-Medium",
                    "Geist-SemiBold",
                    "Geist-Bold",
                    "Geist[wght]",
                    "Inter.ttc",
                    "Inter-Regular",
                    "DejaVuSans.ttf",
                ][..],
            ),
            (
                "DASI_MONO_FONT",
                &[
                    "GeistMono-Regular",
                    "GeistMono-Medium",
                    "GeistMono-SemiBold",
                    "GeistMono[wght]",
                    "CascadiaCodeNF-Regular",
                    "CascadiaMono-Regular",
                    "DejaVuSansMono",
                ][..],
            ),
            (
                "DASI_ICON_FONT",
                &[
                    "MaterialSymbolsRounded",
                    "MaterialSymbolsOutlined",
                    "MaterialSymbolsSharp",
                ][..],
            ),
            ("DASI_EMOJI_FONT", &["NotoColorEmoji"][..]),
        ] {
            if let Ok(raw) = env::var(env_var)
                && !raw.is_empty()
            {
                let mut loaded_any = false;
                for p in raw.split(':').filter(|s| !s.is_empty()) {
                    if Path::new(p).is_file() {
                        let _ = db.load_font_file(p);
                        loaded_any = true;
                    }
                }
                if loaded_any {
                    continue;
                }
            }
            for pat in patterns {
                if let Some(found) = find_font_matching(&search_roots, pat) {
                    let _ = db.load_font_file(&found);
                    if !pat.starts_with("Geist")
                        && !pat.starts_with("Cascadia")
                        && !pat.starts_with("Inter-")
                    {
                        break;
                    }
                }
            }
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
                        .find(|(name, _)| name.to_lowercase().contains(&cand.to_lowercase()))
                        .map(|(name, _)| name.clone())
                }) {
                    return found;
                }
            }
            fallback.to_string()
        };

        let sans_family = pick_family(
            &[
                "Geist",
                "Inter",
                "Inter Display",
                "SF Pro Text",
                "DejaVu Sans",
            ],
            "sans-serif",
        );
        let mono_code_family = pick_family(
            &[
                "Geist Mono",
                "Cascadia Code NF",
                "Cascadia Mono",
                "Cascadia Code",
                "DejaVu Sans Mono",
            ],
            "monospace",
        );
        let icon_family = pick_family(
            &[
                "Material Symbols Rounded",
                "Material Symbols Outlined",
                "Material Symbols Sharp",
            ],
            "Material Symbols Rounded",
        );
        let emoji_family = pick_family(&["Noto Color Emoji"], "Noto Color Emoji");

        let font_system = FontSystem::new_with_locale_and_db("en-US".into(), db);
        Self {
            glass: false,
            font_system,
            swash_cache: SwashCache::new(),
            shape_cache: HashMap::with_capacity(512),
            shape_gen: 0,
            mono_metrics_cache: HashMap::with_capacity(16),
            wrap_cache: HashMap::with_capacity(64),
            wrap_gen: 0,
            chrome_cache: Vec::with_capacity(4),
            scratch: None,
            panel_backdrop: None,
            caret_backup: None,
            sans_family,
            mono_code_family,
            icon_family,
            emoji_family,
        }
    }

    pub fn prewarm_chrome(&mut self, state: &LauncherView, layout: &SheetLayout, scale: f32) {
        let _ = self.ensure_chrome(state, layout, scale);
    }

    fn ensure_chrome(&mut self, state: &LauncherView, layout: &SheetLayout, scale: f32) -> &Pixmap {
        let pw = ((layout.surface_w as f32) * scale).round().max(1.0) as u32;
        let ph = ((layout.surface_h as f32) * scale).round().max(1.0) as u32;
        let t = state.theme;

        let key = ChromeKey {
            pw,
            ph,
            scale_100: (scale * 100.0).round() as u32,
            sheet_w: layout.sheet_w,
            sheet_h: layout.sheet_h,
            is_light: t.is_light,
            glass: self.glass,
            bg: t.bg,
            panel_bg: t.panel_bg,
            outline: t.outline,
        };

        if let Some(pos) = self.chrome_cache.iter().position(|(k, _)| *k == key) {
            if pos != 0 {
                let entry = self.chrome_cache.remove(pos);
                self.chrome_cache.insert(0, entry);
            }
            return &self.chrome_cache[0].1;
        }

        let mut pm = Pixmap::new(pw, ph).expect("chrome pixmap");
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let sh = layout.sheet_h as f32;

        if t.id == "mono" {
            fill_rounded_rect(&mut pm, scale, ox, oy, sw, sh, 6.0, t.panel_bg);
            stroke_rounded_rect(
                &mut pm,
                scale,
                ox + 0.5,
                oy + 0.5,
                sw - 1.0,
                sh - 1.0,
                5.5,
                1.0,
                t.outline,
            );
        } else {
            // 1. Multi-layer smooth rounded macOS window drop shadow (single-pass analytic SDF + 1D edges).
            let cut_inset = CORNER_RADIUS + 2.0;
            let shadow_alpha_scale = 0.78;
            draw_chrome_shadow(
                &mut pm,
                scale,
                ox,
                oy,
                sw,
                sh,
                CORNER_RADIUS,
                cut_inset,
                shadow_alpha_scale,
                &[
                    (24.0_f32, 16.0_f32, 0.014_f32),
                    (21.0, 14.0, 0.018),
                    (18.0, 12.0, 0.024),
                    (15.0, 10.0, 0.032),
                    (12.5, 8.2, 0.042),
                    (10.0, 6.5, 0.054),
                    (7.8, 5.0, 0.068),
                    (5.8, 3.6, 0.085),
                    (4.0, 2.4, 0.105),
                    (2.6, 1.5, 0.128),
                    (1.4, 0.8, 0.155),
                    (0.5, 0.3, 0.180),
                ],
            );

            // 2. Subtle dark outer halo around the window rim
            let outer_halo = if t.is_light {
                Rgba::new(0, 0, 0, 36)
            } else {
                Rgba::new(0, 0, 0, 140)
            };
            stroke_rounded_rect(
                &mut pm,
                scale,
                ox - 0.5,
                oy - 0.5,
                sw + 1.0,
                sh + 1.0,
                CORNER_RADIUS + 0.5,
                1.0,
                outer_halo,
            );

            // Replace the shadow inside the panel so it cannot darken the glass.
            let opacity = if self.glass { 0.94 } else { 0.99 };
            let top = t.panel_bg.alpha(opacity);
            let bottom = t.panel_bg.mix(t.bg, 0.55).alpha(opacity + 0.03);
            fill_rounded_rect_vgrad_source(
                &mut pm,
                scale,
                ox,
                oy,
                sw,
                sh,
                CORNER_RADIUS,
                top,
                bottom,
            );

            stroke_rounded_rect(
                &mut pm,
                scale,
                ox + 0.5,
                oy + 0.5,
                sw - 1.0,
                sh - 1.0,
                CORNER_RADIUS - 0.5,
                1.0,
                t.outline,
            );

            // A narrow top reflection catches the rim without outlining every edge.
            fill_rect(
                &mut pm,
                scale,
                ox + CORNER_RADIUS,
                oy,
                sw - CORNER_RADIUS * 2.,
                1.,
                t.fg.alpha(0.075),
            );
        }

        if self.chrome_cache.len() >= 4 {
            self.chrome_cache.pop();
        }
        self.chrome_cache.insert(0, (key, pm));
        &self.chrome_cache[0].1
    }

    pub(super) fn draw_caret(
        &mut self,
        pixmap: &mut Pixmap,
        scale: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Rgba,
    ) {
        let Some((x0, y0, x1, y1)) = rect_pixel_bounds(pixmap, scale, x, y, w, h) else {
            return;
        };
        let pw = pixmap.width() as usize;
        let span = (x1 - x0) as usize;
        let rows = (y1 - y0) as usize;
        let mut bg = Vec::with_capacity(span * rows * 4);
        let data = pixmap.data();
        for row in y0..y1 {
            let start = (row as usize * pw + x0 as usize) * 4;
            bg.extend_from_slice(&data[start..start + span * 4]);
        }
        fill_rect_px(pixmap, x0, y0, x1, y1, color);
        self.caret_backup = Some(CaretBackup {
            pw: pixmap.width(),
            ph: pixmap.height(),
            x0,
            y0,
            x1,
            y1,
            bg,
            last_color: color,
        });
    }

    pub fn has_scratch_matching(&self, layout: &SheetLayout, scale: f32) -> bool {
        let pw = ((layout.surface_w as f32) * scale).round().max(1.0) as u32;
        let ph = ((layout.surface_h as f32) * scale).round().max(1.0) as u32;
        self.scratch
            .as_ref()
            .is_some_and(|pm| pm.width() == pw && pm.height() == ph)
    }

    /// Update only the caret pixels in-place in `self.scratch`.
    /// Returns `Some((x, y, w, h))` in physical pixels if the caret changed.
    pub fn repaint_caret_in_place(&mut self, color: Rgba) -> Option<(i32, i32, i32, i32)> {
        let pm = self.scratch.as_mut()?;
        let backup = self.caret_backup.as_mut()?;
        if backup.pw != pm.width() || backup.ph != pm.height() || backup.last_color == color {
            return None;
        }
        let pw = pm.width() as usize;
        let span = (backup.x1 - backup.x0) as usize;
        let data = pm.data_mut();
        for (i, row) in (backup.y0..backup.y1).enumerate() {
            let dst_start = (row as usize * pw + backup.x0 as usize) * 4;
            let src_start = i * span * 4;
            data[dst_start..dst_start + span * 4]
                .copy_from_slice(&backup.bg[src_start..src_start + span * 4]);
        }
        fill_rect_px(pm, backup.x0, backup.y0, backup.x1, backup.y1, color);
        backup.last_color = color;
        Some((
            backup.x0,
            backup.y0,
            backup.x1 - backup.x0,
            backup.y1 - backup.y0,
        ))
    }

    pub fn render_sheet(
        &mut self,
        state: &LauncherView,
        layout: &SheetLayout,
        scale: f32,
    ) -> &Pixmap {
        self.render_frame(state, layout, scale, &Default::default())
    }

    pub fn last_frame(&self) -> Option<&Pixmap> {
        self.scratch.as_ref()
    }

    pub fn render_frame(
        &mut self,
        state: &LauncherView,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) -> &Pixmap {
        let footer = layout::footer(state, layout, &mut TextMetrics(self, scale));
        self.paint(state, layout, scale, frame, footer)
    }

    pub fn clear_panel_backdrop(&mut self) {
        self.panel_backdrop = None;
    }

    // Only the foreground changed. Always lay out and paint the current footer,
    // including confirmation, empty filter and nested menu states.
    pub fn paint_panel_update(
        &mut self, state: &LauncherView, layout: &SheetLayout, scale: f32,
        frame: &crate::motion::Frame, footer: layout::Footer,
    ) -> &Pixmap {
        if state.panel.is_some() && self.has_scratch_matching(layout, scale)
            && let Some(base) = &self.panel_backdrop
            && self.scratch.as_ref().is_some_and(|pm| pm.width() == base.width() && pm.height() == base.height())
        {
            let mut pm = self.scratch.take().unwrap();
            pm.data_mut().copy_from_slice(base.data());
            self.caret_backup = None;
            self.draw_footer(&mut pm, state, layout, scale, frame, footer);
            return self.scratch.insert(pm);
        }
        self.paint(state, layout, scale, frame, footer)
    }

    pub fn paint(
        &mut self,
        state: &LauncherView,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
        footer: layout::Footer,
    ) -> &Pixmap {
        let pw = ((layout.surface_w as f32) * scale).round().max(1.0) as u32;
        let ph = ((layout.surface_h as f32) * scale).round().max(1.0) as u32;
        self.caret_backup = None;

        // Fast-copy cached rounded shadow + window chrome (~0.15ms)
        let mut pixmap = self
            .scratch
            .take()
            .filter(|pm| pm.width() == pw && pm.height() == ph)
            .unwrap_or_else(|| Pixmap::new(pw, ph).expect("pixmap allocation"));
        pixmap
            .data_mut()
            .copy_from_slice(self.ensure_chrome(state, layout, scale).data());

        // Keep the split preview recess outside ChromeKey
        // so toggling preview or arming confirmation never regenerates the drop shadow.
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let t = state.theme;
        if layout.preview_w > 0 {
            let preview = layout.preview_rect();
            let split_x = if layout.preview_left { preview.x + preview.w } else { preview.x };
            let body_top = preview.y;
            let body_h = preview.h;
            let input_div = t.hairline;
            let recess = if t.is_light {
                t.bg_alt.alpha(0.45)
            } else {
                t.bg.mix(t.bg_alt, 0.5).alpha(0.36)
            };
            fill_rect(
                &mut pixmap,
                scale,
                preview.x + 1.0,
                body_top,
                (layout.preview_w as f32 - 2.0).max(0.0),
                body_h,
                recess,
            );
            fill_rect(
                &mut pixmap,
                scale,
                split_x,
                body_top,
                1.0,
                body_h,
                input_div,
            );
        }
        // Consistent 1px hairline anchor separating the search/header bar from body content.
        fill_rect(
            &mut pixmap,
            scale,
            ox + 1.0,
            oy + if layout.input_y == 0 { INPUT_H } else { layout.input_y - 1 } as f32,
            sw - 2.0,
            1.0,
            t.fg.alpha(if t.is_light { 0.08 } else { 0.07 }),
        );

        self.draw_input_bar(&mut pixmap, state, layout, scale, frame);
        if state.sheet.dashboard && !state.sheet.show_help {
            self.draw_dashboard(&mut pixmap, state, layout, scale, frame);
        } else {
            self.draw_body(&mut pixmap, state, layout, scale, frame);
        }
        if state.panel.is_some() && layout.has_footer {
            Self::dim_panel_backdrop(&mut pixmap, state.theme, layout, scale);
            if let Some(base) = self.panel_backdrop.as_mut().filter(|pm| pm.width() == pixmap.width() && pm.height() == pixmap.height()) {
                base.data_mut().copy_from_slice(pixmap.data());
            } else {
                self.panel_backdrop = Some(pixmap.clone());
            }
        } else {
            self.clear_panel_backdrop();
        }
        if layout.has_footer {
            self.draw_footer(&mut pixmap, state, layout, scale, frame, footer);
        }

        self.scratch.insert(pixmap)
    }
}

pub struct TextMetrics<'a>(pub &'a mut Renderer, pub f32);
impl layout::Metrics for TextMetrics<'_> {
    fn label(&mut self, text: &str, primary: bool) -> f32 {
        let family = self.0.sans_family.clone();
        self.0.measure_text(
            self.1,
            text,
            &family,
            12.,
            if primary {
                cosmic_text::Weight::MEDIUM
            } else {
                cosmic_text::Weight::NORMAL
            },
            None,
        )
    }
    fn key(&mut self, text: &str) -> f32 {
        let family = self.0.mono_code_family.clone();
        self.0.measure_text(
            self.1,
            text,
            &family,
            10.5,
            cosmic_text::Weight::MEDIUM,
            None,
        )
    }
    fn metadata(&mut self, text: &str, max: f32) -> (String, f32) {
        let family = self.0.sans_family.clone();
        self.0.elide_text(
            self.1,
            text,
            &family,
            12.5,
            cosmic_text::Weight::NORMAL,
            max,
        )
    }
}

impl Rgba {
    fn to_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }
}
