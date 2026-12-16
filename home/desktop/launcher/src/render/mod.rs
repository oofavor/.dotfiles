mod footer;
mod header;
mod layout;
mod overlays;
mod preview;
mod preview_file;
mod primitives;
mod rows;
mod text;

pub use layout::{
    CORNER_RADIUS, MIN_PREVIEW_WIDTH, DisplayEntry, HitMap, HitTarget, LogicalRect, SHADOW_PAD_TOP, SHADOW_PAD_X,
    SheetLayout, compute_layout, max_rows, sheet_top,
};
pub use primitives::{copy_pixmap_to_wl_argb8888, render_full_preview};

use crate::config::{AppConfig, Rgba};
use crate::state::LauncherState;
use cosmic_text::{CacheKey, FontSystem, SwashCache};
use layout::{FOOTER_H, INPUT_H};
use primitives::{
    fill_bottom_rounded_rect, fill_rect, fill_rounded_rect, rounded_rect_path, stroke_rounded_rect,
};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;
use text::{find_font_matching, system_font_roots};
use tiny_skia::{Color, FillRule, Paint, Pixmap, Stroke, Transform};

#[derive(Hash, PartialEq, Eq, Clone)]
struct ShapeKey {
    text: String,
    family: String,
    px_size_10: u32,
    px_lh_10: u32,
    weight: u16,
    italic: bool,
}

#[derive(Clone)]
struct CachedGlyph {
    cache_key: CacheKey,
    x: i32,
    y: i32,
}

#[derive(Clone)]
struct CachedRun {
    line_w: f32,
    glyphs: Vec<CachedGlyph>,
}

#[derive(PartialEq, Eq, Clone)]
struct ChromeKey {
    pw: u32,
    ph: u32,
    scale_100: u32,
    sheet_w: i32,
    sheet_h: i32,
    preview_w: i32,
    footer_y: i32,
    is_light: bool,
    armed: bool,
    glass: bool,
    accent: Rgba,
    panel_bg: Rgba,
    bg_alt: Rgba,
    outline: Rgba,
    bar_alert: Rgba,
}

pub struct Renderer {
    pub glass: bool,
    font_system: FontSystem,
    swash_cache: SwashCache,
    shape_cache: HashMap<ShapeKey, CachedRun>,
    chrome_cache: Option<(ChromeKey, Pixmap)>,
    scratch: Option<Pixmap>,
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
                "FOLIO_SANS_FONT",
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
                "FOLIO_MONO_FONT",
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
                "FOLIO_ICON_FONT",
                &[
                    "MaterialSymbolsRounded",
                    "MaterialSymbolsOutlined",
                    "MaterialSymbolsSharp",
                ][..],
            ),
            ("FOLIO_EMOJI_FONT", &["NotoColorEmoji"][..]),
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
            chrome_cache: None,
            scratch: None,
            sans_family,
            mono_code_family,
            icon_family,
            emoji_family,
        }
    }

    fn ensure_chrome(
        &mut self,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
    ) -> &Pixmap {
        let pw = ((layout.surface_w as f32) * scale).round().max(1.0) as u32;
        let ph = ((layout.surface_h as f32) * scale).round().max(1.0) as u32;
        let t = &state.theme;
        let armed = !state.armed.is_empty();

        let key = ChromeKey {
            pw,
            ph,
            scale_100: (scale * 100.0).round() as u32,
            sheet_w: layout.sheet_w,
            sheet_h: layout.sheet_h,
            preview_w: layout.preview_w,
            footer_y: layout.footer_y,
            is_light: t.is_light,
            armed,
            glass: self.glass,
            accent: t.accent,
            panel_bg: t.panel_bg,
            bg_alt: t.bg_alt,
            outline: t.outline,
            bar_alert: t.bar_alert,
        };

        let hit = matches!(&self.chrome_cache, Some((k, _)) if *k == key);
        if !hit {
            let mut pm = Pixmap::new(pw, ph).expect("chrome pixmap");
            let ox = SHADOW_PAD_X as f32;
            let oy = SHADOW_PAD_TOP as f32;
            let sw = layout.sheet_w as f32;
            let sh = layout.sheet_h as f32;

            // 1. Multi-layer smooth rounded macOS window drop shadow
            let shadow_alpha_scale: f32 = if t.is_light { 0.22 } else { 0.92 };
            for (spread, dy, alpha) in [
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
            ] {
                let a = ((alpha * shadow_alpha_scale * 255.0).round() as u8).max(1);
                fill_rounded_rect(
                    &mut pm,
                    scale,
                    ox - spread,
                    oy - spread * 0.45 + dy,
                    sw + spread * 2.0,
                    sh + spread * 1.35,
                    CORNER_RADIUS + spread * 0.65,
                    Rgba::new(0, 0, 0, a),
                );
            }

            // 2. Subtle dark outer halo around the window rim
            let outer_halo = if t.is_light {
                Rgba::new(0, 0, 0, 36)
            } else {
                Rgba::new(0, 0, 0, 196)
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
            let tint = if t.is_light { 0.022 } else { 0.055 };
            let opacity = if self.glass {
                if t.is_light { 0.82 } else { 0.72 }
            } else {
                0.97
            };
            let top = t.panel_bg.mix(t.accent, tint).alpha(opacity);
            let bottom = t.panel_bg.mix(t.accent, tint * 0.28).alpha(opacity + 0.025);
            let mut paint = Paint::default();
            paint.blend_mode = tiny_skia::BlendMode::Source;
            paint.shader = tiny_skia::LinearGradient::new(
                tiny_skia::Point::from_xy(0., oy * scale),
                tiny_skia::Point::from_xy(0., (oy + sh) * scale),
                vec![
                    tiny_skia::GradientStop::new(0., top.to_skia()),
                    tiny_skia::GradientStop::new(1., bottom.to_skia()),
                ],
                tiny_skia::SpreadMode::Pad,
                Transform::identity(),
            )
            .unwrap();
            let path = rounded_rect_path(
                ox * scale,
                oy * scale,
                sw * scale,
                sh * scale,
                CORNER_RADIUS * scale,
            )
            .unwrap();
            pm.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );

            let fy = oy + layout.footer_y as f32;

            // Optional Telescope split preview pane recess + 1px divider
            let input_div = if t.is_light {
                Rgba::new(0, 0, 0, 22)
            } else {
                Rgba::new(255, 255, 255, 24)
            };
            if layout.preview_w > 0 {
                let split_x = ox + layout.list_w() as f32;
                let body_top = oy + (INPUT_H + 1) as f32;
                let body_h = (fy - 1.0 - body_top).max(0.0);
                let recess = if t.is_light {
                    t.bg_alt.alpha(0.45)
                } else {
                    t.bg.mix(t.bg_alt, 0.5).alpha(0.36)
                };
                fill_rect(
                    &mut pm,
                    scale,
                    split_x + 1.0,
                    body_top,
                    (layout.preview_w as f32 - 2.0).max(0.0),
                    body_h,
                    recess,
                );
                fill_rect(&mut pm, scale, split_x, body_top, 1.0, body_h, input_div);
            }

            fill_bottom_rounded_rect(
                &mut pm,
                scale,
                ox,
                fy,
                sw,
                FOOTER_H as f32,
                CORNER_RADIUS,
                t.bg_alt.mix(t.accent, tint).alpha(0.68),
            );

            // 5. Horizontal 1px dividers (input bottom + footer top)
            let footer_div = if t.is_light {
                Rgba::new(0, 0, 0, 26)
            } else {
                Rgba::new(255, 255, 255, 30)
            };
            fill_rect(
                &mut pm,
                scale,
                ox + 1.0,
                oy + INPUT_H as f32,
                sw - 2.0,
                1.0,
                input_div,
            );
            fill_rect(
                &mut pm,
                scale,
                ox + 1.0,
                fy - 1.0,
                sw - 2.0,
                1.0,
                footer_div,
            );

            // The inner rim also signals a pending confirmation.
            let rim_col = if armed { t.bar_alert } else { t.outline };
            stroke_rounded_rect(
                &mut pm,
                scale,
                ox + 0.5,
                oy + 0.5,
                sw - 1.0,
                sh - 1.0,
                CORNER_RADIUS - 0.5,
                1.0,
                rim_col,
            );

            if !armed {
                let mut sheen = Paint::default();
                sheen.shader = tiny_skia::LinearGradient::new(
                    tiny_skia::Point::from_xy(0., oy * scale),
                    tiny_skia::Point::from_xy(0., (oy + INPUT_H as f32) * scale),
                    vec![
                        tiny_skia::GradientStop::new(0., Color::from_rgba8(255, 255, 255, 59)),
                        tiny_skia::GradientStop::new(1., Color::TRANSPARENT),
                    ],
                    tiny_skia::SpreadMode::Pad,
                    Transform::identity(),
                )
                .unwrap();
                pm.stroke_path(
                    &path,
                    &sheen,
                    &Stroke {
                        width: scale,
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    None,
                );
            }

            self.chrome_cache = Some((key, pm));
        }

        &self.chrome_cache.as_ref().unwrap().1
    }

    pub fn render_sheet(
        &mut self,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
    ) -> (&Pixmap, HitMap) {
        self.render_frame(state, layout, scale, &Default::default())
    }

    pub fn last_frame(&self) -> Option<&Pixmap> {
        self.scratch.as_ref()
    }

    pub fn render_frame(
        &mut self,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) -> (&Pixmap, HitMap) {
        let pw = ((layout.surface_w as f32) * scale).round().max(1.0) as u32;
        let ph = ((layout.surface_h as f32) * scale).round().max(1.0) as u32;

        // Fast-copy cached rounded shadow + window chrome (~0.15ms)
        let mut pixmap = self
            .scratch
            .take()
            .filter(|pm| pm.width() == pw && pm.height() == ph)
            .unwrap_or_else(|| Pixmap::new(pw, ph).expect("pixmap allocation"));
        pixmap
            .data_mut()
            .copy_from_slice(self.ensure_chrome(state, layout, scale).data());

        let mut hits = HitMap::default();
        hits.sheet_rect = Some(LogicalRect {
            x: SHADOW_PAD_X as f32,
            y: SHADOW_PAD_TOP as f32,
            w: layout.sheet_w as f32,
            h: layout.sheet_h as f32,
        });

        self.draw_input_bar(&mut pixmap, &mut hits, state, layout, scale, frame);
        self.draw_body(&mut pixmap, &mut hits, state, layout, scale, frame);
        self.draw_footer(&mut pixmap, &mut hits, state, layout, scale, frame);

        let pm_ref = self.scratch.insert(pixmap);
        (pm_ref, hits)
    }
}
