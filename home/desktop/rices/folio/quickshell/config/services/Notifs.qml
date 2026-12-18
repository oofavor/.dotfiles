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

    property alias settings: storage
    NotificationState { id: storage; owner: root }
    onUnreadChanged: storage.schedule()
    readonly property var history: server.trackedNotifications.values.slice().reverse().concat(storage.archive)
    readonly property int count: history.length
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

    function dismiss(n) {
        if (n.archived) storage.forget(n);
        else n.dismiss();
    }

    function clearAll() {
        for (const n of storage.archive.slice()) storage.forget(n);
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
        if (!n.archived) n.closed.connect(onClosed);

        if (defaultAction)
            defaultAction.invoke();

        if (!closed && !n.archived) {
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
        inlineReplySupported: true

        onNotification: n => {
            n.tracked = true;
            const fresh = !(n.id in root.receivedAt);
            root.receivedAt[n.id] = Date.now();
            if (!root.unread.includes(n.id))
                root.unread = [...root.unread, n.id];
            storage.schedule();
            if (!n.lastGeneration && !storage.reminders[n.id] && storage.rule(n).preview) {
                root.arrived(n);
                if (fresh) storage.play(n);
            }
            const noticeId = n.id;
            n.closed.connect(() => {
                root.unread = root.unread.filter(id => id !== noticeId);
                delete root.receivedAt[noticeId];
                storage.cancel(noticeId);
            });
        }
    }

    IpcHandler {
        target: "notifications"

        function muted(): string {
            return Object.keys(storage.rules).filter(k => !storage.rules[k].preview).map(k => k.slice(4)).join("\n");
        }
        function unmuteAll(): void {
            for (const key of Object.keys(storage.rules))
                if (!storage.rules[key].preview) storage.configure(key.slice(4), "preview", true);
        }
        function configure(app: string, setting: string, value: int): void {
            storage.configure(app, setting, value);
        }
        function toggleDnd(): void {
            root.toggleDnd();
        }
    }
}
