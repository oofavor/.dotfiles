use super::Renderer;
use super::preview::PreviewArea;
use super::primitives::{draw_preview_image, fill_rounded_rect, stroke_rounded_rect};
use crate::state::{ItemAction, LauncherItem, LauncherState};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

const TEXT_LINE: f32 = 17.0;
const DIR_LINE: f32 = 18.0;

impl PreviewArea {
    fn file_height(self) -> f32 {
        // Two header lines, then room for the footer.
        (self.max_y - self.cy - 36. - 22.).max(60.)
    }

    fn file_rows(self, line_height: f32) -> usize {
        ((self.file_height() - 14.) / line_height).floor().max(1.) as usize
    }
}

impl super::SheetLayout {
    pub fn file_scroll_limit(&self, content: &crate::sources::FilePreviewContent) -> usize {
        use crate::sources::FilePreviewContent;
        let area = PreviewArea::new(self);
        match content {
            FilePreviewContent::Text { lines, .. } => lines.len().saturating_sub(area.file_rows(TEXT_LINE)),
            FilePreviewContent::Directory { entries, .. } => entries.len().saturating_sub(area.file_rows(DIR_LINE)),
            _ => 0,
        }
    }
}

impl Renderer {
    pub(super) fn draw_preview_file(
        &mut self,
        pm: &mut Pixmap,
        state: &LauncherState,
        item: &LauncherItem,
        area: PreviewArea,
        scale: f32,
    ) {
        let t = &state.theme;
        let sans = self.sans_family.clone();
        let mono = self.mono_code_family.clone();
        let PreviewArea {
            inner_x,
            inner_w,
            mut cy,
            ..
        } = area;
        let ItemAction::OpenFile { path: abs_path, .. } = &item.action else { return };
        let (elided_name, _) =
            self.elide_filename(scale, &item.display_title(), 14.0, Weight::SEMIBOLD, inner_w);
        self.draw_text(
            pm,
            scale,
            &elided_name,
            &sans,
            14.0,
            Weight::SEMIBOLD,
            Style::Normal,
            None,
            t.text_strong,
            inner_x,
            cy,
            inner_w,
            false,
        );
        let content = state.file_previews.get(abs_path);
        if let Some(crate::sources::FilePreviewContent::Image {
            img, info, total_bytes,
        }) = content {
            let rows = [
                match info {
                    crate::sources::PreviewInfo::Dimensions(w, h) => ("Dimensions", format!("{w}×{h}")),
                    crate::sources::PreviewInfo::PdfFirstPage => ("Page", "1".into()),
                },
                ("Size", crate::sources::human_bytes(*total_bytes)),
                ("Folder", item.detail.clone()),
            ];
            cy += 28.0;
            let media_h = self.draw_preview_info(pm, state, PreviewArea { cy, ..area }, scale, &rows);
            draw_preview_image(pm, scale, img, inner_x + 8.0, cy, inner_w - 16.0, media_h, false);
            return;
        }
        cy += 19.0;
        let (elided_rel, _) =
            self.elide_middle_path(scale, &item.detail, &mono, 11.0, Weight::NORMAL, inner_w);
        self.draw_text(
            pm,
            scale,
            &elided_rel,
            &mono,
            11.0,
            Weight::NORMAL,
            Style::Normal,
            None,
            t.dim,
            inner_x,
            cy,
            inner_w,
            false,
        );
        cy += 17.0;

        let box_h = area.file_height();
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

        let mut footer_meta = String::new();

        let start = if state.preview_path == abs_path.as_str() { state.preview_line } else { 0 };
        match content {
            Some(crate::sources::FilePreviewContent::Text {
                lines,
                total_bytes,
                truncated: _,
            }) => {
                let line_h = TEXT_LINE;
                let code_sz = 12.0;
                let max_rows = area.file_rows(line_h);
                let start = start.min(lines.len().saturating_sub(max_rows));
                let gutter_w = 26.0;
                let code_x = inner_x + 8.0 + gutter_w;
                let code_w = (inner_w - 22.0 - gutter_w).max(40.0);
                let char_w = self.measure_text(scale, "0000000000", &mono, code_sz, Weight::NORMAL, None) / 10.0;
                let max_cols = ((code_w / char_w.max(5.0)).floor() as usize).max(16);
                let mut ly = cy + 7.0;
                let mut drawn_rows = 0usize;
                let mut last_src_line = start;
                for (idx, line) in lines.iter().enumerate().skip(start) {
                    if drawn_rows >= max_rows {
                        break;
                    }
                    last_src_line = idx + 1;
                    let trimmed = line.trim_start();
                    let line_col = if trimmed.starts_with("//")
                        || trimmed.starts_with('#')
                        || trimmed.starts_with("--")
                        || trimmed.starts_with("/*")
                        || trimmed.starts_with('*')
                    {
                        t.dim
                    } else if trimmed.starts_with('[') && trimmed.ends_with(']') {
                        t.accent
                    } else {
                        t.fg
                    };

                    // Split long source lines softly across up to 2 visual rows so meaningful code stays legible.
                    let chars: Vec<char> = line.chars().collect();
                    let lead_spaces = chars.iter().take_while(|&&c| c == ' ').count().min(12);
                    let hang_indent = " ".repeat((lead_spaces + 2).min(14));
                    let mut offset = 0usize;
                    let mut seg_idx = 0usize;
                    let mut open_quote: Option<char> = None;
                    while drawn_rows < max_rows && (seg_idx == 0 || (offset < chars.len() && seg_idx < 2)) {
                        if seg_idx == 0 {
                            let lno = format!("{:>2}", idx + 1);
                            self.draw_text(
                                pm,
                                scale,
                                &lno,
                                &mono,
                                10.5,
                                Weight::NORMAL,
                                Style::Normal,
                                None,
                                t.dim.mix(t.fg, 0.24),
                                inner_x + 7.0,
                                ly + 1.0,
                                gutter_w - 4.0,
                                false,
                            );
                        }
                        let rem = &chars[offset..];
                        let (chunk_str, next_off) = if rem.len() <= max_cols {
                            let body: String = rem.iter().collect();
                            if seg_idx > 0 {
                                (format!("{hang_indent}{}", body.trim_start()), chars.len())
                            } else {
                                (body, chars.len())
                            }
                        } else if seg_idx == 0 {
                            // Prefer breaking on whitespace, path separators, or punctuation near the wrap edge.
                            let slice = &rem[..max_cols];
                            let brk = slice
                                .iter()
                                .rposition(|c| matches!(c, ' ' | ',' | '(' | '.' | ':' | '/'))
                                .filter(|&p| p * 10 >= max_cols * 4)
                                .map(|p| p + 1)
                                .unwrap_or(max_cols);
                            (rem[..brk].iter().collect::<String>(), offset + brk)
                        } else {
                            let rest_s = format!("{hang_indent}{}", rem.iter().collect::<String>().trim_start());
                            let (el, _) = self.elide_text(scale, &rest_s, &mono, code_sz, Weight::NORMAL, code_w - 8.0);
                            (el, chars.len())
                        };
                        let draw_x = if seg_idx == 0 { code_x } else { code_x + 8.0 };
                        let draw_w = if seg_idx == 0 { code_w } else { (code_w - 8.0).max(24.0) };
                        if seg_idx == 0
                            && line_col == t.fg
                            && let Some((lhs, rhs)) = chunk_str.split_once('=')
                            && !lhs.trim().is_empty()
                            && !lhs.contains('"')
                            && !rhs.starts_with('=')
                        {
                            let lhs_w = self.measure_text(scale, lhs, &mono, code_sz, Weight::NORMAL, None);
                            self.draw_text(
                                pm, scale, lhs, &mono, code_sz, Weight::NORMAL, Style::Normal, None,
                                t.accent, draw_x, ly, lhs_w + 2.0, false,
                            );
                            let rest = &chunk_str[lhs.len()..];
                            let rhs_trim = rhs.trim_start();
                            let quote_ch = rhs_trim.chars().next().filter(|&c| c == '"' || c == '\'');
                            let rhs_col = if let Some(q) = quote_ch {
                                // Track whether the quote remains open across the wrap boundary.
                                if rhs_trim.matches(q).count() % 2 == 1 {
                                    open_quote = Some(q);
                                }
                                t.secondary
                            } else {
                                t.fg
                            };
                            self.draw_text(
                                pm, scale, rest, &mono, code_sz, Weight::NORMAL, Style::Normal, None,
                                rhs_col, draw_x + lhs_w, ly, (draw_w - lhs_w).max(0.0), false,
                            );
                        } else if seg_idx > 0 && let Some(q) = open_quote {
                            // Keep string color continuous across the wrap up to and including the closing quote.
                            if let Some(q_pos) = chunk_str.find(q) {
                                let split_at = q_pos + q.len_utf8();
                                let str_part = &chunk_str[..split_at];
                                let tail_part = &chunk_str[split_at..];
                                let sw = self.measure_text(scale, str_part, &mono, code_sz, Weight::NORMAL, None);
                                self.draw_text(
                                    pm, scale, str_part, &mono, code_sz, Weight::NORMAL, Style::Normal, None,
                                    t.secondary, draw_x, ly, sw + 2.0, false,
                                );
                                if !tail_part.is_empty() {
                                    self.draw_text(
                                        pm, scale, tail_part, &mono, code_sz, Weight::NORMAL, Style::Normal, None,
                                        t.fg, draw_x + sw, ly, (draw_w - sw).max(0.0), false,
                                    );
                                }
                                open_quote = None;
                            } else {
                                self.draw_text(
                                    pm, scale, &chunk_str, &mono, code_sz, Weight::NORMAL, Style::Normal, None,
                                    t.secondary, draw_x, ly, draw_w, false,
                                );
                            }
                        } else {
                            self.draw_text(
                                pm,
                                scale,
                                &chunk_str,
                                &mono,
                                code_sz,
                                Weight::NORMAL,
                                Style::Normal,
                                None,
                                line_col,
                                draw_x,
                                ly,
                                draw_w,
                                false,
                            );
                        }
                        ly += line_h;
                        drawn_rows += 1;
                        offset = next_off;
                        seg_idx += 1;
                    }
                }
                let sz = crate::sources::human_bytes(*total_bytes);
                footer_meta = if lines.len() > max_rows || start > 0 {
                    format!(
                        "Lines {}–{} of {} · {sz}",
                        start + 1,
                        last_src_line.max(start + 1).min(lines.len()),
                        lines.len()
                    )
                } else {
                    format!("{} lines · {sz}", lines.len())
                };
            }
            Some(crate::sources::FilePreviewContent::Directory {
                entries,
                total_count,
            }) => {
                let line_h = DIR_LINE;
                let max_lines = area.file_rows(line_h);
                let start = start.min(entries.len().saturating_sub(max_lines));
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
                    for (ename, sub_dir) in entries.iter().skip(start).take(max_lines) {
                        let icon_name = if *sub_dir { "folder" } else { "description" };
                        let icon_col = if *sub_dir {
                            t.accent
                        } else {
                            t.dim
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
                            scale,
                            &label,
                            &mono,
                            11.0,
                            if *sub_dir {
                                Weight::MEDIUM
                            } else {
                                Weight::NORMAL
                            },
                            inner_w - 34.0,
                        );
                        self.draw_text(
                            pm,
                            scale,
                            &elided_e,
                            &mono,
                            11.0,
                            if *sub_dir {
                                Weight::MEDIUM
                            } else {
                                Weight::NORMAL
                            },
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
                footer_meta = if entries.len() > max_lines || start > 0 {
                    format!(
                        "Items {}–{} of {total_count}  (Alt+↑↓)",
                        start + 1,
                        (start + max_lines).min(entries.len()),
                    )
                } else {
                    format!("{total_count} items")
                };
            }
            Some(crate::sources::FilePreviewContent::Image { .. }) => unreachable!("rendered above"),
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
                let iw = self.measure_text(scale, &info, &mono, 11.0, Weight::NORMAL, None);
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
                footer_meta = format!("{kind} · {sz}");
            }
            Some(crate::sources::FilePreviewContent::Unavailable) => {
                self.draw_wrapped_text(
                    pm, scale, "Can't read this file. Toggle preview off and on to retry.",
                    &mono, 11., t.dim, inner_x + 10., cy + 7., inner_w - 20., 3,
                );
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

        if !footer_meta.is_empty() {
            let sans = self.sans_family.clone();
            self.draw_text(
                pm,
                scale,
                &footer_meta,
                &sans,
                11.5,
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
    }
}
