pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Networking

Singleton {
    id: root

    readonly property var devices: Networking.devices.values
    readonly property var wifiDevice: devices.find(d => d.type === DeviceType.Wifi) ?? null
    readonly property var wiredDevice: devices.find(d => d.type === DeviceType.Wired) ?? null

    readonly property bool wifiEnabled: Networking.wifiEnabled
    readonly property bool wiredConnected: wiredDevice?.connected ?? false
    readonly property var networks: (wifiDevice?.networks.values ?? []).slice().sort((a, b) => (b.connected - a.connected) || (b.known - a.known) || (b.signalStrength - a.signalStrength))
    readonly property var active: networks.find(n => n.connected) ?? null
    readonly property real strength: active?.signalStrength ?? 0

    property bool vpnActive: false
    property bool vpnChecked: false
    property string vpnName: ""

    readonly property string label: wiredConnected ? "Ethernet" : active ? active.name : wifiEnabled ? "Not connected" : "Off"

    readonly property string icon: {
        if (wiredConnected)
            return "lan";
        if (!wifiEnabled)
            return "signal_wifi_off";
        if (!active)
            return "signal_wifi_statusbar_not_connected";
        return signalIcon(strength);
    }

    function signalIcon(s) {
        if (s > 0.75)
            return "signal_wifi_4_bar";
        if (s > 0.5)
            return "network_wifi_3_bar";
        if (s > 0.25)
            return "network_wifi_2_bar";
        return "network_wifi_1_bar";
    }

    function isSecure(network) {
        return network.security !== WifiSecurityType.Open && network.security !== WifiSecurityType.Unknown;
    }

    function setWifiEnabled(on) {
        Networking.wifiEnabled = on;
    }

    function setScanning(on) {
        if (wifiDevice)
            wifiDevice.scannerEnabled = on;
    }

    function copyIp() {
        Quickshell.execDetached(["sh", "-c",
            "ip=$(ip -4 -o addr show scope global 2>/dev/null | awk '!/tailscale0|docker|br-/ { split($4, a, \"/\"); print a[1]; exit }'); " +
            "[ -n \"$ip\" ] && printf '%s' \"$ip\" | wl-copy && notify-send -a Network 'IP copied' \"$ip\""
        ]);
    }

    Process {
        id: vpnProbe
        running: true
        command: ["sh", "-c",
            "ip -o link show up 2>/dev/null | awk -F': ' '{print $2}' | grep -Ei '(tun|wg|sing|throne)' | grep -v '^tailscale0$' | head -n1"
        ]
        stdout: StdioCollector {
            onStreamFinished: {
                const iface = text.trim();
                root.vpnName = iface;
                root.vpnActive = iface.length > 0;
                root.vpnChecked = true;
            }
        }
    }

    // Event-driven netlink listener: zero idle wakeups instead of polling every 8s,
    // while updating VPN status (Throne/sing-box/xray/WireGuard) immediately on link changes.
    Process {
        id: linkMonitor
        running: true
        command: ["stdbuf", "-oL", "ip", "-o", "monitor", "link"]
        stdout: SplitParser {
            onRead: line => {
                if (/(tun|wg|sing|throne)/i.test(line) && !/\btailscale0\b/.test(line))
                    vpnDebounce.restart();
            }
        }
        onExited: linkMonitorRestart.start()
    }

    Timer {
        id: vpnDebounce
        interval: 250
        onTriggered: if (!vpnProbe.running) vpnProbe.running = true
    }

    Timer {
        id: linkMonitorRestart
        interval: 5000
        onTriggered: linkMonitor.running = true
    }
}
