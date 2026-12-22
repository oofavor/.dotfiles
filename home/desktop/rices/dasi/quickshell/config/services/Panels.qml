pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// Which Dasi sheet or overlay is open and on which output. Only one at a time.
// All launcher & system control flows delegate directly to the Rust dasi-launcher daemon.
Singleton {
    id: root

    readonly property var names: ["calendar", "power", "keys", "index"]
    readonly property var connectors: ({
        notices: "notifications",
        refresh: "display",
        audio: "audio",
        wifi: "wifi",
        bluetooth: "bluetooth",
        power_mode: "power"
    })
    property string current: ""
    property string output: ""

    function resolve(name) {
        if (name === "powermenu") return "power";
        return name;
    }

    function openLauncher(prefix) {
        close();
        if (prefix && prefix.length > 0)
            Niri.spawn(["dasi-launcher", "toggle", prefix]);
        else
            Niri.spawn(["dasi-launcher", "toggle"]);
    }

    function toggle(name, output) {
        const panel = resolve(name);
        if (current === panel && screenName(output) === screenName(root.output)) {
            close();
            return;
        }
        open(panel, output);
    }

    function open(name, output) {
        const panel = resolve(name);
        if (panel === "launcher") {
            openLauncher("");
            return;
        }
        if (Object.prototype.hasOwnProperty.call(connectors, panel)) {
            openLauncher("@" + connectors[panel] + " ");
            return;
        }
        if (panel === "vpn") {
            close();
            const throne = Object.values(Niri.windows).find(win => win.app_id === "Throne");
            if (throne) Niri.focusWindow(throne.id);
            else Niri.spawn(["Throne"]);
            return;
        }
        if (!names.includes(panel))
            return;
        root.output = screenName(output);
        current = panel;
    }

    function close() {
        current = "";
    }

    function screenName(preferred) {
        const screens = Quickshell.screens;
        return (screens.find(s => s.name === preferred)
            ?? screens.find(s => s.name === Niri.focusedOutput)
            ?? screens[0])?.name ?? "";
    }

    function isOpenOn(name, display) {
        return current === name && screenName(output) === display;
    }

    IpcHandler {
        target: "panels"

        function toggle(name: string): void {
            root.toggle(name, "");
        }

        function launcher(prefix: string): void {
            root.openLauncher(prefix);
        }
    }
}
