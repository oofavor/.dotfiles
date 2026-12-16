use crate::config::AppConfig;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemState {
    pub battery: String,
    pub wifi: WifiState,
    pub bluetooth: BluetoothState,
    pub power: PowerState,
    pub media: MediaState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WifiState {
    pub available: bool,
    pub enabled: bool,
    pub dev_path: String,
    pub iface: String,
    pub active: String,
    pub label: String,
    pub icon: String,
    pub vpn_name: String,
    pub networks: Vec<WifiNet>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WifiNet {
    pub name: String,
    pub signal: i32,
    pub connected: bool,
    pub known: bool,
    pub secure: bool,
    pub changing: bool,
    pub icon: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BluetoothState {
    pub available: bool,
    pub enabled: bool,
    pub starting: bool,
    pub adapter_path: String,
    pub icon: String,
    pub power_error: String,
    pub devices: Vec<BtDevice>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BtDevice {
    pub name: String,
    pub label: String,
    pub address: String,
    pub path: String,
    pub paired: bool,
    pub connected: bool,
    pub pairing: bool,
    pub connecting: bool,
    pub icon: String,
}

impl BtDevice {
    pub fn display_name(&self) -> &str {
        if self.label.is_empty() {
            &self.name
        } else {
            &self.label
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerState {
    pub available: bool,
    pub active_name: String,
    pub active_icon: String,
    pub modes: Vec<PowerMode>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerMode {
    pub key: String,
    pub name: String,
    pub detail: String,
    pub icon: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaState {
    pub active: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub player: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct WifiPassword(pub String);

impl std::fmt::Debug for WifiPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemAction {
    WifiToggle,
    WifiEnable,
    WifiScan(bool),
    WifiConnect { ssid: String, psk: Option<WifiPassword> },
    WifiDisconnect,
    CopyIp,
    BtToggle,
    BtEnable,
    BtDiscover(bool),
    BtConnect { address: String },
    BtDisconnect { address: String },
    BtPair { address: String },
    PowerSet(String),
    MediaTogglePlaying,
    MediaNext,
}

pub fn probe_all() -> SystemState {
    SystemState {
        battery: probe_battery(),
        wifi: probe_wifi(),
        bluetooth: probe_bluetooth(),
        power: probe_power(),
        media: probe_media(),
    }
}

pub fn execute(action: &SystemAction, cfg: &AppConfig, current: &SystemState) -> Result<Option<SystemState>, ()> {
    Ok(match action {
        SystemAction::WifiToggle => {
            let next = if current.wifi.enabled { "false" } else { "true" };
            set_wifi_enabled(next);
            Some(probe_all())
        }
        SystemAction::WifiEnable => {
            set_wifi_enabled("true");
            Some(probe_all())
        }
        SystemAction::WifiScan(on) => {
            if *on && !current.wifi.dev_path.is_empty() {
                let _ = Command::new("busctl")
                    .args([
                        "call",
                        "org.freedesktop.NetworkManager",
                        &current.wifi.dev_path,
                        "org.freedesktop.NetworkManager.Device.Wireless",
                        "RequestScan",
                        "a{sv}",
                        "0",
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                Some(probe_all())
            } else {
                None
            }
        }
        SystemAction::WifiConnect { ssid, psk } => {
            let mut cmd = Command::new("nmcli");
            cmd.args(["--wait", "30"]).stdout(Stdio::null()).stderr(Stdio::null());
            if psk.is_some() {
                // Keep secrets out of argv, diagnostics and the process environment.
                cmd.arg("--ask").stdin(Stdio::piped());
            } else {
                cmd.stdin(Stdio::null());
            }
            let mut child = cmd.args(["device", "wifi", "connect", ssid]).spawn().map_err(|_| ())?;
            if let (Some(mut input), Some(secret)) = (child.stdin.take(), psk) {
                let _ = writeln!(input, "{}", secret.0);
            }
            if !child.wait().is_ok_and(|status| status.success()) {
                return Err(());
            }
            Some(probe_all())
        }
        SystemAction::WifiDisconnect => {
            if !current.wifi.iface.is_empty() {
                let _ = Command::new("nmcli")
                    .args(["device", "disconnect", &current.wifi.iface])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            Some(probe_all())
        }
        SystemAction::CopyIp => {
            copy_global_ip(&cfg.wl_copy_bin);
            None
        }
        SystemAction::BtToggle => {
            let target = !current.bluetooth.enabled;
            set_bt_enabled(&current.bluetooth.adapter_path, target);
            Some(probe_all())
        }
        SystemAction::BtEnable => {
            set_bt_enabled(&current.bluetooth.adapter_path, true);
            Some(probe_all())
        }
        SystemAction::BtDiscover(on) => {
            let adapter = bt_adapter_path(&current.bluetooth.adapter_path);
            let method = if *on {
                "StartDiscovery"
            } else {
                "StopDiscovery"
            };
            let _ = Command::new("busctl")
                .args(["call", "org.bluez", adapter, "org.bluez.Adapter1", method])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if *on { Some(probe_all()) } else { None }
        }
        SystemAction::BtConnect { address } => {
            run_bt_device_op(current, address, "Connect", "connect");
            Some(probe_all())
        }
        SystemAction::BtDisconnect { address } => {
            run_bt_device_op(current, address, "Disconnect", "disconnect");
            Some(probe_all())
        }
        SystemAction::BtPair { address } => {
            let _ = Command::new("bluetoothctl")
                .args(["pair", address])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = Command::new("bluetoothctl")
                .args(["trust", address])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = Command::new("bluetoothctl")
                .args(["connect", address])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            Some(probe_all())
        }
        SystemAction::PowerSet(key) => {
            let profile = match key.to_ascii_lowercase().as_str() {
                "silent" | "power-saver" | "saver" => "power-saver",
                "performance" | "perf" => "performance",
                _ => "balanced",
            };
            let _ = Command::new("busctl")
                .args([
                    "set-property",
                    "org.freedesktop.UPower.PowerProfiles",
                    "/org/freedesktop/UPower/PowerProfiles",
                    "org.freedesktop.UPower.PowerProfiles",
                    "ActiveProfile",
                    "s",
                    profile,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            Some(probe_all())
        }
        SystemAction::MediaTogglePlaying => {
            run_playerctl(&current.media.player, "play-pause");
            Some(probe_all())
        }
        SystemAction::MediaNext => {
            run_playerctl(&current.media.player, "next");
            Some(probe_all())
        }
    })
}

fn set_wifi_enabled(val: &str) {
    let ok = Command::new("busctl")
        .args([
            "set-property",
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
            "WirelessEnabled",
            "b",
            val,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        let state = if val == "true" { "on" } else { "off" };
        let _ = Command::new("nmcli")
            .args(["radio", "wifi", state])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn bt_adapter_path(path: &str) -> &str {
    if path.is_empty() {
        "/org/bluez/hci0"
    } else {
        path
    }
}

fn set_bt_enabled(adapter_path: &str, on: bool) {
    if on {
        let _ = Command::new("rfkill")
            .args(["unblock", "bluetooth"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let adapter = bt_adapter_path(adapter_path);
    let _ = Command::new("busctl")
        .args([
            "set-property",
            "org.bluez",
            adapter,
            "org.bluez.Adapter1",
            "Powered",
            "b",
            if on { "true" } else { "false" },
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn run_bt_device_op(current: &SystemState, address: &str, dbus_method: &str, cli_op: &str) {
    let dev_path = current
        .bluetooth
        .devices
        .iter()
        .find(|d| d.address == address || d.name == address)
        .map(|d| d.path.as_str())
        .filter(|p| !p.is_empty());

    if let Some(path) = dev_path {
        let ok = Command::new("busctl")
            .args(["call", "org.bluez", path, "org.bluez.Device1", dbus_method])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            return;
        }
    }
    let _ = Command::new("bluetoothctl")
        .args([cli_op, address])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn run_playerctl(player: &str, action: &str) {
    let mut cmd = Command::new("playerctl");
    if !player.is_empty() {
        cmd.arg(format!("--player={player}"));
    }
    let _ = cmd
        .arg(action)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn copy_global_ip(wl_copy_bin: &str) {
    let Ok(out) = Command::new("ip")
        .args(["-4", "-o", "addr", "show", "scope", "global"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let Some(ip) = parse_global_ipv4(&String::from_utf8_lossy(&out.stdout)) else {
        return;
    };
    if let Ok(mut child) = Command::new(wl_copy_bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(ip.as_bytes());
    }
    let _ = Command::new("notify-send")
        .args(["-a", "Network", "IP copied", &ip])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn parse_global_ipv4(output: &str) -> Option<String> {
    for line in output.lines() {
        let mut parts = line.split_whitespace();
        let _idx = parts.next()?;
        let iface = parts.next()?;
        if iface == "tailscale0" || iface.contains("docker") || iface.starts_with("br-") {
            continue;
        }
        while let Some(tok) = parts.next() {
            if tok == "inet"
                && let Some(cidr) = parts.next()
            {
                let ip = cidr.split('/').next().unwrap_or("");
                if !ip.is_empty() {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

// ── D-Bus JSON helpers ────────────────────────────────────────────────────────

fn busctl_json(args: &[&str]) -> Option<Value> {
    let out = Command::new("busctl").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let root: Value = serde_json::from_slice(&out.stdout).ok()?;
    root.get("data")?.get(0).cloned()
}

fn dbus_prop<'a>(props: &'a Value, key: &str) -> Option<&'a Value> {
    props.get(key)?.get("data")
}

fn dbus_str(props: &Value, key: &str) -> String {
    dbus_prop(props, key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn dbus_bool(props: &Value, key: &str) -> bool {
    dbus_prop(props, key).and_then(Value::as_bool).unwrap_or(false)
}

fn dbus_u64(props: &Value, key: &str) -> u64 {
    dbus_prop(props, key).and_then(Value::as_u64).unwrap_or(0)
}

fn dbus_i64(props: &Value, key: &str) -> i64 {
    dbus_prop(props, key).and_then(Value::as_i64).unwrap_or(0)
}

fn dbus_bytes_string(props: &Value, key: &str) -> String {
    let Some(arr) = dbus_prop(props, key).and_then(Value::as_array) else {
        return String::new();
    };
    let bytes: Vec<u8> = arr
        .iter()
        .filter_map(|v| v.as_u64().map(|n| n as u8))
        .collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

// ── Wi-Fi + VPN (NetworkManager) ─────────────────────────────────────────────

pub fn probe_wifi() -> WifiState {
    let Some(objects) = busctl_json(&[
        "call",
        "--json=short",
        "org.freedesktop.NetworkManager",
        "/org/freedesktop",
        "org.freedesktop.DBus.ObjectManager",
        "GetManagedObjects",
    ]) else {
        return WifiState::default();
    };
    parse_wifi_objects(&objects)
}

fn parse_wifi_objects(objects: &Value) -> WifiState {
    let Some(map) = objects.as_object() else {
        return WifiState::default();
    };

    let enabled = map
        .get("/org/freedesktop/NetworkManager")
        .and_then(|ifaces| ifaces.get("org.freedesktop.NetworkManager"))
        .is_some_and(|nm| dbus_bool(nm, "WirelessEnabled"));

    let mut available = false;
    let mut dev_path = String::new();
    let mut iface = String::new();
    let mut active_ap = String::new();
    let mut wifi_changing = false;
    let mut wired_connected = false;
    let mut vpn_name = String::new();
    let mut known_ssids: HashSet<String> = HashSet::new();

    for (path, ifaces) in map {
        if let Some(dev) = ifaces.get("org.freedesktop.NetworkManager.Device") {
            let dev_type = dbus_u64(dev, "DeviceType");
            let state = dbus_u64(dev, "State");
            let dev_iface = dbus_str(dev, "Interface");

            if dev_type == 1 && state == 100 {
                wired_connected = true;
            } else if dev_type == 2 && !available {
                available = true;
                dev_path = path.clone();
                iface = dev_iface.clone();
                wifi_changing = (40..=90).contains(&state);
                if let Some(w) = ifaces.get("org.freedesktop.NetworkManager.Device.Wireless") {
                    active_ap = dbus_str(w, "ActiveAccessPoint");
                }
            }

            if vpn_name.is_empty() && state == 100 && is_vpn_iface(&dev_iface) {
                vpn_name = dev_iface;
            }
        }

        if let Some(conn) = ifaces.get("org.freedesktop.NetworkManager.Settings.Connection") {
            let filename = dbus_str(conn, "Filename");
            if let Some(stem) = saved_connection_stem(&filename) {
                known_ssids.insert(stem.to_string());
                // Handle NM duplicate connection names like "nowifi 1" -> "nowifi".
                if let Some((base, suffix)) = stem.rsplit_once(' ')
                    && !base.is_empty()
                    && suffix.bytes().all(|b| b.is_ascii_digit())
                {
                    known_ssids.insert(base.to_string());
                }
            }
        }
    }

    let mut by_ssid: HashMap<String, WifiNet> = HashMap::new();
    for (path, ifaces) in map {
        let Some(ap) = ifaces.get("org.freedesktop.NetworkManager.AccessPoint") else {
            continue;
        };
        let ssid = dbus_bytes_string(ap, "Ssid");
        if ssid.is_empty() {
            continue;
        }
        let signal = dbus_u64(ap, "Strength").min(100) as i32;
        let flags = dbus_u64(ap, "Flags");
        let wpa = dbus_u64(ap, "WpaFlags");
        let rsn = dbus_u64(ap, "RsnFlags");
        let secure = (flags & 1) != 0 || wpa != 0 || rsn != 0;
        let connected = !active_ap.is_empty() && path == &active_ap;
        let known = connected || known_ssids.contains(&ssid);

        by_ssid
            .entry(ssid.clone())
            .and_modify(|e| {
                if signal > e.signal {
                    e.signal = signal;
                    e.icon = wifi_signal_icon(signal).into();
                }
                e.connected |= connected;
                e.known |= known;
                e.secure |= secure;
            })
            .or_insert_with(|| WifiNet {
                name: ssid,
                signal,
                connected,
                known,
                secure,
                changing: false,
                icon: wifi_signal_icon(signal).into(),
            });
    }

    let mut networks: Vec<WifiNet> = by_ssid.into_values().collect();
    networks.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.known.cmp(&a.known))
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.name.cmp(&b.name))
    });

    if wifi_changing
        && let Some(first) = networks.iter_mut().find(|n| n.connected)
    {
        first.changing = true;
    }

    let active_net = networks.iter().find(|n| n.connected);
    let active = active_net.map(|n| n.name.clone()).unwrap_or_default();
    let strength = active_net.map(|n| n.signal).unwrap_or(0);

    let label = if wired_connected {
        "Ethernet".into()
    } else if !active.is_empty() {
        active.clone()
    } else if enabled {
        "Not connected".into()
    } else {
        "Off".into()
    };

    let icon = if wired_connected {
        "lan"
    } else if !enabled {
        "signal_wifi_off"
    } else if active.is_empty() {
        "signal_wifi_statusbar_not_connected"
    } else {
        wifi_signal_icon(strength)
    }
    .into();

    WifiState {
        available,
        enabled,
        dev_path,
        iface,
        active,
        label,
        icon,
        vpn_name,
        networks,
    }
}

fn is_vpn_iface(iface: &str) -> bool {
    if iface.is_empty() || iface == "tailscale0" {
        return false;
    }
    let low = iface.to_ascii_lowercase();
    low.contains("tun") || low.contains("wg") || low.contains("sing") || low.contains("throne")
}

fn saved_connection_stem(filename: &str) -> Option<&str> {
    let base = filename.rsplit('/').next()?;
    let stem = base.strip_suffix(".nmconnection").unwrap_or(base);
    if stem.is_empty() { None } else { Some(stem) }
}

fn wifi_signal_icon(signal: i32) -> &'static str {
    if signal > 75 {
        "signal_wifi_4_bar"
    } else if signal > 50 {
        "network_wifi_3_bar"
    } else if signal > 25 {
        "network_wifi_2_bar"
    } else {
        "network_wifi_1_bar"
    }
}

// ── Bluetooth (BlueZ) ────────────────────────────────────────────────────────

pub fn probe_bluetooth() -> BluetoothState {
    let Some(objects) = busctl_json(&[
        "call",
        "--json=short",
        "org.bluez",
        "/",
        "org.freedesktop.DBus.ObjectManager",
        "GetManagedObjects",
    ]) else {
        return BluetoothState::default();
    };
    parse_bluetooth_objects(&objects)
}

fn parse_bluetooth_objects(objects: &Value) -> BluetoothState {
    let Some(map) = objects.as_object() else {
        return BluetoothState::default();
    };

    let mut available = false;
    let mut enabled = false;
    let mut adapter_path = String::new();
    let mut devices = Vec::new();

    for (path, ifaces) in map {
        if let Some(adapter) = ifaces.get("org.bluez.Adapter1")
            && !available
        {
            available = true;
            enabled = dbus_bool(adapter, "Powered");
            adapter_path = path.clone();
        }
        if let Some(dev) = ifaces.get("org.bluez.Device1") {
            let name = {
                let n = dbus_str(dev, "Name");
                if n.is_empty() {
                    dbus_str(dev, "Alias")
                } else {
                    n
                }
            };
            if name.is_empty() {
                continue;
            }
            let address = dbus_str(dev, "Address");
            let paired = dbus_bool(dev, "Paired");
            let connected = dbus_bool(dev, "Connected");
            let icon = bt_device_icon(&dbus_str(dev, "Icon")).into();
            let battery = ifaces
                .get("org.bluez.Battery1")
                .and_then(|b| dbus_prop(b, "Percentage"))
                .and_then(Value::as_u64);
            let label = match (connected, battery) {
                (true, Some(pct)) => format!("{name} · {pct}%"),
                _ => name.clone(),
            };
            devices.push(BtDevice {
                name,
                label,
                address,
                path: path.clone(),
                paired,
                connected,
                pairing: false,
                connecting: false,
                icon,
            });
        }
    }

    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let any_connected = devices.iter().any(|d| d.connected);
    let icon = if !enabled {
        "bluetooth_disabled"
    } else if any_connected {
        "bluetooth_connected"
    } else {
        "bluetooth"
    }
    .into();

    BluetoothState {
        available,
        enabled,
        starting: false,
        adapter_path,
        icon,
        power_error: String::new(),
        devices,
    }
}

fn bt_device_icon(raw: &str) -> &'static str {
    if raw.contains("headset") || raw.contains("headphone") {
        "headphones"
    } else if raw.contains("audio") {
        "speaker"
    } else if raw.contains("mouse") {
        "mouse"
    } else if raw.contains("keyboard") {
        "keyboard"
    } else if raw.contains("phone") {
        "smartphone"
    } else if raw.contains("gaming") || raw.contains("joystick") {
        "stadia_controller"
    } else if raw.contains("computer") {
        "computer"
    } else {
        "bluetooth"
    }
}

// ── Power Profiles & Battery (UPower) ────────────────────────────────────────

pub fn probe_power() -> PowerState {
    let Some(props) = busctl_json(&[
        "call",
        "--json=short",
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
        "org.freedesktop.DBus.Properties",
        "GetAll",
        "s",
        "org.freedesktop.UPower.PowerProfiles",
    ]) else {
        return PowerState::default();
    };
    parse_power_props(&props)
}

fn parse_power_props(props: &Value) -> PowerState {
    let active_raw = dbus_str(props, "ActiveProfile");
    let advertised: HashSet<String> = dbus_prop(props, "Profiles")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|p| dbus_str(p, "Profile"))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let specs = [
        ("power-saver", "silent", "Silent", "low-power · 2.0 GHz", "eco"),
        ("balanced", "balanced", "Balanced", "balanced · boost", "balance"),
        (
            "performance",
            "performance",
            "Performance",
            "performance · max",
            "bolt",
        ),
    ];

    let modes: Vec<PowerMode> = specs
        .iter()
        .filter(|&&(dbus_name, ..)| advertised.is_empty() || advertised.contains(dbus_name))
        .map(|&(dbus_name, key, name, detail, icon)| PowerMode {
            key: key.into(),
            name: name.into(),
            detail: detail.into(),
            icon: icon.into(),
            active: active_raw == dbus_name,
        })
        .collect();

    let (active_name, active_icon) = modes
        .iter()
        .find(|m| m.active)
        .or_else(|| modes.iter().find(|m| m.key == "balanced"))
        .or_else(|| modes.first())
        .map(|m| (m.name.clone(), m.icon.clone()))
        .unwrap_or_else(|| ("Balanced".into(), "balance".into()));

    PowerState {
        available: !modes.is_empty(),
        active_name,
        active_icon,
        modes,
    }
}

pub fn probe_battery() -> String {
    let Some(props) = busctl_json(&[
        "call",
        "--json=short",
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.DBus.Properties",
        "GetAll",
        "s",
        "org.freedesktop.UPower.Device",
    ]) else {
        return String::new();
    };
    if !dbus_bool(&props, "IsPresent") && dbus_u64(&props, "Type") != 2 {
        return String::new();
    }
    let state = dbus_u64(&props, "State");
    let to_empty = dbus_i64(&props, "TimeToEmpty");
    let to_full = dbus_i64(&props, "TimeToFull");
    format_battery_status(state, to_empty, to_full)
}

fn format_battery_status(state: u64, time_to_empty: i64, time_to_full: i64) -> String {
    let fmt_secs = |secs: i64| -> String {
        if secs <= 0 {
            return String::new();
        }
        let h = secs / 3600;
        let m = ((secs % 3600) + 30) / 60;
        if h > 0 {
            format!("{h}h {m}m")
        } else {
            format!("{m}m")
        }
    };
    match state {
        4 => "Fully charged".into(),
        1 | 5 => {
            let left = fmt_secs(time_to_full);
            if left.is_empty() {
                "Charging".into()
            } else {
                format!("Charging · full in {left}")
            }
        }
        2 => {
            let left = fmt_secs(time_to_empty);
            if left.is_empty() {
                "On battery".into()
            } else {
                format!("{left} remaining")
            }
        }
        _ => "Plugged in".into(),
    }
}

// ── Media (MPRIS via playerctl) ──────────────────────────────────────────────

pub fn probe_media() -> MediaState {
    let Ok(out) = Command::new("playerctl")
        .args([
            "-a",
            "metadata",
            "--format",
            "{{status}}\t{{title}}\t{{artist}}\t{{playerName}}",
        ])
        .output()
    else {
        return MediaState::default();
    };
    if !out.status.success() {
        return MediaState::default();
    }
    parse_playerctl(&String::from_utf8_lossy(&out.stdout))
}

fn parse_playerctl(output: &str) -> MediaState {
    let mut fallback: Option<MediaState> = None;
    for line in output.lines() {
        let mut cols = line.splitn(4, '\t');
        let status = cols.next().unwrap_or("").trim();
        let title = cols.next().unwrap_or("").trim();
        let artist = cols.next().unwrap_or("").trim();
        let player = cols.next().unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        let playing = status.eq_ignore_ascii_case("Playing");
        let entry = MediaState {
            active: true,
            playing,
            title: title.to_string(),
            artist: if artist.is_empty() {
                player.to_string()
            } else {
                artist.to_string()
            },
            player: player.to_string(),
        };
        if playing {
            return entry;
        }
        if fallback.is_none() {
            fallback = Some(entry);
        }
    }
    fallback.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_action_debug_redacts_password() {
        let action = SystemAction::WifiConnect {
            ssid: "Example".into(),
            psk: Some(WifiPassword("synthetic-test-secret".into())),
        };
        assert!(!format!("{action:?}").contains("synthetic-test-secret"));
    }

    #[test]
    fn parses_global_ipv4_skipping_tailscale_and_docker() {
        let sample = "\
2: wlp1s0    inet 192.168.1.42/24 brd 192.168.1.255 scope global dynamic noprefixroute wlp1s0
3: tailscale0 inet 100.64.0.1/32 scope global tailscale0
4: docker0   inet 172.17.0.1/16 scope global docker0";
        assert_eq!(parse_global_ipv4(sample).as_deref(), Some("192.168.1.42"));

        let ts_first = "\
3: tailscale0 inet 100.64.0.1/32 scope global tailscale0
4: br-abc123 inet 172.18.0.1/16 scope global br-abc123
5: eth0      inet 10.0.0.5/24 scope global eth0";
        assert_eq!(parse_global_ipv4(ts_first).as_deref(), Some("10.0.0.5"));
    }

    #[test]
    fn formats_battery_status_matching_upower_states() {
        assert_eq!(format_battery_status(4, 0, 0), "Fully charged");
        assert_eq!(format_battery_status(1, 0, 3900), "Charging · full in 1h 5m");
        assert_eq!(format_battery_status(2, 1800, 0), "30m remaining");
        assert_eq!(format_battery_status(2, 0, 0), "On battery");
        assert_eq!(format_battery_status(0, 0, 0), "Plugged in");
    }

    #[test]
    fn parses_playerctl_preferring_playing_player() {
        let sample = "Paused\tOld Song\tArtist A\tfirefox\nPlaying\tLive Track\tArtist B\tspotify\n";
        let media = parse_playerctl(sample);
        assert!(media.active);
        assert!(media.playing);
        assert_eq!(media.title, "Live Track");
        assert_eq!(media.artist, "Artist B");
        assert_eq!(media.player, "spotify");
    }

    #[test]
    fn parses_wifi_and_bluetooth_dbus_json() {
        let nm: Value = serde_json::from_str(
            r#"{
                "/org/freedesktop/NetworkManager": {
                    "org.freedesktop.NetworkManager": {
                        "WirelessEnabled": {"type": "b", "data": true}
                    }
                },
                "/org/freedesktop/NetworkManager/Devices/2": {
                    "org.freedesktop.NetworkManager.Device": {
                        "DeviceType": {"type": "u", "data": 2},
                        "State": {"type": "u", "data": 100},
                        "Interface": {"type": "s", "data": "wlp1s0"}
                    },
                    "org.freedesktop.NetworkManager.Device.Wireless": {
                        "ActiveAccessPoint": {"type": "o", "data": "/ap/1"}
                    }
                },
                "/org/freedesktop/NetworkManager/Devices/9": {
                    "org.freedesktop.NetworkManager.Device": {
                        "DeviceType": {"type": "u", "data": 16},
                        "State": {"type": "u", "data": 100},
                        "Interface": {"type": "s", "data": "throne-tun"}
                    }
                },
                "/org/freedesktop/NetworkManager/Settings/1": {
                    "org.freedesktop.NetworkManager.Settings.Connection": {
                        "Filename": {"type": "s", "data": "/etc/NetworkManager/system-connections/Home 1.nmconnection"}
                    }
                },
                "/ap/1": {
                    "org.freedesktop.NetworkManager.AccessPoint": {
                        "Ssid": {"type": "ay", "data": [72, 111, 109, 101]},
                        "Strength": {"type": "y", "data": 80},
                        "Flags": {"type": "u", "data": 1},
                        "WpaFlags": {"type": "u", "data": 0},
                        "RsnFlags": {"type": "u", "data": 392}
                    }
                }
            }"#,
        )
        .unwrap();
        let wifi = parse_wifi_objects(&nm);
        assert!(wifi.available && wifi.enabled);
        assert_eq!(wifi.active, "Home");
        assert_eq!(wifi.vpn_name, "throne-tun");
        assert_eq!(wifi.networks.len(), 1);
        assert!(wifi.networks[0].connected && wifi.networks[0].known && wifi.networks[0].secure);

        let bt: Value = serde_json::from_str(
            r#"{
                "/org/bluez/hci0": {
                    "org.bluez.Adapter1": {"Powered": {"type": "b", "data": true}}
                },
                "/org/bluez/hci0/dev_1": {
                    "org.bluez.Device1": {
                        "Name": {"type": "s", "data": "Headset"},
                        "Address": {"type": "s", "data": "AA:BB:CC:DD:EE:01"},
                        "Icon": {"type": "s", "data": "audio-headset"},
                        "Paired": {"type": "b", "data": true},
                        "Connected": {"type": "b", "data": true}
                    },
                    "org.bluez.Battery1": {
                        "Percentage": {"type": "y", "data": 85}
                    }
                }
            }"#,
        )
        .unwrap();
        let parsed_bt = parse_bluetooth_objects(&bt);
        assert!(parsed_bt.available && parsed_bt.enabled);
        assert_eq!(parsed_bt.devices[0].display_name(), "Headset · 85%");
        assert_eq!(parsed_bt.devices[0].icon, "headphones");
    }
}
