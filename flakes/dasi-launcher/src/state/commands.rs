use super::items::{cmd_item, simple_setting};
use super::{ItemAction, ItemKind, LauncherItem, LauncherState, Mode};
use crate::config::theme_swatches;
use crate::levels::{self, LevelKind};
use crate::system::SystemAction;

impl LauncherState {
    // Keep the search title (also used for saved IDs), submenu shortcut and
    // confirmation policy together. The power menu uses the shorter verb.
    pub(super) fn session_commands(&self) -> [(&'static str, &'static str, LauncherItem, &'static str); 5] {
        [
            ("lock", "l", cmd_item("Lock", "screen", "Power", "Session lock", "lock", false,
                ItemAction::ExecDetached(vec![self.cfg.lock_command.clone()])), "lock screen desk"),
            ("sleep", "s", cmd_item("Suspend", "machine", "Power", "Sleep", "bedtime", false,
                ItemAction::ExecDetached(vec!["systemctl".into(), "suspend".into()])), "suspend sleep hibernate"),
            ("restart", "r", cmd_item("Restart", "machine", "Power", "Reboot", "restart_alt", true,
                ItemAction::ExecDetached(vec!["systemctl".into(), "reboot".into()])), "restart reboot"),
            ("shutdown", "off", cmd_item("Shut down", "machine", "Power", "Power off", "power_settings_new", true,
                ItemAction::ExecDetached(vec!["systemctl".into(), "poweroff".into()])), "shutdown shut down poweroff power off"),
            ("logout", "out", cmd_item("Log out", "of niri", "Power", "End session", "logout", true,
                ItemAction::ExecDetached(vec!["niri".into(), "msg".into(), "action".into(), "quit".into(),
                    "--skip-confirmation".into()])), "logout log out quit exit niri"),
        ]
    }

    fn build_all_actions(&self) -> Vec<(LauncherItem, String)> {
        let mut list: Vec<(LauncherItem, String)> = Vec::with_capacity(48);

        let panel_open = |name: &'static str, detail: &str, icon: &str, panel: &'static str, badge: &str| {
            let mut item = simple_setting(
                name,
                detail,
                badge,
                icon,
                false,
                ItemAction::QsCall {
                    target: "panels",
                    func: "open",
                    args: vec![panel.into()],
                },
            );
            item.verb = "Open".into();
            item.key = format!("cmd:{name}");
            item.name = format!("Open {name}");
            item
        };

        list.push((
            panel_open(
                "VPN settings",
                if self.sys.wifi.vpn_name.is_empty() {
                    "Throne"
                } else {
                    &self.sys.wifi.vpn_name
                },
                "vpn_lock",
                "vpn",
                "Network",
            ),
            "vpn tunnel throne".into(),
        ));
        list.push((
            super::controls::copy_ip(),
            "copy ip address network local".into(),
        ));

        for sw in theme_swatches() {
            if sw.id == self.theme.id {
                continue;
            }
            list.push((
                LauncherItem {
                    kind: ItemKind::Scheme,
                    key: sw.id.into(),
                    verb: "Use".into(),
                    name: sw.name.into(),
                    body: String::new(),
                    detail: if sw.is_light {
                        "Light theme".into()
                    } else {
                        "Dark theme".into()
                    },
                    badge: "Theme".into(),
                    icon: "palette".into(),
                    app_icon: String::new(),
                    emoji: String::new(),
                    swatch: Some(*sw),
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: false,
                    confirm: false,
                    prefix: String::new(),
                    action: ItemAction::SetTheme(sw.id.into()),
                },
                "theme scheme colour color switch appearance".into(),
            ));
        }

        list.push((
            simple_setting(
                "Colour pictures",
                if self.qs.colour { "Tinted" } else { "Monochrome" },
                "Theme",
                "tonality",
                false,
                ItemAction::QsCall {
                    target: "theme",
                    func: "toggleColour",
                    args: vec![],
                },
            ),
            "colour color tint shaders pictures".into(),
        ));

        list.push((
            cmd_item(
                if self.qs.toggles.focus_seconds > 0 {
                    "End"
                } else {
                    "Start"
                },
                "focus mode",
                "Focus",
                &if self.qs.toggles.focus_seconds > 0 {
                    format!("{} min left", (self.qs.toggles.focus_seconds + 59) / 60)
                } else {
                    "25 min · hide the bar".into()
                },
                "timer",
                false,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "toggleFocus",
                    args: vec![],
                },
            ),
            "pomodoro focus work timer".into(),
        ));

        list.push((
            simple_setting(
                if self.qs.toggles.dnd { "Turn off Do Not Disturb" } else { "Turn on Do Not Disturb" },
                "",
                if self.qs.toggles.dnd { "On" } else { "Off" },
                if self.qs.toggles.dnd {
                    "notifications_off"
                } else {
                    "notifications"
                },
                false,
                ItemAction::QsCall {
                    target: "notifications",
                    func: "toggleDnd",
                    args: vec![],
                },
            ),
            "quiet dnd do not disturb mute notifications".into(),
        ));

        list.push((
            simple_setting(
                if self.qs.toggles.night_light { "Turn off night light" } else { "Turn on night light" },
                "",
                if self.qs.toggles.night_light { "On" } else { "Off" },
                "nightlight",
                false,
                ItemAction::QsCall {
                    target: "toggles",
                    func: "nightLight",
                    args: vec![],
                },
            ),
            "night light warm redshift wlsunset".into(),
        ));

        list.push((
            simple_setting(
                if self.qs.toggles.caffeine { "Allow sleep" } else { "Keep awake" },
                "",
                if self.qs.toggles.caffeine { "On" } else { "Off" },
                "coffee",
                false,
                ItemAction::QsCall {
                    target: "toggles",
                    func: "caffeine",
                    args: vec![],
                },
            ),
            "keep awake caffeine stay awake sleep idle".into(),
        ));

        if !self.qs.privacy {
            for output in &self.levels.audio_outputs {
                let mut row = simple_setting(
                    &format!("Use {}", output.label),
                    "Audio output",
                    if output.active { "Current" } else { "" },
                    "graphic_eq",
                    false,
                    ItemAction::AudioSelectOutput { id: output.id },
                );
                row.verb = "Select output".into();
                row.active = output.active;
                list.push((row, "audio sound output speakers headphones".into()));
            }
        }
        if self.levels.volume_available {
            let vol = self.levels.volume;
            let muted = self.levels.muted;
            let badge = if muted {
                "Muted".into()
            } else {
                format!("{vol}%")
            };
            list.push((
                simple_setting(
                    "Volume",
                    if self.qs.privacy { "" } else { &self.levels.audio_device_name },
                    &badge,
                    levels::volume_icon(vol, muted),
                    false,
                    ItemAction::AdjustLevel {
                        kind: LevelKind::Volume,
                        value: vol,
                        dimmed: muted,
                    },
                ),
                "volume audio sound level loudness slider".into(),
            ));
        }

        list.push((
            simple_setting(
                if self.levels.mic_muted { "Unmute microphone" } else { "Mute microphone" },
                "",
                if self.levels.mic_muted { "Muted" } else { "Live" },
                if self.levels.mic_muted { "mic_off" } else { "mic" },
                false,
                ItemAction::AudioToggleMicMute,
            ),
            "mic microphone mute audio".into(),
        ));

        list.push((
            simple_setting(
                if self.levels.muted { "Unmute audio" } else { "Mute audio" },
                if self.qs.privacy { "" } else { &self.levels.audio_device_name },
                &if self.levels.muted {
                    "Muted".into()
                } else {
                    format!("{}%", self.levels.volume)
                },
                if self.levels.muted {
                    "volume_off"
                } else {
                    "volume_up"
                },
                false,
                ItemAction::AudioToggleMute,
            ),
            "volume sound mute audio".into(),
        ));

        list.push((
            simple_setting(
                "Open audio mixer",
                "",
                "",
                "tune",
                false,
                ItemAction::ExecDetached(vec!["pwvucontrol".into()]),
            ),
            "volume mixer pwvucontrol".into(),
        ));

        if self.sys.bluetooth.enabled && !self.qs.privacy {
            for device in &self.sys.bluetooth.devices {
                if !device.paired || device.pairing || device.connecting || device.name.is_empty() {
                    continue;
                }
                let op = if device.connected { "Disconnect" } else { "Connect" };
                let mut row = super::controls::bluetooth_device_row(
                    device, if device.connected { "disconnect" } else { "connect" }, "",
                    if device.connected { "Connected" } else { "Paired" },
                );
                row.name = format!("{op} {}", device.display_name());
                row.verb = row.name.clone();
                list.push((row, format!("bluetooth {} {}", device.icon, device.name)));
            }
        }
        list.push((
            panel_open("Calendar", "Date & schedule", "calendar_today", "calendar", ""),
            "calendar date month week".into(),
        ));
        list.push((
            cmd_item(
                "Show",
                "Keyboard shortcuts",
                "Help",
                "Key & mouse bindings",
                "keyboard",
                false,
                ItemAction::QsCall {
                    target: "panels",
                    func: "open",
                    args: vec!["keys".into()],
                },
            ),
            "keys keybinds shortcuts help sheet".into(),
        ));
        list.push((
            cmd_item(
                if self.qs.bar_hidden { "Show" } else { "Hide" },
                "the top bar",
                "View",
                "Zen full-height mode",
                "web_asset",
                false,
                ItemAction::QsCall {
                    target: "bar",
                    func: "toggle",
                    args: vec![],
                },
            ),
            "bar top rail hide show zen fullscreen".into(),
        ));

        if self.sys.power.available {
            for m in &self.sys.power.modes {
                let mut item = simple_setting(
                    &format!("Enable {} mode", m.name),
                    &m.detail,
                    if m.active { "Current" } else { "" },
                    &m.icon,
                    false,
                    ItemAction::System {
                        action: SystemAction::PowerSet(m.key.clone()),
                    },
                );
                item.active = m.active;
                list.push((
                    item,
                    format!("power mode cpu {} {} tdp battery", m.name, m.key),
                ));
            }
        }

        if self.levels.brightness_available {
            let bri = self.levels.brightness;
            list.push((
                simple_setting(
                    "Brightness",
                    "Built-in backlight",
                    &format!("{bri}%"),
                    levels::brightness_icon(bri),
                    false,
                    ItemAction::AdjustLevel {
                        kind: LevelKind::Brightness,
                        value: bri,
                        dimmed: false,
                    },
                ),
                "brightness backlight screen dim light display level slider".into(),
            ));
        }

        if self.display.available() {
            for rate in std::iter::once(0).chain(self.display.rates.iter().copied()) {
                let hz = (rate + 500) / 1000;
                let (title, detail, keywords) = if rate == 0 {
                    ("Set refresh rate to Auto".into(), "Lower on battery", "automatic adaptive".into())
                } else {
                    (format!("Set refresh rate to {hz} Hz"), "", format!("{hz}hz {hz} hz"))
                };
                let current = self.display.choice == rate;
                let mut item = simple_setting(
                    &title,
                    detail,
                    if current { "Current" } else { "" },
                    "monitor",
                    false,
                    ItemAction::DisplaySetRefresh { rate },
                );
                item.active = current;
                item.verb = "Apply".into();
                list.push((item, format!("refresh rate hz display screen monitor {keywords}")));
            }
        }

        if self.sys.media.active {
            list.push((
                cmd_item(
                    if self.sys.media.playing { "Pause" } else { "Play" },
                    &self.sys.media.title,
                    "Media",
                    &self.sys.media.artist,
                    if self.sys.media.playing {
                        "pause"
                    } else {
                        "play_arrow"
                    },
                    false,
                    ItemAction::System {
                        action: SystemAction::MediaTogglePlaying,
                    },
                ),
                "play pause music media track song".into(),
            ));
            list.push((
                cmd_item(
                    "Next",
                    "track",
                    "Media",
                    &self.sys.media.title,
                    "skip_next",
                    false,
                    ItemAction::System {
                        action: SystemAction::MediaNext,
                    },
                ),
                "next skip track song music".into(),
            ));
        }

        for (name, badge, icon, detail, prefix, words) in [
            ("Find files", "?", "description", "Search files & folders in ~ and ~/.dotfiles", "?", "file files find search path open folder nvim"),
            ("Controls", "", "tune", "Browse system controls and commands", "@", "controls settings connectors commands"),
            ("Dashboard", "", "dashboard", "Quick settings and media", "dashboard", "dashboard quick settings"),
            ("Clipboard history", ";", "content_paste", "Search & paste recent copies", ";", "clip clipboard history paste copy"),
            ("Symbols & emoji", ":", "mood", "Search Unicode symbols", ":", "emoji symbol unicode"),
            ("Calculator", "=", "calculate", "Math & unit conversions", "=", "calc calculator math convert currency"),
            ("Run shell command", ">", "terminal", "Execute in Ghostty or background", ">", "run shell command exec terminal"),
            ("Append quick note", "+", "edit_note", "Save to quick note", "+", "note append dump obsidian"),
        ] {
            list.push((
                LauncherItem {
                    kind: ItemKind::Mode,
                    key: String::new(),
                    verb: String::new(),
                    name: name.into(),
                    body: String::new(),
                    detail: detail.into(),
                    badge: badge.into(),
                    icon: icon.into(),
                    app_icon: String::new(),
                    emoji: String::new(),
                    swatch: None,
                    color_clip: None,
                    clip_id: String::new(),
                    clip_format: String::new(),
                    is_code: false,
                    active: false,
                    confirm: false,
                    prefix: prefix.into(),
                    action: ItemAction::EnterPrefix(prefix.into()),
                },
                words.into(),
            ));
        }

        for (row, _) in &mut list {
            row.key = match &row.action {
                // Keep saved favorites and aliases stable when shortcuts change.
                ItemAction::EnterPrefix(_) | ItemAction::QsCall { .. } if !row.key.is_empty() => continue,
                ItemAction::EnterPrefix(p) if p == "?" => "mode:~".into(),
                ItemAction::EnterPrefix(p) => format!("mode:{}", p.trim()),
                ItemAction::SetTheme(id) => format!("theme:{id}"),
                ItemAction::AdjustLevel { kind: LevelKind::Brightness, .. } => {
                    "cmd:display.brightness".into()
                }
                ItemAction::AdjustLevel { kind: LevelKind::Volume, .. } => {
                    "cmd:audio.volume".into()
                }
                ItemAction::SetLevel { .. } => continue,
                ItemAction::AudioToggleMute => "cmd:audio.toggleMute".into(),
                ItemAction::AudioToggleMicMute => "cmd:audio.toggleMicMute".into(),
                ItemAction::AudioSelectOutput { .. } => continue,
                ItemAction::DisplaySetRefresh { rate } => format!("cmd:display.setChoice:{rate}"),
                ItemAction::ExecDetached(cmd)
                    if cmd.first().map(String::as_str) == Some("pwvucontrol") =>
                {
                    "cmd:audio.mixer".into()
                }
                ItemAction::System {
                    action: SystemAction::PowerSet(key),
                    ..
                } => format!("cmd:power.set:{key}"),
                ItemAction::System { .. } => continue,
                ItemAction::QsCall { target: "panels", .. } => format!("cmd:{}", row.name),
                ItemAction::QsCall {
                    target, func, args, ..
                } => {
                    let mut id = format!("cmd:{target}.{func}");
                    for arg in args {
                        id.push(':');
                        id.push_str(arg);
                    }
                    id
                }
                ItemAction::ExecDetached(_) => format!("cmd:{}", row.display_title()),
                _ => continue,
            };
        }
        if self.sys.wifi.available {
            let words = if self.sys.wifi.enabled { "wifi off disable wifi" } else { "wifi on enable wifi" };
            list.push((self.wifi_switch(), words.into()));
        }
        // Require vault intent in Search so “lock” still leads to the screen lock.
        // Never learn these operations or promote them to Home.
        let query = self.arg().to_lowercase();
        if self.controls_root() && query.is_empty()
            || ["va", "bitw", "rbw"].iter().any(|token| query.contains(token))
        {
            for (op, verb, detail, icon) in [
                ("lock", "Lock", "Require a password next time", "lock"),
                ("unlock", "Unlock", "Use the system password prompt", "lock_open"),
                ("sync", "Sync", "Update the local vault", "sync"),
            ] {
                let Some(path) = self.prefs.vault.get(op).filter(|path| !path.is_empty()) else { continue };
                let mut row = cmd_item(verb, "Vaultwarden", "Vault", detail, icon, false,
                    ItemAction::ExecDetached(vec![path.clone()]));
                row.key = format!("vault:{op}");
                list.push((row, format!("{op} vaultwarden bitwarden rbw")));
            }
        }
        use crate::preferences::CustomCommand;
        for (key, command) in &self.prefs.commands {
            let (id, name, args, icon, words, confirm) = match command {
                CustomCommand::Legacy(argv) => (key, key, argv, "terminal", key.clone(), false),
                CustomCommand::Named { id, name, argv, icon, keywords, confirm } =>
                    (id, name, argv, if icon.is_empty() { "terminal" } else { icon.as_str() }, keywords.join(" "), *confirm),
            };
            if id.is_empty() || name.trim().is_empty() || args.first().is_none_or(String::is_empty) { continue; }
            let verb = if matches!(command, CustomCommand::Legacy(_)) { "Run" } else { "" };
            let mut item = cmd_item(verb, name, "Custom", "Home Manager", icon, confirm,
                ItemAction::ExecDetached(args.clone()));
            item.key = format!("cmd:custom:{id}");
            list.push((item, words));
        }
        list
    }

    // Keep arguments and local paths out of preference keys. A partial match
    // on a template fills the keyword, never sends the search text.
    pub(super) fn quicklinks(&self, q: &str) -> Vec<(LauncherItem, f64)> {
        if q.is_empty() || self.qs.privacy { return Vec::new(); }
        let pq = crate::fuzzy::PreparedQuery::new(q);
        let (keyword, term) = self.arg().split_once(char::is_whitespace).unwrap_or((self.arg(), ""));
        let keyword = keyword.to_lowercase();
        let links = self.prefs.quicklinks.iter().map(|(k, v)| (k, &v.name, &v.destination))
            .chain(self.prefs.web_searches.iter().filter(|(k, _)| !self.prefs.quicklinks.contains_key(*k))
                .map(|(k, url)| (k, k, url)));
        let mut rows = vec![];
        for (key, name, dest) in links {
            let exact = keyword == *key;
            let template = dest.contains("{query}");
            if exact && !term.is_empty() && !template { continue; }
            let score = if exact { -80. } else if let Some(s) = pq.score_raw(&[key, name]) { s + 5. } else { continue };
            let action = if template && (!exact || term.is_empty()) {
                ItemAction::EnterPrefix(format!("{key} "))
            } else if dest.starts_with('/') {
                ItemAction::ExecDetached(vec!["xdg-open".into(), dest.clone()])
            } else {
                ItemAction::ExecDetached(self.web_command(dest, term))
            };
            let detail = if template && (!exact || term.is_empty()) { format!("{key} <query>") }
                else if exact && !term.is_empty() { term.to_owned() } else { key.clone() };
            rows.push((cmd_item("Open", name, "Quicklink", &detail, "open_in_browser", false, action), score));
        }
        rows
    }

    pub(crate) fn web_command(&self, template: &str, term: &str) -> Vec<String> {
        let mut encoded = String::new();
        for b in term.trim().bytes() {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { encoded.push(b as char); }
            else { encoded.push_str(&format!("%{b:02X}")); }
        }
        let url = template.replace("{query}", &encoded);
        let mut command = self.prefs.web_open_command.clone();
        if command.is_empty() {
            command.push("xdg-open".into());
        }
        command.push(url);
        command
    }

    pub(super) fn dynamic_level_item(&self, q: &str) -> Option<LauncherItem> {
        let section = if self.mode() == Mode::Controls {
            self.locked_section.as_str()
        } else {
            ""
        };
        let (kind, pct) = levels::parse_level_query(q, section, &self.levels)?;
        match kind {
            LevelKind::Brightness if !self.levels.brightness_available => return None,
            LevelKind::Volume if !self.levels.volume_available => return None,
            _ => {}
        }
        let (name, detail, icon) = match kind {
            LevelKind::Brightness => (
                format!("Set brightness to {pct}%"),
                format!("Currently {}%", self.levels.brightness),
                levels::brightness_icon(pct),
            ),
            LevelKind::Volume => (
                format!("Set volume to {pct}%"),
                if self.levels.muted {
                    "Currently muted".into()
                } else {
                    format!("Currently {}%", self.levels.volume)
                },
                levels::volume_icon(pct, false),
            ),
        };
        Some(simple_setting(
            &name,
            &detail,
            &format!("{pct}%"),
            icon,
            false,
            ItemAction::SetLevel { kind, value: pct },
        ))
    }

    // Both Search and Tab project the same catalog onto destinations. A match
    // inside a connector improves its score; it never creates another child row.
    pub(super) fn root_commands(&self, q: &str) -> Vec<(LauncherItem, f64)> {
        let pq = crate::fuzzy::PreparedQuery::new(q);
        let tab = self.controls_root();
        let named = super::match_section(q);
        let alias = self.prefs.alias(q).filter(|_| !tab && !q.is_empty());
        let mut child_scores = std::collections::HashMap::<&'static str, f64>::new();
        let mut commands = Vec::new();
        let catalog = self.build_all_actions().into_iter().map(|(row, words)| {
            let owner = row.connector();
            (row, words, owner)
        });
        let session = self.session_commands().into_iter().map(|(_, _, mut row, words)| {
            row.key = format!("cmd:{}", row.display_title());
            (row, words.to_owned(), Some("power"))
        });
        for (row, words, owner) in catalog.chain(session) {
            if tab && matches!(&row.action, ItemAction::EnterPrefix(p) if p == "@") {
                continue;
            }
            // Explicit preferences bypass discovery, never confirmation or privacy.
            if alias == Some(&row.key) || (!tab && q.is_empty() && self.prefs.favorites.contains(&row.key)) {
                commands.push((row, 0.));
                continue;
            }
            if q.is_empty() {
                if owner.is_none() { commands.push((row, 0.)); }
                continue;
            }
            let Some(score) = row.command_score(&pq, &words) else { continue };
            if let Some(key) = owner && !row.direct_shortcut(q) {
                let best = child_scores.entry(key).or_insert(f64::INFINITY);
                *best = best.min(score + 1.);
            } else {
                commands.push((row, score));
            }
        }
        // Iterate the registry, not the hash table, for deterministic ties and
        // fixed group order. Adding devices does not add top-level rows.
        let mut roots = Vec::with_capacity(super::SECTIONS.len() + commands.len());
        for (dest, row) in self.connector_rows() {
            let score = if q.is_empty() || alias == Some(&row.key) {
                0.
            } else if named == Some(dest.key) && (tab || q.len() >= 2) {
                -60.
            } else {
                row.command_score(&pq, dest.keywords).unwrap_or(f64::INFINITY)
            };
            let best = child_scores.get(dest.key).copied().unwrap_or(f64::INFINITY).min(score);
            if best.is_finite() {
                roots.push((row, best));
            }
        }
        roots.extend(commands);
        roots
    }

    pub(super) fn build_actions_filtered(&self, q: &str) -> Vec<LauncherItem> {
        let pq = crate::fuzzy::PreparedQuery::new(q);
        let mut scored: Vec<(f64, usize, LauncherItem)> = Vec::new();
        for (idx, (item, words)) in self.build_all_actions().into_iter().enumerate() {
            if item.connector() != Some(self.locked_section.as_str()) {
                continue;
            } else if q.is_empty() && self.levels.volume_available
                && matches!(item.action, ItemAction::AudioToggleMute)
            {
                // Enter on the volume slider already toggles speaker mute.
                continue;
            }
            if let Some(s) = item.command_score(&pq, &words) {
                scored.push((s + 5.0, idx, item));
            }
        }
        if !q.is_empty() {
            scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        }
        let mut out: Vec<LauncherItem> = scored.into_iter().map(|(_, _, item)| item).collect();
        if let Some(dyn_item) = self.dynamic_level_item(q) {
            out.insert(0, dyn_item);
        }
        out
    }
}
