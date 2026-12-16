use super::items::{ctrl_action, ctrl_mode, simple_setting};
use super::{ItemAction, ItemKind, LauncherItem, LauncherState, SECTIONS, match_section};
use crate::config::theme_swatches;
use crate::system::SystemAction;

impl LauncherState {
    pub(super) fn connector_rows(&self, q: &str) -> Vec<LauncherItem> {
        let wifi = &self.sys.wifi;
        let bt = &self.sys.bluetooth;
        let notices = &self.qs.notifications;
        let mut rows = Vec::new();
        for &(key, alias, title) in SECTIONS {
            if !q.is_empty() && !key.starts_with(q) && !alias.starts_with(q)
                && !title.to_lowercase().contains(q) {
                continue;
            }
            let (icon, status, active): (&str, String, bool) = match key {
                "wifi" => {
                    let connected = !wifi.active.is_empty();
                    let status = if connected { wifi.active.clone() }
                        else if !wifi.available { "Unavailable".into() }
                        else if wifi.enabled { "Not connected".into() }
                        else { "Off".into() };
                    (if wifi.icon.is_empty() { "wifi" } else { &wifi.icon }, status, connected)
                }
                "bluetooth" => {
                    let status = if !bt.power_error.is_empty() { bt.power_error.clone() }
                        else if bt.starting { "Starting…".into() }
                        else if !bt.available { "Unavailable".into() }
                        else if !bt.enabled { "Off".into() }
                        else if let Some(device) = bt.devices.iter().find(|d| d.connected) { device.display_name().into() }
                        else { "On".into() };
                    ("bluetooth", status, bt.enabled && bt.power_error.is_empty())
                }
                "power" => ("bolt", self.sys.power.active_name.clone(), false),
                "display" => {
                    let choice = self.display.choice;
                    let rate = if !self.display.available() {
                        String::new()
                    } else if choice == 0 {
                        "Auto".into()
                    } else {
                        format!("{} Hz", (choice + 500) / 1000)
                    };
                    let status = match (rate.is_empty(), self.levels.brightness_available) {
                        (false, true) => format!("{rate} · {}%", self.levels.brightness),
                        (false, false) => rate,
                        (true, true) => format!("{}%", self.levels.brightness),
                        (true, false) => "Night light".into(),
                    };
                    ("monitor", status, false)
                }
                "audio" => {
                    let level = if self.levels.volume_available {
                        if self.levels.muted {
                            "Muted".into()
                        } else {
                            format!("{}%", self.levels.volume)
                        }
                    } else {
                        String::new()
                    };
                    let dev = if self.qs.privacy {
                        ""
                    } else {
                        self.levels.audio_device_name.as_str()
                    };
                    let status = match (dev.is_empty(), level.is_empty()) {
                        (false, false) => format!("{dev} · {level}"),
                        (false, true) => dev.into(),
                        (true, false) => level,
                        (true, true) => String::new(),
                    };
                    ("graphic_eq", status, false)
                }
                "theme" => ("palette", self.theme.name.clone(), false),
                "notifications" => {
                    let unread = !self.qs.privacy && notices.unread_count > 0;
                    let status = if self.qs.privacy { "Hidden while sharing".into() }
                        else if unread { format!("{} unread", notices.unread_count) }
                        else if notices.count > 0 { format!("{} in inbox", notices.count) }
                        else { "All caught up".into() };
                    ("notifications", status, unread)
                }
                "tms" => ("terminal", "Sessions and directories".into(), false),
                "ssh" => ("dns", "Hosts and tailnet peers".into(), false),
                _ => continue,
            };
            let mut row = ctrl_mode(key, &format!("@{alias}"), title, &status, icon, &format!("@{key} "));
            row.active = active;
            rows.push(row);
        }
        // An exact shortcut must select the same section as its space completion.
        if let Some(exact) = match_section(q) {
            rows.sort_by_key(|row| row.key != exact);
        }
        rows
    }

    pub(super) fn build_control_items(&self, q: &str) -> Vec<LauncherItem> {
        if self.locked_section.is_empty() {
            return self.connector_rows(q);
        }
        if matches!(self.locked_section.as_str(), "audio" | "display") {
            return self.build_actions_filtered(q);
        }
        if self.locked_section == "theme" {
            return theme_swatches()
                .iter()
                .filter(|t| {
                    q.is_empty()
                        || t.name.to_lowercase().contains(q)
                        || t.id.starts_with(q)
                })
                .map(|t| {
                    let is_cur = t.id == self.theme.id;
                    LauncherItem {
                        kind: ItemKind::Scheme,
                        key: t.id.into(),
                        verb: "Apply".into(),
                        name: t.name.into(),
                        body: String::new(),
                        detail: if t.is_light {
                            "Light theme".into()
                        } else {
                            "Dark theme".into()
                        },
                        badge: if is_cur { "Active".into() } else { String::new() },
                        icon: "palette".into(),
                        app_icon: String::new(),
                        emoji: String::new(),
                        swatch: Some(*t),
                        color_clip: None,
                        clip_id: String::new(),
                        clip_format: String::new(),
                        is_code: false,
                        active: is_cur,
                        confirm: false,
                        prefix: format!("@theme {}", t.name),
                        action: ItemAction::SetTheme(t.id.into()),
                    }
                })
                .collect();
        }

        // Section-level commands (when locked_action is empty)
        if self.locked_action.is_empty() {
            let base = format!("@{} ", self.locked_section);
            let mut cmds: Vec<LauncherItem> = Vec::new();
            match self.locked_section.as_str() {
                "wifi" => {
                    cmds.push(ctrl_mode(
                        "connect",
                        "c",
                        "Connect to network",
                        if self.sys.wifi.active.is_empty() {
                            "Browse nearby networks"
                        } else {
                            &self.sys.wifi.active
                        },
                        "wifi",
                        &format!("{base}connect "),
                    ));
                    cmds.push(ctrl_action(
                        "toggle",
                        "t",
                        if self.sys.wifi.enabled {
                            "Turn Wi-Fi off"
                        } else {
                            "Turn Wi-Fi on"
                        },
                        "",
                        if self.sys.wifi.enabled {
                            "wifi_off"
                        } else {
                            "wifi"
                        },
                        false,
                        &format!("{base}toggle"),
                        ItemAction::System {
                            action: SystemAction::WifiToggle,
                            keep_open: true,
                        },
                    ));
                    if !self.sys.wifi.active.is_empty() {
                        cmds.push(ctrl_action(
                            "disconnect",
                            "d",
                            "Disconnect",
                            &self.sys.wifi.active,
                            "link_off",
                            false,
                            &format!("{base}disconnect"),
                            ItemAction::System {
                                action: SystemAction::WifiDisconnect,
                                keep_open: true,
                            },
                        ));
                        cmds.push(ctrl_action(
                            "ip",
                            "i",
                            "Copy IP address",
                            &self.sys.wifi.label,
                            "content_copy",
                            false,
                            &format!("{base}ip"),
                            ItemAction::System {
                                action: SystemAction::CopyIp,
                                keep_open: false,
                            },
                        ));
                    }
                }
                "bluetooth" => {
                    cmds.push(ctrl_mode(
                        "connect",
                        "c",
                        "Connect device",
                        "Paired devices",
                        "bluetooth_connected",
                        &format!("{base}connect "),
                    ));
                    cmds.push(ctrl_mode(
                        "pair",
                        "p",
                        "Pair new device",
                        "Scan for nearby devices",
                        "bluetooth_searching",
                        &format!("{base}pair "),
                    ));
                    if let Some(device) = self.sys.bluetooth.devices.iter().find(|d| d.connected) {
                        cmds.push(ctrl_mode(
                            "disconnect",
                            "d",
                            "Disconnect device",
                            device.display_name(),
                            "link_off",
                            &format!("{base}disconnect "),
                        ));
                    }
                    cmds.push(ctrl_action(
                        "toggle",
                        "t",
                        if self.sys.bluetooth.enabled {
                            "Turn Bluetooth off"
                        } else {
                            "Turn Bluetooth on"
                        },
                        if self.sys.bluetooth.starting {
                            "Starting…"
                        } else {
                            ""
                        },
                        if self.sys.bluetooth.enabled {
                            "bluetooth_disabled"
                        } else {
                            "bluetooth"
                        },
                        false,
                        &format!("{base}toggle"),
                        ItemAction::System {
                            action: SystemAction::BtToggle,
                            keep_open: true,
                        },
                    ));
                }
                "power" => {
                    cmds.push(ctrl_mode(
                        "profile",
                        "p",
                        "Power profile",
                        if self.sys.power.active_name.is_empty() {
                            "Balanced"
                        } else {
                            &self.sys.power.active_name
                        },
                        if self.sys.power.active_icon.is_empty() {
                            "speed"
                        } else {
                            &self.sys.power.active_icon
                        },
                        &format!("{base}profile "),
                    ));
                    cmds.push(ctrl_action(
                        "lock",
                        "l",
                        "Lock screen",
                        "",
                        "lock",
                        false,
                        &format!("{base}lock"),
                        ItemAction::ExecDetached(vec![self.cfg.lock_command.clone()]),
                    ));
                    cmds.push(ctrl_action(
                        "sleep",
                        "s",
                        "Suspend",
                        "",
                        "bedtime",
                        false,
                        &format!("{base}sleep"),
                        ItemAction::ExecDetached(vec!["systemctl".into(), "suspend".into()]),
                    ));
                    cmds.push(ctrl_action(
                        "restart",
                        "r",
                        "Restart",
                        "",
                        "restart_alt",
                        true,
                        &format!("{base}restart"),
                        ItemAction::ExecDetached(vec!["systemctl".into(), "reboot".into()]),
                    ));
                    cmds.push(ctrl_action(
                        "shutdown",
                        "off",
                        "Shut down",
                        "",
                        "power_settings_new",
                        true,
                        &format!("{base}shutdown"),
                        ItemAction::ExecDetached(vec!["systemctl".into(), "poweroff".into()]),
                    ));
                    cmds.push(ctrl_action(
                        "logout",
                        "out",
                        "Log out",
                        "",
                        "logout",
                        true,
                        &format!("{base}logout"),
                        ItemAction::ExecDetached(vec![
                            "niri".into(),
                            "msg".into(),
                            "action".into(),
                            "quit".into(),
                            "--skip-confirmation".into(),
                        ]),
                    ));
                }
                _ => {}
            }

            let settings = match self.locked_section.as_str() {
                "wifi" => Some(("Edit network connections", "nm-connection-editor")),
                "bluetooth" => Some(("Advanced Bluetooth settings", "blueman-manager")),
                _ => None,
            };
            if let Some((title, app)) = settings {
                cmds.push(ctrl_action("settings", "s", title, "", "settings", false,
                    &format!("{base}settings"), ItemAction::ExecDetached(vec![app.into()])));
            }
            if !q.is_empty() {
                cmds.sort_by_key(|item| !item.badge.eq_ignore_ascii_case(q));
            }
            return cmds
                .into_iter()
                .filter(|a| {
                    q.is_empty()
                        || a.key.starts_with(q)
                        || a.badge.eq_ignore_ascii_case(q)
                        || a.name.to_lowercase().contains(q)
                })
                .collect();
        }

        // Leaf targets (wifi connect, bluetooth connect/pair/disconnect, power profile)
        match self.locked_section.as_str() {
            "power" => {
                let modes = if self.sys.power.modes.is_empty() {
                    vec![
                        ("silent", "Silent", "low-power · 2.0 GHz", "eco", false),
                        ("balanced", "Balanced", "balanced · boost", "balance", true),
                        ("performance", "Performance", "performance · max", "bolt", false),
                    ]
                    .into_iter()
                    .map(|(k, n, d, i, act)| {
                        let mut item = simple_setting(
                            n,
                            d,
                            if act { "Active" } else { "" },
                            i,
                            false,
                            ItemAction::System {
                                action: SystemAction::PowerSet(k.into()),
                                keep_open: true,
                            },
                        );
                        item.active = act;
                        item
                    })
                    .collect::<Vec<_>>()
                } else {
                    self.sys
                        .power
                        .modes
                        .iter()
                        .filter(|m| self.sys.power.available || m.key != "performance")
                        .map(|m| {
                            let mut item = simple_setting(
                                &m.name,
                                &m.detail,
                                if m.active { "Active" } else { "" },
                                &m.icon,
                                false,
                                ItemAction::System {
                                    action: SystemAction::PowerSet(m.key.clone()),
                                    keep_open: true,
                                },
                            );
                            item.active = m.active;
                            item
                        })
                        .collect()
                };
                modes
                    .into_iter()
                    .filter(|t| {
                        q.is_empty()
                            || t.name.to_lowercase().contains(q)
                            || t.detail.to_lowercase().contains(q)
                    })
                    .collect()
            }
            "wifi" => {
                if !self.sys.wifi.enabled {
                    return vec![simple_setting(
                        "Turn Wi-Fi on",
                        "Wi-Fi is currently off",
                        "Enable",
                        "wifi",
                        false,
                        ItemAction::System {
                            action: SystemAction::WifiEnable,
                            keep_open: true,
                        },
                    )];
                }
                self.sys
                    .wifi
                    .networks
                    .iter()
                    .filter(|n| q.is_empty() || n.name.to_lowercase().contains(q))
                    .map(|n| {
                        let failed = self.failed_wifi.as_deref() == Some(n.name.as_str());
                        let detail = if n.changing {
                            "Connecting…"
                        } else if n.connected {
                            "Connected"
                        } else if failed {
                            "Failed · Enter to retry"
                        } else if n.known {
                            "Saved"
                        } else if n.secure {
                            "Secured"
                        } else {
                            "Open"
                        };
                        let mut item = simple_setting(
                            &n.name,
                            detail,
                            &format!("{}%", n.signal),
                            &n.icon,
                            false,
                            if n.connected || n.changing {
                                ItemAction::None
                            } else {
                                ItemAction::WifiConnect {
                                    name: n.name.clone(),
                                    needs_psk: n.secure && (!n.known || failed),
                                }
                            },
                        );
                        item.active = n.connected;
                        item
                    })
                    .collect()
            }
            "bluetooth" => {
                if !self.sys.bluetooth.enabled {
                    return vec![simple_setting(
                        "Turn Bluetooth on",
                        "Bluetooth is currently off",
                        "Enable",
                        "bluetooth",
                        false,
                        ItemAction::System {
                            action: SystemAction::BtEnable,
                            keep_open: true,
                        },
                    )];
                }
                let op = self.locked_action.as_str();
                self.sys
                    .bluetooth
                    .devices
                    .iter()
                    .filter(|d| match op {
                        "pair" => !d.paired,
                        "disconnect" => d.connected,
                        _ => d.paired && !d.connected,
                    })
                    .filter(|d| q.is_empty() || d.name.to_lowercase().contains(q))
                    .map(|d| {
                        let detail = if d.pairing {
                            "Pairing…"
                        } else if d.connecting {
                            "Connecting…"
                        } else if d.connected {
                            "Connected"
                        } else if d.paired {
                            "Paired"
                        } else {
                            "Available"
                        };
                        let badge = if d.pairing {
                            "Pairing"
                        } else if d.connecting {
                            "Busy"
                        } else {
                            op
                        };
                        let target_id = if d.address.is_empty() {
                            d.name.clone()
                        } else {
                            d.address.clone()
                        };
                        let action = match op {
                            "pair" => SystemAction::BtPair { address: target_id },
                            "disconnect" => SystemAction::BtDisconnect { address: target_id },
                            _ => SystemAction::BtConnect { address: target_id },
                        };
                        let mut item = simple_setting(
                            d.display_name(),
                            detail,
                            badge,
                            &d.icon,
                            false,
                            ItemAction::System {
                                action,
                                keep_open: true,
                            },
                        );
                        item.active = d.connected;
                        item
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}
