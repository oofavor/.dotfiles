use super::items::{rex_to_item, ssh_to_item, tmux_to_item};
use super::{ItemAction, ItemKind, LauncherItem, LauncherState, Mode};
use crate::fuzzy::PreparedQuery;
use crate::niri::{NiriState, in_focus};
use std::collections::HashSet;

impl LauncherState {
    pub(super) fn build_windows_items(
        &self,
        q: &str,
        niri: &NiriState,
        skip_focused: bool,
    ) -> (Vec<(f64, LauncherItem)>, HashSet<String>) {
        let pq = PreparedQuery::new(q);
        let mut running_apps = HashSet::new();
        let mut rows: Vec<(f64, u64, LauncherItem)> = Vec::new();
        let focused = if self.mode() == Mode::Search {
            self.home_focus.or(niri.focused_window_id)
        } else {
            niri.focused_window_id
        };
        for win in niri.windows.values() {
            if win.pid == Some(std::process::id() as i32) { continue; }
            let app_id = win.app_id.as_deref().unwrap_or("");
            let app = self.apps.lookup_by_app_id(app_id);
            if let Some(ref a) = app {
                running_apps.insert(a.id.clone());
            }
            if skip_focused && Some(win.id) == focused {
                continue;
            }
            let app_name = app.as_ref().map(|a| a.name.as_str()).unwrap_or(app_id);
            let title_raw = if self.qs.privacy {
                ""
            } else {
                win.title.as_deref().unwrap_or("")
            };
            let (name, title) = in_focus(app_name, title_raw);
            let desk = niri.slot_label_for_workspace(win.workspace_id);
            let key = app.as_ref().map(|a| format!("app:{}", a.id)).unwrap_or_default();
            let alias = self.mode() == Mode::Search && !q.is_empty() && self.prefs.alias(q) == Some(&key);
            let Some(score) = pq.score_raw(&[&name, &title, app_id, &desk]).or(alias.then_some(0.)) else {
                continue;
            };
            let badge = if desk.is_empty() { "Open".into() } else { desk.clone() };
            let detail = match (title.is_empty(), desk.is_empty()) {
                (false, false) => format!("{title} · {desk}"),
                (false, true) => title,
                (true, false) => desk,
                (true, true) => String::new(),
            };
            let recent = niri.focus_order.get(&win.id).copied().unwrap_or(0);
            rows.push((
                score,
                recent,
                LauncherItem {
                    kind: ItemKind::Window,
                    key,
                    verb: String::new(),
                    name,
                    body: String::new(),
                    detail,
                    badge,
                    icon: "web_asset".into(),
                    app_icon: app.as_ref().map(|a| a.icon_name.clone()).unwrap_or_default(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: true,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::FocusWindow {
                        win_id: win.id,
                        app,
                    },
                },
            ));
        }
        // Tied windows must not change order when privacy reveals their titles.
        let window_id = |row: &LauncherItem| match &row.action {
            ItemAction::FocusWindow { win_id, .. } => *win_id,
            _ => 0,
        };
        rows.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1))
            .then_with(|| window_id(&a.2).cmp(&window_id(&b.2))));
        (rows.into_iter().map(|(s, _, i)| (s, i)).collect(), running_apps)
    }

    pub(super) fn build_search_items(&self, q: &str, niri: &NiriState) -> Vec<LauncherItem> {
        let pq = PreparedQuery::new(q);
        let (mut windows, running_apps) = self.build_windows_items(q, niri, q.is_empty());
        let prefs = &self.prefs;
        let alias = prefs.alias(q).filter(|_| !q.is_empty());
        let ranking = (!self.qs.privacy).then_some(&self.ranking);
        let boost_for = |key: &str| ranking.and_then(|scores| scores.score(key, q));
        let mut results = Vec::new();
        let mut favorites = Vec::new();
        let mut add = |item: LauncherItem, score: Option<f64>| {
            if prefs.hidden.contains(&item.key) {
                return;
            }
            let pin = prefs.favorites.iter().position(|id| id == &item.key);
            if q.is_empty()
                && let Some(index) = pin
            {
                favorites.push((index, item));
                return;
            }
            if q.is_empty() {
                if !item.confirm && let Some(boost) = boost_for(&item.key) {
                    results.push((-boost, item));
                }
            } else if alias == Some(&item.key) {
                results.push((-100., item));
            } else if let Some(score) = score {
                let boost = boost_for(&item.key).unwrap_or_default();
                results.push((score - boost, item));
            }
        };
        windows.retain(|(_, w)| !prefs.hidden.contains(&w.key));
        let apps = self.apps.snapshot_apps();
        let mut key_buf = String::with_capacity(64);
        for app in apps.iter() {
            key_buf.clear();
            key_buf.push_str("app:");
            key_buf.push_str(&app.id);
            if prefs.hidden.contains(&key_buf) {
                continue;
            }
            let pinned = prefs.favorites.contains(&key_buf);
            if running_apps.contains(&app.id) {
                if q.is_empty() && !pinned {
                    continue;
                }
                if let Some(i) = windows.iter().position(|(_, w)| w.key == key_buf) {
                    if q.is_empty() {
                        add(windows.remove(i).1, None);
                    }
                    continue;
                }
            }
            if q.is_empty() && !pinned && boost_for(&key_buf).is_none() {
                continue;
            }
            let generic_lower = if !app.generic_lower.is_empty() && app.generic_lower != app.name_lower {
                app.generic_lower.as_str()
            } else {
                ""
            };
            let score = pq.score_lower(&[
                &app.name_lower,
                generic_lower,
                &app.id_lower,
                &app.keywords_lower,
            ]);
            if score.is_none() && alias != Some(&key_buf) {
                continue;
            }
            let detail = if !generic_lower.is_empty() {
                app.generic_name.clone()
            } else {
                String::new()
            };
            add(
                LauncherItem {
                    kind: ItemKind::App,
                    key: key_buf.clone(),
                    verb: String::new(),
                    name: app.name.clone(),
                    body: String::new(),
                    detail,
                    badge: String::new(),
                    icon: "apps".into(),
                    app_icon: app.icon_name.clone(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: false,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::LaunchApp(app.clone()),
                },
                score.map(|s| s + 2.),
            );
        }
        if !q.is_empty() {
            for (score, w) in windows.drain(..) {
                add(w, Some(score));
            }
        }
        let project_alias = alias.and_then(|id| id.strip_prefix("project:"));
        for e in &self.tmux_entries {
            let score = if q.len() >= 2 {
                pq.score_raw(&[&e.name, e.name.trim_start_matches('.')])
            } else {
                None
            };
            if score.is_some() || q.is_empty() || project_alias == Some(e.session_name.as_str()) {
                add(tmux_to_item(e), score.map(|s| s + 3.));
            }
        }
        for e in &self.rex_entries {
            if !e.is_local && self.qs.privacy {
                continue;
            }
            let item = rex_to_item(e);
            let score = if q.len() >= 2 {
                pq.score_raw(&[&e.label, &e.host_label])
            } else {
                None
            };
            if score.is_some() || q.is_empty() || alias == Some(&item.key) {
                add(item, score.map(|s| s + 3.));
            }
        }
        if !self.qs.privacy && prefs.needs_ssh() {
            for e in &self.ssh_entries {
                let item = ssh_to_item(e);
                if prefs.favorites.contains(&item.key) || alias == Some(&item.key) {
                    let score = if q.is_empty() {
                        None
                    } else {
                        pq.score_raw(&[&item.name])
                    };
                    add(item, score.map(|s| s + 3.));
                }
            }
        }
        if !q.is_empty() || !prefs.favorites.is_empty() || ranking.is_some_and(|r| !r.is_empty()) {
            for (item, score) in self.root_commands(q) {
                add(item, Some(score + 5.));
            }
        }
        for (link, score) in self.quicklinks(q) { add(link, Some(score)); }
        if !q.is_empty() && !self.qs.privacy {
            for name in prefs.snippets.keys() {
                if let Some(score) = pq.score_raw(&[name, "snippet"]) {
                    add(super::items::cmd_item("Copy", name, "Snippet", "", "content_copy", false,
                        ItemAction::Snippet(name.clone())), Some(score + 3.));
                }
            }
        }
        results.sort_by(|a, b| a.0.total_cmp(&b.0));
        if q.is_empty() {
            favorites.sort_by_key(|(index, _)| *index);
            let mut out: Vec<_> = favorites.into_iter().map(|(_, item)| item).collect();
            // Keep the command browser in a fixed order. Only Home promotes
            // learned destinations, and favorites were already taken above.
            let (frequent, suggestions): (Vec<_>, Vec<_>) = results.into_iter()
                .partition(|(_, item)| item.destination().is_some());
            out.extend(frequent.into_iter().take(3).map(|(_, item)| item));
            out.extend(windows.into_iter().map(|(_, w)| w));
            out.extend(suggestions.into_iter().map(|(_, item)| item));
            return out;
        }
        let mut top: Vec<_> = results.into_iter().map(|(_, item)| item).collect();
        let exact_alias = top.first().is_some_and(|item| alias == Some(&item.key));

        if !exact_alias && let Some(dyn_item) = desk_command(self.arg()).or_else(|| self.dynamic_level_item(q)) {
            top.insert(0, dyn_item);
        }

        if self.looks_like_math() && !exact_alias {
            if self.calc_ready() {
                top.insert(
                    0,
                    LauncherItem {
                        kind: ItemKind::Sum,
                        key: String::new(),
                        verb: "Copy".into(),
                        name: self.calc_result.clone(),
                        body: String::new(),
                        detail: self.arg().to_string(),
                        badge: "Calc".into(),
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
                    },
                );
            } else if top.is_empty() && self.calc_for != self.arg() {
                top.push(LauncherItem {
                    kind: ItemKind::Hint,
                    key: String::new(),
                    verb: String::new(),
                    name: "Calculating…".into(),
                    body: String::new(),
                    detail: self.arg().to_string(),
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
                });
            }
        }

        if self.file_worker && self.prefs.global_files && !self.qs.privacy && !self.file_entries.is_empty() {
            top.extend(self.build_file_items(q));
            if self.file_entries.len() > 3 {
                let mut more = super::items::cmd_item("Show", "more files", "?", self.arg(), "folder", false,
                    ItemAction::EnterPrefix(format!("?{}", self.arg())));
                more.key = "files:more".into();
                top.push(more);
            }
        }
        // A temporary Web-only row would take focus and carry it below late files.
        // An empty cached reply is still provisional while the index refreshes.
        if top.is_empty() && self.loading_files {
            return top;
        }
        if let Some(engine) = self.prefs.web_engines.first() {
            top.push(super::items::cmd_item(
                "Search", "the web", &engine.name, self.arg(), "open_in_browser", false,
                ItemAction::WebSearch(self.arg().to_owned()),
            ));
        }
        top
    }
}

// Free-form commands deliberately have no preference key: never learn their text.
fn desk_command(query: &str) -> Option<LauncherItem> {
    use super::items::cmd_item;
    let mut parts = query.split_whitespace();
    let command = parts.next()?;
    let arg = parts.next().unwrap_or("");
    let hint =
        |example: &str| cmd_item("", example, "Example", "", "help", false, ItemAction::None);
    if command == "session" {
        let save = arg == "save";
        let name = if save {
            parts.next().unwrap_or("")
        } else {
            arg
        };
        if name.is_empty()
            || name == "save"
            || name.len() > 40
            || parts.next().is_some()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Some(hint(if name.is_empty() { "Add a session name, e.g. session save work" }
                else if name.len() > 40 { "Use a session name of at most 40 characters" }
                else if name == "save" { "Choose a name other than save" }
                else { "Use one name with letters, digits, - or _" }));
        }
        let op = if save { "save" } else { "restore" };
        return Some(cmd_item(
            if save { "Save" } else { "Restore" },
            name,
            "Session",
            if save {
                "Replace this preset if it exists"
            } else {
                "Open missing apps and restore workspaces"
            },
            "web_asset",
            save,
            ItemAction::ExecDetached(vec!["dasi-session".into(), op.into(), name.into()]),
        ));
    }
    let label = parts.collect::<Vec<_>>().join(" ");
    let call = |func, args| ItemAction::QsCall {
        target: "timers",
        func,
        args,
    };
    match command {
        "timer" if arg == "cancel" && label.is_empty() => Some(cmd_item(
            "Cancel",
            "next timer or reminder",
            "",
            "",
            "timer",
            true,
            call("cancel", vec![]),
        )),
        "timer" => {
            let seconds =
                [('s', 1), ('m', 60), ('h', 3600)]
                    .into_iter()
                    .find_map(|(unit, scale)| {
                        arg.strip_suffix(unit)?
                            .parse::<u32>()
                            .ok()?
                            .checked_mul(scale)
                    });
            let Some(secs @ 1..=86400) = seconds else {
                return Some(hint(if arg.is_empty() { "Add a duration, e.g. timer 15m" }
                    else if seconds.is_some() { "Choose a duration between 1s and 24h" }
                    else { "Use a whole number and s, m or h, e.g. timer 15m" }));
            };
            Some(cmd_item(
                "Start",
                &format!("{arg} timer"),
                "",
                &label,
                "timer",
                false,
                call("start", vec![secs.to_string(), label.clone()]),
            ))
        }
        "remind" => {
            let time = arg.split_once(':').and_then(|(h, m)| {
                if m.len() != 2 || h.len() > 2 {
                    return None;
                }
                Some((h.parse::<u8>().ok()?, m.parse::<u8>().ok()?))
            });
            let Some((h @ 0..=23, m @ 0..=59)) = time else {
                return Some(hint(if time.is_some() { "Choose a time from 00:00 to 23:59" }
                    else { "Enter a time as HH:MM, e.g. remind 17:00 meeting" }));
            };
            if label.is_empty() {
                return Some(hint("Add a reminder after the time, e.g. remind 17:00 meeting"));
            }
            Some(cmd_item(
                "Remind at",
                arg,
                "",
                &label,
                "timer",
                false,
                call("remind", vec![h.to_string(), m.to_string(), label.clone()]),
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod desk_tests {
    use super::*;

    #[test]
    fn home_keeps_the_opening_window_excluded_when_focus_moves_to_the_layer() {
        let mut s = LauncherState::fixture();
        s.open = true;
        s.home_focus = Some(2);
        let mut niri = NiriState::default();
        for id in [3, 2, 1, 4] {
            niri.windows.insert(id, crate::niri::NiriWindow {
                id, app_id: Some("demo".into()), title: Some(format!("Window {id}")),
                pid: (id == 4).then_some(std::process::id() as i32),
                workspace_id: None, is_focused: id == 2, focus_timestamp: None,
            });
        }
        for focus in [Some(2), None, Some(2)] {
            niri.focused_window_id = focus;
            let rows = s.build_windows_items("", &niri, true).0;
            let ids: Vec<_> = rows.into_iter().filter_map(|(_, row)| match row.action {
                ItemAction::FocusWindow { win_id, .. } => Some(win_id),
                _ => None,
            }).collect();
            assert_eq!(ids, [1, 3]);
        }
        assert_eq!(s.build_windows_items("demo", &niri, false).0.len(), 3);
    }

    #[test]
    fn commands_are_explicit_and_untracked() {
        for query in [
            "timer 15m",
            "remind 9:05 tea",
            "session save work",
            "session work",
        ] {
            let row = desk_command(query).unwrap();
            assert!(row.key.is_empty());
            assert!(!matches!(row.action, ItemAction::None));
        }
        for query in [
            "timer 0s",
            "timer 999999999h",
            "remind 24:00 tea",
            "session ../login",
        ] {
            assert!(matches!(
                desk_command(query).unwrap().action,
                ItemAction::None
            ));
        }
        assert!(desk_command("focus timer").is_none());
    }
}
