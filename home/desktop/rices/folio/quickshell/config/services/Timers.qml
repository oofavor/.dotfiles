pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

Singleton {
    id: root

    property var queue: []
    property double now: Date.now()
    readonly property int remaining: queue.length ? Math.max(0, Math.ceil((queue[0].due - now) / 1000)) : 0
    readonly property string countdown: remaining >= 3600
        ? Math.floor(remaining / 3600) + "h" + String(Math.floor(remaining / 60) % 60).padStart(2, "0")
        : Math.floor(remaining / 60) + ":" + String(remaining % 60).padStart(2, "0")

    function update(entries) {
        queue = entries;
        store.setText(JSON.stringify(entries));
    }

    function tick() {
        now = Date.now();
        while (queue.length && queue[0].due <= now) {
            const first = queue[0];
            update(queue.slice(1));
            Quickshell.execDetached(["notify-send", "-a", "Folio", "--", first.title, first.label]);
        }
    }

    function dispatch(fn, args) {
        tick();
        if (fn === "cancel") {
            if (!queue.length) return false;
            update(queue.slice(1));
            return true;
        }
        let entry;
        const n = Number(args[0]);
        if (!Number.isInteger(n)) return false;
        if (fn === "start" && n >= 1 && n <= 86400) {
            entry = { due: now + n * 1000, title: "Timer finished", label: args[1] || "Time’s up" };
        } else if (fn === "remind" && n >= 0 && n < 24) {
            const minutes = Number(args[1]);
            if (!Number.isInteger(minutes) || minutes < 0 || minutes > 59 || !args[2]) return false;
            const next = new Date(now);
            next.setHours(n, minutes, 0, 0);
            if (next.getTime() <= now) next.setDate(next.getDate() + 1);
            entry = { due: next.getTime(), title: "Reminder", label: args[2] };
        } else return false;
        update(queue.concat([entry]).sort((a, b) => a.due - b.due));
        return true;
    }

    Timer {
        interval: 1000
        repeat: true
        running: root.queue.length > 0
        onTriggered: root.tick()
    }

    // Survive a shell reload without retaining reminder text after logout.
    FileView {
        id: store
        path: Quickshell.env("XDG_RUNTIME_DIR") + "/folio-timers.json"
        printErrors: false
        atomicWrites: true
        blockLoading: true
        onLoaded: {
            try {
                const saved = JSON.parse(text());
                if (Array.isArray(saved)) {
                    root.queue = saved.filter(e => Number.isFinite(e.due) && typeof e.label === "string" && typeof e.title === "string");
                    root.tick();
                }
            } catch (_) {}
        }
    }
}
