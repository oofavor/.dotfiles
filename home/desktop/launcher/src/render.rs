use crate::apps::DecodedImage;
use crate::config::{AppConfig, Rgba};
use crate::state::{ItemAction, ItemKind, LauncherItem, LauncherState, Mode};
use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent,
    Weight, Wrap,
};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path as SkiaPath, PathBuilder, Pixmap, PixmapPaint,
    PixmapRef, Stroke, Transform,
};

pub const SHADOW_PAD_X: i32 = 28;
pub const SHADOW_PAD_TOP: i32 = 16;
pub const SHADOW_PAD_BOTTOM: i32 = 36;

pub const CORNER_RADIUS: f32 = 14.0;
const INPUT_H: i32 = 52;
const FOOTER_H: i32 = 34;
const FIRST_HEADER_H: i32 = 26;
const SUB_HEADER_H: i32 = 26;
const LIST_BOTTOM_PAD: i32 = 6;

#[derive(Clone, Copy, Debug)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LogicalRect {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Clone, Debug)]
pub enum HitTarget {
    TogglePanel,
    ToggleHelp,
    TogglePreview,
    HelpBody,
    PanelBody,
    PanelBack,
    PanelRow(usize),
    Back,
    Breadcrumb(usize),
    ClearInput,
    TogglePasswordVis,
    Row(usize),
    ActivateSelected,
    ToggleActions,
    EscLink,
}

#[derive(Clone, Debug, Default)]
pub struct HitMap {
    pub sheet_rect: Option<LogicalRect>,
    pub list_rect: Option<LogicalRect>,
    pub targets: Vec<(LogicalRect, HitTarget)>,
}

impl HitMap {
    pub fn hit(&self, x: f32, y: f32) -> Option<HitTarget> {
        for (rect, target) in self.targets.iter().rev() {
            if rect.contains(x, y) {
                return Some(target.clone());
            }
        }
        None
    }
}

#[derive(Clone, Debug)]
pub enum DisplayEntry {
    Header { title: String, is_first: bool },
    Row(usize),
}

pub struct SheetLayout {
    pub sheet_w: i32,
    pub sheet_h: i32,
    pub preview_w: i32,
    pub surface_w: i32,
    pub surface_h: i32,
    pub max_rows: usize,
    pub visible_rows: usize,
    pub entries: Vec<DisplayEntry>,
    pub footer_y: i32,
}

impl SheetLayout {
    pub fn list_w(&self) -> i32 {
        self.sheet_w - self.preview_w
    }

    pub fn row_y(&self, index: usize, row_h: f32) -> Option<f32> {
        let mut y = (SHADOW_PAD_TOP + INPUT_H + 1) as f32;
        for entry in &self.entries {
            y += match entry {
                DisplayEntry::Header { is_first: true, .. } => FIRST_HEADER_H as f32,
                DisplayEntry::Header { .. } => SUB_HEADER_H as f32,
                DisplayEntry::Row(i) if *i == index => return Some(y),
                DisplayEntry::Row(_) => row_h,
            };
        }
        None
    }
}

fn group_title(state: &LauncherState, item: &LauncherItem) -> &'static str {
    if state.controls_root() {
        match item.key.as_str() {
            "wifi" | "bluetooth" => "Connectivity",
            "tms" | "ssh" => "Developer",
            _ => "System",
        }
    } else if item.key == "focus_session" {
        "Now"
    } else if item.kind == ItemKind::Window {
        "Open Windows"
    } else {
        "Suggestions"
    }
}

fn grouped(state: &LauncherState) -> bool {
    state.arg().is_empty() && (state.mode() == Mode::Search || state.controls_root())
}

fn build_display_entries(state: &LauncherState, visible_rows: usize) -> Vec<DisplayEntry> {
    if state.pending_network.is_some() || visible_rows == 0 {
        return Vec::new();
    }
    let mut entries = Vec::with_capacity(visible_rows + 3);
    let mut last_group = None;
    for index in state.scroll_offset..state.scroll_offset + visible_rows {
        if grouped(state) {
            let group = group_title(state, &state.items[index]);
            if last_group != Some(group) {
                entries.push(DisplayEntry::Header {
                    title: group.into(),
                    is_first: last_group.is_none(),
                });
                last_group = Some(group);
            }
        } else if entries.is_empty() {
            let title = if state.controls_root() {
                "Matches".into()
            } else {
                state.heading()
            };
            entries.push(DisplayEntry::Header {
                title,
                is_first: true,
            });
        }
        entries.push(DisplayEntry::Row(index));
    }
    entries
}

pub fn sheet_top(state: &LauncherState, height: i32) -> i32 {
    (state.bar_offset() + 24).max((height as f32 * 0.16).round() as i32)
}

fn body_height(state: &LauncherState, screen_h: i32) -> i32 {
    if state.pending_network.is_some() {
        return 60;
    }
    (screen_h - sheet_top(state, screen_h) - INPUT_H - FOOTER_H - 2 - 20).clamp(140, 384)
}

pub fn max_rows(state: &LauncherState, screen_h: i32) -> usize {
    // Keep page size stable while scrolling across group boundaries.
    let mut headers = FIRST_HEADER_H;
    if grouped(state) {
        headers += SUB_HEADER_H
            * state
                .items
                .windows(2)
                .filter(|pair| group_title(state, &pair[0]) != group_title(state, &pair[1]))
                .count() as i32;
    }
    ((body_height(state, screen_h) - headers - LIST_BOTTOM_PAD) / state.active_row_height()).max(1)
        as usize
}

pub fn compute_layout(state: &LauncherState, screen_w: i32, screen_h: i32) -> SheetLayout {
    let sheet_w = 780.min((screen_w - 32).max(320));
    let preview_w = if state.preview_visible() && sheet_w >= 560 {
        (sheet_w as f32 * 0.41).round() as i32
    } else {
        0
    };
    let max_rows = max_rows(state, screen_h);
    let visible_rows = state
        .items
        .len()
        .saturating_sub(state.scroll_offset)
        .min(max_rows);
    let entries = build_display_entries(state, visible_rows);
    let body_h = body_height(state, screen_h);
    let footer_y = INPUT_H + 1 + body_h + 1;
    let sheet_h = footer_y + FOOTER_H;

    SheetLayout {
        sheet_w,
        sheet_h,
        preview_w,
        surface_w: sheet_w + SHADOW_PAD_X * 2,
        surface_h: sheet_h + SHADOW_PAD_TOP + SHADOW_PAD_BOTTOM,
        max_rows,
        visible_rows,
        entries,
        footer_y,
    }
}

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

        // 2. Explicit env fonts or discovered system fonts (Inter, Cascadia, Material Symbols, Noto Color Emoji)
        let search_roots = system_font_roots();
        for (env_var, patterns) in [
            (
                "FOLIO_SANS_FONT",
                &[
                    "Inter.ttc",
                    "Inter-Regular",
                    "Inter-Medium",
                    "Inter-SemiBold",
                    "InterVariable",
                    "DejaVuSans.ttf",
                ][..],
            ),
            (
                "FOLIO_MONO_FONT",
                &[
                    "CascadiaCodeNF-Regular",
                    "CascadiaMono-Regular",
                    "CascadiaCode-Regular",
                    "CascadiaMonoNF-Regular",
                    "CascadiaCodeNF-SemiBold",
                    "CascadiaMono-SemiBold",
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
            if let Ok(p) = env::var(env_var)
                && !p.is_empty()
                && Path::new(&p).is_file()
            {
                let _ = db.load_font_file(&p);
                continue;
            }
            for pat in patterns {
                if let Some(found) = find_font_matching(&search_roots, pat) {
                    let _ = db.load_font_file(&found);
                    if !pat.starts_with("Cascadia") && !pat.starts_with("Inter-") {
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
            &["Inter", "Inter Display", "SF Pro Text", "DejaVu Sans"],
            "sans-serif",
        );
        let mono_code_family = pick_family(
            &[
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

        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let sh = layout.sheet_h as f32;
        let t = &state.theme;
        let armed = !state.armed.is_empty();
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();

        hits.sheet_rect = Some(LogicalRect {
            x: ox,
            y: oy,
            w: sw,
            h: sh,
        });

        let placeholder_col = if t.is_light {
            Rgba::from_hex("#74716b")
        } else {
            Rgba::from_hex("#a1a1ab")
        };

        // ── 1. Top Search / Input Bar (52pt, Telescope × fzf) ────────────
        let input_h = INPUT_H as f32;
        let mut cx = ox + 16.0;
        let right_edge = ox + sw - 14.0;

        // Leading back button when inside a sub-mode or password prompt
        if state.can_step_back() {
            let btn_rect = LogicalRect {
                x: ox + 12.0,
                y: oy + (input_h - 24.0) * 0.5,
                w: 24.0,
                h: 24.0,
            };
            let btn_bg = if state.hovered_back {
                t.fg.alpha(if t.is_light { 0.09 } else { 0.11 })
            } else {
                t.fg.alpha(if t.is_light { 0.045 } else { 0.055 })
            };
            fill_rounded_rect(
                &mut pixmap,
                scale,
                btn_rect.x,
                btn_rect.y,
                btn_rect.w,
                btn_rect.h,
                5.0,
                btn_bg,
            );
            self.draw_icon_centered(
                &mut pixmap,
                scale,
                "arrow_back",
                14.5,
                btn_rect.x + 12.0,
                btn_rect.y + 12.0,
                if armed {
                    t.bar_alert
                } else if state.hovered_back {
                    t.fg
                } else {
                    t.dim
                },
            );
            hits.targets.push((btn_rect, HitTarget::Back));
            cx = btn_rect.x + btn_rect.w + 8.0;
        }

        // Path-style monospace breadcrumbs (e.g. `@controls / wi-fi / connect`)
        let path_crumbs = state.context_path();
        if !path_crumbs.is_empty() {
            for (idx, seg) in path_crumbs.iter().enumerate() {
                if idx > 0 {
                    let slash_w = self.measure_text("/", &mono, 12.0, Weight::NORMAL, None);
                    self.draw_text(
                        &mut pixmap,
                        scale,
                        "/",
                        &mono,
                        12.0,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim.alpha(0.55),
                        cx,
                        oy + (input_h - 15.0) * 0.5,
                        slash_w + 2.0,
                        false,
                    );
                    cx += slash_w + 6.0;
                }
                let (elided, tw) = self.elide_text(seg, &mono, 12.0, Weight::MEDIUM, 150.0);
                let is_root = idx == 0;
                let ch = 22.0;
                let cy = oy + (input_h - ch) * 0.5;
                if is_root {
                    let cw = tw + 12.0;
                    fill_rounded_rect(
                        &mut pixmap,
                        scale,
                        cx,
                        cy,
                        cw,
                        ch,
                        4.5,
                        t.accent.alpha(if t.is_light { 0.11 } else { 0.14 }),
                    );
                    stroke_rounded_rect(
                        &mut pixmap,
                        scale,
                        cx + 0.5,
                        cy + 0.5,
                        cw - 1.0,
                        ch - 1.0,
                        4.0,
                        1.0,
                        t.accent.alpha(if t.is_light { 0.24 } else { 0.28 }),
                    );
                    self.draw_text(
                        &mut pixmap,
                        scale,
                        &elided,
                        &mono,
                        12.0,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        t.accent,
                        cx + 6.0,
                        cy + (ch - 15.0) * 0.5,
                        cw - 12.0,
                        false,
                    );
                    hits.targets.push((
                        LogicalRect {
                            x: cx,
                            y: cy,
                            w: cw,
                            h: ch,
                        },
                        HitTarget::Breadcrumb(idx),
                    ));
                    cx += cw + 6.0;
                } else {
                    let cw = tw + 4.0;
                    let col = if idx + 1 == path_crumbs.len() {
                        t.fg
                    } else {
                        t.dim
                    };
                    self.draw_text(
                        &mut pixmap,
                        scale,
                        &elided,
                        &mono,
                        12.0,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        col,
                        cx + 2.0,
                        cy + (ch - 15.0) * 0.5,
                        tw + 2.0,
                        false,
                    );
                    hits.targets.push((
                        LogicalRect {
                            x: cx,
                            y: cy,
                            w: cw,
                            h: ch,
                        },
                        HitTarget::Breadcrumb(idx),
                    ));
                    cx += cw + 6.0;
                }
            }
            cx += 2.0;
        }

        // Minimal `❯` Telescope/fzf prompt glyph
        let prompt_col = if armed {
            t.bar_alert
        } else if state.normal_mode() {
            t.dim.alpha(0.65)
        } else {
            t.accent
        };
        let prompt_w = self.measure_text("❯", &mono, 15.5, Weight::SEMIBOLD, None);
        self.draw_text(
            &mut pixmap,
            scale,
            "❯",
            &mono,
            15.5,
            Weight::SEMIBOLD,
            Style::Normal,
            None,
            prompt_col,
            cx,
            oy + (input_h - 19.0) * 0.5,
            prompt_w + 2.0,
            false,
        );
        cx += prompt_w + 9.0;

        // Right side of input bar (right-to-left): Eye / Clear × / Split Preview toggle / fzf N/M counter
        let mut input_right = right_edge;
        if state.pending_network.is_some() {
            let eye_rect = LogicalRect {
                x: input_right - 26.0,
                y: oy + (input_h - 26.0) * 0.5,
                w: 26.0,
                h: 26.0,
            };
            self.draw_icon_centered(
                &mut pixmap,
                scale,
                if state.show_password {
                    "visibility_off"
                } else {
                    "visibility"
                },
                17.0,
                eye_rect.x + 13.0,
                eye_rect.y + 13.0,
                if state.hovered_eye { t.fg } else { t.dim },
            );
            hits.targets.push((eye_rect, HitTarget::TogglePasswordVis));
            input_right = eye_rect.x - 8.0;
        } else {
            // Split preview toggle button (p / Alt+P)
            let prev_rect = LogicalRect {
                x: input_right - 24.0,
                y: oy + (input_h - 24.0) * 0.5,
                w: 24.0,
                h: 24.0,
            };
            let prev_active = layout.preview_w > 0;
            fill_rounded_rect(
                &mut pixmap,
                scale,
                prev_rect.x,
                prev_rect.y,
                prev_rect.w,
                prev_rect.h,
                5.0,
                if prev_active {
                    t.accent.alpha(if t.is_light { 0.14 } else { 0.18 })
                } else {
                    t.fg.alpha(if t.is_light { 0.04 } else { 0.05 })
                },
            );
            if prev_active {
                stroke_rounded_rect(
                    &mut pixmap,
                    scale,
                    prev_rect.x + 0.5,
                    prev_rect.y + 0.5,
                    prev_rect.w - 1.0,
                    prev_rect.h - 1.0,
                    4.5,
                    1.0,
                    t.accent.alpha(0.35),
                );
            }
            self.draw_icon_centered(
                &mut pixmap,
                scale,
                "vertical_split",
                14.5,
                prev_rect.x + 12.0,
                prev_rect.y + 12.0,
                if prev_active { t.accent } else { t.dim },
            );
            hits.targets.push((prev_rect, HitTarget::TogglePreview));
            input_right = prev_rect.x - 8.0;

            if !state.input.is_empty() && state.action_notice.is_none() {
                let clr_rect = LogicalRect {
                    x: input_right - 22.0,
                    y: oy + (input_h - 22.0) * 0.5,
                    w: 22.0,
                    h: 22.0,
                };
                if state.hovered_clear {
                    fill_rounded_rect(
                        &mut pixmap,
                        scale,
                        clr_rect.x,
                        clr_rect.y,
                        clr_rect.w,
                        clr_rect.h,
                        5.0,
                        t.fg.alpha(0.09),
                    );
                }
                self.draw_icon_centered(
                    &mut pixmap,
                    scale,
                    "close",
                    14.5,
                    clr_rect.x + 11.0,
                    clr_rect.y + 11.0,
                    (if state.hovered_clear { t.fg } else { t.dim }).alpha(frame.clear),
                );
                hits.targets.push((clr_rect, HitTarget::ClearInput));
                input_right = clr_rect.x - 8.0;
            }

            if state.is_loading() || state.scanning_wifi || state.discovering_bt {
                let status = if state.scanning_wifi {
                    "scanning…"
                } else if state.discovering_bt {
                    "discovering…"
                } else {
                    "loading…"
                };
                let sw_txt = self.measure_text(status, &mono, 11.5, Weight::MEDIUM, None);
                let sx = input_right - sw_txt;
                self.draw_text(
                    &mut pixmap,
                    scale,
                    status,
                    &mono,
                    11.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    t.accent.alpha(0.85),
                    sx,
                    oy + (input_h - 14.5) * 0.5,
                    sw_txt + 2.0,
                    false,
                );
                input_right = sx - 10.0;
            } else {
                // fzf-style tabular match counter (`1/7`)
                let actionable = state
                    .items
                    .iter()
                    .filter(|i| i.kind != ItemKind::Hint)
                    .count();
                if actionable > 0 {
                    let cur = (state.selected + 1).min(actionable);
                    let count_str = format!("{cur}/{actionable}");
                    let cw = self.measure_text(&count_str, &mono, 11.5, Weight::MEDIUM, None);
                    let c_x = input_right - cw;
                    let c_col = if !state.input.is_empty() || state.normal_mode() {
                        t.accent.alpha(0.85)
                    } else {
                        t.dim.alpha(0.82)
                    };
                    self.draw_text(
                        &mut pixmap,
                        scale,
                        &count_str,
                        &mono,
                        11.5,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        c_col,
                        c_x,
                        oy + (input_h - 14.5) * 0.5,
                        cw + 2.0,
                        false,
                    );
                    input_right = c_x - 10.0;
                }
            }
        }

        // Input text / placeholder / ghost completion / caret (always monospace)
        let input_w = (input_right - cx).max(40.0);
        let in_family: &str = &mono;
        let in_size: f32 = 15.0;
        let in_line_h = (in_size * 1.25).round();
        let in_y = oy + (input_h - in_line_h) * 0.5;

        let caret = t.accent.alpha(
            if state.panel.is_some() || state.show_help || state.normal_mode() {
                0.
            } else {
                frame.caret
            },
        );
        if state.pending_network.is_some() {
            if state.password.is_empty() {
                self.draw_text(
                    &mut pixmap,
                    scale,
                    "Enter Wi-Fi password...",
                    in_family,
                    in_size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    placeholder_col,
                    cx,
                    in_y,
                    input_w,
                    true,
                );
                fill_rect(
                    &mut pixmap,
                    scale,
                    cx - 1.5,
                    oy + (input_h - 19.0) * 0.5,
                    2.0,
                    19.0,
                    caret,
                );
            } else {
                let shown = if state.show_password {
                    state.password.clone()
                } else {
                    "•".repeat(state.password.chars().count())
                };
                let tw = self.draw_text(
                    &mut pixmap,
                    scale,
                    &shown,
                    in_family,
                    in_size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.text_strong,
                    cx,
                    in_y,
                    input_w,
                    true,
                );
                let caret_x = (cx + tw + 1.5).min(input_right - 2.0);
                fill_rect(
                    &mut pixmap,
                    scale,
                    caret_x,
                    oy + (input_h - 19.0) * 0.5,
                    2.0,
                    19.0,
                    caret,
                );
            }
        } else if state.input.is_empty() {
            fill_rect(
                &mut pixmap,
                scale,
                cx - 2.0,
                oy + (input_h - 19.0) * 0.5,
                2.0,
                19.0,
                caret,
            );
            let ph = state.placeholder();
            self.draw_text(
                &mut pixmap,
                scale,
                &ph,
                in_family,
                in_size,
                Weight::NORMAL,
                Style::Normal,
                None,
                placeholder_col,
                cx,
                in_y,
                input_w,
                true,
            );
        } else {
            let tw = self.draw_text(
                &mut pixmap,
                scale,
                &state.input,
                in_family,
                in_size,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.text_strong,
                cx,
                in_y,
                input_w,
                true,
            );
            let before = state.input.get(..state.cursor).unwrap_or(&state.input);
            let advance = if before == state.input {
                tw
            } else {
                self.measure_text(before, in_family, in_size, Weight::NORMAL, None)
            };
            let caret_x = (cx + advance + 1.5).min(input_right - 2.0);
            if state.action_notice.is_none() {
                fill_rect(
                    &mut pixmap,
                    scale,
                    caret_x,
                    oy + (input_h - 19.0) * 0.5,
                    2.0,
                    19.0,
                    caret,
                );
            }
            let sugg = state.suggestion();
            if state.cursor == state.input.len() && !sugg.is_empty() && caret_x + 8.0 < input_right
            {
                self.draw_text(
                    &mut pixmap,
                    scale,
                    &sugg,
                    in_family,
                    in_size,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    placeholder_col,
                    caret_x + 2.0,
                    in_y,
                    (input_right - caret_x - 3.0).max(0.0),
                    true,
                );
            }
        }

        // ── 2. Body Area (List Pane + Optional Telescope Split Preview) ──
        let mut y = oy + (INPUT_H + 1) as f32;
        let list_w = layout.list_w() as f32;

        if let Some(ref net_name) = state.pending_network {
            let info_h = 64.0;
            let blue = Rgba::from_hex("#2979d6");
            draw_icon_tile(
                &mut pixmap,
                scale,
                ox + 18.0,
                y + (info_h - 22.0) * 0.5,
                22.0,
                blue.alpha(if t.is_light { 0.14 } else { 0.18 }),
                Some(blue.alpha(0.32)),
            );
            self.draw_icon_centered(
                &mut pixmap,
                scale,
                "wifi_lock",
                13.5,
                ox + 18.0 + 11.0,
                y + info_h * 0.5,
                if t.is_light { blue } else { Rgba::from_hex("#69b1ff") },
            );
            let msg =
                format!("Connecting to {net_name} — password is sent directly to NetworkManager.");
            self.draw_text(
                &mut pixmap,
                scale,
                &msg,
                &sans,
                13.0,
                Weight::NORMAL,
                Style::Normal,
                None,
                t.dim,
                ox + 48.0,
                y + (info_h - 16.0) * 0.5,
                sw - 66.0,
                true,
            );
        } else if layout.visible_rows > 0 {
            let body_start_y = y;
            let row_h = state.active_row_height() as f32;
            let has_scroll = state.items.len() > layout.max_rows;
            let pill_x = ox + 8.0;
            let pill_w = if has_scroll {
                list_w - 20.0
            } else {
                list_w - 16.0
            };

            // Paint below all labels so the moving highlight never covers adjacent text.
            if let Some(i) = state.hovered_row
                && i != state.selected
                && let Some(hy) = layout.row_y(i, row_h)
            {
                fill_rounded_rect(
                    &mut pixmap,
                    scale,
                    pill_x,
                    hy,
                    pill_w,
                    row_h,
                    6.0,
                    t.fg.alpha(0.05 * frame.hover),
                );
            }
            if state
                .items
                .get(state.selected)
                .is_some_and(|it| it.kind != ItemKind::Hint)
                && let Some(sy) = layout.row_y(state.selected, row_h)
            {
                let sy = sy + frame.selection;
                let bg = if armed {
                    t.bar_alert.alpha(0.20)
                } else {
                    t.accent.alpha(if t.is_light {
                        if state.normal_mode() { 0.13 } else { 0.095 }
                    } else if state.normal_mode() {
                        0.15
                    } else {
                        0.115
                    })
                };
                // Concentric inner corner: outer 14px - 8px inset = 6px
                fill_rounded_rect(&mut pixmap, scale, pill_x, sy, pill_w, row_h, 6.0, bg);
                let rim = if armed {
                    t.bar_alert.alpha(0.72)
                } else if state.normal_mode() {
                    t.accent.alpha(0.32)
                } else {
                    t.fg.alpha(0.06)
                };
                stroke_rounded_rect(
                    &mut pixmap,
                    scale,
                    pill_x + 0.5,
                    sy + 0.5,
                    pill_w - 1.0,
                    row_h - 1.0,
                    5.5,
                    1.0,
                    rim,
                );
                // Signature thin vertical left accent bar
                let bar_h = (row_h - 10.0).max(12.0);
                let bar_col = if armed { t.bar_alert } else { t.accent };
                fill_rounded_rect(
                    &mut pixmap,
                    scale,
                    pill_x + 1.5,
                    sy + (row_h - bar_h) * 0.5,
                    2.5,
                    bar_h,
                    1.25,
                    bar_col,
                );
            }

            for entry in &layout.entries {
                let ox = ox + frame.offset;
                match entry {
                    DisplayEntry::Header { title, is_first } => {
                        let hh = if *is_first {
                            FIRST_HEADER_H as f32
                        } else {
                            SUB_HEADER_H as f32
                        };
                        let upper = title.to_uppercase();
                        let text_y = y + if *is_first { 8.0 } else { 9.0 };
                        let tw = self.draw_text(
                            &mut pixmap,
                            scale,
                            &upper,
                            &mono,
                            10.0,
                            Weight::SEMIBOLD,
                            Style::Normal,
                            Some(0.75),
                            t.dim.alpha(0.85),
                            ox + 16.0,
                            text_y,
                            list_w - 36.0,
                            true,
                        );
                        // Subtle hairline rule extending right from section header
                        let line_x = ox + 16.0 + tw + 10.0;
                        let line_w = (ox + list_w - 14.0) - line_x;
                        if line_w > 12.0 {
                            fill_rect(
                                &mut pixmap,
                                scale,
                                line_x,
                                text_y + 6.5,
                                line_w,
                                1.0,
                                t.fg.alpha(if t.is_light { 0.08 } else { 0.065 }),
                            );
                        }
                        y += hh;
                    }
                    DisplayEntry::Row(item_idx) => {
                        let item_idx = *item_idx;
                        let Some(item) = state.items.get(item_idx) else {
                            continue;
                        };
                        let ry = y;
                        let is_selected = item_idx == state.selected && item.kind != ItemKind::Hint;
                        let is_danger = is_selected && armed;
                        if item.kind != ItemKind::Hint {
                            hits.targets.push((
                                LogicalRect {
                                    x: pill_x,
                                    y: ry,
                                    w: pill_w,
                                    h: row_h,
                                },
                                HitTarget::Row(item_idx),
                            ));
                        }

                        // Leading icon (compact 20pt glass-tinted tile)
                        let icon_x = ox + 17.0;
                        let icon_sz = if state.controls_root() { 22.0 } else { 20.0 };
                        let icon_y = ry + (row_h - icon_sz) * 0.5;
                        let mut lx = icon_x + icon_sz + 11.0;
                        let is_thumb = !item.clip_format.is_empty() && !state.qs.privacy;

                        if let Some(sw_data) = item.swatch {
                            // Miniature palette swatch
                            let palette_w = 42.0;
                            fill_rounded_rect(
                                &mut pixmap,
                                scale,
                                icon_x,
                                icon_y,
                                palette_w,
                                icon_sz,
                                5.0,
                                sw_data.bg,
                            );
                            for (i, color) in
                                [sw_data.bg.mix(sw_data.fg, 0.30), sw_data.fg, sw_data.accent]
                                    .iter()
                                    .enumerate()
                            {
                                fill_circle(
                                    &mut pixmap,
                                    scale,
                                    icon_x + 9.0 + i as f32 * 12.0,
                                    icon_y + icon_sz * 0.5,
                                    4.2,
                                    *color,
                                );
                            }
                            stroke_rounded_rect(
                                &mut pixmap,
                                scale,
                                icon_x + 0.5,
                                icon_y + 0.5,
                                palette_w - 1.0,
                                icon_sz - 1.0,
                                4.5,
                                1.0,
                                if item.active { t.accent } else { t.outline },
                            );
                            lx = icon_x + palette_w + 10.0;
                        } else if let Some(col) = item.color_clip {
                            draw_icon_tile(
                                &mut pixmap,
                                scale,
                                icon_x,
                                icon_y,
                                icon_sz,
                                col,
                                Some(t.outline),
                            );
                        } else if is_thumb {
                            let tw = 26.0;
                            fill_rounded_rect(
                                &mut pixmap,
                                scale,
                                icon_x,
                                icon_y,
                                tw,
                                icon_sz,
                                4.0,
                                t.surface,
                            );
                            if let Some(img) = state.clip_thumbs.get(&item.clip_id) {
                                blit_image_fit(
                                    &mut pixmap,
                                    scale,
                                    img,
                                    icon_x + 1.0,
                                    icon_y + 1.0,
                                    tw - 2.0,
                                    icon_sz - 2.0,
                                );
                            } else {
                                self.draw_icon_centered(
                                    &mut pixmap,
                                    scale,
                                    "image",
                                    12.5,
                                    icon_x + tw * 0.5,
                                    icon_y + icon_sz * 0.5,
                                    t.dim,
                                );
                            }
                            lx = icon_x + tw + 10.0;
                        } else if item.kind == ItemKind::Emoji && !item.emoji.is_empty() {
                            self.draw_text(
                                &mut pixmap,
                                scale,
                                &item.emoji,
                                &self.emoji_family.clone(),
                                16.0,
                                Weight::NORMAL,
                                Style::Normal,
                                None,
                                t.fg,
                                icon_x + 1.0,
                                ry + (row_h - 19.5) * 0.5,
                                22.0,
                                false,
                            );
                        } else if let Some(img) = state.apps.get_icon(&item.app_icon) {
                            blit_image_fit(
                                &mut pixmap,
                                scale,
                                &img,
                                icon_x,
                                icon_y,
                                icon_sz,
                                icon_sz,
                            );
                            if item.kind == ItemKind::Window {
                                let ring = if is_selected { t.surface } else { t.panel_bg };
                                fill_circle(
                                    &mut pixmap,
                                    scale,
                                    icon_x + icon_sz - 1.5,
                                    icon_y + icon_sz - 1.5,
                                    3.6,
                                    ring,
                                );
                                fill_circle(
                                    &mut pixmap,
                                    scale,
                                    icon_x + icon_sz - 1.5,
                                    icon_y + icon_sz - 1.5,
                                    2.3,
                                    Rgba::from_hex("#22c55e"),
                                );
                            }
                        } else if item.kind == ItemKind::Hint {
                            self.draw_icon_centered(
                                &mut pixmap,
                                scale,
                                item.fallback_icon(),
                                14.5,
                                icon_x + icon_sz * 0.5,
                                icon_y + icon_sz * 0.5,
                                t.dim,
                            );
                        } else {
                            let (tile_bg, tile_border, glyph_col) =
                                semantic_icon_tile(item, t.is_light, is_danger);
                            draw_icon_tile(
                                &mut pixmap,
                                scale,
                                icon_x,
                                icon_y,
                                icon_sz,
                                tile_bg,
                                tile_border,
                            );
                            self.draw_icon_centered(
                                &mut pixmap,
                                scale,
                                item.fallback_icon(),
                                13.5,
                                icon_x + icon_sz * 0.5,
                                icon_y + icon_sz * 0.5,
                                glyph_col,
                            );
                            if item.kind == ItemKind::Window {
                                let ring = if is_selected { t.surface } else { t.panel_bg };
                                fill_circle(
                                    &mut pixmap,
                                    scale,
                                    icon_x + icon_sz - 1.5,
                                    icon_y + icon_sz - 1.5,
                                    3.6,
                                    ring,
                                );
                                fill_circle(
                                    &mut pixmap,
                                    scale,
                                    icon_x + icon_sz - 1.5,
                                    icon_y + icon_sz - 1.5,
                                    2.3,
                                    Rgba::from_hex("#22c55e"),
                                );
                            }
                        }

                        // Right-aligned metadata/badge (laid out right-to-left from pill right - 10)
                        let mut rx = pill_x + pill_w - 10.0 + frame.offset;

                        if is_danger {
                            let confirm_pill = if state.armed == "Delete" {
                                "DELETE"
                            } else {
                                "CONFIRM"
                            };
                            let pw_lbl = self.measure_text(
                                confirm_pill,
                                &mono,
                                10.5,
                                Weight::SEMIBOLD,
                                None,
                            ) + 12.0;
                            let ph_lbl = 19.0;
                            let px = rx - pw_lbl;
                            let py = ry + (row_h - ph_lbl) * 0.5;
                            fill_rounded_rect(
                                &mut pixmap,
                                scale,
                                px,
                                py,
                                pw_lbl,
                                ph_lbl,
                                4.5,
                                t.bar_alert.alpha(0.24),
                            );
                            stroke_rounded_rect(
                                &mut pixmap,
                                scale,
                                px + 0.5,
                                py + 0.5,
                                pw_lbl - 1.0,
                                ph_lbl - 1.0,
                                4.0,
                                1.0,
                                t.bar_alert,
                            );
                            self.draw_text(
                                &mut pixmap,
                                scale,
                                confirm_pill,
                                &mono,
                                10.5,
                                Weight::SEMIBOLD,
                                Style::Normal,
                                None,
                                t.bar_alert,
                                px + 6.0,
                                py + (ph_lbl - 13.0) * 0.5,
                                pw_lbl - 12.0,
                                false,
                            );
                            rx = px - 8.0;

                            if layout.preview_w == 0 {
                                let warn_msg = if state.armed == "Delete" {
                                    "Shift+↵ delete"
                                } else {
                                    "↵ confirm"
                                };
                                let ww =
                                    self.measure_text(warn_msg, &mono, 11.0, Weight::MEDIUM, None);
                                let wx = rx - ww;
                                self.draw_text(
                                    &mut pixmap,
                                    scale,
                                    warn_msg,
                                    &mono,
                                    11.0,
                                    Weight::MEDIUM,
                                    Style::Normal,
                                    None,
                                    t.bar_alert,
                                    wx,
                                    ry + (row_h - 14.0) * 0.5,
                                    ww + 2.0,
                                    false,
                                );
                                rx = wx - 12.0;
                            }
                        } else if state.mode() == Mode::Controls
                            && !item.badge.is_empty()
                            && !item.prefix.is_empty()
                            && matches!(item.kind, ItemKind::Mode | ItemKind::Setting)
                        {
                            let kw =
                                (self.measure_text(&item.badge, &mono, 10.5, Weight::MEDIUM, None)
                                    + 12.0)
                                    .max(22.0);
                            self.draw_keycap_mono(
                                &mut pixmap,
                                scale,
                                rx - kw,
                                ry + (row_h - 19.0) * 0.5,
                                kw,
                                19.0,
                                4.5,
                                t.fg.alpha(if is_selected { 0.11 } else { 0.055 }),
                                t.fg.alpha(0.11),
                                &item.badge,
                                10.5,
                                if is_selected { t.accent } else { t.dim },
                            );
                            rx -= kw + 12.0;
                        } else {
                            let right_label =
                                if state.input.is_empty() && state.mode() == Mode::Search {
                                    String::new()
                                } else {
                                    row_right_label(item)
                                };
                            if !right_label.is_empty() {
                                let rw = self.measure_text(
                                    &right_label,
                                    &mono,
                                    11.0,
                                    Weight::NORMAL,
                                    None,
                                );
                                let rl_x = rx - rw;
                                self.draw_text(
                                    &mut pixmap,
                                    scale,
                                    &right_label,
                                    &mono,
                                    11.0,
                                    Weight::NORMAL,
                                    Style::Normal,
                                    None,
                                    if is_selected { t.dim.mix(t.fg, 0.25) } else { t.dim },
                                    rl_x,
                                    ry + (row_h - 14.0) * 0.5,
                                    rw + 2.0,
                                    false,
                                );
                                rx = rl_x - 8.0;

                                // Subtle green active dot for active settings/themes/connections
                                if item.active
                                    && matches!(
                                        item.kind,
                                        ItemKind::Setting | ItemKind::Scheme | ItemKind::Notice
                                    )
                                {
                                    fill_circle(
                                        &mut pixmap,
                                        scale,
                                        rx,
                                        ry + row_h * 0.5,
                                        2.8,
                                        Rgba::from_hex("#22c55e"),
                                    );
                                    rx -= 10.0;
                                } else {
                                    rx -= 4.0;
                                }
                            }
                        }

                        // A shared status column leaves a predictable scan line for each row.
                        let status_x = (state.controls_root() && list_w >= 460.0)
                            .then_some(ox + (list_w * 0.39).clamp(192.0, 248.0));
                        let text_max_w = (status_x.map_or(rx, |x| x - 20.0) - lx).max(52.0);
                        if item.kind == ItemKind::Notice && !item.body.is_empty() {
                            let (t1, t1_w) = self.elide_text(
                                &item.name,
                                &sans,
                                13.0,
                                Weight::MEDIUM,
                                text_max_w,
                            );
                            self.draw_text(
                                &mut pixmap,
                                scale,
                                &t1,
                                &sans,
                                13.0,
                                Weight::MEDIUM,
                                Style::Normal,
                                None,
                                if is_selected { t.text_strong } else { t.fg },
                                lx,
                                ry + 8.0,
                                text_max_w,
                                false,
                            );
                            if !item.detail.is_empty() && lx + t1_w + 16.0 < rx {
                                let sub_max = rx - (lx + t1_w + 8.0);
                                let (sub_elided, _) = self.elide_text(
                                    &item.detail,
                                    &mono,
                                    11.0,
                                    Weight::NORMAL,
                                    sub_max,
                                );
                                self.draw_text(
                                    &mut pixmap,
                                    scale,
                                    &sub_elided,
                                    &mono,
                                    11.0,
                                    Weight::NORMAL,
                                    Style::Normal,
                                    None,
                                    t.dim,
                                    lx + t1_w + 8.0,
                                    ry + 9.5,
                                    sub_max,
                                    false,
                                );
                            }
                            let (t2, _) = self.elide_text(
                                &item.body,
                                &sans,
                                12.0,
                                Weight::NORMAL,
                                text_max_w,
                            );
                            self.draw_text(
                                &mut pixmap,
                                scale,
                                &t2,
                                &sans,
                                12.0,
                                Weight::NORMAL,
                                Style::Normal,
                                None,
                                t.dim,
                                lx,
                                ry + 27.0,
                                text_max_w,
                                false,
                            );
                        } else {
                            let title = item.display_title();
                            let (t_fam, t_sz, t_w): (&str, f32, Weight) =
                                if item.kind == ItemKind::Sum {
                                    (&mono, 14.0, Weight::SEMIBOLD)
                                } else if item.is_code
                                    || matches!(
                                        item.kind,
                                        ItemKind::Run
                                            | ItemKind::Tmux
                                            | ItemKind::Ssh
                                            | ItemKind::Tailnet
                                    )
                                {
                                    (&mono, 12.5, Weight::MEDIUM)
                                } else {
                                    (&sans, 13.5, Weight::MEDIUM)
                                };
                            let t_col = if item.kind == ItemKind::Hint {
                                t.dim
                            } else if is_selected {
                                t.text_strong
                            } else {
                                t.fg
                            };
                            let (elided_title, title_w) =
                                self.elide_text(&title, t_fam, t_sz, t_w, text_max_w);
                            let t_lh = (t_sz * 1.25).round();
                            self.draw_text(
                                &mut pixmap,
                                scale,
                                &elided_title,
                                t_fam,
                                t_sz,
                                t_w,
                                Style::Normal,
                                None,
                                t_col,
                                lx,
                                ry + (row_h - t_lh) * 0.5,
                                text_max_w,
                                false,
                            );

                            // Inline subtitle 8pt after title
                            let subtitle = if item.kind == ItemKind::Sum && !item.detail.is_empty()
                            {
                                format!("= {}", item.detail)
                            } else {
                                item.detail.clone()
                            };
                            if !subtitle.is_empty() && !subtitle.eq_ignore_ascii_case(&title) {
                                let sub_x = status_x.unwrap_or(lx + title_w + 8.0);
                                if status_x.is_some() && item.active {
                                    let dot = if item.key == "notifications" {
                                        t.accent
                                    } else if t.is_light {
                                        Rgba::from_hex("#138047")
                                    } else {
                                        Rgba::from_hex("#55d995")
                                    };
                                    fill_circle(
                                        &mut pixmap,
                                        scale,
                                        sub_x - 10.0,
                                        ry + row_h * 0.5,
                                        2.8,
                                        dot,
                                    );
                                }
                                let sub_avail = rx - sub_x;
                                if sub_avail >= 24.0 {
                                    let (s_fam, s_sz): (&str, f32) = if matches!(
                                        item.kind,
                                        ItemKind::Sum
                                            | ItemKind::File
                                            | ItemKind::Tmux
                                            | ItemKind::Project
                                            | ItemKind::Ssh
                                            | ItemKind::Tailnet
                                    ) {
                                        (&mono, 11.5)
                                    } else {
                                        (&sans, 12.0)
                                    };
                                    let (elided_sub, _) = self.elide_text(
                                        &subtitle,
                                        s_fam,
                                        s_sz,
                                        Weight::NORMAL,
                                        sub_avail,
                                    );
                                    let s_lh = (s_sz * 1.25).round();
                                    self.draw_text(
                                        &mut pixmap,
                                        scale,
                                        &elided_sub,
                                        s_fam,
                                        s_sz,
                                        Weight::NORMAL,
                                        Style::Normal,
                                        None,
                                        t.dim,
                                        sub_x,
                                        ry + (row_h - s_lh) * 0.5,
                                        sub_avail,
                                        false,
                                    );
                                }
                            }
                        }

                        y += row_h;
                    }
                }
            }

            let list_h = y - body_start_y;
            hits.list_rect = Some(LogicalRect {
                x: ox + 8.0,
                y: body_start_y,
                w: list_w - 16.0,
                h: list_h,
            });

            // Thin rounded scrollbar inside the list pane
            if has_scroll {
                let total = state.items.len() as f32;
                let vis = layout.max_rows as f32;
                let track_top = body_start_y + 6.0;
                let track_h = (list_h - 6.0).max(24.0);
                let thumb_h = (track_h * (vis / total)).max(22.0);
                let max_off = (state.items.len() - layout.max_rows) as f32;
                let frac = if max_off > 0.0 {
                    (state.scroll_offset as f32) / max_off
                } else {
                    0.0
                };
                let thumb_y = track_top + frac * (track_h - thumb_h);
                let thumb_col = if t.is_light {
                    Rgba::new(0, 0, 0, 52)
                } else {
                    Rgba::new(255, 255, 255, 52)
                };
                fill_rounded_rect(
                    &mut pixmap,
                    scale,
                    ox + list_w - 7.0,
                    thumb_y,
                    3.0,
                    thumb_h,
                    1.5,
                    thumb_col,
                );
            }

            // Optional Telescope split preview pane
            if layout.preview_w > 0 {
                self.draw_preview_pane(&mut pixmap, state, layout, scale);
            }
        } else {
            let msg = state.empty_message();
            let mid = (y + oy + layout.footer_y as f32) * 0.5;
            let mw = self
                .measure_text(&msg, &mono, 13.0, Weight::MEDIUM, None)
                .min(sw - 40.0);
            self.draw_icon_centered(
                &mut pixmap,
                scale,
                &state.mode_icon(),
                26.0,
                ox + sw * 0.5,
                mid - 14.0,
                t.dim,
            );
            self.draw_text(
                &mut pixmap,
                scale,
                &msg,
                &mono,
                13.0,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.dim,
                ox + (sw - mw) * 0.5,
                mid + 9.0,
                mw + 2.0,
                true,
            );
        }

        // ── 3. Bottom Statusline Footer (34pt, Neovim / lualine style) ───
        let foot_y = oy + layout.footer_y as f32;
        let foot_h = FOOTER_H as f32;
        let foot_cy = foot_y + foot_h * 0.5;

        // Mode pill (lualine-style high-contrast block)
        let (mode_label, pill_fill, pill_border, pill_fg) = {
            let ink_on_accent = if t.is_light {
                Rgba::new(255, 255, 255, 255)
            } else {
                Rgba::from_hex("#0d0e11")
            };
            if armed {
                (
                    "CONFIRM",
                    t.bar_alert,
                    t.bar_alert,
                    Rgba::new(255, 255, 255, 255),
                )
            } else if state.show_help {
                ("HELP", t.accent, t.accent, ink_on_accent)
            } else if state.panel.is_some() {
                ("ACTIONS", t.accent, t.accent, ink_on_accent)
            } else if state.input_mode == crate::state::InputMode::PendingG {
                ("G …", t.secondary, t.secondary, ink_on_accent)
            } else if state.normal_mode() {
                ("NORMAL", t.accent, t.accent, ink_on_accent)
            } else {
                (
                    "INSERT",
                    t.fg.alpha(if t.is_light { 0.09 } else { 0.11 }),
                    t.fg.alpha(if t.is_light { 0.16 } else { 0.16 }),
                    t.fg,
                )
            }
        };
        let mut lx_foot = ox + 12.0;
        let mp_w = self.measure_text(mode_label, &mono, 10.0, Weight::BOLD, Some(0.5)) + 14.0;
        let mp_h = 20.0;
        let mp_y = foot_y + (foot_h - mp_h) * 0.5;
        fill_rounded_rect(&mut pixmap, scale, lx_foot, mp_y, mp_w, mp_h, 4.5, pill_fill);
        stroke_rounded_rect(
            &mut pixmap,
            scale,
            lx_foot + 0.5,
            mp_y + 0.5,
            mp_w - 1.0,
            mp_h - 1.0,
            4.0,
            1.0,
            pill_border,
        );
        self.draw_text(
            &mut pixmap,
            scale,
            mode_label,
            &mono,
            10.0,
            Weight::BOLD,
            Style::Normal,
            Some(0.5),
            pill_fg,
            lx_foot + 7.0,
            mp_y + (mp_h - 12.5) * 0.5,
            mp_w - 12.0,
            false,
        );
        lx_foot += mp_w + 10.0;

        // Statusline context segment + jump history or contextual hint
        let status_txt = if armed {
            state.footer_hint()
        } else if state.pending_network.is_some() {
            "^H show/hide password".to_string()
        } else if state.show_help {
            "Esc / ? / q close help".to_string()
        } else if state.normal_mode() {
            format!("{}  ·  j/k  /  :  p  y", state.status_segment())
        } else {
            format!("{}  ·  ^C normal", state.status_segment())
        };
        let status_col = if armed {
            t.bar_alert
        } else {
            t.dim
        };
        let sw_l = self.draw_text(
            &mut pixmap,
            scale,
            &status_txt,
            &mono,
            11.0,
            Weight::MEDIUM,
            Style::Normal,
            None,
            status_col,
            lx_foot,
            foot_y + (foot_h - 14.0) * 0.5,
            sw * 0.42,
            true,
        );
        lx_foot += sw_l + 8.0;

        if !armed && !state.nav_history.is_empty() && !state.show_help && state.panel.is_none() {
            let jmp = format!("^O ↩{}", state.nav_history.len());
            let jw = self.measure_text(&jmp, &mono, 10.5, Weight::MEDIUM, None);
            self.draw_text(
                &mut pixmap,
                scale,
                &jmp,
                &mono,
                10.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.accent.alpha(0.85),
                lx_foot,
                foot_y + (foot_h - 13.5) * 0.5,
                jw + 2.0,
                false,
            );
            lx_foot += jw + 8.0;
        }
        let fx_left_limit = lx_foot + 6.0;

        // Right-aligned compact lualine hints: Primary ↵ | Actions ^K / ␣ | Help ?
        let mut fx = ox + sw - 12.0;
        let (sec_key_fill, sec_key_border, sec_key_fg, sec_lbl_fg, sep_col) = if t.is_light {
            (
                Rgba::from_hex("#dcdad4"),
                Rgba::from_hex("#c7c5bf"),
                Rgba::from_hex("#4c4a45"),
                Rgba::from_hex("#64625d"),
                Rgba::from_hex("#cfcdc7"),
            )
        } else {
            (
                t.fg.alpha(0.08),
                t.fg.alpha(0.11),
                Rgba::from_hex("#b8b8be"),
                Rgba::from_hex("#9c9ca6"),
                t.fg.alpha(0.11),
            )
        };

        // `?` Which-Key help button on far right
        if !armed && state.pending_network.is_none() {
            let kh = 20.0;
            let kw = 22.0;
            let ky = foot_y + (foot_h - kh) * 0.5;
            let kx = fx - kw;
            let (hf, hb, hfg) = if state.show_help {
                (t.accent.alpha(0.22), t.accent, t.accent)
            } else {
                (sec_key_fill, sec_key_border, sec_key_fg)
            };
            self.draw_keycap_mono(&mut pixmap, scale, kx, ky, kw, kh, 4.5, hf, hb, "?", 11.0, hfg);
            hits.targets.push((
                LogicalRect {
                    x: kx - 2.0,
                    y: foot_y + 3.0,
                    w: kw + 4.0,
                    h: foot_h - 6.0,
                },
                HitTarget::ToggleHelp,
            ));
            fx = kx - 8.0;
        }

        if !armed && !state.show_help {
            let (sec_lbl, sec_key, sec_target) = if state.panel.is_some() || state.has_actions() {
                (
                    "Actions",
                    if state.normal_mode() { "␣" } else { "^K" },
                    HitTarget::TogglePanel,
                )
            } else if matches!(state.mode(), Mode::Search | Mode::Actions)
                && state.pending_network.is_none()
            {
                (
                    if state.mode() == Mode::Actions {
                        "Search"
                    } else {
                        "Commands"
                    },
                    "Tab",
                    HitTarget::ToggleActions,
                )
            } else {
                (
                    if state.pending_network.is_some() {
                        "Cancel"
                    } else {
                        "Back"
                    },
                    "Esc",
                    HitTarget::EscLink,
                )
            };

            let kh = 20.0;
            let ky = foot_y + (foot_h - kh) * 0.5;
            let kw =
                (self.measure_text(sec_key, &mono, 10.5, Weight::MEDIUM, None) + 10.0).max(24.0);
            let kx = fx - kw;
            self.draw_keycap_mono(
                &mut pixmap,
                scale,
                kx,
                ky,
                kw,
                kh,
                4.5,
                sec_key_fill,
                sec_key_border,
                sec_key,
                10.5,
                sec_key_fg,
            );
            let lw = self.measure_text(sec_lbl, &sans, 11.5, Weight::MEDIUM, None);
            let lx = kx - 6.0 - lw;
            if lx >= fx_left_limit {
                self.draw_text(
                    &mut pixmap,
                    scale,
                    sec_lbl,
                    &sans,
                    11.5,
                    Weight::MEDIUM,
                    Style::Normal,
                    None,
                    sec_lbl_fg,
                    lx,
                    foot_y + (foot_h - 14.5) * 0.5,
                    lw + 2.0,
                    false,
                );
                hits.targets.push((
                    LogicalRect {
                        x: lx - 4.0,
                        y: foot_y + 3.0,
                        w: (fx - lx) + 6.0,
                        h: foot_h - 6.0,
                    },
                    sec_target,
                ));
                fx = lx - 10.0;

                if !state.primary_action_label().is_empty() && fx > fx_left_limit + 76.0 {
                    fill_rect(&mut pixmap, scale, fx, foot_cy - 6.0, 1.0, 12.0, sep_col);
                    fx -= 10.0;
                }
            }
        }

        let primary_lbl = if state.panel.is_some() || state.show_help {
            String::new()
        } else {
            state.primary_action_label()
        };
        if !primary_lbl.is_empty() && fx > fx_left_limit + 40.0 {
            let kh = 20.0;
            let kw = 22.0;
            let ky = foot_y + (foot_h - kh) * 0.5;
            let kx = fx - kw;
            let (pk_fill, pk_border, pk_fg, pl_fg) = if armed {
                (
                    t.bar_alert.alpha(0.24),
                    t.bar_alert,
                    t.bar_alert,
                    t.bar_alert,
                )
            } else if t.is_light {
                (
                    Rgba::from_hex("#d4d2cc"),
                    Rgba::from_hex("#bfbdb7"),
                    Rgba::from_hex("#1a1a1a"),
                    Rgba::from_hex("#1a1a1a"),
                )
            } else {
                (
                    t.fg.alpha(0.13),
                    t.fg.alpha(0.15),
                    t.text_strong,
                    t.text_strong,
                )
            };

            fill_rounded_rect(&mut pixmap, scale, kx, ky, kw, kh, 4.5, pk_fill);
            stroke_rounded_rect(
                &mut pixmap,
                scale,
                kx + 0.5,
                ky + 0.5,
                kw - 1.0,
                kh - 1.0,
                4.0,
                1.0,
                pk_border,
            );
            draw_return_glyph(&mut pixmap, scale, kx + kw * 0.5, ky + kh * 0.5, pk_fg);

            let lw = self.measure_text(&primary_lbl, &sans, 11.5, Weight::SEMIBOLD, None);
            let lx = kx - 6.0 - lw;
            if lx >= fx_left_limit {
                self.draw_text(
                    &mut pixmap,
                    scale,
                    &primary_lbl,
                    &sans,
                    11.5,
                    Weight::SEMIBOLD,
                    Style::Normal,
                    None,
                    pl_fg,
                    lx,
                    foot_y + (foot_h - 14.5) * 0.5,
                    lw + 2.0,
                    false,
                );
                hits.targets.push((
                    LogicalRect {
                        x: lx - 4.0,
                        y: foot_y + 3.0,
                        w: (fx - lx) + 6.0,
                        h: foot_h - 6.0,
                    },
                    HitTarget::ActivateSelected,
                ));
            }
        }

        if let Some(panel) = &state.panel {
            let esc_x = fx - 32.0;
            self.draw_keycap_mono(
                &mut pixmap,
                scale,
                esc_x,
                foot_cy - 10.0,
                30.0,
                20.0,
                4.5,
                sec_key_fill,
                sec_key_border,
                "Esc",
                10.5,
                sec_key_fg,
            );
            self.draw_text(
                &mut pixmap,
                scale,
                "Back",
                &sans,
                11.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.fg,
                esc_x - 36.0,
                foot_cy - 7.5,
                34.0,
                true,
            );
            hits.targets.push((
                LogicalRect {
                    x: esc_x - 40.0,
                    y: foot_y,
                    w: 76.0,
                    h: foot_h,
                },
                HitTarget::PanelBack,
            ));
            self.draw_action_panel(&mut pixmap, &mut hits, panel, t, layout, scale, frame);
        } else if state.show_help {
            self.draw_help_overlay(&mut pixmap, &mut hits, state, layout, scale);
        }

        let pm_ref = self.scratch.insert(pixmap);
        (pm_ref, hits)
    }

    /// Telescope-style split preview pane on the right side of the body.
    fn draw_preview_pane(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
    ) {
        let Some(item) = state.items.get(state.selected) else {
            return;
        };
        if item.kind == ItemKind::Hint {
            return;
        }
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();

        let px = SHADOW_PAD_X as f32 + layout.list_w() as f32;
        let py = SHADOW_PAD_TOP as f32 + (INPUT_H + 1) as f32;
        let pw = layout.preview_w as f32;
        let ph = (layout.footer_y - INPUT_H - 2) as f32;
        let pad = 14.0;
        let inner_x = px + pad;
        let inner_w = (pw - pad * 2.0).max(40.0);
        let max_y = py + ph - 12.0;

        // Preview header label + hairline
        let kind_hdr = format!("PREVIEW · {}", item.kind_label().to_uppercase());
        let hw = self.draw_text(
            pm,
            scale,
            &kind_hdr,
            &mono,
            10.0,
            Weight::SEMIBOLD,
            Style::Normal,
            Some(0.75),
            t.dim.alpha(0.85),
            inner_x,
            py + 8.0,
            inner_w,
            true,
        );
        let hl_x = inner_x + hw + 8.0;
        let hl_w = (px + pw - pad) - hl_x;
        if hl_w > 10.0 {
            fill_rect(
                pm,
                scale,
                hl_x,
                py + 14.5,
                hl_w,
                1.0,
                t.fg.alpha(if t.is_light { 0.08 } else { 0.065 }),
            );
        }

        let mut cy = py + 30.0;

        match item.kind {
            ItemKind::Scheme => {
                if let Some(sw) = item.swatch {
                    // Miniature Neovim/Folio theme preview card
                    let card_h = 112.0_f32.min((max_y - cy - 90.0).max(74.0));
                    fill_rounded_rect(pm, scale, inner_x, cy, inner_w, card_h, 8.0, sw.bg);
                    stroke_rounded_rect(
                        pm,
                        scale,
                        inner_x + 0.5,
                        cy + 0.5,
                        inner_w - 1.0,
                        card_h - 1.0,
                        7.5,
                        1.0,
                        if item.active {
                            sw.accent
                        } else {
                            sw.fg.alpha(0.18)
                        },
                    );
                    // Simulated mini prompt line
                    self.draw_text(
                        pm,
                        scale,
                        "❯",
                        &mono,
                        12.0,
                        Weight::BOLD,
                        Style::Normal,
                        None,
                        sw.accent,
                        inner_x + 12.0,
                        cy + 10.0,
                        16.0,
                        false,
                    );
                    self.draw_text(
                        pm,
                        scale,
                        sw.id,
                        &mono,
                        12.0,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        sw.fg,
                        inner_x + 26.0,
                        cy + 10.0,
                        inner_w - 40.0,
                        true,
                    );
                    fill_rect(
                        pm,
                        scale,
                        inner_x + 1.0,
                        cy + 30.0,
                        inner_w - 2.0,
                        1.0,
                        sw.fg.alpha(0.12),
                    );
                    // Simulated active row with left accent bar
                    fill_rounded_rect(
                        pm,
                        scale,
                        inner_x + 8.0,
                        cy + 38.0,
                        inner_w - 16.0,
                        22.0,
                        4.0,
                        sw.accent.alpha(0.16),
                    );
                    fill_rounded_rect(
                        pm,
                        scale,
                        inner_x + 9.5,
                        cy + 42.0,
                        2.5,
                        14.0,
                        1.25,
                        sw.accent,
                    );
                    self.draw_text(
                        pm,
                        scale,
                        "Ghostty",
                        &sans,
                        11.5,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        sw.fg,
                        inner_x + 18.0,
                        cy + 42.0,
                        inner_w - 40.0,
                        true,
                    );
                    // Simulated second row
                    self.draw_text(
                        pm,
                        scale,
                        "Neovim",
                        &sans,
                        11.5,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        sw.fg.alpha(0.62),
                        inner_x + 18.0,
                        cy + 66.0,
                        inner_w - 40.0,
                        true,
                    );
                    // Simulated mini statusline pill
                    let sl_y = cy + card_h - 20.0;
                    fill_rounded_rect(
                        pm,
                        scale,
                        inner_x + 8.0,
                        sl_y,
                        42.0,
                        13.0,
                        3.0,
                        sw.accent,
                    );
                    self.draw_text(
                        pm,
                        scale,
                        "NORMAL",
                        &mono,
                        8.0,
                        Weight::BOLD,
                        Style::Normal,
                        None,
                        if sw.is_light {
                            Rgba::new(255, 255, 255, 255)
                        } else {
                            sw.bg
                        },
                        inner_x + 12.0,
                        sl_y + 1.5,
                        36.0,
                        false,
                    );
                    cy += card_h + 14.0;

                    // Palette title + polarity
                    self.draw_text(
                        pm,
                        scale,
                        sw.name,
                        &sans,
                        14.0,
                        Weight::SEMIBOLD,
                        Style::Normal,
                        None,
                        t.text_strong,
                        inner_x,
                        cy,
                        inner_w,
                        true,
                    );
                    cy += 20.0;
                    let mode_meta = if sw.is_light {
                        "Light palette · live switch"
                    } else {
                        "Dark palette · live switch"
                    };
                    self.draw_text(
                        pm,
                        scale,
                        mode_meta,
                        &mono,
                        11.0,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim,
                        inner_x,
                        cy,
                        inner_w,
                        true,
                    );
                    cy += 22.0;

                    // 3 hex color chips
                    for (label, col) in [("bg", sw.bg), ("fg", sw.fg), ("accent", sw.accent)] {
                        if cy + 22.0 > max_y {
                            break;
                        }
                        fill_rounded_rect(pm, scale, inner_x, cy + 2.0, 14.0, 14.0, 3.5, col);
                        stroke_rounded_rect(
                            pm,
                            scale,
                            inner_x + 0.5,
                            cy + 2.5,
                            13.0,
                            13.0,
                            3.0,
                            1.0,
                            t.fg.alpha(0.22),
                        );
                        let hex = format!("#{:02x}{:02x}{:02x}", col.r, col.g, col.b);
                        let line = format!("{label:<7} {hex}");
                        self.draw_text(
                            pm,
                            scale,
                            &line,
                            &mono,
                            11.5,
                            Weight::NORMAL,
                            Style::Normal,
                            None,
                            t.fg,
                            inner_x + 22.0,
                            cy + 1.5,
                            inner_w - 24.0,
                            true,
                        );
                        cy += 22.0;
                    }
                }
            }
            ItemKind::Clip => {
                if state.qs.privacy {
                    self.draw_icon_centered(
                        pm,
                        scale,
                        "visibility_off",
                        28.0,
                        px + pw * 0.5,
                        cy + 46.0,
                        t.dim,
                    );
                    self.draw_wrapped_text(
                        pm,
                        scale,
                        "Clipboard preview is hidden while screen sharing is active.",
                        &sans,
                        12.0,
                        t.dim,
                        inner_x,
                        cy + 74.0,
                        inner_w,
                        3,
                    );
                } else if let Some(col) = item.color_clip {
                    fill_rounded_rect(pm, scale, inner_x, cy, inner_w, 72.0, 8.0, col);
                    stroke_rounded_rect(
                        pm,
                        scale,
                        inner_x + 0.5,
                        cy + 0.5,
                        inner_w - 1.0,
                        71.0,
                        7.5,
                        1.0,
                        t.fg.alpha(0.2),
                    );
                    cy += 84.0;
                    let hex = format!("#{:02X}{:02X}{:02X}", col.r, col.g, col.b);
                    self.draw_text(
                        pm,
                        scale,
                        &hex,
                        &mono,
                        15.0,
                        Weight::SEMIBOLD,
                        Style::Normal,
                        None,
                        t.text_strong,
                        inner_x,
                        cy,
                        inner_w,
                        true,
                    );
                    cy += 22.0;
                    let rgb = format!("rgb({}, {}, {})", col.r, col.g, col.b);
                    self.draw_text(
                        pm,
                        scale,
                        &rgb,
                        &mono,
                        11.5,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim,
                        inner_x,
                        cy,
                        inner_w,
                        true,
                    );
                } else if !item.clip_format.is_empty() {
                    let box_h = (max_y - cy - 42.0).clamp(80.0, 180.0);
                    fill_rounded_rect(
                        pm,
                        scale,
                        inner_x,
                        cy,
                        inner_w,
                        box_h,
                        7.0,
                        t.fg.alpha(0.05),
                    );
                    if let Some(img) = state.clip_thumbs.get(&item.clip_id) {
                        blit_image_fit(
                            pm,
                            scale,
                            img,
                            inner_x + 6.0,
                            cy + 6.0,
                            inner_w - 12.0,
                            box_h - 12.0,
                        );
                    } else {
                        self.draw_icon_centered(
                            pm,
                            scale,
                            "image",
                            28.0,
                            inner_x + inner_w * 0.5,
                            cy + box_h * 0.5,
                            t.dim,
                        );
                    }
                    cy += box_h + 10.0;
                    let fmt = format!("Image · {}", item.clip_format.to_uppercase());
                    self.draw_text(
                        pm,
                        scale,
                        &fmt,
                        &mono,
                        11.5,
                        Weight::MEDIUM,
                        Style::Normal,
                        None,
                        t.fg,
                        inner_x,
                        cy,
                        inner_w,
                        true,
                    );
                } else {
                    let raw = if let ItemAction::ClipEntry { ref line } = item.action {
                        line.split_once('\t').map(|(_, v)| v).unwrap_or(line.as_str())
                    } else {
                        item.name.as_str()
                    };
                    let box_h = (max_y - cy - 28.0).max(52.0);
                    fill_rounded_rect(
                        pm,
                        scale,
                        inner_x,
                        cy,
                        inner_w,
                        box_h,
                        6.0,
                        t.fg.alpha(if t.is_light { 0.04 } else { 0.045 }),
                    );
                    stroke_rounded_rect(
                        pm,
                        scale,
                        inner_x + 0.5,
                        cy + 0.5,
                        inner_w - 1.0,
                        box_h - 1.0,
                        5.5,
                        1.0,
                        t.fg.alpha(0.08),
                    );
                    let max_lines = ((box_h - 16.0) / 16.0).floor().max(1.0) as usize;
                    self.draw_wrapped_text(
                        pm,
                        scale,
                        raw,
                        &mono,
                        11.5,
                        t.fg,
                        inner_x + 9.0,
                        cy + 8.0,
                        inner_w - 18.0,
                        max_lines,
                    );
                    let meta = format!(
                        "{} chars · #{} · ↵ copy",
                        raw.chars().count(),
                        item.clip_id
                    );
                    self.draw_text(
                        pm,
                        scale,
                        &meta,
                        &mono,
                        10.5,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim,
                        inner_x,
                        cy + box_h + 8.0,
                        inner_w,
                        true,
                    );
                }
            }
            ItemKind::Sum => {
                if !item.detail.is_empty() {
                    let expr = format!("= {}", item.detail);
                    self.draw_wrapped_text(
                        pm,
                        scale,
                        &expr,
                        &mono,
                        12.0,
                        t.dim,
                        inner_x,
                        cy + 4.0,
                        inner_w,
                        3,
                    );
                    cy += 42.0;
                }
                let card_h = 64.0;
                fill_rounded_rect(
                    pm,
                    scale,
                    inner_x,
                    cy,
                    inner_w,
                    card_h,
                    7.0,
                    t.accent.alpha(if t.is_light { 0.10 } else { 0.12 }),
                );
                stroke_rounded_rect(
                    pm,
                    scale,
                    inner_x + 0.5,
                    cy + 0.5,
                    inner_w - 1.0,
                    card_h - 1.0,
                    6.5,
                    1.0,
                    t.accent.alpha(0.28),
                );
                let (res_elided, _) =
                    self.elide_text(&item.name, &mono, 22.0, Weight::SEMIBOLD, inner_w - 20.0);
                self.draw_text(
                    pm,
                    scale,
                    &res_elided,
                    &mono,
                    22.0,
                    Weight::SEMIBOLD,
                    Style::Normal,
                    None,
                    t.accent,
                    inner_x + 12.0,
                    cy + (card_h - 27.0) * 0.5,
                    inner_w - 24.0,
                    false,
                );
                cy += card_h + 14.0;
                self.draw_text(
                    pm,
                    scale,
                    "↵ copy result · y yank",
                    &mono,
                    11.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    inner_x,
                    cy,
                    inner_w,
                    true,
                );
            }
            ItemKind::Notice => {
                if state.qs.privacy {
                    self.draw_wrapped_text(
                        pm,
                        scale,
                        "Notification details are hidden while screen sharing.",
                        &sans,
                        12.0,
                        t.dim,
                        inner_x,
                        cy + 20.0,
                        inner_w,
                        3,
                    );
                } else {
                    let meta = if item.badge.is_empty() {
                        item.detail.clone()
                    } else {
                        format!("{} · {}", item.detail, item.badge)
                    };
                    if !meta.is_empty() {
                        self.draw_text(
                            pm,
                            scale,
                            &meta,
                            &mono,
                            11.0,
                            Weight::MEDIUM,
                            Style::Normal,
                            None,
                            t.accent,
                            inner_x,
                            cy,
                            inner_w,
                            true,
                        );
                        cy += 18.0;
                    }
                    cy = self.draw_wrapped_text(
                        pm,
                        scale,
                        &item.name,
                        &sans,
                        13.5,
                        t.text_strong,
                        inner_x,
                        cy,
                        inner_w,
                        3,
                    );
                    cy += 8.0;
                    if !item.body.is_empty() {
                        let rem_lines = ((max_y - cy - 26.0) / 16.0).floor().max(1.0) as usize;
                        self.draw_wrapped_text(
                            pm,
                            scale,
                            &item.body,
                            &sans,
                            12.0,
                            t.dim,
                            inner_x,
                            cy,
                            inner_w,
                            rem_lines,
                        );
                    }
                    self.draw_text(
                        pm,
                        scale,
                        "↵ open · Tab actions · Del dismiss",
                        &mono,
                        10.5,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.dim,
                        inner_x,
                        max_y - 14.0,
                        inner_w,
                        true,
                    );
                }
            }
            ItemKind::File => {
                let (abs_path, rel_path, is_dir, is_text) = match &item.action {
                    ItemAction::OpenFile {
                        path,
                        rel_path,
                        is_dir,
                        is_text,
                    } => (path.as_str(), rel_path.as_str(), *is_dir, *is_text),
                    _ => ("", item.body.as_str(), false, false),
                };

                // Filename + relative path
                let (elided_name, _) =
                    self.elide_text(&item.name, &mono, 13.0, Weight::SEMIBOLD, inner_w);
                self.draw_text(
                    pm,
                    scale,
                    &elided_name,
                    &mono,
                    13.0,
                    Weight::SEMIBOLD,
                    Style::Normal,
                    None,
                    t.text_strong,
                    inner_x,
                    cy,
                    inner_w,
                    false,
                );
                cy += 18.0;
                let (elided_rel, _) =
                    self.elide_text(rel_path, &mono, 10.5, Weight::NORMAL, inner_w);
                self.draw_text(
                    pm,
                    scale,
                    &elided_rel,
                    &mono,
                    10.5,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    inner_x,
                    cy,
                    inner_w,
                    false,
                );
                cy += 18.0;

                let box_h = (max_y - cy - 22.0).max(60.0);
                fill_rounded_rect(
                    pm,
                    scale,
                    inner_x,
                    cy,
                    inner_w,
                    box_h,
                    6.0,
                    t.fg.alpha(if t.is_light { 0.04 } else { 0.045 }),
                );
                stroke_rounded_rect(
                    pm,
                    scale,
                    inner_x + 0.5,
                    cy + 0.5,
                    inner_w - 1.0,
                    box_h - 1.0,
                    5.5,
                    1.0,
                    t.fg.alpha(0.08),
                );

                let mut footer_meta = if is_dir {
                    "↵ terminal · Shift+↵ fm · y yank".to_string()
                } else if is_text {
                    "↵ nvim · Shift+↵ open · y yank".to_string()
                } else {
                    "↵ open · Shift+↵ term · y yank".to_string()
                };

                match state.file_previews.get(abs_path) {
                    Some(crate::sources::FilePreviewContent::Text {
                        lines,
                        total_bytes,
                        truncated,
                    }) => {
                        let line_h = 14.5_f32;
                        let max_lines = ((box_h - 14.0) / line_h).floor().max(1.0) as usize;
                        let gutter_w = 24.0;
                        let code_x = inner_x + 8.0 + gutter_w;
                        let code_w = (inner_w - 16.0 - gutter_w).max(40.0);
                        let mut ly = cy + 7.0;
                        for (idx, line) in lines.iter().take(max_lines).enumerate() {
                            let lno = format!("{:>2}", idx + 1);
                            self.draw_text(
                                pm,
                                scale,
                                &lno,
                                &mono,
                                10.0,
                                Weight::NORMAL,
                                Style::Normal,
                                None,
                                t.dim.alpha(0.65),
                                inner_x + 7.0,
                                ly + 0.5,
                                gutter_w - 4.0,
                                false,
                            );
                            let (elided_line, _) =
                                self.elide_text(line, &mono, 10.5, Weight::NORMAL, code_w);
                            self.draw_text(
                                pm,
                                scale,
                                &elided_line,
                                &mono,
                                10.5,
                                Weight::NORMAL,
                                Style::Normal,
                                None,
                                t.fg,
                                code_x,
                                ly,
                                code_w,
                                false,
                            );
                            ly += line_h;
                        }
                        let sz = crate::sources::human_bytes(*total_bytes);
                        let trunc = if *truncated { " · preview" } else { "" };
                        footer_meta = format!("{sz}{trunc} · ↵ nvim · y yank");
                    }
                    Some(crate::sources::FilePreviewContent::Directory {
                        entries,
                        total_count,
                    }) => {
                        let line_h = 17.0_f32;
                        let max_lines = ((box_h - 14.0) / line_h).floor().max(1.0) as usize;
                        let mut ly = cy + 7.0;
                        if entries.is_empty() {
                            self.draw_text(
                                pm,
                                scale,
                                "(empty directory)",
                                &mono,
                                11.0,
                                Weight::NORMAL,
                                Style::Normal,
                                None,
                                t.dim,
                                inner_x + 10.0,
                                ly,
                                inner_w - 20.0,
                                true,
                            );
                        } else {
                            for (ename, sub_dir) in entries.iter().take(max_lines) {
                                let icon_name = if *sub_dir { "folder" } else { "description" };
                                let icon_col = if *sub_dir {
                                    t.accent
                                } else {
                                    t.dim.alpha(0.85)
                                };
                                self.draw_icon_centered(
                                    pm,
                                    scale,
                                    icon_name,
                                    13.0,
                                    inner_x + 15.0,
                                    ly + 7.5,
                                    icon_col,
                                );
                                let label = if *sub_dir {
                                    format!("{ename}/")
                                } else {
                                    ename.clone()
                                };
                                let (elided_e, _) = self.elide_text(
                                    &label,
                                    &mono,
                                    11.0,
                                    if *sub_dir { Weight::MEDIUM } else { Weight::NORMAL },
                                    inner_w - 34.0,
                                );
                                self.draw_text(
                                    pm,
                                    scale,
                                    &elided_e,
                                    &mono,
                                    11.0,
                                    if *sub_dir { Weight::MEDIUM } else { Weight::NORMAL },
                                    Style::Normal,
                                    None,
                                    if *sub_dir { t.text_strong } else { t.fg },
                                    inner_x + 26.0,
                                    ly,
                                    inner_w - 34.0,
                                    false,
                                );
                                ly += line_h;
                            }
                        }
                        footer_meta = format!("{total_count} items · ↵ term · y yank");
                    }
                    Some(crate::sources::FilePreviewContent::Image { img, total_bytes }) => {
                        blit_image_fit(
                            pm,
                            scale,
                            img,
                            inner_x + 8.0,
                            cy + 8.0,
                            inner_w - 16.0,
                            box_h - 16.0,
                        );
                        let sz = crate::sources::human_bytes(*total_bytes);
                        footer_meta = format!("{}×{} · {sz} · ↵ open", img.width, img.height);
                    }
                    Some(crate::sources::FilePreviewContent::Binary { kind, total_bytes }) => {
                        self.draw_icon_centered(
                            pm,
                            scale,
                            "description",
                            28.0,
                            inner_x + inner_w * 0.5,
                            cy + box_h * 0.5 - 12.0,
                            t.dim,
                        );
                        let sz = crate::sources::human_bytes(*total_bytes);
                        let info = format!("{kind} · {sz}");
                        let iw = self.measure_text(&info, &mono, 11.0, Weight::NORMAL, None);
                        self.draw_text(
                            pm,
                            scale,
                            &info,
                            &mono,
                            11.0,
                            Weight::NORMAL,
                            Style::Normal,
                            None,
                            t.dim,
                            inner_x + ((inner_w - iw) * 0.5).max(8.0),
                            cy + box_h * 0.5 + 14.0,
                            inner_w - 16.0,
                            true,
                        );
                        footer_meta = format!("{sz} · ↵ open · y yank");
                    }
                    None => {
                        self.draw_text(
                            pm,
                            scale,
                            "Loading preview…",
                            &mono,
                            11.0,
                            Weight::NORMAL,
                            Style::Normal,
                            None,
                            t.dim,
                            inner_x + 10.0,
                            cy + 10.0,
                            inner_w - 20.0,
                            true,
                        );
                    }
                }

                self.draw_text(
                    pm,
                    scale,
                    &footer_meta,
                    &mono,
                    10.5,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    inner_x,
                    cy + box_h + 7.0,
                    inner_w,
                    true,
                );
            }
            _ => {
                // General inspector (Apps, Windows, Controls, Tmux, SSH, Commands, Emoji)
                if item.kind == ItemKind::Emoji && !item.emoji.is_empty() {
                    self.draw_text(
                        pm,
                        scale,
                        &item.emoji,
                        &self.emoji_family.clone(),
                        36.0,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.fg,
                        inner_x,
                        cy,
                        48.0,
                        false,
                    );
                    cy += 48.0;
                } else if let Some(img) = state.apps.get_icon(&item.app_icon) {
                    blit_image_fit(pm, scale, &img, inner_x, cy, 36.0, 36.0);
                    cy += 46.0;
                } else {
                    let (tile_bg, tile_border, glyph_col) =
                        semantic_icon_tile(item, t.is_light, false);
                    draw_icon_tile(pm, scale, inner_x, cy, 34.0, tile_bg, tile_border);
                    self.draw_icon_centered(
                        pm,
                        scale,
                        item.fallback_icon(),
                        20.0,
                        inner_x + 17.0,
                        cy + 17.0,
                        glyph_col,
                    );
                    cy += 44.0;
                }

                let title = item.display_title();
                cy = self.draw_wrapped_text(
                    pm,
                    scale,
                    &title,
                    &sans,
                    14.0,
                    t.text_strong,
                    inner_x,
                    cy,
                    inner_w,
                    2,
                );
                cy += 6.0;

                if !item.detail.is_empty() {
                    cy = self.draw_wrapped_text(
                        pm,
                        scale,
                        &item.detail,
                        &mono,
                        11.5,
                        t.dim,
                        inner_x,
                        cy,
                        inner_w,
                        4,
                    );
                    cy += 10.0;
                }

                // Command / metadata preview box when applicable
                let extra_cmd = match &item.action {
                    ItemAction::LaunchApp(app) => Some(app.command.join(" ")),
                    ItemAction::SshConnect { host, .. } => Some(format!("ssh {host}")),
                    ItemAction::OpenProject(tm) => Some(tm.path.clone()),
                    ItemAction::RunShell(cmd) => Some(cmd.clone()),
                    _ => None,
                };
                if let Some(cmd) = extra_cmd
                    && !cmd.is_empty()
                    && cy + 36.0 < max_y
                {
                    fill_rounded_rect(
                        pm,
                        scale,
                        inner_x,
                        cy,
                        inner_w,
                        42.0,
                        5.5,
                        t.fg.alpha(0.05),
                    );
                    self.draw_wrapped_text(
                        pm,
                        scale,
                        &cmd,
                        &mono,
                        11.0,
                        t.fg.alpha(0.85),
                        inner_x + 8.0,
                        cy + 7.0,
                        inner_w - 16.0,
                        2,
                    );
                }

                let hint = if state.has_actions() {
                    "↵ run · ^K actions · y yank"
                } else {
                    "↵ open · y yank"
                };
                self.draw_text(
                    pm,
                    scale,
                    hint,
                    &mono,
                    10.5,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    inner_x,
                    max_y - 14.0,
                    inner_w,
                    true,
                );
            }
        }
    }

    /// Which-Key style floating keyboard shortcuts overlay (`?` / `Ctrl+/`).
    fn draw_help_overlay(
        &mut self,
        pm: &mut Pixmap,
        hits: &mut HitMap,
        state: &LauncherState,
        layout: &SheetLayout,
        scale: f32,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let ox = SHADOW_PAD_X as f32;
        let oy = SHADOW_PAD_TOP as f32;
        let sw = layout.sheet_w as f32;
        let body_top = oy + (INPUT_H + 1) as f32;
        let body_h = (layout.footer_y - INPUT_H - 2) as f32;

        // Subtle dim over list body
        fill_rect(
            pm,
            scale,
            ox + 1.0,
            body_top,
            sw - 2.0,
            body_h,
            Rgba::new(0, 0, 0, if t.is_light { 36 } else { 118 }),
        );

        let pad_x = 18.0;
        let pad_y = 12.0;
        let x = ox + pad_x;
        let y = body_top + pad_y;
        let w = (sw - pad_x * 2.0).max(240.0);
        let h = (body_h - pad_y * 2.0).max(120.0);
        let surface = t.panel_bg.mix(t.fg, if t.is_light { 0.01 } else { 0.055 });

        for (spread, alpha) in [(10.0, 0.06), (5.0, 0.11), (2.0, 0.18)] {
            fill_rounded_rect(
                pm,
                scale,
                x - spread,
                y + 3.0 - spread,
                w + spread * 2.0,
                h + spread * 2.0,
                10.0 + spread,
                Rgba::new(0, 0, 0, 255).alpha(alpha),
            );
        }
        fill_rounded_rect(pm, scale, x, y, w, h, 10.0, surface);
        stroke_rounded_rect(
            pm,
            scale,
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            9.5,
            1.0,
            t.accent.alpha(0.32),
        );
        hits.targets.push((LogicalRect { x, y, w, h }, HitTarget::HelpBody));

        // Modal header
        self.draw_text(
            pm,
            scale,
            "KEYMAPS · VIM & TELESCOPE",
            &mono,
            10.5,
            Weight::BOLD,
            Style::Normal,
            Some(0.75),
            t.accent,
            x + 14.0,
            y + 10.0,
            w * 0.6,
            true,
        );
        let close_hint = "Esc / ? / q";
        let chw = self.measure_text(close_hint, &mono, 10.5, Weight::MEDIUM, None);
        self.draw_text(
            pm,
            scale,
            close_hint,
            &mono,
            10.5,
            Weight::MEDIUM,
            Style::Normal,
            None,
            t.dim,
            x + w - 14.0 - chw,
            y + 10.0,
            chw + 2.0,
            false,
        );
        fill_rect(pm, scale, x + 1.0, y + 30.0, w - 2.0, 1.0, t.fg.alpha(0.09));

        // 2-column grid of bindings grouped by category
        let bindings = state.help_bindings();
        let col_gap = 18.0;
        let col_w = (w - 28.0 - col_gap) * 0.5;
        let max_y = y + h - 10.0;

        let left_groups = ["MOTION", "INSERT"];
        let right_groups = ["MODES", "ACTIONS"];

        for (col_idx, groups) in [left_groups, right_groups].iter().enumerate() {
            let cx = x + 14.0 + col_idx as f32 * (col_w + col_gap);
            let mut cy = y + 38.0;

            for group in groups {
                if cy + 16.0 > max_y {
                    break;
                }
                let gw = self.draw_text(
                    pm,
                    scale,
                    group,
                    &mono,
                    9.5,
                    Weight::BOLD,
                    Style::Normal,
                    Some(0.75),
                    t.dim,
                    cx,
                    cy,
                    col_w,
                    true,
                );
                let line_x = cx + gw + 8.0;
                if cx + col_w - line_x > 10.0 {
                    fill_rect(
                        pm,
                        scale,
                        line_x,
                        cy + 6.0,
                        cx + col_w - line_x,
                        1.0,
                        t.fg.alpha(0.07),
                    );
                }
                cy += 17.0;

                for (g, key, desc) in &bindings {
                    if g != group {
                        continue;
                    }
                    if cy + 19.0 > max_y {
                        break;
                    }
                    let key_col_w = 96.0_f32.min(col_w * 0.36);
                    let kw = (self.measure_text(key, &mono, 10.5, Weight::MEDIUM, None) + 10.0)
                        .min(key_col_w);
                    self.draw_keycap_mono(
                        pm,
                        scale,
                        cx,
                        cy,
                        kw,
                        17.0,
                        3.5,
                        t.accent.alpha(if t.is_light { 0.09 } else { 0.11 }),
                        t.accent.alpha(0.22),
                        key,
                        10.5,
                        t.accent,
                    );
                    let desc_x = cx + key_col_w + 8.0;
                    let desc_w = (cx + col_w - desc_x).max(40.0);
                    let (elided, _) =
                        self.elide_text(desc, &sans, 11.5, Weight::NORMAL, desc_w);
                    self.draw_text(
                        pm,
                        scale,
                        &elided,
                        &sans,
                        11.5,
                        Weight::NORMAL,
                        Style::Normal,
                        None,
                        t.fg,
                        desc_x,
                        cy + 1.5,
                        desc_w,
                        false,
                    );
                    cy += 21.0;
                }
                cy += 6.0;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_action_panel(
        &mut self,
        pm: &mut Pixmap,
        hits: &mut HitMap,
        panel: &crate::actions::ActionPanel,
        t: &crate::config::Theme,
        layout: &SheetLayout,
        scale: f32,
        frame: &crate::motion::Frame,
    ) {
        let font = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let row_h = 30.0;
        let width = (layout.sheet_w as f32 - 24.0).min(340.0);
        let x = SHADOW_PAD_X as f32 + layout.sheet_w as f32 - width - 10.0;
        let bottom = (SHADOW_PAD_TOP + layout.footer_y) as f32 - 8.0 + frame.panel_offset;
        let capacity = ((layout.footer_y - INPUT_H - 96) / 30).clamp(1, 7) as usize;
        let count = panel.len().clamp(1, capacity);
        let first = panel.selected.saturating_sub(count - 1);
        let height = 74.0 + count as f32 * row_h;
        let y = bottom - height;
        let surface = t.panel_bg.mix(t.fg, if t.is_light { 0.015 } else { 0.065 });
        for (spread, alpha) in [(9.0, 0.045), (5.0, 0.085), (2.0, 0.14)] {
            fill_rounded_rect(
                pm,
                scale,
                x - spread,
                y + 3.0 - spread,
                width + spread * 2.0,
                height + spread * 2.0,
                10.0 + spread,
                Rgba::new(0, 0, 0, 255).alpha(alpha),
            );
        }
        fill_rounded_rect(pm, scale, x, y, width, height, 10.0, surface);
        stroke_rounded_rect(
            pm,
            scale,
            x + 0.5,
            y + 0.5,
            width - 1.0,
            height - 1.0,
            9.5,
            1.0,
            t.accent.alpha(0.28),
        );
        hits.targets.push((
            LogicalRect {
                x,
                y,
                w: width,
                h: height,
            },
            HitTarget::PanelBody,
        ));

        let hdr = format!("ACTIONS · {}", panel.title.to_uppercase());
        let (title, _) = self.elide_text(&hdr, &mono, 10.0, Weight::BOLD, width - 72.0);
        self.draw_text(
            pm,
            scale,
            &title,
            &mono,
            10.0,
            Weight::BOLD,
            Style::Normal,
            Some(0.6),
            t.dim,
            x + 14.0,
            y + 10.0,
            width - 68.0,
            true,
        );
        if panel.len() > capacity {
            let position = format!("{}/{}", panel.selected + 1, panel.len());
            self.draw_text(
                pm,
                scale,
                &position,
                &mono,
                10.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                t.accent,
                x + width - 44.0,
                y + 10.0,
                40.0,
                true,
            );
        }
        for i in first..first + count {
            let ry = y + 30.0 + (i - first) as f32 * row_h;
            let Some(choice) = panel.choice(i) else {
                self.draw_text(
                    pm,
                    scale,
                    panel.empty_message(),
                    &mono,
                    12.0,
                    Weight::NORMAL,
                    Style::Normal,
                    None,
                    t.dim,
                    x + 14.0,
                    ry + 7.0,
                    width - 28.0,
                    true,
                );
                break;
            };
            let selected = panel.selected == i;
            let color = if choice.danger { t.bar_alert } else { t.fg };
            if selected {
                fill_rounded_rect(
                    pm,
                    scale,
                    x + 6.0,
                    ry,
                    width - 12.0,
                    row_h,
                    5.0,
                    if choice.danger {
                        t.bar_alert.alpha(0.16)
                    } else {
                        t.accent.alpha(if t.is_light { 0.11 } else { 0.14 })
                    },
                );
                fill_rounded_rect(
                    pm,
                    scale,
                    x + 7.5,
                    ry + 5.0,
                    2.0,
                    row_h - 10.0,
                    1.0,
                    if choice.danger { t.bar_alert } else { t.accent },
                );
            }
            self.draw_icon_centered(
                pm,
                scale,
                choice.icon,
                15.0,
                x + 23.0,
                ry + row_h * 0.5,
                if selected {
                    if choice.danger { t.bar_alert } else { t.accent }
                } else if choice.danger {
                    t.bar_alert
                } else {
                    t.dim
                },
            );
            let confirm = selected && panel.confirming;
            let label = if confirm {
                format!("Confirm {}", choice.label)
            } else {
                choice.label.clone()
            };
            let right = if selected {
                40.0
            } else if choice.shortcut.is_empty() {
                14.0
            } else {
                74.0
            };
            let available = width - 40.0 - right;
            let (label, _) = self.elide_text(&label, &font, 12.5, Weight::MEDIUM, available);
            self.draw_text(
                pm,
                scale,
                &label,
                &font,
                12.5,
                Weight::MEDIUM,
                Style::Normal,
                None,
                if selected && !choice.danger {
                    t.text_strong
                } else {
                    color
                },
                x + 40.0,
                ry + (row_h - 16.0) * 0.5,
                available,
                true,
            );
            if selected {
                draw_return_glyph(
                    pm,
                    scale,
                    x + width - 22.0,
                    ry + row_h * 0.5,
                    if choice.danger { t.bar_alert } else { t.accent },
                );
            } else if !choice.shortcut.is_empty() {
                self.draw_keycap_mono(
                    pm,
                    scale,
                    x + width - 66.0,
                    ry + (row_h - 18.0) * 0.5,
                    54.0,
                    18.0,
                    4.0,
                    t.fg.alpha(0.06),
                    t.fg.alpha(0.1),
                    choice.shortcut,
                    10.0,
                    t.dim,
                );
            }
            hits.targets.push((
                LogicalRect {
                    x: x + 6.0,
                    y: ry,
                    w: width - 12.0,
                    h: row_h,
                },
                HitTarget::PanelRow(i),
            ));
        }
        fill_rect(
            pm,
            scale,
            x + 1.0,
            bottom - 38.0,
            width - 2.0,
            1.0,
            t.fg.alpha(0.11),
        );
        self.draw_text(
            pm,
            scale,
            "❯",
            &mono,
            13.5,
            Weight::SEMIBOLD,
            Style::Normal,
            None,
            t.accent,
            x + 14.0,
            bottom - 27.5,
            14.0,
            false,
        );
        let empty = panel.query.is_empty();
        let query = if empty {
            "filter actions…"
        } else {
            panel.query.as_str()
        };
        let available = width - 48.0;
        let (text, tw) = self.elide_text(query, &mono, 12.5, Weight::NORMAL, available);
        self.draw_text(
            pm,
            scale,
            &text,
            &mono,
            12.5,
            Weight::NORMAL,
            Style::Normal,
            None,
            if empty { t.dim } else { t.fg },
            x + 32.0,
            bottom - 26.5,
            available,
            true,
        );
        let caret_x = if empty { x + 30.0 } else { x + 33.0 + tw };
        fill_rect(
            pm,
            scale,
            caret_x,
            bottom - 27.0,
            2.0,
            16.0,
            t.accent.alpha(frame.caret),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_keycap_mono(
        &mut self,
        pixmap: &mut Pixmap,
        scale: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Rgba,
        border: Rgba,
        label: &str,
        font_size: f32,
        fg: Rgba,
    ) {
        fill_rounded_rect(pixmap, scale, x, y, w, h, radius, fill);
        stroke_rounded_rect(
            pixmap,
            scale,
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            (radius - 0.5).max(0.5),
            1.0,
            border,
        );
        let fam = self.mono_code_family.clone();
        let tw = self.measure_text(label, &fam, font_size, Weight::MEDIUM, None);
        let lh = (font_size * 1.25).round();
        self.draw_text(
            pixmap,
            scale,
            label,
            &fam,
            font_size,
            Weight::MEDIUM,
            Style::Normal,
            None,
            fg,
            x + (w - tw) * 0.5,
            y + (h - lh) * 0.5 + 0.5,
            tw + 2.0,
            false,
        );
    }

    /// Word-wraps multi-line text inside a bounded width, returning the final y coordinate.
    #[allow(clippy::too_many_arguments)]
    fn draw_wrapped_text(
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
                            self.elide_text(&format!("{cur} …"), family, size, Weight::NORMAL, max_w)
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

    fn shape_cached(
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

    fn measure_text(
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

    fn elide_text(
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
    fn draw_icon_centered(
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

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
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
        let max_px_x = if clip_right {
            Some(((x + max_w) * scale).round() as i32)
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
                max_px_x,
                extra_px,
            );
            (run.line_w + (run.glyphs.len().saturating_sub(1) as f32) * extra_px) / scale
        } else {
            0.0
        }
    }
}

fn row_right_label(item: &LauncherItem) -> String {
    if item.key == "focus_session" || (item.kind == ItemKind::Scheme && !item.active) {
        return String::new();
    }
    if !item.badge.is_empty()
        && matches!(
            item.kind,
            ItemKind::Setting
                | ItemKind::Scheme
                | ItemKind::Notice
                | ItemKind::Clip
                | ItemKind::Mode
        )
    {
        return item.badge.clone();
    }
    item.kind_label().to_string()
}

fn semantic_icon_tile(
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
    if item.key == "focus_session" {
        return glass_tile("#55d995", "#138047");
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

fn draw_icon_tile(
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
fn draw_return_glyph(pixmap: &mut Pixmap, scale: f32, cx: f32, cy: f32, color: Rgba) {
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

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<SkiaPath> {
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
fn fill_rounded_rect(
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
fn fill_bottom_rounded_rect(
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
fn stroke_rounded_rect(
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

#[allow(clippy::too_many_arguments)]
fn draw_cached_run(
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    pixmap: &mut Pixmap,
    run: &CachedRun,
    origin_x: i32,
    origin_y: i32,
    color: Rgba,
    clip_max_x: Option<i32>,
    extra_px: f32,
) {
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let max_x = clip_max_x.map(|m| m.min(pw)).unwrap_or(pw);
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
                        if dx < 0 || dx >= max_x {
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
                        if dx < 0 || dx >= max_x {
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

fn fill_rect(pixmap: &mut Pixmap, scale: f32, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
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

fn fill_circle(pixmap: &mut Pixmap, scale: f32, cx: f32, cy: f32, r: f32, color: Rgba) {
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

fn blit_image_fit(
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

fn system_font_roots() -> Vec<PathBuf> {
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

fn find_font_matching(roots: &[PathBuf], substr: &str) -> Option<PathBuf> {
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
