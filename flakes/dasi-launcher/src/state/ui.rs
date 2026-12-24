use super::{ItemAction, ItemKind, LauncherState, Mode, section_title};
use crate::levels::LevelKind;

impl LauncherState {
    // Unlike heading(), this identifies the input mode, not the current results.
    pub fn mode_label(&self) -> &'static str {
        if self.dashboard() { return "Dashboard"; }
        match self.mode() {
            Mode::Search => "Search",
            Mode::Windows => "Windows",
            Mode::Calc => "Calculator",
            Mode::Run => "Run",
            Mode::Note => "Note",
            Mode::Emoji => "Emoji",
            Mode::Clip => "Clipboard",
            Mode::Files => "Files",
            Mode::Controls if self.controls_root() => "Controls",
            Mode::Controls => section_title(&self.locked_section),
        }
    }

    pub fn mode_icon(&self) -> &'static str {
        if self.pending_network.is_some() {
            return "wifi_lock";
        }
        match self.mode() {
            Mode::Search => "search",
            Mode::Windows => "web_asset",
            Mode::Calc => "calculate",
            Mode::Run => "terminal",
            Mode::Note => "edit_note",
            Mode::Emoji => "mood",
            Mode::Clip => "content_paste",
            Mode::Files => "folder",
            Mode::Controls => match self.locked_section.as_str() {
                "wifi" => "wifi",
                "bluetooth" => "bluetooth",
                "power" => "bolt",
                "display" => "monitor",
                "audio" => "graphic_eq",
                "theme" => "palette",
                "notifications" => "notifications",
                "tmux" => "terminal",
                "rex" => "terminal",
                "ssh" => "dns",
                _ => "tune",
            },
        }
    }

    pub fn heading(&self) -> String {
        if self.pending_network.is_some() {
            return "Wi-Fi Authentication".into();
        }
        match self.mode() {
            Mode::Search => {
                if self.calc_ready() && self.items.len() == 1 {
                    "Calculator".into()
                } else if !self.arg().is_empty() {
                    "Results".into()
                } else {
                    "Home".into()
                }
            }
            Mode::Windows => "Open Windows".into(),
            Mode::Calc => "Calculator".into(),
            Mode::Run => "Run Command".into(),
            Mode::Note => "Quick Note".into(),
            Mode::Emoji => "Symbols & Emoji".into(),
            Mode::Clip => "Clipboard".into(),
            Mode::Files => "Files".into(),
            Mode::Controls => {
                if self.inbox() {
                    if self.action_notice.is_some() {
                        "Notification Actions".into()
                    } else {
                        "Notifications".into()
                    }
                } else if self.locked_section == "tmux" {
                    "Tmux sessions".into()
                } else if self.locked_section == "rex" {
                    if self.locked_action == "new" {
                        "Choose Host".into()
                    } else {
                        "Rex".into()
                    }
                } else if self.locked_section == "ssh" {
                    "SSH & Tailscale".into()
                } else if !self.locked_action.is_empty() {
                    match self.locked_section.as_str() {
                        "wifi" => "Networks",
                        "bluetooth" => "Devices",
                        "power" => "Power Profiles",
                        _ => "Options",
                    }
                    .into()
                } else if !self.locked_section.is_empty() {
                    match self.locked_section.as_str() {
                        "wifi" | "bluetooth" => "Actions",
                        "power" => "Power & Session",
                        "theme" => "Palettes",
                        other => section_title(other),
                    }.into()
                } else {
                    "Controls".into()
                }
            }
        }
    }

    pub fn primary_action_label(&self) -> String {
        // Keep the footer in place while the shell acknowledges a switch. Activation
        // still checks effects.blocks, so a second press cannot toggle it twice.
        if let Some(item) = self.items.get(self.selected) {
            let enabled = match &item.action {
                ItemAction::QsCall { target: "toggles", func: "caffeine", .. } => Some(self.qs.toggles.caffeine),
                ItemAction::QsCall { target: "toggles", func: "nightLight", .. } => Some(self.qs.toggles.night_light),
                ItemAction::QsCall { target: "notifications", func: "toggleDnd", .. } => Some(self.qs.toggles.dnd),
                _ => None,
            };
            if let Some(on) = enabled && self.armed.is_empty() && self.pending_network.is_none() {
                return if on { "Turn off" } else { "Turn on" }.into();
            }
            if self.effects.blocks(&item.action) { return String::new(); }
        }
        if self.pending_network.is_some() {
            return "Connect".into();
        }
        if !self.armed.is_empty() {
            if let Some(item) = self.items.get(self.selected).filter(|i| i.confirm) {
                return format!("Confirm {}", item.display_title());
            }
            return format!("Confirm {}", self.armed);
        }
        if self.inbox() && self.action_notice.is_some() {
            return self.items.get(self.selected).map(|row| row.name.clone()).unwrap_or_default();
        }
        let Some(item) = self.items.get(self.selected) else {
            return String::new();
        };
        if self.dashboard() {
            return match self.selected {
                0 => "Open Wi-Fi", 1 => "Open Bluetooth", 2 => "Open Power",
                3 => "Open Audio", 4 => "Open Display",
                5..=7 if !self.shell_online => "",
                5..=7 if item.badge == "On" => "Turn off",
                5..=7 => "Turn on",
                _ => &item.name,
            }.into();
        }
        match item.kind {
            ItemKind::App => "Open".into(),
            ItemKind::Window => "Focus".into(),
            ItemKind::Command if matches!(item.action, ItemAction::None) => String::new(),
            ItemKind::Command if item.key == "files:more" => "Show more files".into(),
            ItemKind::Command if matches!(item.action, ItemAction::Snippet(_)) => "Copy snippet".into(),
            ItemKind::Command if matches!(item.action, ItemAction::EnterPrefix(_)) => "Enter query".into(),
            ItemKind::Command if matches!(item.action, ItemAction::WebSearch(_)) => "Search".into(),
            ItemKind::Command if item.verb == "Open" || item.key.starts_with("vault:") => item.verb.clone(),
            ItemKind::Command => "Run command".into(),
            ItemKind::Setting if matches!(item.action, ItemAction::None) => String::new(),
            ItemKind::Setting if matches!(&item.action, ItemAction::WifiConnect { name, .. }
                if self.failed_wifi.as_ref() == Some(name)) => "Retry".into(),
            ItemKind::Setting if !item.verb.is_empty() => item.verb.clone(),
            ItemKind::Setting => match &item.action {
                ItemAction::AdjustLevel { kind: LevelKind::Brightness, .. } => "+5% Brightness".into(),
                ItemAction::AdjustLevel { kind: LevelKind::Volume, dimmed, .. } => {
                    if *dimmed { "Unmute".into() } else { "Mute".into() }
                }
                ItemAction::SetLevel { kind: LevelKind::Brightness, .. } => "Set Brightness".into(),
                ItemAction::SetLevel { kind: LevelKind::Volume, .. } => "Set Volume".into(),
                _ => match self.locked_action.as_str() {
                    "connect" => "Connect".into(),
                    "pair" => "Pair Device".into(),
                    "disconnect" => "Disconnect".into(),
                    "profile" => "Set Profile".into(),
                    _ => "Run Command".into(),
                },
            },
            ItemKind::Scheme => "Switch Theme".into(),
            ItemKind::Sum => "Copy".into(),
            ItemKind::Clip => "Copy".into(),
            ItemKind::File => match &item.action {
                ItemAction::OpenFile { is_dir: true, .. } => "Open in file manager".into(),
                ItemAction::OpenFile { use_viewer: false, .. } => "Reveal in file manager".into(),
                _ => "Open".into(),
            },
            ItemKind::Run => "Run Command".into(),
            ItemKind::Note => "Save Note".into(),
            ItemKind::Emoji => "Copy Emoji".into(),
            ItemKind::Tmux => "Attach Session".into(),
            ItemKind::Project => "Open Project".into(),
            ItemKind::Rex if matches!(item.action, ItemAction::RexStartNew { .. }) => "Choose Host".into(),
            ItemKind::Rex => "Open in Rex Rune".into(),
            ItemKind::RexHost => {
                if self.rex_new_name.is_empty() {
                    "Open Host".into()
                } else {
                    "Create Session".into()
                }
            }
            ItemKind::Ssh | ItemKind::Tailnet => "Open SSH".into(),
            ItemKind::Mode if item.destination().is_some() || self.controls_root() || self.mode() == Mode::Search => format!("Open {}", item.name),
            ItemKind::Mode if self.mode() == Mode::Controls => match item.key.as_str() {
                "profile" => "Choose Profile".into(),
                "connect" if self.locked_section == "wifi" => "Browse Networks".into(),
                "connect" | "disconnect" | "pair" => "Choose Device".into(),
                _ => "Open".into(),
            },
            ItemKind::Mode => "Open Control".into(),
            ItemKind::Notice => "Open".into(),
            ItemKind::Hint => String::new(),
        }
    }

    pub fn placeholder(&self) -> String {
        if self.dashboard() {
            return "Search apps and commands…".into();
        }
        if self.action_notice.is_some() {
            return "Choose an action…".into();
        }
        if self.inbox() {
            return "Filter notifications…".into();
        }
        if self.locked_section == "rex" && self.locked_action == "new" {
            return if self.rex_new_name.is_empty() {
                "Choose a host…".into()
            } else {
                format!("Choose a host for \"{}\"…", self.rex_new_name)
            };
        }
        if !self.locked_action.is_empty() {
            return format!("Filter {}…", self.heading().to_lowercase());
        }
        match self.locked_section.as_str() {
            "tmux" => return "Filter tmux sessions & projects…".into(),
            "rex" => return "Filter or name a new session…".into(),
            "ssh" => return "Filter SSH hosts & Tailscale peers…".into(),
            "theme" => return "Search themes…".into(),
            sec if !sec.is_empty() => return "Search actions…".into(),
            _ => {}
        }
        match self.mode() {
            Mode::Search => "Search apps and commands…".into(),
            Mode::Windows => "Filter open windows…".into(),
            Mode::Calc => "Calculate or convert units…".into(),
            Mode::Run => "Run a shell command…".into(),
            Mode::Note => format!("Append a note to {}…", self.cfg.note_name()),
            Mode::Emoji => "Search symbols & emoji…".into(),
            Mode::Clip => "Filter history or try type:links…".into(),
            Mode::Files => self.file_warning.unwrap_or("Search files by name or path…").into(),
            Mode::Controls => "Filter controls and commands…".into(),
        }
    }

    pub fn completion(&self) -> String {
        if self.mode() != Mode::Controls {
            return String::new();
        }
        if self.inbox() && !self.locked_section.is_empty() {
            return String::new();
        }
        let Some(first) = self.items.get(self.selected) else {
            return String::new();
        };
        if matches!(first.action, ItemAction::RexStartNew { .. }) {
            return String::new();
        }
        if self.directory_mode() {
            let mut path = format!("@{} ", self.locked_section);
            if !self.locked_action.is_empty() {
                path.push_str(&self.locked_action);
                path.push(' ');
            }
            path.push_str(&first.name);
            return path;
        }
        // An action keyword (e.g. "copy ip") may find a connector. Do not
        // consume the space after "copy" as if the user had typed "wifi".
        if self.controls_root() && let Some(dest) = first.destination() {
            let q = self.arg().to_lowercase();
            if !dest.key.starts_with(&q) && dest.alias != q && !dest.title.to_lowercase().starts_with(&q) {
                return String::new();
            }
        }
        first.prefix.clone()
    }

    pub fn suggestion(&self) -> String {
        if self.mode() != Mode::Controls || self.input.is_empty() {
            return String::new();
        }
        let Some(first) = self.items.get(self.selected) else {
            return String::new();
        };
        if matches!(first.action, ItemAction::RexStartNew { .. }) {
            return String::new();
        }
        // Only a connector key is a completable path, never a command ID.
        if self.controls_root() && (first.kind != ItemKind::Mode || first.connector().is_none()) {
            return String::new();
        }
        let typed = self.input.to_lowercase();
        let candidate = if self.directory_mode() {
            first.name.as_str()
        } else if let Some(section) = first.destination() {
            section.key
        } else if !first.key.is_empty() {
            &first.key
        } else {
            &first.name
        };
        if candidate.to_lowercase().starts_with(&typed) && candidate.len() > typed.len() {
            let char_count = typed.chars().count();
            return candidate.chars().skip(char_count).collect();
        }
        String::new()
    }

    pub fn footer_hint(&self) -> String {
        if self.show_help || self.panel.is_some() { return String::new(); }
        if !self.armed.is_empty() { return String::new(); }
        if self.pending_network.is_some() { return "Alt+V  Show / hide".into(); }
        if let Some(status) = self.effects.status() { return status; }
        if self.mode() == Mode::Emoji && let Some(item) = self.items.get(self.selected) {
            return item.name.clone();
        }
        if self.mode() == Mode::Files && !self.qs.privacy && let Some(message) = self.file_warning {
            return message.into();
        }
        if self.dashboard() {
            return match self.selected {
                0 if self.sys.wifi.available => "Space  Toggle Wi-Fi · ↑↓ / ←→  Move",
                1 if self.sys.bluetooth.available => "Space  Toggle Bluetooth · ↑↓ / ←→  Move",
                3 if self.levels.volume_available => "←→  Volume · Space  Mute",
                4 if self.levels.brightness_available => "←→  Brightness",
                5..=7 if !self.shell_online => "Shell unavailable",
                _ => "↑↓ / ←→  Move",
            }.into();
        }
        if !self.qs.privacy && ((self.mode() == Mode::Files && self.file_worker && !self.loading_files)
            || (self.mode() == Mode::Controls && matches!(self.locked_section.as_str(), "ssh" | "tmux")))
        {
            return "F5  Refresh".into();
        }
        if self.can_rescan() {
            return if self.scan_failed { "F5  Retry scan" } else { "F5  Rescan" }.into();
        }
        if self.undo_hidden.is_some() && !self.qs.privacy { return "Ctrl+Z  Undo hide".into(); }
        if self.mode() == Mode::Clip && !self.marked_clips.is_empty() && !self.qs.privacy {
            return format!("Ctrl+Y  Copy {} marked", self.marked_clips.len());
        }
        let Some(item) = self.items.get(self.selected) else { return String::new() };
        match &item.action {
            ItemAction::None if self.locked_section == "wifi" && self.locked_action == "connect" => {
                "Ctrl+H  Back".into()
            }
            ItemAction::AdjustLevel { .. } if self.input.is_empty() => "←→  Adjust".into(),
            ItemAction::AdjustLevel { .. } => "Alt+←→  Adjust".into(),
            ItemAction::ClipEntry { .. } if item.clip_format.is_empty() => "Ctrl+Space  Mark".into(),
            ItemAction::NoticeOp { .. } if self.action_notice.is_none() => {
                "Del  Dismiss".into()
            }
            ItemAction::OpenFile { path, .. }
                if self.preview_visible()
                    && matches!(
                        self.file_previews.get(path),
                        Some(
                            crate::sources::FilePreviewContent::Text { .. }
                                | crate::sources::FilePreviewContent::Directory { .. }
                        )
                    ) =>
            {
                "Alt+↑↓  Scroll preview".into()
            }
            _ if self.controls_root() && self.input.is_empty() => {
                "Backspace  Search".into()
            }
            _ => String::new(),
        }
    }

    pub fn empty_message(&self) -> String {
        if self.inbox() && self.qs.privacy {
            return "Notifications are hidden while screen sharing.".into();
        }
        if self.inbox() && self.qs.notifications.count == 0 {
            return "Inbox is empty. You're all caught up.".into();
        }
        if self.inbox() && self.arg().eq_ignore_ascii_case("unread") {
            return "No unread notifications.".into();
        }
        if self.qs.privacy && matches!(self.locked_section.as_str(), "wifi" | "bluetooth" | "ssh") {
            return "Hidden for privacy.".into();
        }
        if self.locked_section == "power" && self.sys.power.modes.is_empty() {
            return "Power profiles unavailable.".into();
        }
        if self.scan_failed { return "Scan failed. Press F5 to retry.".into(); }
        if self.scanning_wifi && self.sys.wifi.networks.is_empty() {
            return "Scanning for nearby Wi-Fi networks…".into();
        }
        if self.discovering_bt {
            return "Searching for nearby Bluetooth devices…".into();
        }
        if self.arg().is_empty() && self.locked_section == "bluetooth" && self.locked_action == "pair" {
            return "No nearby unpaired devices found.".into();
        }
        if self.arg().is_empty() && self.locked_section == "wifi" && self.locked_action == "connect" {
            return "No Wi-Fi networks found.".into();
        }
        if self.mode() == Mode::Clip && self.qs.privacy {
            return "Clipboard history is hidden while screen sharing.".into();
        }
        if self.mode() == Mode::Files {
            if self.qs.privacy { return "File search is hidden while screen sharing.".into(); }
            if let Some(warning) = self.file_warning { return warning.into(); }
        }
        if self.mode() == Mode::Search && self.loading_files && !self.qs.privacy {
            return "Searching files…".into();
        }
        if self.is_loading() {
            return if self.mode() == Mode::Files {
                "Searching files…".into()
            } else {
                "Loading…".into()
            };
        }
        if !self.arg().is_empty() {
            return "No matches. Try a shorter search.".into();
        }
        match self.mode() {
            Mode::Search => "Search for an app, a control or the dashboard.".into(),
            Mode::Windows => "No other open windows.".into(),
            Mode::Clip => "Clipboard history is empty.".into(),
            Mode::Files => "No files found. Check your file roots and exclusions.".into(),
            Mode::Run => {
                "Type a command. Enter runs it in Ghostty. Use Ctrl+O to run it in the background.".into()
            }
            Mode::Note => format!("Type a note to append to {}.", self.cfg.note_name()),
            Mode::Calc => "Try 240 * 1.15, sqrt(144), or 100 usd to eur.".into(),
            Mode::Controls if self.locked_section == "tmux" => {
                "No tmux sessions or projects found.".into()
            }
            Mode::Controls if self.locked_section == "rex" && self.locked_action == "new" => {
                "No Rex hosts configured.".into()
            }
            Mode::Controls if self.locked_section == "rex" => {
                "No Rex sessions found.".into()
            }
            Mode::Controls if self.locked_section == "ssh" => {
                "No SSH hosts or Tailscale peers found.".into()
            }
            _ => "No results.".into(),
        }
    }

    pub fn is_loading(&self) -> bool {
        (self.mode() == Mode::Clip && self.loading_clip)
            || (self.mode() == Mode::Files && self.loading_files && self.file_entries.is_empty())
            || (self.locked_section == "tmux" && self.loading_tmux)
            || (self.locked_section == "rex" && self.loading_rex)
            || (self.locked_section == "ssh" && self.loading_ssh)
    }

    pub fn toggle_help(&mut self) {
        if self.pending_network.is_some() {
            return;
        }
        self.show_help = !self.show_help;
        if self.show_help {
            self.armed.clear();
            self.panel = None;
            self.help_offset = 0;
            self.help_query.clear();
            self.hovered_row = None;
        }
    }

    pub fn toggle_preview(&mut self) {
        if !self.can_preview() { return; }
        let mode = self.mode();
        let show = !self.preview_visible();
        if !show { self.keep_search_preview = false; }
        if show && self.auto_preview_mode() {
            self.preview_modes.remove(&mode);
        } else {
            self.preview_modes.insert(mode, show);
        }
        if let Some(path) = self.visible_file_path()
            && matches!(self.file_previews.get(path), Some(crate::sources::FilePreviewContent::Unavailable))
        {
            let path = path.to_owned();
            self.file_previews.remove(&path);
        }
    }

    pub fn context_path(&self) -> Vec<String> {
        if let Some(ref net) = self.pending_network {
            if self.qs.privacy { return vec!["@".into(), "wi-fi".into()]; }
            return vec!["@".into(), "wi-fi".into(), net.clone()];
        }
        if let Some(ref n) = self.action_notice {
            return vec!["@".into(), "notifications".into(), n.sender.clone()];
        }
        match self.mode() {
            Mode::Search => Vec::new(),
            Mode::Controls => {
                let mut out = vec!["@".to_string()];
                if !self.locked_section.is_empty() {
                    out.push(section_title(&self.locked_section).to_lowercase());
                }
                if !self.locked_action.is_empty() {
                    out.push(self.locked_action.clone());
                }
                out
            }
            Mode::Windows => vec!["#windows".into()],
            Mode::Calc => vec!["=calc".into()],
            Mode::Run => vec![">run".into()],
            Mode::Note => vec!["+note".into()],
            Mode::Emoji => vec![":emoji".into()],
            Mode::Clip => vec![";clip".into()],
            Mode::Files => vec!["?".into()],
        }
    }

    pub fn scroll_help(&mut self, step: isize) {
        self.help_offset = self.help_offset.saturating_add_signed(step)
            .min(self.help_bindings().len().saturating_sub(1));
    }

    pub fn help_bindings(&self) -> Vec<(&'static str, &str, &str)> {
        let q = self.help_query.to_lowercase();
        if self.dashboard() {
            return [
                ("Dashboard", "↑ / ↓", "Move between sections"),
                ("Dashboard", "← / →", "Move tile or adjust slider"),
                ("Dashboard", "Shift+← / Shift+→", "Fine-adjust slider (1%)"),
                ("Dashboard", "Ctrl+J / Ctrl+K", "Next or previous control"),
                ("Dashboard", "Space", "Toggle Wi-Fi, Bluetooth or mute"),
                ("Dashboard", "↵ / Ctrl+L", "Open or activate"),
                ("Dashboard", super::shortcuts::ACTIONS, "Contextual actions"),
                ("Modes", "Alt+1 / Alt+2 / Alt+3", "Search, Controls, Dashboard"),
                ("Modes", "Type", "Jump to search"),
                ("Navigation", "Esc / Ctrl+C", "Close dashboard"),
            ].into_iter().filter(|(group, key, label)| {
                let text = format!("{group} {key} {label}").to_lowercase();
                q.split_whitespace().all(|word| text.contains(word))
            }).collect();
        }
        let mut bindings = vec![
            ("Navigation", "↑ / ↓", "Move selection"),
            ("Navigation", "Ctrl+J / Ctrl+K", "Move selection (Vim)"),
            ("Navigation", "Ctrl+N / Ctrl+P", "Next / previous result"),
            ("Navigation", "Ctrl+C", "Close launcher immediately"),
            ("Navigation", "Ctrl+D / Ctrl+U", "Half page down or up"),
            ("Navigation", "Ctrl+H", "Step back one level"),
            ("Navigation", super::shortcuts::HISTORY, "Jump back in history"),
            ("Navigation", "Esc", "Dismiss overlay, cancel or close"),
            ("Modes", "Alt+1 / Alt+2 / Alt+3", "Search, Controls, Dashboard"),
            ("Query prefixes (at start)", "@", "Controls (@w, @bt, @p)"),
            ("Query prefixes (at start)", "#", "Dashboard"),
            ("Query prefixes (at start)", "?", "Find files"),
            ("Query prefixes (at start)", ";", "Clipboard history"),
            ("Query prefixes (at start)", ":", "Symbols & emoji"),
            ("Query prefixes (at start)", "=", "Calculator"),
            ("Query prefixes (at start)", ">", "Run shell command"),
            ("Query prefixes (at start)", "+", "Quick note"),
            ("Controls & files", "Alt+↑ / Alt+↓", "Scroll file preview"),
            ("Controls & files", "Alt+← / Alt+→", "Adjust volume or brightness"),
            ("Actions", "↵ / Ctrl+L", "Open selection (2× for power)"),
            ("Actions", super::shortcuts::ACTIONS, "Contextual actions"),
            ("Actions", "Alt+Enter", "Contextual actions"),
            ("Actions", "Ctrl+Y", "Copy selection"),
            ("Actions", "Alt+P", "Toggle preview"),
            ("Actions", "Alt+V", "Show or hide password"),
            ("Actions", "Ctrl+/", "Toggle shortcut help"),
            ("Editing", "Ctrl+W", "Delete previous word"),
            ("Editing", "Ctrl+A / Ctrl+E", "Start or end of input"),
            ("Editing", "Ctrl+R", "Recent searches"),
            ("Editing", "Ctrl+Z / Alt+H", "Undo or restore hidden"),
            ("Dashboard", "↑↓ / ←→", "Move across tiles"),
            ("Controls & files", "F5", "Refresh files, SSH hosts or tmux sessions"),
            ("Connectivity", "F5", "Rescan Wi-Fi networks or nearby Bluetooth devices"),
            ("Dashboard", "Space", "Toggle switch or mute"),
            ("Dashboard", "← / →", "Adjust focused slider"),
            ("Clipboard", "Ctrl+Space", "Mark clipboard text"),
            ("Clipboard", "type:", "all, text, links, images, colors, code"),
            ("Emoji", "←↑↓→", "Move between symbols"),
            ("Clipboard", super::shortcuts::ACTIONS, "Delete clipboard entry"),
            ("Notifications", super::shortcuts::ACTIONS, "Open notice actions"),
            ("Notifications", "Del", "Dismiss notification"),
        ];
        bindings.extend(self.prefs.compositor_keys.iter().map(|(key, name)| ("Niri", key.as_str(), name.as_str())));
        if !self.qs.privacy {
            for (group, aliases) in [("Home Manager aliases", &self.prefs.managed), ("Local aliases", &self.prefs.aliases)] {
                let offset = bindings.len();
                for (key, id) in aliases {
                    if self.prefs.alias(key) == Some(id) && !self.prefs.hidden.contains(id) {
                        bindings.push((group, key.as_str(), id.as_str()));
                    }
                }
                bindings[offset..].sort_by_key(|row| row.1);
            }
        }
        let current = match self.mode() {
            Mode::Clip => "Clipboard",
            Mode::Emoji => "Emoji",
            Mode::Files => "Controls & files",
            _ if self.inbox() => "Notifications",
            _ if matches!(self.locked_section.as_str(), "wifi" | "bluetooth") => "Connectivity",
            _ if matches!(self.locked_section.as_str(), "audio" | "display") => "Controls & files",
            _ => "",
        };
        if !current.is_empty() {
            bindings.sort_by_key(|(group, _, _)| *group != current);
        }
        bindings.into_iter().filter(|(group, key, label)| {
            if q.trim().is_empty() { return true; }
            let searchable = format!("{group} {key} {label}").to_lowercase();
            q.split_whitespace().all(|word| searchable.contains(word))
        }).collect()
    }
}
