use super::items::{ssh_to_item, tmux_to_item};
use super::{ItemAction, ItemKind, LauncherItem, LauncherState, Mode};
use crate::fuzzy::fuzzy_score;
use crate::niri::{NiriState, in_focus};
use std::collections::HashSet;

impl LauncherState {
    pub(super) fn build_windows_items(
        &self,
        q: &str,
        niri: &NiriState,
        skip_focused: bool,
    ) -> (Vec<LauncherItem>, HashSet<String>) {
        let mut running_apps = HashSet::new();
        let mut rows: Vec<(f64, u64, LauncherItem)> = Vec::new();
        for win in niri.windows.values() {
            let app_id = win.app_id.as_deref().unwrap_or("");
            let app = self.apps.lookup_by_app_id(app_id);
            if let Some(ref a) = app {
                running_apps.insert(a.id.clone());
            }
            if skip_focused && Some(win.id) == niri.focused_window_id {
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
            let Some(score) = fuzzy_score(q, &[&name, &title, app_id, &desk]).or(alias.then_some(0.)) else {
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
        rows.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        (rows.into_iter().map(|(_, _, i)| i).collect(), running_apps)
    }

    pub(super) fn build_search_items(&self, q: &str, niri: &NiriState) -> Vec<LauncherItem> {
        let (mut windows, running_apps) = self.build_windows_items(q, niri, q.is_empty());
        let prefs = &self.prefs;
        let alias = prefs.alias(q).filter(|_| !q.is_empty());
        let boosts = prefs.boosts(q, crate::preferences::now(), self.apps.snapshot_usage());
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
                if !self.qs.privacy && !item.confirm && let Some(boost) = boosts.get(&item.key) {
                    results.push((-*boost, item));
                }
            } else if alias == Some(&item.key) {
                results.push((-100., item));
            } else if let Some(score) = score {
                let boost = boosts.get(&item.key).copied().unwrap_or_default();
                results.push((score - boost, item));
            }
        };
        windows.retain(|w| !prefs.hidden.contains(&w.key));
        for app in self.apps.snapshot_apps() {
            let key = format!("app:{}", app.id);
            let pinned = prefs.favorites.contains(&key);
            if prefs.hidden.contains(&key) {
                continue;
            }
            if running_apps.contains(&app.id) {
                if q.is_empty() && !pinned {
                    continue;
                }
                if let Some(i) = windows.iter().position(|w| w.key == key) {
                    if q.is_empty() {
                        add(windows.remove(i), None);
                    }
                    continue;
                }
            }
            let detail = if !app.generic_name.is_empty()
                && !app.generic_name.eq_ignore_ascii_case(&app.name)
            {
                app.generic_name.clone()
            } else {
                String::new()
            };
            if q.is_empty() && !pinned && !boosts.contains_key(&key) {
                continue;
            }
            let score = fuzzy_score(q, &[&app.name, &detail, &app.id, &app.keywords]);
            if score.is_none() && alias != Some(&key) {
                continue;
            }
            add(
                LauncherItem {
                    kind: ItemKind::App,
                    key,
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
                    action: ItemAction::LaunchApp(app),
                },
                score.map(|s| s + 2.),
            );
        }
        if !q.is_empty() {
            for w in windows.drain(..) {
                let score = fuzzy_score(q, &[&w.name, &w.detail]).unwrap_or(0.);
                add(w, Some(score));
            }
        }
        for e in &self.tmux_entries {
            let score = if q.len() >= 2 {
                fuzzy_score(q, &[&e.name, e.name.trim_start_matches('.')])
            } else {
                None
            };
            add(tmux_to_item(e), score.map(|s| s + 3.));
        }
        if !self.qs.privacy && prefs.needs_ssh() {
            for e in &self.ssh_entries {
                let item = ssh_to_item(e);
                if prefs.favorites.contains(&item.key) || alias == Some(&item.key) {
                    let score = if q.is_empty() {
                        None
                    } else {
                        fuzzy_score(q, &[&item.name])
                    };
                    add(item, score.map(|s| s + 3.));
                }
            }
        }
        if !q.is_empty() || !prefs.favorites.is_empty() || !boosts.is_empty() {
            for (item, words) in self.build_all_actions() {
                let score = if q.is_empty() {
                    None
                } else {
                    item.command_score(q, &words)
                };
                add(item, score.map(|s| s + 5.));
            }
        }
        results.sort_by(|a, b| a.0.total_cmp(&b.0));
        if q.is_empty() {
            favorites.sort_by_key(|(index, _)| *index);
            let mut out: Vec<_> = favorites.into_iter().map(|(_, item)| item).collect();
            let suggestions = 8usize
                .saturating_sub(out.len() + windows.len().min(3))
                .max(3);
            out.extend(windows.into_iter().take(3));
            out.extend(results.into_iter().take(suggestions).map(|(_, item)| item));
            return out;
        }
        let mut top: Vec<_> = results.into_iter().take(32).map(|(_, item)| item).collect();
        let exact_alias = top.first().is_some_and(|item| alias == Some(&item.key));

        if !exact_alias && let Some(dyn_item) = self.dynamic_level_item(q).or_else(|| self.web_shortcut()) {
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

        top
    }
}
