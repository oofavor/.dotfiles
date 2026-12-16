use super::Renderer;
use super::preview::PreviewArea;
use super::primitives::{blit_image_fit, fill_rounded_rect, stroke_rounded_rect};
use crate::state::{ItemAction, LauncherItem, LauncherState};
use cosmic_text::{Style, Weight};
use tiny_skia::Pixmap;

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
        let mono = self.mono_code_family.clone();
        let PreviewArea {
            inner_x,
            inner_w,
            mut cy,
            max_y,
            ..
        } = area;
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
        let (elided_name, _) = self.elide_text(&item.name, &mono, 13.0, Weight::SEMIBOLD, inner_w);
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
        let (elided_rel, _) = self.elide_text(rel_path, &mono, 10.5, Weight::NORMAL, inner_w);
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
            "↵ terminal · Shift+↵ fm · Ctrl+Y copy".to_string()
        } else if is_text {
            "↵ nvim · Shift+↵ open · Ctrl+Y copy".to_string()
        } else {
            "↵ open · Shift+↵ term · Ctrl+Y copy".to_string()
        };

        let start = if state.preview_path == abs_path { state.preview_line } else { 0 };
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
                for (idx, line) in lines.iter().enumerate().skip(start).take(max_lines) {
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
                footer_meta = if lines.len() > max_lines || start > 0 {
                    format!("Alt+↑↓  {}–{}/{} · {sz}{trunc}", start + 1, (start + max_lines).min(lines.len()), lines.len())
                } else { format!("{sz}{trunc} · ↵ nvim · Ctrl+Y copy") };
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
                    for (ename, sub_dir) in entries.iter().skip(start).take(max_lines) {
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
                    format!("Alt+↑↓  {}–{}/{} · {total_count} items", start + 1, (start + max_lines).min(entries.len()), entries.len())
                } else { format!("{total_count} items · ↵ term · Ctrl+Y copy") };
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
                footer_meta = format!("{sz} · ↵ open · Ctrl+Y copy");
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
}
