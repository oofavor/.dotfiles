pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Bluetooth
import Quickshell.Io

Singleton {
    id: root

    readonly property BluetoothAdapter adapter: Bluetooth.defaultAdapter
    readonly property bool available: adapter !== null
    readonly property bool enabled: adapter?.enabled ?? false
    readonly property var devices: (adapter?.devices.values ?? []).filter(d => d.name || d.deviceName).slice().sort((a, b) => (b.connected - a.connected) || (b.paired - a.paired) || (a.name || "").localeCompare(b.name || ""))
    readonly property var connected: devices.filter(d => d.connected)

    readonly property string icon: !enabled ? "bluetooth_disabled" : connected.length > 0 ? "bluetooth_connected" : "bluetooth"
    readonly property string label: !available ? "Unavailable" : !enabled ? "Off" : connected.length === 1 ? deviceLabel(connected[0]) : connected.length > 1 ? connected.length + " devices" : "On"

    function deviceLabel(device) {
        const name = device.name || device.deviceName;
        return device.connected && device.batteryAvailable
            ? name + " · " + Math.round(device.battery * 100) + "%" : name;
    }

    property string powerError: ""
    readonly property bool starting: unblock.running || powerTimeout.running

    onEnabledChanged: {
        powerTimeout.stop();
        powerError = "";
    }

    function setEnabled(on) {
        if (!adapter || starting) return;
        powerError = "";
        if (on) unblock.running = true;
        else adapter.enabled = false;
    }

    Process {
        id: unblock
        command: ["rfkill", "unblock", "bluetooth"]
        onExited: (code, status) => {
            if (!root.adapter || root.enabled) return;
            powerTimeout.start();
            root.adapter.enabled = true;
        }
    }

    Timer {
        id: powerTimeout
        interval: 4000
        onTriggered: if (!root.enabled) root.powerError = "Could not enable Bluetooth. Check radio blocks."
    }

    function setDiscovering(on) {
        if (adapter && adapter.enabled)
            adapter.discovering = on;
    }

    function deviceIcon(d) {
        const i = d.icon || "";
        if (i.includes("headset") || i.includes("headphone"))
            return "headphones";
        if (i.includes("audio"))
            return "speaker";
        if (i.includes("mouse"))
            return "mouse";
        if (i.includes("keyboard"))
            return "keyboard";
        if (i.includes("phone"))
            return "smartphone";
        if (i.includes("gaming") || i.includes("joystick"))
            return "stadia_controller";
        if (i.includes("computer"))
            return "computer";
        return "bluetooth";
    }
}
