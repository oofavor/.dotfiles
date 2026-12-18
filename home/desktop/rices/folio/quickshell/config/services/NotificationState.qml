import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Notifications
import "../common/Logic.js" as Logic

// Text-only, bounded history. Never serialize actions, draft replies, images,
// sender-provided paths or D-Bus IDs (they are only meaningful until restart).
Scope {
    id: store
    required property var owner
    property var archive: []
    property var rules: ({})
    property var reminders: ({})
    property bool ready: false
    readonly property string directory: Quickshell.statePath("notifications")
    readonly property var sounds: ["Off", "Message", "Bell", "Complete"]
    readonly property var tones: ["", "message-new-instant", "bell", "complete"]

    function appKey(n) { return (n.desktopEntry || owner.groupKey(n)).trim().toLowerCase(); }
    function rule(n) { return rules["app:" + appKey(n)] ?? {preview: true, sound: 0, save: true}; }
    function configure(key, field, value) {
        if (!key || !["preview", "sound", "save"].includes(field)) return;
        const name = "app:" + key.trim().toLowerCase();
        const next = Object.assign({preview: true, sound: 0, save: true}, rules[name]);
        next[field] = field === "sound" ? Math.max(0, Math.min(3, value)) : !!value;
        rules = Object.assign({}, rules, {[name]: next});
        if (!next.save) {
            for (const n of archive.slice()) if (!rule(n).save) forget(n);
        }
        schedule();
    }
    function play(n) {
        const tone = tones[rule(n).sound];
        if (!tone || owner.previewsSuppressed || !rule(n).preview || n.hints?.["suppress-sound"]
            || n.urgency === NotificationUrgency.Low || cooldown.running || sound.running) return;
        sound.command = ["pw-play", "/run/current-system/sw/share/sounds/freedesktop/stereo/" + tone + ".oga"];
        sound.running = true;
        cooldown.start();
    }
    Process { id: sound }
    Timer { id: cooldown; interval: 1200 }

    function forget(n) {
        archive = archive.filter(item => item.id !== n.id);
        owner.unread = owner.unread.filter(id => id !== n.id);
        delete owner.receivedAt[n.id];
        cancel(n.id);
    }
    function cancel(id) {
        if (reminders[id]) {
            const next = Object.assign({}, reminders);
            delete next[id];
            reminders = next;
        }
        schedule();
    }
    function snooze(n, minutes) {
        const when = new Date();
        if (minutes === 0) {
            when.setDate(when.getDate() + 1);
            when.setHours(9, 0, 0, 0);
        } else when.setTime(Date.now() + minutes * 60000);
        reminders = Object.assign({}, reminders, {[n.id]: when.getTime()});
        schedule();
    }
    Timer {
        interval: 1000; repeat: true
        running: Object.keys(store.reminders).length > 0 && !store.owner.previewsSuppressed
        onTriggered: {
            for (const [key, due] of Object.entries(store.reminders)) {
                if (due > Date.now()) continue;
                const id = Number(key);
                const n = store.owner.history.find(item => item.id === id);
                store.cancel(id);
                if (!n || !store.rule(n).preview) continue;
                if (!store.owner.unread.includes(id)) store.owner.unread = [...store.owner.unread, id];
                store.owner.arrived(n);
                store.play(n);
            }
        }
    }

    // FileView writes atomically inside a private directory. Fail closed if
    // permissions cannot be established; the in-memory inbox still works.
    Process {
        command: ["install", "-d", "-m", "700", store.directory]
        running: true
        onExited: code => { if (code === 0) store.load(); }
    }
    FileView {
        id: file
        blockLoading: true
        atomicWrites: true
        printErrors: false
    }
    function load() {
        file.path = directory + "/inbox.json";
        try {
            const state = JSON.parse(file.text() || "{}");
            rules = state.rules ?? {};
            const restored = [];
            const unread = owner.unread.slice();
            const pending = Object.assign({}, reminders);
            for (const row of (state.rows ?? []).slice(0, 100)) {
                if (!row.appName || !Number.isFinite(row.time) || row.time < Date.now() - 7 * 86400000) continue;
                const id = -1 - restored.length;
                restored.push({id, appName: row.appName, desktopEntry: row.desktopEntry,
                    summary: row.summary, body: row.body, urgency: row.urgency, actions: [], archived: true});
                owner.receivedAt[id] = row.time;
                if (row.unread) unread.push(id);
                if (row.due) pending[id] = row.due;
            }
            archive = restored;
            owner.unread = unread;
            reminders = pending;
        } catch (e) { console.warn("Cannot restore notification history"); }
        ready = true;
        schedule();
    }
    function schedule() { if (ready) commit.restart(); }
    Timer {
        id: commit
        interval: 120
        onTriggered: {
            const rows = [];
            for (const n of store.owner.history) {
                const time = store.owner.receivedAt[n.id];
                if (!time || time < Date.now() - 7 * 86400000 || n.transient || !store.rule(n).save
                    || n.hints?.["x-folio-private"] || n.hints?.["x-kde-privacy"] === "private") continue;
                rows.push({time, appName: store.owner.groupKey(n).slice(0, 128),
                    desktopEntry: (n.desktopEntry || "").slice(0, 128), urgency: n.urgency,
                    summary: Logic.plain(n.summary).slice(0, 256), body: Logic.plain(n.body).slice(0, 1024),
                    unread: store.owner.unread.includes(n.id), due: store.reminders[n.id]});
                if (rows.length >= 100) break;
            }
            file.setText(JSON.stringify({rules: store.rules, rows}));
        }
    }
}
