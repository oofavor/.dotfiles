use super::{ItemAction, LauncherItem, LauncherState, items::simple_setting};
use crate::{
    levels::{self, LevelKind},
    system::SystemAction,
};
use std::fs;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub time: String,
    pub date: String,
    pub cpu: String,
    pub memory: String,
    pub temperature: String,
}

// Called only by the background worker. CPU utilization needs two samples.
impl Stats {
    pub fn sample(prev: &mut Option<(u64, u64)>) -> Self {
        let mut stats = Self::default();
        if let Ok(out) = std::process::Command::new("date")
            .env("LC_ALL", "C")
            .arg("+%H:%M%n%A, %B %-d")
            .output()
            && let Some((time, date)) = String::from_utf8_lossy(&out.stdout).trim().split_once('\n')
        {
            stats.time = time.into();
            stats.date = date.into();
        }
        if let Ok(text) = fs::read_to_string("/proc/stat") {
            let ticks: Vec<u64> = text
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .skip(1)
                .take(8)
                .filter_map(|s| s.parse().ok())
                .collect();
            if ticks.len() == 8 {
                let total = ticks.iter().sum::<u64>();
                let idle = ticks[3] + ticks[4];
                if let Some((t, i)) = prev.replace((total, idle))
                    && total > t
                    && idle >= i
                {
                    stats.cpu =
                        format!("{}%", 100u64.saturating_sub((idle - i) * 100 / (total - t)));
                }
            }
        }
        if let Ok(text) = fs::read_to_string("/proc/meminfo") {
            let read = |name: &str| {
                text.lines()
                    .find_map(|s| s.strip_prefix(name))?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            };
            if let (Some(total), Some(free)) = (read("MemTotal:"), read("MemAvailable:")) {
                stats.memory = format!("{:.1} GiB", total.saturating_sub(free) as f64 / 1048576.);
            }
        }
        if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
            for zone in entries.flatten().map(|e| e.path()) {
                if !matches!(
                    fs::read_to_string(zone.join("type"))
                        .unwrap_or_default()
                        .trim(),
                    "x86_pkg_temp" | "cpu-thermal" | "cpu_thermal"
                ) {
                    continue;
                }
                if let Ok(temp) = fs::read_to_string(zone.join("temp"))
                    .unwrap_or_default()
                    .trim()
                    .parse::<i32>()
                {
                    stats.temperature = format!("{}°C", temp / 1000);
                    break;
                }
            }
        }
        stats
    }
}

pub const VOLUME: usize = 3;
pub const LIGHT: usize = 4;
pub const MEDIA: usize = 8;
impl LauncherState {
    pub fn dashboard(&self) -> bool {
        self.active_prefix == "dashboard"
    }
    pub(super) fn dashboard_items(&self) -> Vec<LauncherItem> {
        let mut rows = Vec::new();
        let mut add = |name: &str, detail: &str, badge: &str, icon: &str, action: ItemAction| {
            rows.push(simple_setting(name, detail, badge, icon, false, action));
        };
        let open = |prefix: &str| ItemAction::EnterPrefix(format!("@{prefix} "));
        let w = &self.sys.wifi;
        let wifi = if !w.available {
            "Unavailable"
        } else if !w.enabled {
            "Off"
        } else if w.active.is_empty() {
            "Not connected"
        } else if self.qs.privacy {
            "Connected"
        } else {
            &w.active
        };
        let signal = w
            .networks
            .iter()
            .find(|n| n.connected)
            .filter(|_| w.enabled)
            .map(|n| format!("{}%", n.signal))
            .unwrap_or_default();
        add(
            "Wi-Fi",
            wifi,
            &signal,
            if w.enabled { "wifi" } else { "wifi_off" },
            open("wifi"),
        );
        let b = &self.sys.bluetooth;
        let device = b.devices.iter().find(|d| d.connected);
        let bt = if !b.available {
            "Unavailable"
        } else if b.starting {
            "Starting…"
        } else if !b.enabled {
            "Off"
        } else if let Some(d) = device {
            if self.qs.privacy {
                "Connected"
            } else {
                d.display_name()
            }
        } else {
            "Not connected"
        };
        add(
            "Bluetooth",
            bt,
            "",
            if device.is_some() {
                "bluetooth_connected"
            } else {
                "bluetooth"
            },
            open("bluetooth"),
        );
        let profile = &self.sys.power.active_name;
        add(
            "Power",
            if profile.is_empty() {
                "Power options"
            } else {
                profile
            },
            &self.sys.battery,
            "battery_full",
            open("power"),
        );
        let l = &self.levels;
        let vol = if !l.volume_available {
            "Unavailable".into()
        } else if l.muted {
            "Muted".into()
        } else {
            format!("{}%", l.volume)
        };
        add(
            "Volume",
            if self.qs.privacy {
                ""
            } else {
                &l.audio_device_name
            },
            &vol,
            levels::volume_icon(l.volume, l.muted),
            open("audio"),
        );
        let bri = if l.brightness_available {
            format!("{}%", l.brightness)
        } else {
            "Unavailable".into()
        };
        add(
            "Brightness",
            "",
            &bri,
            levels::brightness_icon(l.brightness),
            open("display"),
        );
        let t = &self.qs.toggles;
        for (name, icon, enabled, target, func) in [
            (
                "Do not disturb",
                "do_not_disturb_on",
                t.dnd,
                "notifications",
                "toggleDnd",
            ),
            (
                "Night light",
                "dark_mode",
                t.night_light,
                "toggles",
                "nightLight",
            ),
            ("Keep awake", "coffee", t.caffeine, "toggles", "caffeine"),
        ] {
            let action = if self.shell_online {
                ItemAction::QsCall {
                    target,
                    func,
                    args: vec![],
                    keep_open: true,
                }
            } else {
                ItemAction::None
            };
            add(
                name,
                "",
                if !self.shell_online {
                    "Unavailable"
                } else if enabled {
                    "On"
                } else {
                    "Off"
                },
                icon,
                action,
            );
        }
        let m = &self.sys.media;
        if m.active && !self.qs.privacy {
            let media = |action| ItemAction::System {
                action,
                keep_open: true,
            };
            add(
                "Previous track",
                "",
                "",
                "skip_previous",
                media(SystemAction::MediaPrevious),
            );
            add(
                if m.playing { "Pause" } else { "Play" },
                &m.title,
                &m.artist,
                if m.playing { "pause" } else { "play_arrow" },
                media(SystemAction::MediaTogglePlaying),
            );
            add(
                "Next track",
                "",
                "",
                "skip_next",
                media(SystemAction::MediaNext),
            );
        }
        rows
    }
    pub fn dashboard_level(&self, i: usize) -> Option<(LevelKind, u8)> {
        match i {
            VOLUME if self.levels.volume_available => Some((LevelKind::Volume, self.levels.volume)),
            LIGHT if self.levels.brightness_available => {
                Some((LevelKind::Brightness, self.levels.brightness))
            }
            _ => None,
        }
    }
    pub fn dashboard_step(&mut self, i: usize, delta: i32) {
        if let Some((kind, value)) = self.dashboard_level(i) {
            self.selected = i;
            self.set_level(kind, value as i32 + delta, true);
        }
    }
    pub fn dashboard_toggle(&mut self) {
        let action = match self.selected {
            0 if self.sys.wifi.available => SystemAction::WifiToggle,
            1 if self.sys.bluetooth.available => SystemAction::BtToggle,
            VOLUME if self.levels.volume_available => return self.toggle_mute(false, true),
            5.. => return self.activate(self.selected, false),
            _ => return,
        };
        self.request_system_action(action, true);
    }
}
