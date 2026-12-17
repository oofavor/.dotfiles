pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Notifications
import "../common/Logic.js" as Logic

// Notification daemon: keeps history and unread IDs for the launcher and bar.
Singleton {
    id: root

    property bool dnd: false
    signal arrived(var notice)
    property var unread: []
    // QObjects can't take ad-hoc properties, so arrival times live here by id.
    property var receivedAt: ({})

    readonly property var history: server.trackedNotifications.values.slice().reverse()
    readonly property int count: server.trackedNotifications.values.length
    readonly property bool previewsSuppressed: dnd || focusSeconds > 0 || Privacy.screen
        || Lock.locked || Lock.sleeping || Panels.current !== ""

    property double focusEnd: 0
    property int focusSeconds: 0
    onFocusSecondsChanged: {
        if (focusSeconds === 0)
            FolioState.focusHidden = false;
    }

    function toggleFocus() {
        focusSeconds = focusSeconds ? 0 : 25 * 60;
        if (focusSeconds > 0) FolioState.focusHidden = true;
        focusEnd = Date.now() + focusSeconds * 1000;
    }

    Timer {
        interval: 1000
        repeat: true
        running: root.focusSeconds > 0
        onTriggered: root.focusSeconds = Math.max(0, Math.ceil((root.focusEnd - Date.now()) / 1000))
    }

    function groupKey(n) {
        return n.appName || n.desktopEntry || "Notification";
    }

    function toggleDnd() {
        dnd = !dnd;
    }

    function clearAll() {
        for (const n of server.trackedNotifications.values.slice())
            n.dismiss();
    }

    // Window-open watcher for apps woken from the tray or launched on click.
    property var _pendingFocus: null

    // Jump to the notification's source:
    // 1) invoke `"default"` action when present (switches chat/tab/channel or wakes tray),
    // 2) focus the best matching open window in Niri (even without a default action),
    // 3) launch the matching GUI .desktop app if closed and focus its window on map.
    // Returns true if a jump target was invoked/focused/launched; false for generic alerts.
    function activate(n) {
        if (!n)
            return false;

        // Read metadata before invoking/dismissing, since invoke() destroys
        // non-resident notifications synchronously.
        const query = {
            "pid": Number(n.hints?.["sender-pid"] ?? n.hints?.["x-kde-pid"] ?? 0),
            "desktopEntry": n.desktopEntry ?? "",
            "appName": n.appName ?? "",
            "appIcon": n.appIcon ?? "",
            "summary": Logic.plain(n.summary)
        };

        const acts = n.actions ?? [];
        let defaultAction = null;
        for (let i = 0; i < acts.length; i++) {
            if (acts[i].identifier === "default") {
                defaultAction = acts[i];
                break;
            }
        }

        const win = Niri.findWindow(query);
        const launchEntry = (!defaultAction && !win) ? Niri.resolveDesktopEntry(query) : null;
        if (!defaultAction && !win && !launchEntry)
            return false;

        if (Panels.current !== "")
            Panels.close();

        let closed = false;
        const onClosed = () => {
            closed = true;
        };
        n.closed.connect(onClosed);

        if (defaultAction)
            defaultAction.invoke();

        if (!closed) {
            n.closed.disconnect(onClosed);
            n.dismiss();
        }

        if (win) {
            _pendingFocus = null;
            pendingFocusTimer.stop();
            Niri.focusWindow(win.id);
            return true;
        }

        if (defaultAction) {
            // App may be hidden in the tray and about to map a window.
            _pendingFocus = query;
            pendingFocusTimer.restart();
            return true;
        }

        if (launchEntry) {
            _pendingFocus = query;
            pendingFocusTimer.restart();
            Niri.spawn(launchEntry.command);
            return true;
        }

        return false;
    }

    function timeAgo(n) {
        const s = Math.max(0, (Time.now - (receivedAt[n.id] ?? Date.now())) / 1000);
        if (s < 60)
            return "now";
        if (s < 3600)
            return Math.floor(s / 60) + "m";
        if (s < 86400)
            return Math.floor(s / 3600) + "h";
        return Math.floor(s / 86400) + "d";
    }

    Timer {
        id: pendingFocusTimer
        interval: 4000
        onTriggered: root._pendingFocus = null
    }

    Connections {
        target: Niri
        function onWindowOpened(window) {
            if (!root._pendingFocus)
                return;
            if (Niri.scoreWindowMatch(window, root._pendingFocus) > 0) {
                root._pendingFocus = null;
                pendingFocusTimer.stop();
                Niri.focusWindow(window.id);
            }
        }
    }

    NotificationServer {
        id: server

        keepOnReload: false
        persistenceSupported: true
        bodySupported: true
        bodyMarkupSupported: true
        bodyHyperlinksSupported: true
        bodyImagesSupported: false
        actionsSupported: true
        imageSupported: true

        onNotification: n => {
            n.tracked = true;
            root.receivedAt[n.id] = Date.now();
            if (!root.unread.includes(n.id))
                root.unread = [...root.unread, n.id];
            if (!n.lastGeneration) root.arrived(n);
            const noticeId = n.id;
            n.closed.connect(() => {
                root.unread = root.unread.filter(id => id !== noticeId);
                delete root.receivedAt[noticeId];
            });
        }
    }

    IpcHandler {
        target: "notifications"

        function toggleDnd(): void {
            root.toggleDnd();
        }
    }
}
