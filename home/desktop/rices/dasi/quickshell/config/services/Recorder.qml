pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// State of screen-record & replay-toggle scripts (home/desktop/screen-tools.nix).
// Scripts report start/stop over IPC; pidfile checks cover shell restarts mid-session.
Singleton {
    id: root

    property bool active: false
    property bool replayActive: false
    property real startedAt: 0
    property int elapsed: 0

    readonly property string pidfile: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/screen-record.pid"
    readonly property string replayPidfile: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/screen-replay.pid"
    readonly property string elapsedText: {
        const h = Math.floor(elapsed / 3600), m = Math.floor(elapsed % 3600 / 60), s = elapsed % 60;
        const pad = n => (n < 10 ? "0" : "") + n;
        return (h > 0 ? h + ":" + pad(m) : m) + ":" + pad(s);
    }

    function stop() {
        Quickshell.execDetached(["sh", "-c", 'kill -INT "$(cat "$1")" 2>/dev/null || true', "sh", pidfile]);
    }

    function saveReplay() {
        Quickshell.execDetached(["sh", "-c", 'kill -USR1 "$(cat "$1")" 2>/dev/null || true', "sh", replayPidfile]);
    }

    function stopReplay() {
        Quickshell.execDetached(["sh", "-c", 'kill -INT "$(cat "$1")" 2>/dev/null || true', "sh", replayPidfile]);
        replayActive = false;
    }

    Timer {
        running: root.active
        repeat: true
        interval: 1000
        triggeredOnStart: true
        onTriggered: root.elapsed = Math.max(0, Math.floor((Date.now() - root.startedAt) / 1000))
    }

    Process {
        running: true
        command: ["sh", "-c", '[ -f "$1" ] && p=$(cat "$1") && [ -n "$p" ] && kill -0 "$p" 2>/dev/null && stat -c %Y "$1"', "sh", root.pidfile]
        stdout: StdioCollector {
            onStreamFinished: {
                const t = parseInt(text);
                if (t > 0) {
                    root.startedAt = t * 1000;
                    root.active = true;
                }
            }
        }
    }

    Process {
        running: true
        command: ["sh", "-c", '[ -f "$1" ] && p=$(cat "$1") && [ -n "$p" ] && kill -0 "$p" 2>/dev/null && echo 1', "sh", root.replayPidfile]
        stdout: StdioCollector {
            onStreamFinished: root.replayActive = text.trim() === "1"
        }
    }

    IpcHandler {
        target: "recorder"

        function started(): void {
            root.startedAt = Date.now();
            root.active = true;
        }

        function stopped(): void {
            root.active = false;
        }

        function replayStarted(): void {
            root.replayActive = true;
        }

        function replayStopped(): void {
            root.replayActive = false;
        }
    }
}
