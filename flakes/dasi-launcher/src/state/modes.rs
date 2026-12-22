use super::items::{
    rex_host_to_item, rex_new_item, rex_to_item, simple_setting, ssh_to_item, tmux_to_item,
};
use super::{ItemAction, ItemKind, LauncherItem, LauncherState, NoticeOp};
use crate::config::Rgba;
use crate::fuzzy::PreparedQuery;
use crate::sources::FileEntry;

impl LauncherState {
    pub(super) fn build_file_items(&self, q: &str) -> Vec<LauncherItem> {
        let pq = PreparedQuery::new(q);
        let mut scored: Vec<(f64, usize, &FileEntry)> = Vec::with_capacity(if q.is_empty() {
            self.file_entries.len()
        } else {
            256
        });
        for (idx, entry) in self.file_entries.iter().enumerate() {
            let score = if q.is_empty() {
                let depth_pen = entry.depth as f64 * 4.0;
                let dir_bias = if entry.is_dir { 1.5 } else { 0.0 };
                let recent = self.recent_dirs.iter().position(|p| *p == entry.abs_path);
                Some(recent.map_or(depth_pen + dir_bias, |i| i as f64 - 10.))
            } else {
                pq.score_lower(&[&entry.name_lower, &entry.rel_path_lower])
                    .map(|s| {
                        let name_bonus = if entry.name_lower.contains(q) {
                            -8.0
                        } else {
                            0.0
                        };
                        let depth_pen = entry.depth as f64 * 0.6;
                        s + name_bonus + depth_pen
                    })
            };
            if let Some(sc) = score {
                scored.push((sc, idx, entry));
            }
        }
        let cmp = |a: &(f64, usize, &FileEntry), b: &(f64, usize, &FileEntry)| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.2.rel_path.len().cmp(&b.2.rel_path.len()))
                .then_with(|| a.1.cmp(&b.1))
        };
        const MAX_FILE_RESULTS: usize = 80;
        if scored.len() > MAX_FILE_RESULTS {
            scored.select_nth_unstable_by(MAX_FILE_RESULTS, cmp);
            scored.truncate(MAX_FILE_RESULTS);
        }
        scored.sort_by(cmp);

        scored
            .into_iter()
            .map(|(_, _, e)| {
                let icon = if e.is_dir {
                    "folder"
                } else if matches!(
                    e.ext_lower.as_str(),
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg"
                ) {
                    "image"
                } else if e.is_text {
                    "code"
                } else {
                    "description"
                };
                let badge = if e.is_dir {
                    "Dir".to_string()
                } else if !e.ext_lower.is_empty() && e.ext_lower.len() <= 5 {
                    e.ext_lower.clone()
                } else {
                    String::new()
                };
                LauncherItem {
                    kind: ItemKind::File,
                    key: e.rel_path.clone(),
                    verb: String::new(),
                    name: e.name.clone(),
                    body: e.rel_path.clone(),
                    detail: e.parent_rel.clone(),
                    badge,
                    icon: icon.into(),
                    app_icon: String::new(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: true,
                    active: false,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::OpenFile {
                        path: e.abs_path.clone(),
                        rel_path: e.rel_path.clone(),
                        is_dir: e.is_dir,
                        is_text: e.is_text,
                        use_viewer: !e.is_dir && has_viewer(&e.ext_lower),
                    },
                }
            })
            .collect()
    }

    pub(super) fn build_clip_items(&self, q: &str) -> Vec<LauncherItem> {
        if self.qs.privacy {
            return Vec::new();
        }
        let words: Vec<&str> = q.split_whitespace().collect();
        let mut out = Vec::new();
        for line in &self.clip_entries {
            let (clip_id, raw_preview) = line.split_once('\t').unwrap_or(("", line.as_str()));
            if !words.is_empty() {
                let lower = raw_preview.to_lowercase();
                if !words.iter().all(|w| lower.contains(w)) {
                    continue;
                }
            }
            let preview = raw_preview.split_whitespace().collect::<Vec<_>>().join(" ");
            let image_info = parse_clip_image(&preview);
            let link_host = parse_link_host(&preview);
            let color_clip = parse_hex_color(&preview);
            let is_code = looks_like_code(&preview);
            let (label, icon, name, detail, format) = if let Some((fmt, dims, _)) = image_info {
                (
                    "Image",
                    "image",
                    format!("Image ({dims})"),
                    String::new(),
                    fmt,
                )
            } else if let Some(host) = link_host {
                ("Link", "link", preview.clone(), host, String::new())
            } else if color_clip.is_some() {
                ("Color", "palette", preview.clone(), String::new(), String::new())
            } else if is_code {
                ("Code", "code", preview.clone(), String::new(), String::new())
            } else {
                ("Text", "content_paste", preview.clone(), String::new(), String::new())
            };
            out.push(LauncherItem {
                kind: ItemKind::Clip,
                key: String::new(),
                verb: "Copy".into(),
                name,
                body: String::new(),
                detail,
                badge: self.marked_clips.iter().position(|id| id == clip_id)
                    .map_or_else(|| label.into(), |i| format!("✓ {}", i + 1)),
                icon: icon.into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip,
                clip_id: clip_id.to_string(),
                clip_format: format,
                is_code,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::ClipEntry { line: line.clone() },
            });
            if out.len() >= 40 {
                break;
            }
        }
        out
    }

    pub(super) fn build_emoji_items(&self, q: &str) -> Vec<LauncherItem> {
        let words: Vec<&str> = q.split_whitespace().collect();
        self.emojis
            .iter()
            .filter(|e| words.iter().all(|w| e.name_lower.contains(w)))
            .take(48)
            .map(|e| LauncherItem {
                kind: ItemKind::Emoji,
                key: String::new(),
                verb: "Copy".into(),
                name: e.pretty.clone(),
                body: String::new(),
                detail: String::new(),
                badge: String::new(),
                icon: "mood".into(),
                app_icon: String::new(),
                emoji: e.ch.clone(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::CopyValue(e.ch.clone()),
            })
            .collect()
    }

    pub(super) fn build_calc_items(&self) -> Vec<LauncherItem> {
        let arg = self.arg();
        if self.calc_ready() {
            vec![LauncherItem {
                kind: ItemKind::Sum,
                key: String::new(),
                verb: "Copy".into(),
                name: self.calc_result.clone(),
                body: String::new(),
                detail: arg.to_string(),
                badge: "Result".into(),
                icon: "calculate".into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::CopyValue(self.calc_result.clone()),
            }]
        } else if !arg.is_empty() {
            vec![LauncherItem {
                kind: ItemKind::Hint,
                key: String::new(),
                verb: String::new(),
                name: if self.calc_for == arg {
                    "Check the expression. Try 2 + 2.".into()
                } else {
                    "Calculating…".into()
                },
                body: String::new(),
                detail: arg.to_string(),
                badge: String::new(),
                icon: "more_horiz".into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::None,
            }]
        } else {
            Vec::new()
        }
    }

    pub(super) fn build_notification_items(&self, q: &str) -> Vec<LauncherItem> {
        if q == "dnd" {
            return vec![simple_setting(
                "Do Not Disturb",
                if self.qs.toggles.dnd { "Turn off" } else { "Turn on" },
                if self.qs.toggles.dnd { "On" } else { "Off" },
                "do_not_disturb_on",
                false,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "toggleDnd",
                    args: vec![],
                },
            )];
        }
        if self.qs.privacy {
            return Vec::new();
        }
        if let Some(ref n) = self.action_notice {
            let mut rows = vec![LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: "Open notification".into(),
                body: String::new(),
                detail: String::new(),
                badge: String::new(),
                icon: "open_in_new".into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Open,
                },
            }];
            for act in &n.actions {
                rows.push(LauncherItem {
                    kind: ItemKind::Notice,
                    key: String::new(),
                    verb: String::new(),
                    name: act.text.clone(),
                    body: String::new(),
                    detail: String::new(),
                    badge: String::new(),
                    icon: "bolt".into(),
                    app_icon: String::new(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: false,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::NoticeOp {
                        notice: n.clone(),
                        op: NoticeOp::Invoke(act.id.clone()),
                    },
                });
            }
            rows.push(LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: "Copy text".into(),
                body: String::new(),
                detail: String::new(),
                badge: "Ctrl+Y".into(),
                icon: "content_copy".into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Copy,
                },
            });
            rows.push(LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: "Dismiss".into(),
                body: String::new(),
                detail: String::new(),
                badge: "Del".into(),
                icon: "delete".into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: false,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Dismiss,
                },
            });
            return rows;
        }
        if q == "clear" {
            if self.qs.notifications.count == 0 {
                return Vec::new();
            }
            let mut item = simple_setting(
                "Clear all notifications",
                "Remove all from history",
                &self.qs.notifications.count.to_string(),
                "delete_sweep",
                true,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "clear",
                    args: vec![],
                },
            );
            item.verb = "Clear all".into();
            return vec![item];
        }

        let mut words: Vec<&str> = q.split_whitespace().collect();
        let unread_only = words.first().copied() == Some("unread");
        if unread_only {
            words.remove(0);
        }
        self.qs
            .notifications
            .items
            .iter()
            .filter(|n| !unread_only || n.unread)
            .filter(|n| {
                let hay = format!("{} {} {}", n.sender, n.summary, n.body).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .map(|n| LauncherItem {
                kind: ItemKind::Notice,
                key: String::new(),
                verb: String::new(),
                name: if n.summary.is_empty() {
                    n.sender.clone()
                } else {
                    n.summary.clone()
                },
                body: n.body.clone(),
                detail: format!("{} · {}", n.sender, n.ago),
                badge: if n.unread { "Unread".into() } else { String::new() },
                icon: if n.unread { "mark_email_unread" } else { "drafts" }.into(),
                app_icon: String::new(),
                emoji: String::new(),
                swatch: None,
                color_clip: None,
                clip_id: String::new(),
                clip_format: String::new(),
                is_code: false,
                active: n.unread,
                confirm: false,
                prefix: String::new(),
                action: ItemAction::NoticeOp {
                    notice: n.clone(),
                    op: NoticeOp::Open,
                },
            })
            .collect()
    }

    pub(super) fn build_directory_items(&self, q: &str) -> Vec<LauncherItem> {
        let pq = PreparedQuery::new(q);
        if self.locked_section == "tmux" {
            let mut scored: Vec<(f64, LauncherItem)> = self
                .tmux_entries
                .iter()
                .filter_map(|e| {
                    let s = pq.score_raw(&[&e.name, &e.detail, &e.path])?;
                    Some((s, tmux_to_item(e)))
                })
                .collect();
            if !q.is_empty() {
                scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
            }
            return scored.into_iter().take(28).map(|(_, i)| i).collect();
        }
        if self.locked_section == "rex" {
            if self.locked_action == "new" {
                let fallback;
                let hosts = if self.rex_hosts.is_empty() {
                    fallback = vec![crate::sources::RexHost {
                        label: "local".into(),
                        endpoint: None,
                        reachable: None,
                        is_local: true,
                    }];
                    fallback.as_slice()
                } else {
                    self.rex_hosts.as_slice()
                };
                let mut scored: Vec<(f64, LauncherItem)> = hosts
                    .iter()
                    .filter_map(|h| {
                        let ep = h.endpoint.as_deref().unwrap_or("this machine");
                        let s = pq.score_raw(&[&h.label, ep])?;
                        Some((s, rex_host_to_item(h, &self.rex_new_name)))
                    })
                    .collect();
                if !q.is_empty() {
                    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
                }
                return scored.into_iter().take(28).map(|(_, i)| i).collect();
            }
            let mut out = vec![rex_new_item(self.arg())];
            let mut scored: Vec<(f64, LauncherItem)> = self
                .rex_entries
                .iter()
                .filter_map(|e| {
                    let ep = e.endpoint.as_deref().unwrap_or("");
                    let s = pq.score_raw(&[&e.label, &e.host_label, ep, &e.session_id])?;
                    Some((s, rex_to_item(e)))
                })
                .collect();
            if !q.is_empty() {
                scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
            }
            out.extend(scored.into_iter().take(27).map(|(_, i)| i));
            return out;
        }
        let mut scored: Vec<(f64, LauncherItem)> = self
            .ssh_entries
            .iter()
            .filter_map(|e| {
                let s = pq.score_raw(&[&e.name, &e.detail, &e.copy_value])?;
                Some((s, ssh_to_item(e)))
            })
            .collect();
        if !q.is_empty() {
            scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
        }
        scored.into_iter().take(28).map(|(_, i)| i).collect()
    }
}

pub(crate) fn parse_clip_image(preview: &str) -> Option<(String, String, &str)> {
    let inner = preview.trim().strip_prefix("[[ binary data ")?.strip_suffix(" ]]")?;
    let (meta, dims) = inner.trim_end().rsplit_once(char::is_whitespace)?;
    let (size, fmt) = meta.trim_end().rsplit_once(char::is_whitespace)?;
    let fmt = fmt.to_ascii_lowercase();
    let (w, h) = dims.split_once('x')?;
    if matches!(fmt.as_str(), "png" | "jpg" | "jpeg" | "webp")
        && w.parse::<u32>().ok()? > 0 && h.parse::<u32>().ok()? > 0
    {
        Some((fmt, format!("{w}×{h}"), size.trim()))
    } else {
        None
    }
}

fn parse_link_host(preview: &str) -> Option<String> {
    let rest = preview
        .strip_prefix("https://")
        .or_else(|| preview.strip_prefix("http://"))?;
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .filter(|h| !h.is_empty() && !h.contains(' '))?;
    Some(host.to_string())
}

fn parse_hex_color(preview: &str) -> Option<Rgba> {
    let s = preview.trim();
    if !s.starts_with('#') {
        return None;
    }
    let hex = &s[1..];
    if (hex.len() == 3 || hex.len() == 6) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(Rgba::from_hex(s))
    } else {
        None
    }
}

fn looks_like_code(preview: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "const ",
        "let ",
        "var ",
        "function ",
        "def ",
        "class ",
        "import ",
        "fn ",
        "#include ",
        "#!",
    ];
    PREFIXES.iter().any(|p| preview.starts_with(p))
        || preview.contains("=>")
        || preview.ends_with('{')
        || preview.ends_with('}')
        || preview.ends_with(';')
}

// Keep app selection in desktop MIME settings; archives stay in the file manager.
fn has_viewer(ext: &str) -> bool {
    matches!(ext,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "tif" | "tiff" | "avif" | "heic"
        | "mp4" | "mkv" | "webm" | "mov" | "avi" | "mpeg" | "mpg" | "ogv" | "m4v"
        | "mp3" | "flac" | "ogg" | "oga" | "opus" | "wav" | "m4a" | "aac"
        | "pdf" | "epub" | "djvu" | "djv"
    )
}
