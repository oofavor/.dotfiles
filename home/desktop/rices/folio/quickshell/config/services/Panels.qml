pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// Which Folio sheet or overlay is open and on which output. Only one at a time.
Singleton {
    id: root

    readonly property var sections: ["dashboard", "calendar", "notices"]
    readonly property var details: ["wifi", "bluetooth", "refresh", "audio"]
    readonly property bool inDashboard: sections.includes(current) || details.includes(current)
    readonly property var names: [...sections, ...details, "launcher", "power", "keys"]
    property string current: ""
    property string output: ""
    property string controlPage: "main"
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

    function back() {
        if (details.includes(current)) open("dashboard", output);
        else close();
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
