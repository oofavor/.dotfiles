use super::{ItemAction, ItemKind, LauncherState, Mode, section_title};
use crate::levels::LevelKind;

impl LauncherState {
    pub fn mode_icon(&self) -> String {
        if self.pending_network.is_some() {
            return "lock".into();
        }
        if self.calc_active() {
            return "calculate".into();
        }
        if self.inbox() {
            return "notifications".into();
        }
        match self.locked_section.as_str() {
            "wifi" => {
                if !self.sys.wifi.icon.is_empty() {
                    return self.sys.wifi.icon.clone();
                }
                return "wifi".into();
            }
            "bluetooth" => {
                if !self.sys.bluetooth.icon.is_empty() {
                    return self.sys.bluetooth.icon.clone();
                }
                return "bluetooth".into();
            }
            "power" => return "bolt".into(),
            "display" => return "monitor".into(),
            "audio" => return "graphic_eq".into(),
            "theme" => return "palette".into(),
            "tms" => return "terminal".into(),
            "ssh" => return "dns".into(),
            _ => {}
        }
        match self.mode() {
            Mode::Search => "search",
            Mode::Windows => "web_asset",
            Mode::Actions => "bolt",
            Mode::Calc => "calculate",
            Mode::Run => "terminal",
            Mode::Note => "edit_note",
            Mode::Emoji => "mood",
            Mode::Clip => "content_paste",
            Mode::Files => "description",
            Mode::Controls => "tune",
        }
        .into()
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
            Mode::Actions => "Commands".into(),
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
                } else if self.locked_section == "tms" {
                    "Projects & tmux".into()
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
                    "Connectors".into()
                }
            }
        }
    }

    pub fn primary_action_label(&self) -> String {
        if self.pending_network.is_some() {
            return "Connect".into();
        }
        if !self.armed.is_empty() {
            return format!("Confirm {}", self.armed);
        }
        if self.inbox() && self.action_notice.is_some() {
            return "Run Action".into();
        }
        let Some(item) = self.items.get(self.selected) else {
            return String::new();
        };
        match item.kind {
            ItemKind::App => "Open Application".into(),
            ItemKind::Window => "Focus Window".into(),
            ItemKind::Command if item.verb == "Open" => "Open".into(),
            ItemKind::Command => "Run command".into(),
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
            ItemKind::Sum => "Copy Result".into(),
            ItemKind::Clip => "Copy Entry".into(),
            ItemKind::File => match &item.action {
                ItemAction::OpenFile { is_dir: true, .. } => "Open in Terminal".into(),
                ItemAction::OpenFile { is_text: true, .. } => "Open in Neovim".into(),
                _ => "Open File".into(),
            },
            ItemKind::Run => "Run Command".into(),
            ItemKind::Note => "Save Note".into(),
            ItemKind::Emoji => "Copy Emoji".into(),
            ItemKind::Tmux => "Attach Session".into(),
            ItemKind::Project => "Open Project".into(),
            ItemKind::Ssh | ItemKind::Tailnet => "Open SSH".into(),
            ItemKind::Mode if self.controls_root() => format!("Open {}", item.name),
            ItemKind::Mode if self.mode() == Mode::Controls => match item.key.as_str() {
                "profile" => "Choose Profile".into(),
                "connect" if self.locked_section == "wifi" => "Browse Networks".into(),
                "connect" | "disconnect" | "pair" => "Choose Device".into(),
                _ => "Open".into(),
            },
            ItemKind::Mode => "Open Control".into(),
            ItemKind::Notice => "Open Notification".into(),
            ItemKind::Hint => String::new(),
        }
    }

    pub fn placeholder(&self) -> String {
        if self.action_notice.is_some() {
            return "Choose an action…".into();
        }
        if self.inbox() {
            return "Filter notifications…".into();
        }
        if !self.locked_action.is_empty() {
            return format!("Filter {}…", self.heading().to_lowercase());
        }
        match self.locked_section.as_str() {
            "tms" => return "Filter projects & tmux sessions…".into(),
            "ssh" => return "Filter SSH hosts & Tailscale peers…".into(),
            "theme" => return "Search themes…".into(),
            sec if !sec.is_empty() => return "Search actions…".into(),
            _ => {}
        }
        match self.mode() {
            Mode::Search => "Search for apps and commands…".into(),
            Mode::Windows => "Filter open windows…".into(),
            Mode::Actions => "Search system commands…".into(),
            Mode::Calc => "Calculate or convert units…".into(),
            Mode::Run => "Run a shell command…".into(),
            Mode::Note => format!("Append a note to {}…", self.cfg.note_name()),
            Mode::Emoji => "Search symbols & emoji…".into(),
            Mode::Clip => "Search clipboard history…".into(),
            Mode::Files => "Find files in ~ and ~/.dotfiles…".into(),
            Mode::Controls => "Search connectors…".into(),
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
        if self.directory_mode() {
            let mut path = format!("@{} ", self.locked_section);
            if !self.locked_action.is_empty() {
                path.push_str(&self.locked_action);
                path.push(' ');
            }
            path.push_str(&first.name);
            return path;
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
        let typed = self.input.to_lowercase();
        let candidate = if self.directory_mode() {
            &first.name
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
        if self.pending_network.is_some() {
            return "Alt+H Show / hide password".into();
        }
        if !self.armed.is_empty() {
            return if self.armed == "Delete" {
                "Press Shift+↵ to delete · Ctrl+H to cancel".into()
            } else {
                "Ctrl+H  Cancel".into()
            };
        }
        if self.inbox() && self.action_notice.is_some() {
            return "↵ Run action".into();
        }
        if self.inbox() {
            return "↵ Open   ·   TAB Actions   ·   DEL Dismiss   ·   CTRL+Y Copy".into();
        }
        if let Some(item) = self.items.get(self.selected) {
            match &item.action {
                ItemAction::AdjustLevel { kind: LevelKind::Brightness, .. } => {
                    return if self.input.is_empty() {
                        "←→ Adjust   ·   SHIFT+←→ ±1%   ·   ↵ +5% / SHIFT+↵ −5%".into()
                    } else {
                        "ALT+←→ Adjust   ·   ↵ +5% / SHIFT+↵ −5%   ·   ALT+↵ Presets".into()
                    };
                }
                ItemAction::AdjustLevel { kind: LevelKind::Volume, .. } => {
                    return if self.input.is_empty() {
                        "←→ Adjust   ·   SHIFT+←→ ±1%   ·   ↵ Mute".into()
                    } else {
                        "ALT+←→ Adjust   ·   ↵ Mute   ·   ALT+↵ Presets".into()
                    };
                }
                ItemAction::SetLevel { .. } => {
                    return "↵ Apply   ·   SHIFT+↵ Keep open".into();
                }
                _ => {}
            }
        }
        match self.mode() {
            Mode::Clip => return "↵ Copy   ·   SHIFT+↵ ×2 Delete".into(),
            Mode::Files => return "↵ Open / Neovim   ·   SHIFT+↵ Alternate   ·   y Yank Path".into(),
            Mode::Calc => {
                return if self.calc_ready() {
                    "↵ Copy result   ·   CTRL+Y Copy".into()
                } else {
                    "Type an expression".into()
                };
            }
            Mode::Run => return "↵ Run in Ghostty   ·   SHIFT+↵ Background".into(),
            Mode::Note => return format!("↵ Append to {}", self.cfg.note_name()),
            Mode::Emoji => return "↵ Copy symbol".into(),
            Mode::Controls => {
                if self.locked_section == "tms" {
                    return "↵ Attach / open   ·   SHIFT+↵ Open here".into();
                }
                if self.locked_section == "ssh" {
                    return "↵ SSH in Ghostty   ·   SHIFT+↵ Copy host".into();
                }
                if self.locked_section == "theme" {
                    return "↵ Switch theme".into();
                }
                match self.locked_action.as_str() {
                    "connect" => return "↵ Connect".into(),
                    "pair" => return "↵ Pair device".into(),
                    "disconnect" => return "↵ Disconnect".into(),
                    "profile" => return "↵ Set power profile".into(),
                    _ => {
                        return if !self.locked_section.is_empty() {
                            "↵ Select   ·   TAB Complete".into()
                        } else {
                            "↵ Enter section   ·   SPACE / TAB Complete".into()
                        };
                    }
                }
            }
            _ => {}
        }
        if let Some(first) = self.items.get(self.selected) {
            match first.kind {
                ItemKind::Window => return "↵ Focus window   ·   SHIFT+↵ New instance".into(),
                ItemKind::Sum => return "↵ Copy result   ·   CTRL+Y Copy".into(),
                ItemKind::Mode => return "↵ Enter mode".into(),
                ItemKind::Tmux | ItemKind::Project => {
                    return "↵ Open project   ·   SHIFT+↵ Open here".into();
                }
                _ => {}
            }
        }
        "↵ Open   ·   ↑↓ Navigate   ·   @ Controls".into()
    }

    pub fn empty_message(&self) -> String {
        if self.inbox() && self.qs.privacy {
            return "Notifications are hidden while screen sharing.".into();
        }
        if self.inbox() && self.qs.notifications.count == 0 {
            return "Inbox is empty — you’re all caught up.".into();
        }
        if self.inbox() && self.arg().eq_ignore_ascii_case("unread") {
            return "No unread notifications.".into();
        }
        if self.scanning_wifi && self.sys.wifi.networks.is_empty() {
            return "Scanning for nearby Wi-Fi networks…".into();
        }
        if self.discovering_bt {
            return "Searching for nearby Bluetooth devices…".into();
        }
        if self.mode() == Mode::Clip && self.qs.privacy {
            return "Clipboard history is hidden while screen sharing.".into();
        }
        if self.is_loading() {
            return if self.mode() == Mode::Files {
                "Indexing files…".into()
            } else {
                "Loading…".into()
            };
        }
        if !self.arg().is_empty() {
            return "No matches. Try a shorter search.".into();
        }
        match self.mode() {
            Mode::Search => "Type an app or command, or press @ to browse connectors.".into(),
            Mode::Windows => "No other open windows.".into(),
            Mode::Clip => "Clipboard history is empty.".into(),
            Mode::Files => "No files found in home directory.".into(),
            Mode::Run => {
                "Type a command — ↵ runs in Ghostty, Shift+↵ runs in background.".into()
            }
            Mode::Note => format!("Type a note to append to {}.", self.cfg.note_name()),
            Mode::Calc => "Try 240 * 1.15, sqrt(144), or 100 usd to eur.".into(),
            Mode::Controls if self.locked_section == "tms" => {
                "No tmux sessions or projects found.".into()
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
            || (self.locked_section == "tms" && self.loading_tmux)
            || (self.locked_section == "ssh" && self.loading_ssh)
    }

    pub fn toggle_help(&mut self) {
        if self.pending_network.is_some() {
            return;
        }
        self.show_help = !self.show_help;
        if self.show_help {
            self.panel = None;
            self.help_offset = 0;
            self.help_query.clear();
            self.hovered_row = None;
        }
    }

    pub fn toggle_preview(&mut self) {
        if self.pending_network.is_some() {
            return;
        }
        let next = !self.preview_visible();
        self.preview_override = Some(next);
    }

    pub fn context_path(&self) -> Vec<String> {
        if let Some(ref net) = self.pending_network {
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
            Mode::Actions => vec![":commands".into()],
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

    pub fn help_bindings(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let q = self.help_query.to_lowercase();
        let bindings = [
            ("MOTION", "Ctrl+J / K", "Next / previous result"),
            ("MOTION", "Ctrl+N / P", "Next / previous result"),
            ("MOTION", "Ctrl+D / U", "Half page down / up"),
            ("MOTION", "Ctrl+H", "Back or cancel"),
            ("MOTION", "Ctrl+O", "Jump back in history"),
            ("EDIT", "Ctrl+W", "Delete previous word"),
            ("EDIT", "Ctrl+A / E", "Start / end of input"),
            ("EDIT", "Ctrl+R", "Recent searches"),
            ("EDIT", "Ctrl+Z", "Undo hide"),
            ("EDIT", "Alt+H", "Restore hidden results"),
            ("MODES", "@ / Super+P", "Connectors"),
            ("MODES", "?", "Find files"),
            ("MODES", "Super+N", "Notifications"),
            ("MODES", "; / :", "Clipboard / emoji"),
            ("MODES", "= / > / +", "Calculator / shell / note"),
            ("ACTIONS", "Ctrl+L / ↵", "Open selection"),
            ("ACTIONS", "Alt+Enter", "Contextual actions"),
            ("ACTIONS", "Ctrl+Y", "Copy selection"),
            ("ACTIONS", "Alt+P", "Toggle preview"),
            ("ACTIONS", "Ctrl+Space", "Mark clipboard text"),
            ("ACTIONS", "Alt+↑ / ↓", "Scroll file preview"),
            ("ACTIONS", "Alt+← / →", "Adjust level"),
            ("ACTIONS", "Esc / Ctrl+C", "Close launcher"),
        ];
        bindings.into_iter().filter(|(group, key, label)| {
            q.is_empty() || format!("{group} {key} {label}").to_lowercase().contains(&q)
        }).collect()
    }
}
