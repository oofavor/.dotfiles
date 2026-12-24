use crate::config::AppConfig;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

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
    WifiConnect {
        ssid: String,
        psk: Option<WifiPassword>,
    },
    WifiDisconnect,
    CopyIp,
    BtToggle,
    BtEnable,
    BtDiscover(bool),
    BtConnect {
        address: String,
    },
    BtDisconnect {
        address: String,
    },
    BtPair {
        address: String,
    },
    PowerSet(String),
    MediaTogglePlaying,
    MediaPrevious,
    MediaNext,
}

#[derive(Clone, Copy)]
pub enum Subsystem { Wifi, Bluetooth, Power, Media }

impl SystemAction {
    pub fn subsystem(&self) -> Subsystem {
        match self {
            Self::WifiToggle | Self::WifiEnable | Self::WifiScan(_) | Self::WifiConnect { .. }
            | Self::WifiDisconnect | Self::CopyIp => Subsystem::Wifi,
            Self::BtToggle | Self::BtEnable | Self::BtDiscover(_) | Self::BtConnect { .. }
            | Self::BtDisconnect { .. } | Self::BtPair { .. } => Subsystem::Bluetooth,
            Self::PowerSet(_) => Subsystem::Power,
            Self::MediaPrevious | Self::MediaNext | Self::MediaTogglePlaying => Subsystem::Media,
        }
    }
}

impl Subsystem {
    pub fn merge(self, current: &SystemState, update: SystemState) -> SystemState {
        let mut next = current.clone();
        match self {
            Self::Wifi => next.wifi = update.wifi,
            Self::Bluetooth => next.bluetooth = update.bluetooth,
            Self::Power => next.power = update.power,
            Self::Media => next.media = update.media,
        }
        next
    }

    pub fn refresh(self, mut state: SystemState) -> SystemState {
        match self {
            Self::Wifi => state.wifi = probe_wifi(),
            Self::Bluetooth => state.bluetooth = probe_bluetooth(),
            Self::Power => state.power = probe_power(),
            Self::Media => state.media = probe_media(),
        }
        state
    }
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

/// Only the acted-on subsystem is refreshed. Merge that field into the latest
/// snapshot, not the unrelated fields carried over from `current`. `Ok(None)`
/// means no state update; `Err(())` includes failed or unconfirmed changes.
pub fn execute(
    action: &SystemAction,
    cfg: &AppConfig,
    current: &SystemState,
    cancelled: impl Fn() -> bool,
) -> Result<Option<SystemState>, ()> {
    let mut next = current.clone();
    match action {
        SystemAction::WifiToggle | SystemAction::WifiEnable => {
            let on = matches!(action, SystemAction::WifiEnable) || !current.wifi.enabled;
            run(
                "busctl",
                &[
                    "set-property",
                    "org.freedesktop.NetworkManager",
                    "/org/freedesktop/NetworkManager",
                    "org.freedesktop.NetworkManager",
                    "WirelessEnabled",
                    "b",
                    boolean(on),
                ],
                SHORT,
            )
            .or_else(|_| {
                run(
                    "nmcli",
                    &["radio", "wifi", if on { "on" } else { "off" }],
                    SHORT,
                )
            })?;
            next.wifi = readback(probe_wifi, |w| w.available && w.enabled == on)?;
        }
        SystemAction::WifiScan(false) => return Ok(None), // RequestScan is one-shot.
        SystemAction::WifiScan(true) => {
            let path = &current.wifi.dev_path;
            if path.is_empty() { return Err(()); }
            let last_scan = || {
                let bytes = output("busctl", &["get-property", "org.freedesktop.NetworkManager", path,
                    "org.freedesktop.NetworkManager.Device.Wireless", "LastScan"]).ok()?;
                std::str::from_utf8(&bytes).ok()?.split_whitespace().nth(1)?.parse::<i64>().ok()
            };
            let before = last_scan().ok_or(())?;
            if cancelled() { return Ok(None); }
            run(
                "busctl",
                &[
                    "call",
                    "org.freedesktop.NetworkManager",
                    path,
                    "org.freedesktop.NetworkManager.Device.Wireless",
                    "RequestScan",
                    "a{sv}",
                    "0",
                ],
                SHORT,
            )?;
            // RequestScan acknowledges submission, not availability of fresh APs.
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if cancelled() { return Ok(None); }
                if last_scan().is_some_and(|stamp| stamp > before) { break; }
                if Instant::now() >= deadline { return Err(()); }
                std::thread::sleep(Duration::from_millis(250));
            }
            next.wifi = readback(probe_wifi, |w| w.available && w.enabled)?;
        }
        SystemAction::WifiConnect { ssid, psk } => {
            if ssid.is_empty() {
                return Err(());
            }
            let mut cmd = Command::new("nmcli");
            cmd.args(["--wait", "30"]);
            // Never place a password in argv, the environment or diagnostics.
            let input = match psk {
                Some(secret) => {
                    cmd.arg("--ask");
                    if secret.0.len() > 4095 || secret.0.contains(['\r', '\n']) {
                        return Err(());
                    }
                    Some(format!("{}\n", secret.0))
                }
                None => None,
            };
            cmd.args(["device", "wifi", "connect", ssid]);
            if !current.wifi.iface.is_empty() {
                cmd.args(["ifname", &current.wifi.iface]);
            }
            command(&mut cmd, 32, input.as_deref(), false, || false)?;
            next.wifi = readback(probe_wifi, |w| w.enabled && w.active == *ssid)?;
        }
        SystemAction::WifiDisconnect => {
            let iface = &current.wifi.iface;
            if iface.is_empty() {
                return Err(());
            }
            run("nmcli", &["--wait", "8", "device", "disconnect", iface], 10)?;
            next.wifi = readback(probe_wifi, |w| {
                w.available && w.iface == *iface && w.active.is_empty()
            })?;
        }
        SystemAction::CopyIp => {
            copy_global_ip(&cfg.wl_copy_bin)?;
            return Ok(None);
        }
        SystemAction::BtToggle | SystemAction::BtEnable => {
            let on = matches!(action, SystemAction::BtEnable) || !current.bluetooth.enabled;
            if on {
                // Optional: some hosts have no rfkill or no permission to unblock.
                let _ = run("rfkill", &["unblock", "bluetooth"], SHORT);
            }
            let mut path = current.bluetooth.adapter_path.clone();
            if path.is_empty() {
                path = readback(probe_bluetooth, |b| b.available)?.adapter_path;
            }
            run(
                "busctl",
                &[
                    "set-property",
                    "org.bluez",
                    &path,
                    "org.bluez.Adapter1",
                    "Powered",
                    "b",
                    boolean(on),
                ],
                SHORT,
            )?;
            next.bluetooth = readback(probe_bluetooth, |b| {
                b.available && b.adapter_path == path && b.enabled == on
            })?;
        }
        SystemAction::BtDiscover(on) => {
            // BlueZ releases discovery when the requesting D-Bus client exits.
            // Keep one bounded client alive; stopping must release OUR session.
            if !*on || cancelled() { return Ok(None); }
            let result = command(
                Command::new("bluetoothctl").args(["--timeout", "5", "scan", "on"]),
                7,
                None,
                false,
                &cancelled,
            );
            if cancelled() {
                return Ok(None);
            }
            result?;
            next.bluetooth = readback(probe_bluetooth, |b| b.available && b.enabled)?;
        }
        SystemAction::BtConnect { address }
        | SystemAction::BtDisconnect { address }
        | SystemAction::BtPair { address } => {
            let pair = matches!(action, SystemAction::BtPair { .. });
            let connect = !matches!(action, SystemAction::BtDisconnect { .. });
            next.bluetooth = bt_device_action(&current.bluetooth, address, pair, connect)?;
        }
        SystemAction::PowerSet(key) => {
            let (profile, mode) = match key.to_ascii_lowercase().as_str() {
                "silent" | "power-saver" | "saver" => ("power-saver", "silent"),
                "performance" | "perf" => ("performance", "performance"),
                "balanced" => ("balanced", "balanced"),
                _ => return Err(()),
            };
            run(
                "busctl",
                &[
                    "set-property",
                    "org.freedesktop.UPower.PowerProfiles",
                    "/org/freedesktop/UPower/PowerProfiles",
                    "org.freedesktop.UPower.PowerProfiles",
                    "ActiveProfile",
                    "s",
                    profile,
                ],
                SHORT,
            )?;
            next.power = readback(probe_power, |p| {
                p.modes.iter().any(|m| m.key == mode && m.active)
            })?;
        }
        SystemAction::MediaPrevious | SystemAction::MediaTogglePlaying | SystemAction::MediaNext => {
            let toggle = matches!(action, SystemAction::MediaTogglePlaying);
            let mut cmd = Command::new("playerctl");
            if !current.media.player.is_empty() {
                cmd.arg(format!("--player={}", current.media.player));
            }
            cmd.arg(if toggle { "play-pause" } else if matches!(action, SystemAction::MediaPrevious) { "previous" } else { "next" });
            command(&mut cmd, SHORT, None, false, || false)?;
            // Next can legitimately leave metadata unchanged (repeat, streams).
            next.media = readback(
                || probe_player(&current.media.player),
                |m| m.active && (!toggle || m.playing != current.media.playing),
            )?;
        }
    }
    Ok(Some(next))
}

fn boolean(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

// Give asynchronous properties a brief chance to settle without repeating the
// action. A slow/failed probe consumes the grace period, not another full cycle.
fn readback<T>(mut probe: impl FnMut() -> T, confirmed: impl Fn(&T) -> bool) -> Result<T, ()> {
    let deadline = Instant::now() + Duration::from_millis(650);
    loop {
        let state = probe();
        if confirmed(&state) {
            return Ok(state);
        }
        if Instant::now() >= deadline {
            return Err(());
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn valid_bt_address(address: &str) -> bool {
    address.len() == 17
        && address
            .split(':')
            .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn bt_device<'a>(bt: &'a BluetoothState, address: &str) -> Option<&'a BtDevice> {
    if !valid_bt_address(address) {
        return None;
    }
    bt.devices
        .iter()
        .find(|d| d.address.eq_ignore_ascii_case(address))
}

fn bt_device_action(
    current: &BluetoothState,
    address: &str,
    pair: bool,
    connect: bool,
) -> Result<BluetoothState, ()> {
    // Never hand a display name to bluetoothctl, or re-pair an existing bond:
    // recent bluetoothctl versions remove the bond first when asked to pair.
    if !valid_bt_address(address) {
        return Err(());
    }
    let live = probe_bluetooth();
    let dev = bt_device(&live, address).ok_or(())?;
    if !live.enabled
        || (!current.adapter_path.is_empty() && current.adapter_path != live.adapter_path)
    {
        return Err(());
    }
    let path = &dev.path;
    let verify = |require_connection: bool| {
        readback(probe_bluetooth, |b| {
            b.enabled
                && b.adapter_path == live.adapter_path
                && bt_device(b, address).is_some_and(|d| {
                    d.path == *path
                        && (!pair || d.paired)
                        && (!require_connection || d.connected == connect)
                })
        })
    };
    let mut connected = dev.connected;
    if pair {
        if !dev.paired {
            run(
                "bluetoothctl",
                &["--timeout", "25", "pair", &dev.address],
                27,
            )?;
            let paired = verify(false)?;
            connected = bt_device(&paired, address).ok_or(())?.connected;
        }
        run(
            "busctl",
            &[
                "set-property",
                "org.bluez",
                path,
                "org.bluez.Device1",
                "Trusted",
                "b",
                "true",
            ],
            SHORT,
        )?;
    }
    if connected != connect {
        let method = if connect { "Connect" } else { "Disconnect" };
        run(
            "busctl",
            &["call", "org.bluez", path, "org.bluez.Device1", method],
            15,
        )?;
    }
    verify(true)
}

const SHORT: u64 = 3;

pub(crate) fn run(bin: &str, args: &[&str], seconds: u64) -> Result<(), ()> {
    command(Command::new(bin).args(args), seconds, None, false, || false).map(drop)
}

pub(crate) fn output(bin: &str, args: &[&str]) -> Result<Vec<u8>, ()> {
    command(Command::new(bin).args(args), SHORT, None, true, || false)
}

pub(crate) fn clip_command(bin: &str, action: &str, id: &str) -> Result<Vec<u8>, ()> {
    command(Command::new(bin).arg(action), SHORT, Some(id), action == "decode", || false)
}

// Drain large ObjectManager replies concurrently: waiting first can deadlock on
// a full pipe. Also bound EOF waits in case a descendant inherited stdout.
fn command(
    cmd: &mut Command,
    seconds: u64,
    input: Option<&str>,
    capture: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, ()> {
    // A single small write fits even if the child never reads stdin (Linux PIPE_BUF).
    if input.is_some_and(|s| s.len() > 4096) {
        return Err(());
    }
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(if capture {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ())?;
    let result = (|| {
        let (tx, rx) = mpsc::channel();
        if let Some(stdout) = child.stdout.take() {
            thread::Builder::new()
                .spawn(move || {
                    let mut bytes = Vec::new();
                    const LIMIT: u64 = 16 * 1024 * 1024;
                    if stdout.take(LIMIT + 1).read_to_end(&mut bytes).is_ok()
                        && bytes.len() <= LIMIT as usize
                    {
                        let _ = tx.send(bytes);
                    }
                })
                .map_err(|_| ())?;
        }
        if let Some(data) = input {
            child
                .stdin
                .take()
                .ok_or(())?
                .write_all(data.as_bytes())
                .map_err(|_| ())?;
        }
        loop {
            if cancelled() || Instant::now() >= deadline {
                return Err(());
            }
            if let Some(status) = child.try_wait().map_err(|_| ())? {
                if !status.success() {
                    return Err(());
                }
                return if capture {
                    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .map_err(|_| ())
                } else {
                    Ok(Vec::new())
                };
            }
            thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn copy_global_ip(wl_copy_bin: &str) -> Result<(), ()> {
    let bytes = output("ip", &["-4", "-o", "addr", "show", "scope", "global"])?;
    let ip = parse_global_ipv4(&String::from_utf8_lossy(&bytes)).ok_or(())?;
    command(
        &mut Command::new(wl_copy_bin),
        SHORT,
        Some(&ip),
        false,
        || false,
    )?;
    let _ = run("notify-send", &["-a", "Network", "IP copied", &ip], SHORT);
    Ok(())
}

fn parse_global_ipv4(output: &str) -> Option<String> {
    for line in output.lines() {
        let mut parts = line.split_whitespace();
        let Some(iface) = parts.nth(1) else {
            continue;
        };
        if iface == "tailscale0" || iface.contains("docker") || iface.starts_with("br-") {
            continue;
        }
        while let Some(tok) = parts.next() {
            if tok == "inet"
                && let Some(cidr) = parts.next()
            {
                let ip = cidr.split('/').next().unwrap_or("");
                if let Ok(ip) = ip.parse::<std::net::Ipv4Addr>() {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

// ── D-Bus JSON helpers ────────────────────────────────────────────────────────

fn busctl_json(args: &[&str]) -> Option<Value> {
    let out = output("busctl", args).ok()?;
    let root: Value = serde_json::from_slice(&out).ok()?;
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
    dbus_prop(props, key)
        .and_then(Value::as_bool)
        .unwrap_or(false)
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
    String::from_utf8_lossy(&bytes).into_owned()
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

    let Some(enabled) = map
        .get("/org/freedesktop/NetworkManager")
        .and_then(|ifaces| ifaces.get("org.freedesktop.NetworkManager"))
        .and_then(|nm| dbus_prop(nm, "WirelessEnabled"))
        .and_then(Value::as_bool)
    else {
        return WifiState::default();
    };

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

    if wifi_changing && let Some(first) = networks.iter_mut().find(|n| n.connected) {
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

    // A missing Powered/Connected property is not evidence that an off or
    // disconnect request succeeded. Never mix devices from different adapters.
    let Some((adapter_path, enabled)) = map.iter().find_map(|(path, ifaces)| {
        let adapter = ifaces.get("org.bluez.Adapter1")?;
        Some((path.clone(), dbus_prop(adapter, "Powered")?.as_bool()?))
    }) else {
        return BluetoothState::default();
    };
    let mut devices = Vec::new();
    for (path, ifaces) in map {
        if let Some(dev) = ifaces.get("org.bluez.Device1") {
            if path.rsplit_once('/').map(|(parent, _)| parent) != Some(adapter_path.as_str()) {
                continue;
            }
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
            if !valid_bt_address(&address) {
                continue;
            }
            let Some(paired) = dbus_prop(dev, "Paired").and_then(Value::as_bool) else {
                continue;
            };
            let Some(connected) = dbus_prop(dev, "Connected").and_then(Value::as_bool) else {
                continue;
            };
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
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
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
        available: true,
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
        (
            "power-saver",
            "silent",
            "Silent",
            "Power saver",
            "eco",
        ),
        (
            "balanced",
            "balanced",
            "Balanced",
            "Balanced power use",
            "balance",
        ),
        (
            "performance",
            "performance",
            "Performance",
            "Prefer performance",
            "bolt",
        ),
    ];

    let modes: Vec<PowerMode> = specs
        .iter()
        .filter(|&&(dbus_name, ..)| advertised.contains(dbus_name))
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
        .map(|m| (m.name.clone(), m.icon.clone()))
        .unwrap_or_default();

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
    let detail = format_battery_status(state, to_empty, to_full);
    match dbus_prop(&props, "Percentage").and_then(Value::as_f64) {
        Some(pct) => format!("{pct:.0}% · {detail}"),
        None => detail,
    }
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
    probe_player("")
}

fn probe_player(player: &str) -> MediaState {
    let selector = if player.is_empty() {
        "-a".to_owned()
    } else {
        format!("--player={player}")
    };
    let Ok(out) = output(
        "playerctl",
        &[
            &selector,
            "metadata",
            "--format",
            "{{status}}\t{{title}}\t{{artist}}\t{{playerName}}",
        ],
    ) else {
        return MediaState::default();
    };
    parse_playerctl(&String::from_utf8_lossy(&out))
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
        assert_eq!(
            format_battery_status(1, 0, 3900),
            "Charging · full in 1h 5m"
        );
        assert_eq!(format_battery_status(2, 1800, 0), "30m remaining");
        assert_eq!(format_battery_status(2, 0, 0), "On battery");
        assert_eq!(format_battery_status(0, 0, 0), "Plugged in");
    }

    #[test]
    fn parses_playerctl_preferring_playing_player() {
        let sample =
            "Paused\tOld Song\tArtist A\tfirefox\nPlaying\tLive Track\tArtist B\tspotify\n";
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

#[cfg(test)]
mod action_tests {
    use super::*;

    #[test]
    fn bluetooth_completion_cannot_roll_back_other_devices() {
        let mut current = SystemState::default();
        current.wifi.active = "new".into();
        current.media.playing = true;
        let mut stale = SystemState::default();
        stale.bluetooth.enabled = true;
        let next = SystemAction::BtEnable.subsystem().merge(&current, stale);
        assert!(next.bluetooth.enabled && next.media.playing);
        assert_eq!(next.wifi.active, "new");
    }

    #[test]
    fn bluetooth_rejects_names_and_invalid_addresses_before_io() {
        assert!(valid_bt_address("01:23:45:67:89:AB"));
        for id in ["Headset", "", "01:23:45:67:89:GG", "00:00:00:00:00"] {
            assert!(bt_device_action(&Default::default(), id, true, true).is_err());
        }
    }

    #[test]
    fn failed_and_missing_commands_cannot_report_success() {
        assert!(run("/nonexistent/dasi-test", &[], 1).is_err());
        assert!(output("sh", &["-c", "printf partial; exit 1"]).is_err());
        assert!(command(Command::new("sh").args(["-c", "exec sleep 2"]), 1, None, false, || true).is_err());
    }
}

#[test]
fn power_requires_advertised_profiles_and_explicit_active_state() {
    let missing = parse_power_props(&serde_json::json!({}));
    assert!(!missing.available && missing.modes.is_empty() && missing.active_name.is_empty());
    let unknown = parse_power_props(&serde_json::json!({
        "Profiles": {"data": [{"Profile": {"data": "balanced"}}]}
    }));
    assert_eq!(unknown.modes.len(), 1);
    assert!(!unknown.modes[0].active && unknown.active_name.is_empty());
}
