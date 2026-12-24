use super::*;
use crate::{
    layout::SheetLayout,
    presentation::{
        ControlMark, DecodedImage, FilePreviewContent, ItemKind, RowView, human_bytes, row_metadata,
    },
};
use std::{collections::HashMap, sync::Arc};

// Keep only visible textures. Retain the source Arc so its address cannot be
// recycled for another thumbnail while a texture still uses that cache key.
#[derive(Default)]
pub(super) struct Images {
    textures: HashMap<usize, (Arc<Vec<u8>>, Arc<RenderImage>, bool)>,
    emoji: HashMap<String, Option<DecodedImage>>,
    visible: std::collections::HashSet<String>,
    decoding: Option<Task<()>>,
}

// Linux font fallback can choose outline glyphs even with Noto selected.
// Shape the full sequence first so flags and joined emoji stay intact.
fn color_emoji(text: &str) -> Option<DecodedImage> {
    use rustybuzz::{
        Face, UnicodeBuffer, shape,
        ttf_parser::{GlyphId, RasterImageFormat},
    };
    static FACE: std::sync::LazyLock<Option<Face<'static>>> = std::sync::LazyLock::new(|| {
        static FONT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let bytes = std::fs::read(std::env::var_os("DASI_EMOJI_FONT")?).ok()?;
        Face::from_slice(FONT.get_or_init(|| bytes), 0)
    });
    let face = FACE.as_ref()?;
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let shaped = shape(face, &[], buffer);
    let [info] = shaped.glyph_infos() else {
        return None;
    };
    if info.glyph_id == 0 {
        return None;
    }
    let bitmap = face.glyph_raster_image(GlyphId(info.glyph_id as u16), u16::MAX)?;
    if bitmap.format != RasterImageFormat::PNG {
        return None;
    }
    crate::assets::decode_png_bytes(bitmap.data, 64, 64)
}
impl Images {
    fn glyph(&mut self, text: &str) -> AnyElement {
        self.visible.insert(text.to_owned());
        if let Some(Some(src)) = self.emoji.get(text).cloned() {
            self.image(&src).size(px(34.)).into_any_element()
        } else {
            div()
                .font_family("Noto Color Emoji")
                .child(text.to_owned())
                .into_any_element()
        }
    }
    fn image(&mut self, src: &DecodedImage) -> Img {
        let key = Arc::as_ptr(&src.data) as usize;
        let entry = self.textures.entry(key).or_insert_with(|| {
            let mut bgra = src.data.as_ref().clone();
            for p in bgra.chunks_exact_mut(4) {
                // Decoders return premultiplied RGBA. GPUI expects straight BGRA.
                if p[3] != 255 && p[3] != 0 {
                    let alpha = p[3] as u16;
                    for c in &mut p[..3] {
                        *c = ((*c as u16 * 255) / alpha).min(255) as u8;
                    }
                }
                p.swap(0, 2);
            }
            let pixels = image::RgbaImage::from_raw(src.width, src.height, bgra)
                .expect("decoded image dimensions");
            let texture = RenderImage::new([image::Frame::new(pixels)]);
            (src.data.clone(), Arc::new(texture), true)
        });
        entry.2 = true;
        img(entry.1.clone()).object_fit(ObjectFit::Contain)
    }
    pub(super) fn finish(&mut self, window: &mut Window, cx: &Context<Launcher>) {
        // Never block navigation on shaping or decoding. Coalesce fast scrolling
        // to the latest visible set and remember unsupported glyphs too.
        self.emoji.retain(|key, _| self.visible.contains(key));
        if self.decoding.is_none() {
            let missing: Vec<_> = self
                .visible
                .iter()
                .filter(|key| !self.emoji.contains_key(*key))
                .cloned()
                .collect();
            if !missing.is_empty() {
                let batch = cx.background_executor().spawn(async move {
                    missing
                        .into_iter()
                        .map(|text| {
                            let image = color_emoji(&text);
                            (text, image)
                        })
                        .collect::<Vec<_>>()
                });
                self.decoding = Some(cx.spawn(async move |this, cx| {
                    let decoded = batch.await;
                    let _ = this.update(cx, |this, cx| {
                        this.images.emoji.extend(decoded);
                        this.images.decoding = None;
                        cx.notify();
                    });
                }));
            }
        }
        self.visible.clear();
        self.textures.retain(|_, (_, texture, used)| {
            if std::mem::take(used) {
                true
            } else {
                let _ = window.drop_image(texture.clone());
                false
            }
        });
    }
}
fn column() -> Div {
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
}
fn message(text: impl Into<SharedString>, t: &Theme) -> Div {
    column()
        .flex_1()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(muted(t))
        .child(text.into())
}
fn mark(t: &Theme, kind: ControlMark) -> Div {
    let accent = color(t.accent);
    match kind {
        ControlMark::Choice(on) => bar()
            .size(px(17.))
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .border_2()
            .border_color(if on { accent } else { muted(t) })
            .when(on, |d| {
                d.child(div().size(px(7.)).rounded_full().bg(accent))
            }),
        ControlMark::Switch(on) => bar()
            .w(px(32.))
            .h(px(18.))
            .px(px(3.))
            .flex_shrink_0()
            .rounded_full()
            .bg(if on { accent } else { muted(t) })
            .when(on, |d| d.justify_end())
            .child(div().size(px(12.)).rounded_full().bg(color(t.bg))),
    }
}
fn symbol(v: &LauncherView, row: &RowView, images: &mut Images) -> Div {
    let t = v.theme;
    let tile = bar()
        .justify_center()
        .size(px(23.))
        .rounded_lg()
        .flex_shrink_0()
        .text_color(color(t.accent));
    if let Some(thumb) = v.clip_thumbs.and_then(|m| m.get(row.clip_id)) {
        return tile.child(images.image(thumb).size_full());
    }
    if let Some(icon) = v.icon(row.app_icon).or_else(|| v.icon(row.icon)) {
        return tile.child(images.image(&icon).size_full());
    }
    if let Some(swatch) = &row.swatch {
        return tile
            .bg(color(swatch.bg))
            .child(div().rounded_full().size(px(17.)).bg(color(swatch.accent)));
    }
    if let Some(c) = row.color_clip {
        return tile.bg(color(c));
    }
    if !row.emoji.is_empty() {
        return tile
            .font_family("Noto Color Emoji")
            .text_xl()
            .child(images.glyph(&row.emoji));
    }
    if row.kind == ItemKind::App || row.kind == ItemKind::Window {
        return tile.bg(color(t.surface)).child(
            row.name
                .chars()
                .next()
                .unwrap_or('·')
                .to_uppercase()
                .to_string(),
        );
    }
    tile.font_family("Material Symbols Rounded")
        .text_size(px(19.))
        .overflow_hidden()
        .child(row.fallback_icon().to_string())
}

impl Launcher {
    fn item(
        v: &LauncherView,
        i: usize,
        images: &mut Images,
        uniform: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = v.theme;
        let row = v.sheet.items.at(i);
        let title = row.display_title();
        let selected = i == v.sheet.selected;
        let rev = v.revision;
        let hover = color(t.surface);
        let action = v.control_mark(&row);
        let status = match action {
            Some(ControlMark::Choice(true)) => ", active",
            Some(ControlMark::Switch(true)) => ", on",
            Some(ControlMark::Switch(false)) => ", off",
            _ => "",
        };
        let mut cell = bar()
            .id(("row", i))
            .role(Role::ListBoxOption)
            .aria_label(format!("{title} {}{status}", row.detail))
            .aria_selected(selected)
            .flex_shrink_0()
            .rounded_lg()
            .px_2()
            .cursor_pointer()
            .when(selected, |d| {
                d.bg(color(t.selection())).aria_active_descendant()
            })
            .when(!selected, |d| d.hover(move |d| d.bg(hover)))
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                this.click(HitTarget::Row(i), event.modifiers().shift, rev, w, cx)
            }));
        if v.sheet.mode == Mode::Emoji {
            return cell
                .font_family("Noto Color Emoji")
                .justify_center()
                .text_size(px(27.))
                .flex_1()
                .h_full()
                .child(images.glyph(&row.emoji));
        }
        let dashboard = v.sheet.dashboard;
        let level = if dashboard && matches!(i, 3 | 4) {
            v.dashboard_level(i)
        } else {
            row.level_bar().map(|(kind, value, _)| (kind, value))
        };
        cell = if dashboard {
            cell.border_1()
                .border_color(if selected {
                    muted(t)
                } else {
                    color(t.hairline)
                })
                .when(!selected, |d| d.bg(color(t.bg_alt)))
        } else {
            cell.px(px(3.)).gap(px(5.)).child(
                div()
                    .w(px(2.))
                    .h(px(19.))
                    .rounded_full()
                    .when(selected, |d| d.bg(color(t.accent))),
            )
        };
        if dashboard && i >= 8 {
            return cell.px_0().justify_center().child(symbol(v, &row, images));
        }
        cell = cell.child(symbol(v, &row, images));
        let secondary = if !row.detail.is_empty() {
            row.detail
        } else {
            row.body
        };
        let unread = row.kind == ItemKind::Notice && row.badge.eq_ignore_ascii_case("Unread");
        let text = if !dashboard && v.sheet.active_row_height <= 32 {
            bar().flex_1().child(line(title).w(relative(0.31))).child(
                line(secondary.clone())
                    .flex_1()
                    .text_size(px(12.5))
                    .text_color(muted(t)),
            )
        } else if dashboard && i >= 3 {
            let fallback = if i >= 5 { "—" } else { row.badge.as_str() };
            bar().flex_1().child(line(title).flex_1()).when(
                level.is_none() && action.is_none(),
                |d| {
                    d.child(
                        line(fallback.to_owned())
                            .text_size(px(12.))
                            .text_color(muted(t)),
                    )
                },
            )
        } else {
            let detail = if dashboard && !row.badge.is_empty() {
                format!("{secondary} · {}", row.badge)
            } else {
                secondary.clone()
            };
            column()
                .flex_1()
                .child(line(title))
                .when(!detail.is_empty(), |d| {
                    d.child(line(detail).text_size(px(12.)).text_color(muted(t)))
                })
        };
        if unread {
            cell = cell.child(div().rounded_full().size(px(6.)).bg(color(t.accent)));
        }
        cell = cell.child(text);
        if let Some((kind, value)) = level {
            let handle = ScrollHandle::new();
            let drag = handle.clone();
            cell = cell
                .child(
                    bar()
                        .id(("level", i))
                        .track_scroll(&handle)
                        .w(relative(if dashboard { 0.46 } else { 0.30 }))
                        .h(px(30.))
                        .cursor_pointer()
                        .role(Role::Slider)
                        .aria_label(format!("{} {value}%", row.name))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                let b = drag.bounds();
                                this.engine.level(i, kind, rev, event.position.x, b);
                                cx.notify();
                            }),
                        )
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .rounded_full()
                                .w_full()
                                .h(px(6.))
                                .bg(color(t.outline))
                                .child(
                                    div()
                                        .rounded_full()
                                        .h_full()
                                        .bg(color(t.accent))
                                        .w(relative(value.min(100) as f32 / 100.)),
                                ),
                        ),
                )
                .child(line(format!("{value}%")).text_sm().text_color(muted(t)));
        } else if let Some(kind) = action {
            cell = cell.child(mark(t, kind));
        } else {
            let meta = if dashboard {
                ""
            } else {
                row_metadata(v, &row, uniform, unread)
            };
            if !meta.is_empty() {
                cell = cell.child(
                    line(meta.to_owned())
                        .max_w(relative(0.32))
                        .text_sm()
                        .text_color(muted(t)),
                );
            }
        }
        cell
    }
    pub(super) fn body(
        v: &LauncherView,
        l: &SheetLayout,
        w: f32,
        h: f32,
        images: &mut Images,
        cx: &Context<Self>,
    ) -> Div {
        let t = v.theme;
        let sheet = &v.sheet;
        let height = (h - 130.).max(46.);
        let mut list = column().flex_1().p_2();
        if sheet.show_help {
            if v.help_bindings.is_empty() {
                return message("No matching shortcuts", t);
            }
            let n = (height / 32.).floor().max(1.) as usize;
            let start = v.help_offset.min(v.help_bindings.len().saturating_sub(n));
            for (group, key, label) in v.help_bindings.iter().skip(start).take(n) {
                list = list.child(
                    bar()
                        .h(px(32.))
                        .px_3()
                        .when(w > 620., |d| {
                            d.child(line(*group).w(px(130.)).text_sm().text_color(muted(t)))
                        })
                        .child(line(label.to_string()).flex_1())
                        .child(line(key.to_string()).text_color(color(t.accent))),
                );
            }
            return list;
        }
        if let Some(menu) = &v.panel {
            if menu.len() == 0 {
                return message(menu.empty_message().to_string(), t);
            }
            let cap = (height / 42.).floor().max(1.) as usize;
            let start = menu.viewport_start(cap);
            for i in start..(start + cap).min(menu.len()) {
                let Some(choice) = menu.choice(i) else {
                    continue;
                };
                let rev = v.revision;
                let hover = color(t.surface);
                list = list.child(
                    bar()
                        .id(("action", i))
                        .role(Role::Button)
                        .aria_label(choice.label.clone())
                        .cursor_pointer()
                        .h(px(42.))
                        .px_3()
                        .rounded_lg()
                        .when(i == menu.selected, |d| d.bg(color(t.selection())))
                        .when(i != menu.selected, |d| d.hover(move |d| d.bg(hover)))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.click(HitTarget::PanelRow(i), false, rev, w, cx)
                        }))
                        .child(
                            line(choice.icon)
                                .font_family("Material Symbols Rounded")
                                .text_lg()
                                .text_color(color(t.accent)),
                        )
                        .child(
                            line(choice.label.clone())
                                .flex_1()
                                .when(choice.danger, |d| d.text_color(color(t.bar_alert))),
                        )
                        .child(line(choice.shortcut).text_sm().text_color(muted(t))),
                );
            }
            return list;
        }
        if sheet.prompt {
            return message(
                if sheet.wifi_error {
                    "Couldn’t connect. Check the password and try again."
                } else {
                    "Enter the Wi-Fi password, then press Enter."
                },
                t,
            );
        }
        if sheet.items.is_empty() {
            return message(v.empty_message.clone(), t);
        }
        if sheet.dashboard {
            let stats = &v.stats;
            let grid = crate::layout::DashboardGrid::new(l);
            let y = |i: usize| {
                grid.rows[i].y - (crate::layout::SHADOW_PAD_TOP + crate::layout::INPUT_H) as f32
            };
            list = column().flex_1().relative().child(
                bar()
                    .px_3()
                    .h(px(y(0)))
                    .child(line(stats.time.clone()).text_size(px(22.)))
                    .child(
                        line(stats.date.clone())
                            .flex_1()
                            .text_size(px(13.))
                            .text_color(muted(t)),
                    )
                    .child(
                        line(format!(
                            "CPU  {}     Memory  {}     {}",
                            stats.cpu, stats.memory, stats.temperature
                        ))
                        .text_size(px(12.))
                        .text_color(muted(t)),
                    ),
            );
            for (index, title) in [(3, "Sound & display"), (5, "Quick settings")] {
                list = list.child(
                    line(title)
                        .absolute()
                        .left(px(12.))
                        .top(px(y(index) - 24.))
                        .font_family("Geist Mono")
                        .text_size(px(12.))
                        .text_color(muted(t)),
                );
            }
            if let Some(media) = sheet.items.get(9) {
                list = list.child(
                    line(format!("{} · {}", media.detail, media.badge))
                        .absolute()
                        .left(px(20.))
                        .right(px(145.))
                        .top(px(y(9) + 4.)),
                );
            }
            for (i, r) in grid.rows.iter().enumerate().take(sheet.items.len()) {
                list = list.child(
                    Self::item(v, i, images, false, cx)
                        .absolute()
                        .left(px(r.x - crate::layout::SHADOW_PAD_X as f32))
                        .top(px(y(i)))
                        .w(px(r.w))
                        .h(px(r.h)),
                );
            }
            return list;
        }
        if let Some(grid) = l.grid {
            let cols = grid.columns.max(1);
            let rows = (height / 48.).floor().max(1.) as usize;
            let start = (sheet.scroll_offset / cols)
                .max((sheet.selected / cols + 1).saturating_sub(rows))
                .min(sheet.selected / cols)
                * cols;
            for base in (start..(start + cols * rows).min(sheet.items.len())).step_by(cols) {
                let mut band = bar().h(px(48.)).gap_1();
                for i in base..base + cols {
                    band = if i < sheet.items.len() {
                        band.child(Self::item(v, i, images, true, cx))
                    } else {
                        band.child(div().flex_1())
                    };
                }
                list = list.child(band);
            }
            return list;
        }
        let uniform = sheet.items.uniform();
        let row_h = sheet.active_row_height as f32;
        let first = visible_start(v, height, row_h);
        let mut used = 0.;
        for i in first..sheet.items.len() {
            let header =
                sheet.grouped && (i == first || sheet.items.group(i - 1) != sheet.items.group(i));
            if header && used + row_h + 24. <= height {
                list = list.child(
                    line(sheet.items.group(i))
                        .h(px(24.))
                        .px_3()
                        .font_family("Geist Mono")
                        .text_size(px(12.))
                        .text_color(muted(t))
                        .flex_shrink_0(),
                );
                used += 24.;
            }
            if used + row_h > height && i > first {
                break;
            }
            list = list.child(Self::item(v, i, images, uniform, cx).h(px(row_h)));
            used += row_h;
        }
        let mut panes = div()
            .flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(list.id("results").role(Role::ListBox));
        if l.preview_w > 0 && w >= 560. && !v.privacy {
            panes = panes.child(Self::preview(v, images, cx).w(px(l.preview_w as f32)));
        }
        panes
    }
    fn preview(v: &LauncherView, images: &mut Images, cx: &Context<Self>) -> Div {
        let row = v.sheet.items.at(v.sheet.selected);
        let t = v.theme;
        let mut pane = column()
            .p_4()
            .gap_2()
            .bg(color(t.bg_alt))
            .border_l_1()
            .border_color(color(t.hairline))
            .child(line(row.display_title()).font_weight(FontWeight::SEMIBOLD));
        if let Some(content) = v.file_content {
            let start = if row.file_path() == Some(v.preview_path.as_str()) {
                v.preview_line
            } else {
                0
            };
            let mut body =
                column()
                    .flex_1()
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        let delta = f32::from(event.delta.pixel_delta(px(36.)).y);
                        if delta != 0. {
                            this.engine.scroll_preview(if delta < 0. { 3 } else { -3 });
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }));
            match content {
                FilePreviewContent::Unavailable => {
                    body = body.child(message("Preview unavailable", t))
                }
                FilePreviewContent::Image {
                    img, total_bytes, ..
                } => {
                    body = body
                        .child(images.image(img).w_full().min_h_0().flex_1())
                        .child(line(human_bytes(*total_bytes)))
                }
                FilePreviewContent::Text {
                    lines,
                    total_bytes,
                    truncated,
                } => {
                    body = body.child(
                        line(format!(
                            "{}{}",
                            human_bytes(*total_bytes),
                            if *truncated {
                                " · Partial preview"
                            } else {
                                ""
                            }
                        ))
                        .text_sm()
                        .text_color(muted(t)),
                    );
                    for text in lines.iter().skip(start).take(32) {
                        body = body.child(
                            line(text.clone())
                                .font_family("monospace")
                                .text_size(px(12.))
                                .h(px(18.))
                                .flex_shrink_0(),
                        );
                    }
                }
                FilePreviewContent::Directory {
                    entries,
                    total_count,
                } => {
                    body = body.child(
                        line(format!("{total_count} entries"))
                            .text_sm()
                            .text_color(muted(t)),
                    );
                    for (name, dir) in entries.iter().skip(start).take(28) {
                        body = body.child(
                            line(format!("{}{}", name, if *dir { "/" } else { "" }))
                                .h(px(22.))
                                .flex_shrink_0(),
                        );
                    }
                }
                FilePreviewContent::Binary { kind, total_bytes } => {
                    body = body.child(line(format!("{kind} · {}", human_bytes(*total_bytes))))
                }
            }
            return pane.child(body);
        }
        if let Some((id, Some(image))) = v.clip_preview
            && id == row.clip_id
        {
            return pane.child(images.image(image).min_h_0().flex_1().w_full());
        }
        if let Some(s) = &row.swatch {
            pane = pane.child(
                column()
                    .rounded_lg()
                    .p_4()
                    .bg(color(s.bg))
                    .text_color(color(s.fg))
                    .child(line(s.name))
                    .child(line("Accent").text_color(color(s.accent))),
            );
        }
        if let Some(c) = row.color_clip {
            pane = pane.child(div().rounded_lg().h(px(100.)).bg(color(c)));
        }
        if !row.body.is_empty() {
            pane = pane.child(div().child(row.body.clone()));
        }
        if !row.detail.is_empty() {
            pane = pane.child(
                div()
                    .text_sm()
                    .text_color(muted(t))
                    .child(row.detail.clone()),
            );
        }
        if let Some(command) = row.command() {
            pane = pane.child(
                div()
                    .font_family("monospace")
                    .text_sm()
                    .child(command.into_owned()),
            );
        }
        pane
    }
}

fn visible_start(v: &LauncherView, height: f32, row_h: f32) -> usize {
    let s = &v.sheet;
    let mut first = s.selected.min(s.items.len() - 1);
    let mut used = row_h + if s.grouped { 24. } else { 0. };
    while first > s.scroll_offset {
        used += row_h;
        if s.grouped && s.items.group(first - 1) != s.items.group(first) {
            used += 24.;
        }
        if used > height {
            break;
        }
        first -= 1;
    }
    first
}
