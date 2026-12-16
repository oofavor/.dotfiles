import QtQuick
import Quickshell
import Quickshell.Bluetooth
import qs.common
import qs.services

QtObject {
    id: controls

    required property string section
    required property string action
    required property string filter
    signal passwordRequested(var network)

    readonly property var themeSwatches: ({
        mono:  { bg: "#1a1918", fg: "#dcd7cb", accent: "#ff6048" },
        paper: { bg: "#f2efe8", fg: "#1d1c1a", accent: "#ba3119" },
        ember: { bg: "#0c0d0f", fg: "#efeff2", accent: "#ff8066" },
        iris:  { bg: "#0c0d0f", fg: "#efeff2", accent: "#b6a0ff" }
    })

    readonly property var sections: [
        { key: "wifi", alias: "w", title: "Wi-Fi", icon: Network.icon, status: Network.wifiDevice ? Network.active?.name || Network.label : "Unavailable" },
        { key: "bluetooth", alias: "bt", title: "Bluetooth", icon: BluetoothService.icon, status: BluetoothService.powerError || BluetoothService.label },
        { key: "power", alias: "p", title: "Power", icon: PowerMode.activeMode.icon || "bolt", status: PowerMode.activeMode.name },
        { key: "display", alias: "d", title: "Display", icon: "monitor", status: !Display.available ? "Night light" : Display.choice ? Display.hz(Display.choice) + " Hz" : "Auto" },
        { key: "audio", alias: "a", title: "Audio", icon: "graphic_eq", status: Audio.deviceName },
        { key: "theme", alias: "t", title: "Themes", icon: "palette", status: Theme.schemes.find(t => t.id === Theme.currentThemeId)?.name ?? "" },
        { key: "tms", alias: "tms", title: "Projects & tmux", icon: "terminal", status: "Sessions and directories" },
        { key: "ssh", alias: "ssh", title: "SSH & Tailscale", icon: "dns", status: "Hosts and tailnet peers" },
        { key: "notifications", alias: "n", title: "Notifications", icon: Notifs.unread.length ? "mark_email_unread" : "notifications", status: Privacy.screen ? "Hidden while sharing" : Notifs.unread.length ? Notifs.unread.length + " unread" : Notifs.count ? Notifs.count + " in inbox" : "All caught up" }
    ]

    readonly property var commands: actions(section)
    readonly property string parentQuery: action ? "@" + section + " " : section ? "@" : ""
    readonly property bool scanning: section === "wifi" && action === "connect" && Network.wifiEnabled
    readonly property bool discovering: section === "bluetooth" && action === "pair" && BluetoothService.enabled

    onScanningChanged: Network.setScanning(scanning)
    onDiscoveringChanged: BluetoothService.setDiscovering(discovering)
    Component.onDestruction: {
        if (scanning) Network.setScanning(false);
        if (discovering) BluetoothService.setDiscovering(false);
    }

    function matchSection(token) {
        const t = String(token || "").trim().toLowerCase();
        if (!t) return "";
        const hit = sections.find(s => s.key === t || s.alias === t);
        return hit ? hit.key : "";
    }

    function matchAction(sec, token) {
        const t = String(token || "").trim().toLowerCase();
        if (!sec || !t) return "";
        const hit = actions(sec).find(a => a.children && (a.key === t || a.alias === t));
        return hit ? hit.key : "";
    }

    function sectionTitle(sec) {
        return sections.find(s => s.key === sec)?.title ?? "Controls";
    }

    function actions(key) {
        const bt = BluetoothService;
        switch (key) {
        case "wifi":
            if (!Network.wifiDevice) return [];
            return [
                { key: "connect", alias: "c", title: "Connect to network", icon: "wifi", children: true, detail: Network.active?.name || "Browse nearby networks" },
                { key: "toggle", alias: "t", title: Network.wifiEnabled ? "Turn Wi-Fi off" : "Turn Wi-Fi on", icon: Network.wifiEnabled ? "wifi_off" : "wifi", detail: Network.wifiEnabled ? "Currently enabled" : "Currently disabled", run: () => Network.setWifiEnabled(!Network.wifiEnabled) },
                ...(Network.active ? [
                    { key: "disconnect", alias: "d", title: "Disconnect", icon: "link_off", detail: Network.active.name, run: () => Network.active?.disconnect() },
                    { key: "ip", alias: "i", title: "Copy IP address", icon: "content_copy", detail: Network.label, run: () => Network.copyIp() }
                ] : []),
                { key: "settings", alias: "s", title: "Edit network connections", icon: "settings", run: () => Quickshell.execDetached(["nm-connection-editor"]) }
            ];
        case "bluetooth":
            if (!bt.available) return [];
            return [
                { key: "connect", alias: "c", title: "Connect device", icon: "bluetooth_connected", children: true, detail: "Paired devices" },
                { key: "pair", alias: "p", title: "Pair new device", icon: "bluetooth_searching", children: true, detail: "Scan for nearby devices" },
                { key: "disconnect", alias: "d", title: "Disconnect device", icon: "link_off", children: true, detail: bt.label },
                { key: "toggle", alias: "t", title: bt.enabled ? "Turn Bluetooth off" : "Turn Bluetooth on", icon: bt.enabled ? "bluetooth_disabled" : "bluetooth", detail: bt.starting ? "Starting…" : bt.enabled ? "Currently enabled" : "Currently disabled", run: () => bt.setEnabled(!bt.enabled) },
                { key: "settings", alias: "s", title: "Advanced Bluetooth settings", icon: "settings", run: () => Quickshell.execDetached(["blueman-manager"]) }
            ];
        case "power":
            return [
                { key: "profile", alias: "p", title: "Power profile", icon: PowerMode.activeMode.icon || "speed", children: true, detail: PowerMode.activeMode.name },
                { key: "lock", alias: "l", title: "Lock screen", icon: "lock", detail: "Session lock", run: () => Quickshell.execDetached(Generated.lockCommand) },
                { key: "sleep", alias: "s", title: "Suspend", icon: "bedtime", detail: "Sleep", run: () => Quickshell.execDetached(["systemctl", "suspend"]) },
                { key: "restart", alias: "r", title: "Restart", icon: "restart_alt", detail: "Reboot machine", confirm: true, run: () => Quickshell.execDetached(["systemctl", "reboot"]) },
                { key: "shutdown", alias: "off", title: "Shut down", icon: "power_settings_new", detail: "Power off", confirm: true, run: () => Quickshell.execDetached(["systemctl", "poweroff"]) },
                { key: "logout", alias: "out", title: "Log out", icon: "logout", detail: "End niri session", confirm: true, run: () => Quickshell.execDetached(["niri", "msg", "action", "quit", "--skip-confirmation"]) }
            ];
        default:
            return [];
        }
    }

    function targets() {
        if (section === "theme") {
            return Theme.schemes.map(t => ({
                name: t.name,
                detail: t.id === Theme.currentThemeId ? "Current theme" : t.id === "paper" ? "Light theme" : "Dark theme",
                badge: t.id === Theme.currentThemeId ? "Active" : "",
                active: t.id === Theme.currentThemeId,
                swatch: themeSwatches[t.id] ?? null,
                icon: "palette",
                run: () => Theme.setScheme(t.id)
            }));
        }
        if (section === "power") {
            return PowerMode.modes.filter(m => PowerMode.available || m.key !== "performance").map(m => ({
                name: m.name,
                detail: m.detail,
                badge: PowerMode.current === m.id ? "Active" : "",
                active: PowerMode.current === m.id,
                icon: m.icon || "speed",
                run: () => PowerMode.set(m.id)
            }));
        }
        if (section === "wifi") {
            if (!Network.wifiEnabled)
                return [{ name: "Turn Wi-Fi on", detail: "Wi-Fi is currently off", icon: "wifi", badge: "Enable", run: () => Network.setWifiEnabled(true) }];
            return Network.networks.map(n => ({
                name: n.name,
                icon: Network.signalIcon(n.signalStrength),
                badge: Math.round(n.signalStrength * 100) + "%",
                active: !!n.connected,
                detail: n.stateChanging ? "Connecting…" : n.connected ? "Connected" : n.known ? "Saved" : Network.isSecure(n) ? "Secured" : "Open",
                run: () => {
                    if (n.connected || n.stateChanging) return;
                    if (n.known || !Network.isSecure(n)) n.connect();
                    else controls.passwordRequested(n);
                }
            }));
        }
        const bt = BluetoothService;
        if (!bt.enabled)
            return [{ name: "Turn Bluetooth on", detail: "Bluetooth is currently off", icon: "bluetooth", badge: "Enable", run: () => bt.setEnabled(true) }];
        const op = action;
        return bt.devices.filter(d => op === "pair" ? !d.paired : op === "disconnect" ? d.connected : d.paired && !d.connected).map(d => ({
            name: bt.deviceLabel(d),
            icon: bt.deviceIcon(d),
            active: !!d.connected,
            badge: d.pairing ? "Pairing" : d.state === BluetoothDeviceState.Connecting ? "Busy" : op,
            detail: d.pairing ? "Pairing…" : d.state === BluetoothDeviceState.Connecting ? "Connecting…" : d.connected ? "Connected" : d.paired ? "Paired" : "Available",
            run: () => {
                if (d.pairing || d.state === BluetoothDeviceState.Connecting) return;
                if (op === "pair") d.pair();
                else if (op === "disconnect") d.disconnect();
                else d.connect();
            }
        }));
    }

    readonly property var rows: {
        const q = filter.trim().toLowerCase();
        if (!section) {
            return sections.filter(s => !q || s.key.startsWith(q) || s.alias.startsWith(q) || s.title.toLowerCase().includes(q)).map(s => ({
                kind: "mode",
                key: s.key,
                badge: "@" + s.alias,
                name: s.title,
                detail: s.status,
                icon: s.icon,
                prefix: "@" + s.key + " "
            }));
        }
        const base = "@" + section + " ";
        if (!action && section !== "theme") {
            return commands.filter(a => !q || a.key.startsWith(q) || a.alias === q || a.title.toLowerCase().includes(q)).map(a => ({
                kind: a.children ? "mode" : "setting",
                key: a.key,
                badge: a.alias,
                name: a.title,
                detail: a.detail || "",
                icon: a.icon,
                prefix: base + a.key + (a.children ? " " : ""),
                verb: a.title,
                confirm: !!a.confirm,
                run: a.run,
                keepOpen: section !== "power" && a.key !== "settings"
            }));
        }
        return targets().filter(t => !q || t.name.toLowerCase().includes(q) || (t.detail || "").toLowerCase().includes(q)).map(t => Object.assign({}, t, {
            kind: "setting",
            verb: action || "Apply",
            prefix: base + (action ? action + " " : "") + t.name,
            keepOpen: section !== "theme"
        }));
    }
}
