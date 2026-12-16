pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import qs.common
import "../common/Logic.js" as Logic

// Tracks the active empty-desk Folio canvas view and per-day workspace activity
// spans for the 24-hour Dial and Orbit views.
Singleton {
    id: root

    readonly property var views: ["orbit", "cosmos", "dial", "numeral", "plate", "words"]
    property string view: "words"
    property int missedCount: 0
    property bool manuallyHidden: false
    property bool focusHidden: false
    readonly property bool barHidden: manuallyHidden || focusHidden

    function setBarHidden(hidden) {
        manuallyHidden = hidden;
        focusHidden = false;
    }

    property var spans: []
    property var lastSeen: ({})
    property string today: Logic.dayKey(Date.now())

    // Keep Theme.onBattery synced cleanly with UPower Battery service.
    Binding {
        target: Theme
        property: "onBattery"
        value: Battery.available && !Battery.pluggedIn
    }

    function show(name) {
        if (views.indexOf(name) !== -1)
            view = name;
    }

    function stepView(delta) {
        const i = views.indexOf(view);
        view = views[(i + delta + views.length) % views.length];
    }

    function deskLabelForWorkspace(ws) {
        if (!ws)
            return "";
        const wins = Niri.windowsOn(ws.id);
        if (wins.length === 0) {
            const meta = ws.name ? (Niri.namedSlots[ws.name] ?? null) : null;
            return meta ? meta.label : (ws.name || ("Desk " + ws.idx));
        }
        const activeWin = ws.active_window_id != null ? (Niri.windows[ws.active_window_id] ?? wins[0]) : wins[0];
        const entry = Niri.appEntry(activeWin.app_id);
        return Logic.proper(entry?.name || activeWin.app_id);
    }

    function isBareOn(outputName) {
        const ws = Niri.workspacesOn(outputName).find(w => w.is_active) ?? null;
        if (!ws)
            return true;
        return !Niri.windowsOn(ws.id).some(w => !w.is_floating);
    }

    function anyBare() {
        for (const s of Quickshell.screens)
            if (isBareOn(s.name))
                return true;
        return false;
    }

    function noteActivity() {
        const now = Date.now();
        const key = Logic.dayKey(now);
        let next = spans;
        if (key !== today) {
            next = [];
            today = key;
        }
        const ws = Niri.workspaces.find(w => w.is_focused) ?? Niri.workspaces.find(w => w.is_active) ?? null;
        if (ws && !Lock.locked) {
            const wins = Niri.windowsOn(ws.id);
            if (wins.length > 0) {
                const slot = ws.name ? (Niri.namedSlots[ws.name]?.key ?? String(ws.idx)) : String(ws.idx);
                const appName = deskLabelForWorkspace(ws);
                next = Logic.noteSpan(next, now, slot, appName);
                const seen = Object.assign({}, lastSeen);
                seen[slot] = now;
                lastSeen = seen;
            }
        }
        spans = next;
    }

    FileView {
        id: dayFile
        path: Quickshell.statePath("folio-day-" + root.today + ".json")
        printErrors: false
        atomicWrites: true
        onLoaded: {
            if (root.spans.length > 0)
                return;
            try {
                const value = JSON.parse(text());
                if (Array.isArray(value)) {
                    root.spans = value;
                    const seen = {};
                    for (const s of value)
                        seen[s.desk] = Math.max(seen[s.desk] || 0, s.to);
                    root.lastSeen = Object.assign(seen, root.lastSeen);
                }
            } catch (_) {}
        }
    }

    Timer {
        interval: 60000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            root.noteActivity();
            if (root.spans.length > 0)
                dayFile.setText(JSON.stringify(root.spans));
        }
    }

    Connections {
        target: Niri
        function onFocusedWindowIdChanged() {
            root.noteActivity();
        }
    }

    IpcHandler {
        target: "folio"

        function nextView(): void {
            root.stepView(1);
        }

        function prevView(): void {
            root.stepView(-1);
        }

        function setView(name: string): void {
            root.show(name);
        }

        function togglePaper(): void {
            Theme.togglePaper();
        }

        function toggleKeys(): void {
            Panels.toggle("keys", "");
        }

        function toggleBar(): void {
            root.setBarHidden(!root.barHidden);
        }
    }

    IpcHandler {
        target: "bar"

        function toggle(): void {
            root.setBarHidden(!root.barHidden);
        }

        function show(): void {
            root.setBarHidden(false);
        }

        function hide(): void {
            root.setBarHidden(true);
        }
    }
}
