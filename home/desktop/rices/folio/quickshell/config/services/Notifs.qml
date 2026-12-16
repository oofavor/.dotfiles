pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import qs.common
import Quickshell.Services.Notifications

// Notification daemon: tracks history and the subset currently shown as toasts.
Singleton {
    id: root

    property bool dnd: false
    property var popups: []
    property var unread: []
    // QObjects can't take ad-hoc properties, so arrival times live here by id.
    property var receivedAt: ({})

    readonly property var history: server.trackedNotifications.values.slice().reverse()
    readonly property int count: server.trackedNotifications.values.length

    // History grouped by app, newest group first, newest first within each:
    // [{ key, items: [Notification] }].
    readonly property var groups: {
        const out = [];
        const byKey = Object.create(null);
        for (const n of history) {
            const key = groupKey(n);
            if (!byKey[key]) {
                byKey[key] = {
                    "key": key,
                    "items": []
                };
                out.push(byKey[key]);
            }
            byKey[key].items.push(n);
        }
        return out;
    }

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

    readonly property bool quiet: dnd || focusSeconds > 0 || Niri.focusedFullscreen || FolioState.barHidden
    onQuietChanged: if (quiet) popups = popups.filter(n => n.urgency === NotificationUrgency.Critical)

    Connections {
        target: Privacy
        function onScreenChanged() {
            if (Privacy.screen) root.popups = [];
            else if (Panels.current === "notices") root.unread = [];
        }
    }

    function groupKey(n) {
        return n.appName || n.desktopEntry || "Notification";
    }

    function dismissGroup(key) {
        for (const n of server.trackedNotifications.values.slice())
            if (groupKey(n) === key)
                n.dismiss();
    }

    function removePopup(n) {
        popups = popups.filter(p => p !== n);
    }

    function toggleDnd() {
        dnd = !dnd;
    }

    function clearAll() {
        popups = [];
        for (const n of server.trackedNotifications.values.slice())
            n.dismiss();
    }

    // Window-open watcher for apps woken from the tray by a notification action.
    property var _pendingFocus: null

    function activate(n) {
        if (!n)
            return;

        // Read metadata before invoking/dismissing, since invoke() destroys
        // non-resident notifications synchronously.
        const query = {
            "pid": Number(n.hints?.["sender-pid"] ?? n.hints?.["x-kde-pid"] ?? 0),
            "desktopEntry": n.desktopEntry ?? "",
            "appName": n.appName ?? "",
            "appIcon": n.appIcon ?? ""
        };

        const acts = n.actions ?? [];
        let defaultAction = null;
        for (let i = 0; i < acts.length; i++) {
            if (acts[i].identifier === "default") {
                defaultAction = acts[i];
                break;
            }
        }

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

        const win = Niri.findWindow(query);
        if (win) {
            _pendingFocus = null;
            pendingFocusTimer.stop();
            Niri.focusWindow(win.id);
        } else if (defaultAction) {
            // App may be hidden in the tray and about to map a window.
            _pendingFocus = query;
            pendingFocusTimer.restart();
        }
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
        interval: 2000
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

    Connections {
        target: Panels
        function onCurrentChanged() {
            if (Panels.current === "notices" && !Privacy.screen) {
                root.popups = [];
                root.unread = [];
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
            if ((Privacy.screen || Panels.current !== "notices") && !root.unread.includes(n.id))
                root.unread = [...root.unread, n.id];
            const noticeId = n.id;
            n.closed.connect(() => {
                root.removePopup(n);
                root.unread = root.unread.filter(id => id !== noticeId);
                delete root.receivedAt[noticeId];
            });
            const critical = n.urgency === NotificationUrgency.Critical;
            if (!Privacy.screen && (!root.quiet || critical) && Panels.current !== "notices")
                root.popups = [n, ...root.popups.filter(p => p !== n)].slice(0, 4);
        }
    }

    IpcHandler {
        target: "notifications"

        function toggleFocus(): void {
            root.toggleFocus();
        }

        function toggleDnd(): void {
            root.toggleDnd();
        }

        function clear(): void {
            root.clearAll();
        }
    }
}
