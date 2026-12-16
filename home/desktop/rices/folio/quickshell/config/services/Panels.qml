pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// Which Folio sheet or overlay is open and on which output. Only one at a time.
Singleton {
    id: root

    readonly property bool inDashboard: current === "dashboard" || current === "calendar"
    readonly property var names: ["dashboard", "calendar", "launcher", "power", "keys"]
    readonly property var connectors: ({
        notices: "notifications", refresh: "display", display: "display",
        audio: "audio", wifi: "wifi", bluetooth: "bluetooth"
    })
    property string current: ""
    property string output: ""
    property string launcherPrefix: ""
    signal launcherRequested(string prefix)

    function resolve(name) {
        if (name === "control" || name === "power_sheet") return "dashboard";
        if (name === "powermenu") return "power";
        return name;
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
        if (Object.prototype.hasOwnProperty.call(connectors, panel)) {
            close();
            Niri.spawn(["folio-launcher", "toggle", "@" + connectors[panel] + " "]);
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

        function close(): void {
            root.close();
        }

        function launcher(prefix: string): void {
            if (root.current === "launcher") {
                root.launcherRequested(prefix);
                return;
            }
            root.launcherPrefix = prefix;
            root.open("launcher", "");
        }
    }
}
