//! Contextual actions are a separate search, never part of the launcher's input.
use crate::fuzzy::fuzzy_score;
use crate::levels::LevelKind;
use crate::state::{ItemAction, ItemKind, LauncherState, NoticeOp};

#[derive(Clone)]
enum Operation {
    Primary,
    Pin,
    MovePin(isize),
    Hide,
    Restore(String),
    Recall(String),
    Reset,
    EditAlias,
    SaveAlias,
    Navigate(&'static str),
    Alternate,
    Copy(String),
    Spawn(Vec<String>),
    WebSearch(usize),
    Notice(NoticeOp),
    Fullscreen(u64),
    Close(u64),
    SetLevel(LevelKind, u8),
    RexKill {
        session_id: String,
        host_label: String,
        is_local: bool,
    },
}

pub struct Choice {
    pub label: String,
    pub icon: &'static str,
    pub shortcut: &'static str,
    pub danger: bool,
    op: Operation,
}

impl Choice {
    fn new(label: impl Into<String>, icon: &'static str, op: Operation) -> Self {
        Self {
            label: label.into(),
            icon,
            shortcut: "",
            danger: false,
            op,
        }
    }

    fn shortcut(mut self, key: &'static str) -> Self {
        self.shortcut = key;
        self
    }

    fn destructive(mut self) -> Self {
        self.danger = true;
        self
    }

    fn copy(label: &str, value: &str) -> Self {
        Self::new(label, "content_copy", Operation::Copy(value.into()))
    }

    pub fn group(&self) -> &'static str {
        match self.op {
            Operation::Primary => "Primary",
            Operation::Copy(_) => "Copy",
            Operation::Pin | Operation::MovePin(_) | Operation::Hide | Operation::EditAlias => "Personalize",
            _ if self.danger || matches!(self.op, Operation::Reset | Operation::Close(_)) => "Manage",
            _ => "Primary",
        }
    }
}

pub struct ActionPanel {
    pub title: String,
    pub query: String,
    pub selected: usize,
    pub first_visible: usize,
    pub confirming: bool,
    pub standalone: bool,
    choices: Vec<Choice>,
    matches: Vec<usize>,
    parent: Option<Box<ActionPanel>>,
}

impl ActionPanel {
    fn new(title: String, choices: Vec<Choice>) -> Self {
        let matches = (0..choices.len()).collect();
        Self {
            title,
            choices,
            matches,
            query: String::new(),
            selected: 0,
            first_visible: 0,
            confirming: false,
            standalone: false,
            parent: None,
        }
    }

    pub fn unavailable() -> Self {
        Self::new("Actions".into(), Vec::new())
    }

    pub fn empty_message(&self) -> &'static str {
        if self.standalone && self.choices.is_empty() {
            "Nothing here yet"
        } else if !self.choices.is_empty() {
            "No matches. Try fewer letters."
        } else {
            "Unavailable. Ctrl+H to go back."
        }
    }

    pub fn has_parent(&self) -> bool {
        self.parent.is_some()
    }

    pub fn len(&self) -> usize {
        self.matches.len()
    }

    pub fn choice(&self, index: usize) -> Option<&Choice> {
        self.matches.get(index).map(|&i| &self.choices[i])
    }

    pub fn editing_alias(&self) -> bool {
        matches!(
            self.choices.first().map(|c| &c.op),
            Some(Operation::SaveAlias)
        )
    }

    pub fn edit(&mut self, text: &str) {
        self.query.push_str(text);
        if self.editing_alias() {
            self.choices[0].label = if self.query.is_empty() {
                "Remove alias"
            } else {
                "Save alias"
            }
            .into();
            return;
        }
        let query = self.query.to_lowercase();
        let mut ranked: Vec<_> = self
            .choices
            .iter()
            .enumerate()
            .filter_map(|(i, choice)| fuzzy_score(&query, &[&choice.label]).map(|s| (s, i)))
            .collect();
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.matches = ranked.into_iter().map(|(_, i)| i).collect();
        self.selected = 0;
        self.confirming = false;
    }

    // Keep rows stationary when the pointer or keyboard moves within the viewport.
    pub fn viewport_start(&self, capacity: usize) -> usize {
        let capacity = capacity.max(1);
        self.first_visible
            .min(self.len().saturating_sub(capacity))
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(capacity))
    }

    pub fn select(&mut self, index: usize) {
        if index < self.len() && index != self.selected {
            self.selected = index;
            self.confirming = false;
        }
    }

    pub fn step(&mut self, delta: isize) {
        if self.len() > 0 {
            self.select((self.selected as isize + delta).rem_euclid(self.len() as isize) as usize);
        }
    }
}

fn app_actions(rows: &mut Vec<Choice>, app: &crate::apps::DesktopApp, terminal: &str) {
    for action in app.actions.iter() {
        let mut cmd = Vec::new();
        if app.terminal {
            cmd.extend([terminal.to_string(), "-e".into()]);
        }
        cmd.extend(action.command.iter().cloned());
        rows.push(Choice::new(
            action.name.as_str(),
            "open_in_new",
            Operation::Spawn(cmd),
        ));
    }
}

impl LauncherState {
    pub fn open_search_list(&mut self, history: bool) {
        if self.qs.privacy
            || self.panel.is_some()
            || !self.armed.is_empty()
            || self.pending_network.is_some()
        {
            return;
        }
        let (title, rows) = if history {
            let rows = self
                .prefs
                .history()
                .into_iter()
                .map(|q| Choice::new(q.clone(), "history", Operation::Recall(q)))
                .collect();
            ("Recent searches", rows)
        } else {
            let mut ids: Vec<_> = self.prefs.hidden.iter().cloned().collect();
            ids.sort();
            let rows = ids
                .into_iter()
                .map(|id| Choice::new(id.clone(), "visibility", Operation::Restore(id)))
                .collect();
            ("Restore hidden result", rows)
        };
        let mut panel = ActionPanel::new(title.into(), rows);
        panel.standalone = true;
        self.panel = Some(panel);
    }

    pub fn has_actions(&self) -> bool {
        !self.show_help
            && self.pending_network.is_none()
            && self.action_notice.is_none()
            && self.armed.is_empty()
            && self.items.get(self.selected).is_some_and(|item| {
                !matches!(&item.action, ItemAction::None)
                    && !(self.qs.privacy && matches!(item.kind, ItemKind::Clip | ItemKind::Notice))
            })
    }

    pub fn toggle_panel(&mut self) {
        if self.panel.take().is_some() || !self.has_actions() {
            return;
        }
        let item = &self.items[self.selected];
        if matches!(item.action, ItemAction::WebSearch(_)) {
            let rows = self.prefs.web_engines.iter().enumerate().map(|(index, engine)| {
                Choice::new(&engine.name, "open_in_browser", Operation::WebSearch(index))
            }).collect();
            self.panel = Some(ActionPanel::new("Search with".into(), rows));
            return;
        }
        let primary_icon = match &item.action {
            ItemAction::Snippet(_) | ItemAction::CopyValue(_) | ItemAction::ClipEntry { .. } => "content_copy",
            ItemAction::RunShell(_) => "play_arrow",
            ItemAction::AppendNote(_) => "edit_note",
            ItemAction::System { .. } | ItemAction::QsCall { .. } => "bolt",
            _ => "open_in_new",
        };
        let mut primary = Choice::new(
            self.primary_action_label(),
            primary_icon,
            Operation::Primary,
        );
        primary.danger = item.confirm;
        let mut rows = vec![primary];
        let alternate = |label: &str, icon: &'static str| {
            Choice::new(label, icon, Operation::Alternate)
        };
        match &item.action {
            ItemAction::LaunchApp(app) => {
                app_actions(&mut rows, app, &self.cfg.terminal_bin);
                if let Some(bin) = app.command.first() {
                    rows.push(Choice::copy("Copy executable", bin));
                }
                rows.push(Choice::copy("Copy desktop ID", &app.id));
            }
            ItemAction::FocusWindow { win_id, app } => {
                if let Some(app) = app {
                    app_actions(&mut rows, app, &self.cfg.terminal_bin);
                    if !app.actions.iter().any(|action| action.id == "new-window") {
                        rows.push(alternate("Launch application again", "open_in_new"));
                    }
                }
                rows.push(Choice::new(
                    "Toggle fullscreen",
                    "fullscreen",
                    Operation::Fullscreen(*win_id),
                ));
                if !self.qs.privacy
                    && let Some(title) = self
                        .niri
                        .snapshot()
                        .windows
                        .get(win_id)
                        .and_then(|w| w.title.clone())
                {
                    rows.push(Choice::copy("Copy window title", &title));
                }
                rows.push(
                    Choice::new("Close window", "close", Operation::Close(*win_id)).destructive(),
                );
            }
            ItemAction::OpenProject(entry) => {
                rows.push(alternate("Open on this workspace", "open_in_new"));
                if !entry.path.is_empty() {
                    rows.push(Choice::new(
                        "Manage Git worktrees",
                        "account_tree",
                        Operation::Spawn(vec![
                            self.cfg.terminal_bin.clone(),
                            "-e".into(),
                            "worktrees".into(),
                            entry.path.clone(),
                        ]),
                    ));
                    rows.push(Choice::new(
                        "Open in file manager",
                        "folder_open",
                        Operation::Spawn(vec!["xdg-open".into(), entry.path.clone()]),
                    ));
                    rows.push(Choice::new(
                        "Open terminal here",
                        "terminal",
                        Operation::Spawn(vec![
                            self.cfg.terminal_bin.clone(),
                            format!("--working-directory={}", entry.path),
                        ]),
                    ));
                    rows.push(Choice::copy("Copy path", &entry.path));
                }
                if entry.is_session {
                    rows.push(Choice::copy("Copy session name", &entry.name));
                }
            }
            ItemAction::RexSession(entry) => {
                rows.push(alternate("Open on this workspace", "open_in_new"));
                if !entry.is_local {
                    rows.push(Choice::new(
                        "SSH in Ghostty",
                        "terminal",
                        Operation::Spawn(vec![
                            self.cfg.terminal_bin.clone(),
                            "-e".into(),
                            "ssh".into(),
                            entry.host_label.clone(),
                        ]),
                    ));
                }
                rows.push(Choice::copy("Copy session name", &entry.label));
                rows.push(Choice::copy("Copy session ID", &entry.session_id));
                if let Some(ref ep) = entry.endpoint {
                    rows.push(Choice::copy("Copy endpoint", ep));
                }
                rows.push(
                    Choice::new(
                        "Kill session",
                        "delete",
                        Operation::RexKill {
                            session_id: entry.session_id.clone(),
                            host_label: entry.host_label.clone(),
                            is_local: entry.is_local,
                        },
                    )
                    .destructive(),
                );
            }
            ItemAction::RexCreate {
                host_label,
                endpoint,
                ..
            } => {
                rows.push(alternate("Open on this workspace", "open_in_new"));
                if let Some(ep) = endpoint {
                    rows.push(Choice::copy("Copy endpoint", ep));
                }
                rows.push(Choice::copy("Copy host", host_label));
            }
            ItemAction::SshConnect { host, copy_value } => {
                rows.push(alternate("Copy address", "content_copy"));
                if host != copy_value {
                    rows.push(Choice::copy("Copy host", host));
                }
            }
            ItemAction::CopyValue(value) if item.kind == ItemKind::Sum => {
                rows.push(Choice::copy("Copy expression", self.arg()));
                rows.push(Choice::copy(
                    "Copy equation",
                    &format!("{} = {value}", self.arg()),
                ));
            }
            ItemAction::ClipEntry { .. } => {
                rows.push(alternate("Delete from history", "delete").destructive());
            }
            ItemAction::OpenFile {
                path,
                rel_path,
                is_dir,
                is_text,
                use_viewer,
            } => {
                if *is_dir {
                    rows.push(alternate("Open in terminal", "terminal"));
                } else {
                    if *is_text {
                        rows.push(alternate("Open in Neovim", "edit_note"));
                        let parent = std::path::Path::new(path).parent().and_then(|p| p.to_str()).unwrap_or(path);
                        rows.push(Choice::new(
                            "Open folder in terminal",
                            "terminal",
                            Operation::Spawn(vec![
                                self.cfg.terminal_bin.clone(),
                                format!("--working-directory={parent}"),
                            ]),
                        ));
                    } else {
                        rows.push(alternate("Open folder in terminal", "terminal"));
                        rows.push(Choice::new(
                            "Open in Neovim",
                            "edit_note",
                            Operation::Spawn(vec![
                                self.cfg.terminal_bin.clone(),
                                "-e".into(),
                                self.cfg.editor_bin.clone(),
                                path.clone(),
                            ]),
                        ));
                    }
                    if *use_viewer {
                        rows.push(Choice::new(
                            "Reveal in file manager",
                            "folder_open",
                            Operation::Spawn(Self::reveal_file_command(path)),
                        ));
                    } else {
                        rows.push(Choice::new(
                            "Open with default app",
                            "open_in_new",
                            Operation::Spawn(vec!["xdg-open".into(), path.clone()]),
                        ));
                    }
                }
                rows.push(Choice::copy("Copy path", path).shortcut("Ctrl+Y"));
                if rel_path != path {
                    rows.push(Choice::copy("Copy relative path", rel_path));
                }
            }
            ItemAction::NoticeOp { notice, .. } => {
                for action in &notice.actions {
                    rows.push(Choice::new(
                        action.text.as_str(),
                        "bolt",
                        Operation::Notice(NoticeOp::Invoke(action.id.clone())),
                    ));
                }
                rows.push(
                    Choice::new("Copy text", "content_copy", Operation::Notice(NoticeOp::Copy))
                        .shortcut("Ctrl+Y"),
                );
                rows.push(
                    Choice::new(
                        "Dismiss",
                        "notifications_off",
                        Operation::Notice(NoticeOp::Dismiss),
                    )
                    .shortcut("Del"),
                );
            }
            ItemAction::RunShell(cmd) => {
                rows.push(alternate("Run in background", "play_arrow"));
                rows.push(Choice::copy("Copy command", cmd).shortcut("Ctrl+Y"));
            }
            ItemAction::AppendNote(note) => {
                rows.push(Choice::copy("Copy note", note).shortcut("Ctrl+Y"));
            }
            ItemAction::EnterPrefix(prefix) => {
                // Use the same Control paths as the keyboard, including the password
                // prompt and device discovery lifecycle.
                let go = |label: &str, icon: &'static str, path: &'static str| {
                    Choice::new(label, icon, Operation::Navigate(path))
                };
                match prefix.as_str() {
                    "@wifi " => {
                        rows.push(go("Browse nearby networks", "wifi", "@wifi connect "));
                        if !self.sys.wifi.active.is_empty() && !self.qs.privacy {
                            rows.push(Choice::copy("Copy network name", &self.sys.wifi.active));
                        }
                    }
                    "@bluetooth " => {
                        rows.push(go(
                            "Connect paired device",
                            "bluetooth_connected",
                            "@bluetooth connect ",
                        ));
                        rows.push(go(
                            "Pair new device",
                            "bluetooth_searching",
                            "@bluetooth pair ",
                        ));
                        if self.sys.bluetooth.devices.iter().any(|d| d.connected) {
                            rows.push(go(
                                "Choose device to disconnect",
                                "link_off",
                                "@bluetooth disconnect ",
                            ));
                        }
                    }
                    "@power " => rows.push(go("Choose power profile", "speed", "@power profile ")),
                    "@notifications " => rows.push(go(
                        "Show unread",
                        "mark_email_unread",
                        "@notifications unread",
                    )),
                    "@theme " => {
                        let c = self.theme.accent;
                        rows.push(Choice::copy(
                            "Copy current accent color",
                            &format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b),
                        ));
                    }
                    _ => {}
                }
                rows.push(Choice::copy("Copy search prefix", prefix));
            }
            ItemAction::SetTheme(_) => {
                if let Some(swatch) = item.swatch {
                    let c = swatch.accent;
                    rows.push(Choice::copy(
                        "Copy accent color",
                        &format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b),
                    ));
                }
                rows.push(Choice::copy("Copy theme name", &item.name));
            }
            ItemAction::WifiConnect { name, .. } => {
                rows.push(Choice::copy("Copy network name", name))
            }
            ItemAction::AdjustLevel { kind, value, .. } => {
                let (icon, presets): (&'static str, &[u8]) = match kind {
                    LevelKind::Brightness => ("brightness_6", &[10, 25, 50, 75, 100]),
                    LevelKind::Volume => ("volume_up", &[0, 25, 50, 75, 100]),
                };
                if *kind == LevelKind::Brightness {
                    rows.push(alternate("−5% brightness", "brightness_low"));
                }
                for &pct in presets {
                    rows.push(Choice::new(
                        format!("Set to {pct}%"),
                        icon,
                        Operation::SetLevel(*kind, pct),
                    ));
                }
                rows.push(Choice::copy("Copy level", &format!("{value}%")));
            }
            ItemAction::SetLevel { value, .. } => {
                rows.push(Choice::copy("Copy level", &format!("{value}%")));
            }
            ItemAction::QsCall { .. } | ItemAction::System { .. } if !item.prefix.is_empty() => {
                rows.push(Choice::copy("Copy search prefix", &item.prefix))
            }
            _ => rows.push(Choice::copy("Copy name", &item.name)),
        }
        if item.personal() && !self.qs.privacy {
            let id = &item.key;
            if self.prefs.hidden.contains(id) {
                rows.push(Choice::new(
                    "Restore in search",
                    "visibility",
                    Operation::Restore(id.clone()),
                ));
            } else {
                if let Some(index) = self.prefs.favorites.iter().position(|k| k == id) {
                    rows.push(Choice::new(if self.prefs.configured_pin(id) { "Unpin Home Manager favorite" } else { "Unpin from favorites" }, "star", Operation::Pin));
                    if index > 0 {
                        rows.push(Choice::new(
                            "Move favorite up",
                            "arrow_upward",
                            Operation::MovePin(-1),
                        ));
                    }
                    if index + 1 < self.prefs.favorites.len() {
                        rows.push(Choice::new(
                            "Move favorite down",
                            "arrow_downward",
                            Operation::MovePin(1),
                        ));
                    }
                } else {
                    rows.push(Choice::new("Pin to favorites", "star", Operation::Pin));
                }
                rows.push(Choice::new(
                    "Hide from search",
                    "visibility_off",
                    Operation::Hide,
                ));
            }
            rows.push(Choice::new(
                if self.prefs.managed.values().any(|key| key == id) { "Edit local alias (Nix alias stays)" } else { "Edit search alias" },
                "edit",
                Operation::EditAlias,
            ));
            rows.push(Choice::new("Reset ranking", "restart_alt", Operation::Reset).destructive());
            rows.push(Choice::copy("Copy result ID", id));
        }
        self.hovered_row = None;
        rows.sort_by_key(|c| match c.group() {
            "Primary" => 0, "Copy" => 1, "Personalize" => 2, _ => 3,
        });
        self.panel = Some(ActionPanel::new(item.display_title(), rows));
    }

    pub fn panel_back(&mut self) {
        if let Some(mut panel) = self.panel.take() {
            if panel.confirming {
                panel.confirming = false;
                self.panel = Some(panel);
            } else {
                self.panel = panel.parent.map(|p| *p);
            }
        }
    }

    pub fn undo_hide(&mut self) {
        if self.qs.privacy { return; }
        if let Some(id) = self.undo_hidden.take() && self.prefs.hidden.remove(&id) {
            self.save_preferences();
            self.rebuild_items();
            if let Some(i) = self.items.iter().position(|row| row.key == id) { self.selected = i; }
        }
    }

    pub fn run_panel_action(&mut self) {
        let Some(mut panel) = self.panel.take() else {
            return;
        };
        let Some(choice) = panel.choice(panel.selected) else {
            self.panel = Some(panel);
            return;
        };
        let op = choice.op.clone();
        // Primary actions already use the launcher's confirmation flow.
        if choice.danger && !matches!(&op, Operation::Primary) && !panel.confirming {
            panel.confirming = true;
            self.panel = Some(panel);
            return;
        }
        match op {
            Operation::Recall(query) => {
                self.input = query;
                self.cursor = self.input.len();
                self.on_input_edited();
            }
            Operation::Restore(id) => {
                self.prefs.hidden.remove(&id);
                if self.undo_hidden.as_ref() == Some(&id) { self.undo_hidden = None; }
                self.save_preferences();
                self.rebuild_items();
            }
            Operation::EditAlias => {
                let id = &self.items[self.selected].key;
                let mut next = ActionPanel::new(
                    "Search alias".into(),
                    vec![Choice::new("Save alias", "edit", Operation::SaveAlias)],
                );
                if let Some((alias, _)) = self.prefs.aliases.iter().find(|(_, key)| *key == id) {
                    next.edit(alias);
                }
                next.parent = Some(Box::new(panel));
                self.panel = Some(next);
            }
            Operation::Pin
            | Operation::MovePin(_)
            | Operation::Hide
            | Operation::Reset
            | Operation::SaveAlias => {
                let id = self.items[self.selected].key.clone();
                let pins = &mut self.prefs.favorites;
                let index = pins.iter().position(|v| v == &id);
                match op {
                    Operation::Pin => {
                        if let Some(i) = index {
                            pins.remove(i);
                        } else {
                            pins.push(id.clone());
                        }
                    }
                    Operation::MovePin(delta) => {
                        if let Some(i) = index {
                            let dest = i.saturating_add_signed(delta);
                            if dest < pins.len() {
                                pins.swap(i, dest);
                            }
                        }
                    }
                    Operation::Hide => {
                        self.prefs.hidden.insert(id.clone());
                        self.undo_hidden = Some(id.clone());
                    }
                    Operation::Reset => self.reset_ranking(&id),
                    Operation::SaveAlias => {
                        let alias = panel.query.trim().to_lowercase();
                        if alias.len() > 32
                            || !alias.chars().all(|c| c.is_alphanumeric() || c == '-')
                        {
                            panel.choices[0].label =
                                "Use letters, digits or - (max 32 bytes)".into();
                            self.panel = Some(panel);
                            return;
                        }
                        if let Some(owner) = self.prefs.managed.get(&alias) {
                            panel.choices[0].label = format!("Edit in Home Manager: {owner}");
                            self.panel = Some(panel);
                            return;
                        }
                        if let Some(owner) = self.prefs.aliases.get(&alias).filter(|k| **k != id) {
                            panel.choices[0].label = format!("Already used by {owner}");
                            self.panel = Some(panel);
                            return;
                        }
                        self.prefs.aliases.retain(|_, k| k != &id);
                        if !alias.is_empty() {
                            self.prefs.aliases.insert(alias, id.clone());
                        }
                    }
                    _ => unreachable!(),
                }
                self.save_preferences();
                self.rebuild_items();
                if let Some(i) = self.items.iter().position(|r| r.key == id) {
                    self.selected = i;
                }
            }
            Operation::Primary => self.activate(self.selected, false),
            Operation::Navigate(path) => self.start(path),
            Operation::Alternate => {
                if self.items[self.selected].kind == ItemKind::Clip {
                    // The panel has just confirmed this exact clipboard entry.
                    self.armed = "Delete".into();
                }
                self.activate(self.selected, true);
            }
            Operation::Copy(value) => {
                self.wl_copy(&value);
            }
            Operation::WebSearch(index) => {
                if let ItemAction::WebSearch(term) = self.items[self.selected].action.clone() {
                    self.search_web(index, &term);
                }
            }
            Operation::Spawn(cmd) => {
                self.launch(&cmd);
            }
            Operation::Notice(op) => {
                if let ItemAction::NoticeOp { notice, .. } =
                    self.items[self.selected].action.clone()
                {
                    self.perform_notice(&notice, op);
                }
            }
            Operation::Fullscreen(id) => {
                self.pending_requests.push(crate::state::AsyncRequest::WindowAction(
                    serde_json::json!({"Action":{"FullscreenWindow":{"id":id}}})
                ));
            }
            Operation::Close(id) => {
                self.pending_requests.push(crate::state::AsyncRequest::WindowAction(
                    serde_json::json!({"Action":{"CloseWindow":{"id":id}}})
                ));
            }
            Operation::SetLevel(kind, pct) => {
                self.set_level(kind, pct as i32);
            }
            Operation::RexKill {
                session_id,
                host_label,
                is_local,
            } => {
                use crate::state::effects::Lane;
                if self.effects.busy(Lane::System) {
                    return;
                }
                let ticket = self.effects.begin(Lane::System, "Kill Rex session");
                self.pending_requests.push(crate::state::AsyncRequest::RexKill {
                    ticket,
                    session_id,
                    server: (!is_local).then_some(host_label),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_across_groups_keeps_actions_and_hit_rows_stationary() {
        use crate::controller::resolve_viewport;
        use crate::layout::HitTarget;
        use crate::presentation::LauncherView;
        let mut state = LauncherState::fixture();
        state.open = true;
        state.start("@");
        let mut choices: Vec<_> = (0..8)
            .map(|i| Choice::new(i.to_string(), "", Operation::Primary))
            .collect();
        choices.push(Choice::copy("Copy", "fixture"));
        choices.push(Choice::new("Pin", "", Operation::Pin));
        state.panel = Some(ActionPanel::new("Test".into(), choices));
        let mut baseline = None;
        for _ in 0..11 {
            let (sheet, _) = resolve_viewport(&mut state, 1280, 800, None, None);
            let hits = sheet.hit_map(&LauncherView::new(&state), &Default::default(), &mut crate::traces::Fixed);
            let bounds: Vec<_> = hits.targets.iter().filter_map(|(rect, target)| {
                matches!(target, HitTarget::PanelBody | HitTarget::PanelRow(_)).then_some(*rect)
            }).collect();
            // The footer's Run button and the selected menu row share a target.
            let selected = state.panel.as_ref().unwrap().selected;
            let selected_hits = hits.targets.iter().filter(|(_, target)| {
                matches!(target, HitTarget::PanelRow(index) if *index == selected)
            }).count();
            assert_eq!(selected_hits, 2);
            assert_eq!(bounds.len(), 2 + sheet.panel_capacity());
            assert_eq!(&bounds, baseline.get_or_insert_with(|| bounds.clone()));
            state.panel.as_mut().unwrap().step(1);
        }
    }

    #[test]
    fn hover_keeps_scrolled_rows_in_place() {
        let choices = (0..10)
            .map(|i| Choice::new(i.to_string(), "", Operation::Primary))
            .collect();
        let mut panel = ActionPanel::new("Test".into(), choices);
        panel.select(9);
        panel.first_visible = panel.viewport_start(4);
        assert_eq!(panel.first_visible, 6);
        panel.select(7);
        assert_eq!(panel.viewport_start(4), 6);
        panel.select(5);
        assert_eq!(panel.viewport_start(4), 5);
        panel.edit("2");
        assert_eq!(panel.viewport_start(4), 0);
    }

    #[test]
    fn filter_wrap_and_cancel_confirmation() {
        let mut panel = ActionPanel::new(
            "Example".into(),
            vec![
                Choice::new("Open", "open_in_new", Operation::Primary),
                Choice::new("Close Window", "close", Operation::Close(1)).destructive(),
            ],
        );
        panel.step(-1);
        assert_eq!(panel.selected, 1);
        panel.confirming = true;
        panel.step(1);
        assert!(!panel.confirming);
        panel.edit("WINDOW");
        assert_eq!(panel.len(), 1);
        assert!(panel.choice(0).unwrap().danger);
        panel.edit("xyz");
        panel.step(1);
        assert!(panel.choice(panel.selected).is_none());
    }
}
