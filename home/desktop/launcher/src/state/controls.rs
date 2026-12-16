use super::items::{ctrl_action, ctrl_mode, simple_setting};
use super::{ItemAction, ItemKind, LauncherItem, LauncherState, SECTIONS};
use crate::config::theme_swatches;
use crate::system::SystemAction;

impl LauncherState {
    pub(super) fn wifi_switch(&self) -> LauncherItem {
        let enabled = self.sys.wifi.enabled;
        let mut row = simple_setting(
            if enabled { "Turn Wi-Fi off" } else { "Turn Wi-Fi on" },
            "", "Network", if enabled { "wifi_off" } else { "wifi" }, enabled,
            ItemAction::System {
                action: if enabled { SystemAction::WifiToggle } else { SystemAction::WifiEnable },
                keep_open: true,
            },
        );
        row.verb = row.name.clone();
        row
    }

    pub(super) fn connector_rows(&self) -> Vec<(&'static super::Connector, LauncherItem)> {
        let wifi = &self.sys.wifi;
        let bt = &self.sys.bluetooth;
        let notices = &self.qs.notifications;
        let mut rows = Vec::new();
        for section in SECTIONS {
            let key = section.key;
            let (icon, status, active): (&str, String, bool) = match key {
                "wifi" => {
                    let connected = !wifi.active.is_empty();
                    let status = if self.connecting_wifi.is_some() { "Connecting…".into() }
                        else if self.failed_wifi.is_some() { "Connection failed".into() }
                        else if connected { wifi.active.clone() }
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
            let mut row = ctrl_mode(section.id, &format!("@{}", section.alias), section.title,
                &status, icon, &format!("@{key} "));
            if self.qs.privacy && matches!(key, "wifi" | "bluetooth" | "audio") {
                row.detail.clear();
            }
            if key == "power" && !self.sys.battery.is_empty() {
                row.detail = format!("{} · {}", row.detail, self.sys.battery);
            }
            row.active = active;
            rows.push((section, row));
        }
        rows
    }

    pub(super) fn build_control_items(&self, q: &str) -> Vec<LauncherItem> {
        if self.locked_section.is_empty() {
            let mut rows = self.root_commands(q);
            if !q.is_empty() {
                rows.sort_by(|a, b| a.1.total_cmp(&b.1));
            }
            let mut out: Vec<_> = rows.into_iter().map(|(row, _)| row).collect();
            if let Some(level) = self.dynamic_level_item(q) {
                out.insert(0, level);
            }
            return out;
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
                        if self.connecting_wifi.is_some() {
                            "Connecting…"
                        } else if self.failed_wifi.is_some() {
                            "Connection failed · Browse to retry"
                        } else if self.sys.wifi.active.is_empty() || self.qs.privacy {
                            "Browse nearby networks"
                        } else {
                            &self.sys.wifi.active
                        },
                        "wifi",
                        &format!("{base}connect "),
                    ));
                    if self.sys.wifi.available {
                        let mut toggle = self.wifi_switch();
                        toggle.key = "toggle".into();
                        toggle.badge = "t".into();
                        toggle.prefix = format!("{base}toggle");
                        cmds.push(toggle);
                    }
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
                    }
                    // The local IPv4 address may come from a wired connection.
                    cmds.push(copy_ip());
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
                    for (key, alias, item, _) in self.session_commands() {
                        let title = if key == "lock" { "Lock screen" } else { &item.verb };
                        cmds.push(ctrl_action(key, alias, title, "", &item.icon, item.confirm,
                            &format!("{base}{key}"), item.action));
                    }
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
                    let mut enable = self.wifi_switch();
                    enable.detail = "Wi-Fi is currently off".into();
                    enable.badge = "Enable".into();
                    return vec![enable];
                }
                self.sys
                    .wifi
                    .networks
                    .iter()
                    .filter(|n| q.is_empty() || n.name.to_lowercase().contains(q))
                    .map(|n| {
                        let failed = self.failed_wifi.as_deref() == Some(n.name.as_str());
                        let connecting = self.connecting_wifi.as_deref() == Some(n.name.as_str()) || n.changing;
                        // Keep progress visible in the right column even for long SSIDs.
                        let signal = format!("{}%", n.signal);
                        let (detail, badge): (&str, &str) = if connecting {
                            (&signal, "Connecting…")
                        } else if n.connected {
                            ("Connected", &signal)
                        } else if failed {
                            ("Connection failed", "Enter to retry")
                        } else if n.known {
                            ("Saved", &signal)
                        } else if n.secure {
                            ("Secured", &signal)
                        } else {
                            ("Open", &signal)
                        };
                        let mut item = simple_setting(
                            &n.name,
                            detail,
                            badge,
                            &n.icon,
                            false,
                            if n.connected || n.changing || self.connecting_wifi.is_some() {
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
                        let mut item = bluetooth_device_row(d, op, detail, badge);
                        item.active = d.connected;
                        item
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

// Both direct search and the device picker must confirm a disconnect.
pub(super) fn bluetooth_device_row(
    device: &crate::system::BtDevice,
    op: &str,
    detail: &str,
    badge: &str,
) -> LauncherItem {
    let address = if device.address.is_empty() { device.name.clone() } else { device.address.clone() };
    let action = match op {
        "pair" => SystemAction::BtPair { address },
        "disconnect" => SystemAction::BtDisconnect { address },
        _ => SystemAction::BtConnect { address },
    };
    simple_setting(device.display_name(), detail, badge, &device.icon, op == "disconnect",
        ItemAction::System { action, keep_open: true })
}

pub(super) fn copy_ip() -> LauncherItem {
    ctrl_action("cmd:wifi.copyIp", "i", "Copy IP address", "Local IPv4", "content_copy", false,
        "@wifi ip", ItemAction::System { action: SystemAction::CopyIp, keep_open: false })
}
