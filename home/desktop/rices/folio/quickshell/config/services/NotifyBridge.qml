pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Notifications
import qs.common
import "../common/Logic.js" as Logic

// Dedicated Folio-only Unix stream socket bridge (v1) for the optional Rust
// `folio-notify` overlay daemon. Strictly off by default; leaves FastIpc and
// NotificationServer ownership untouched and falls back to QML automatically.
Singleton {
    id: root

    readonly property string _envOverride: Quickshell.env("FOLIO_NOTIFY_BRIDGE") || ""
    readonly property bool enabled: _envOverride === "0"
        ? false
        : (Generated.rustNotifyOverlay || _envOverride === "1")

    readonly property string _customSocket: Quickshell.env("FOLIO_NOTIFY_SOCKET") || ""
    readonly property string socketDir: {
        if (_customSocket) {
            const idx = _customSocket.lastIndexOf("/");
            return idx > 0 ? _customSocket.slice(0, idx) : "/tmp";
        }
        return (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/folio-notify";
    }
    readonly property string socketPath: _customSocket || (socketDir + "/bridge.sock")

    readonly property int protocolVersion: 1
    readonly property int maxFrameBytes: 65536
    readonly property int maxTrackedIds: 256

    // Shared presentation state mirrored to the connected Rust overlay.
    readonly property bool suppressed: Notifs.previewsSuppressed
    readonly property string focusedOutput: Niri.focusedOutput || (Quickshell.screens[0]?.name ?? "")
    readonly property int topInset: FolioState.barHidden ? Theme.barSide : Theme.barTotal + 6
    readonly property int rightInset: Theme.barSide
    readonly property bool reducedMotion: Theme.reduceMotion || Quickshell.env("FOLIO_REDUCED_MOTION") === "1"

    property bool _dirReady: false
    property var _client: null
    property var _pendingClient: null
    property bool _ready: false
    property int _epoch: 0
    property int _seq: 0
    property var _sentSeq: ({})

    // True only when enabled AND a single renderer completed the v1 `hello` handshake.
    readonly property bool activeRenderer: enabled && _client !== null && _ready

    onEnabledChanged: {
        if (!enabled) {
            _detachClient(_pendingClient, true);
            _detachClient(_client, true);
            _dirReady = false;
        } else if (!_dirReady && !dirPrep.running) {
            dirPrep.running = true;
        }
    }

    onSuppressedChanged: {
        if (!activeRenderer)
            return;
        // Suppression (and unsuppression) always starts a fresh epoch with an empty view
        // and invalidates any in-flight click targets.
        _bumpEpochAndSendState();
    }

    onFocusedOutputChanged: _sendStateSameEpoch()
    onTopInsetChanged: _sendStateSameEpoch()
    onRightInsetChanged: _sendStateSameEpoch()
    onReducedMotionChanged: _sendStateSameEpoch()

    function _utf8ByteLength(str) {
        let bytes = 0;
        for (let i = 0; i < str.length; i++) {
            const c = str.charCodeAt(i);
            if (c < 0x80)
                bytes += 1;
            else if (c < 0x800)
                bytes += 2;
            else if (c >= 0xd800 && c <= 0xdbff) {
                bytes += 4;
                i++;
            } else
                bytes += 3;
        }
        return bytes;
    }

    function _truncate(str, maxChars) {
        const s = String(str || "");
        return s.length <= maxChars ? s : s.slice(0, maxChars);
    }

    function _resolveIconKey(n) {
        if (!n)
            return null;
        const entry = Niri.appEntry(n.desktopEntry) ?? Niri.appEntry(n.appName);
        const candidates = [
            { value: entry?.icon, trustedAbs: true },
            { value: n.appIcon, trustedAbs: false },
            { value: n.desktopEntry, trustedAbs: false },
            { value: n.appName ? String(n.appName).toLowerCase() : "", trustedAbs: false }
        ];
        for (const cand of candidates) {
            if (!cand.value)
                continue;
            let s = String(cand.value).trim();
            if (!s)
                continue;
            if (s.startsWith("image://icon/"))
                s = s.slice(13).trim();
            // Reject URLs and path traversal; never pass raw remote or untrusted paths.
            if (!s || s.includes("://") || s.includes(".."))
                continue;
            if (s.startsWith("/") && !cand.trustedAbs)
                continue;
            return _truncate(s, 256);
        }
        return null;
    }

    function _writeMsg(conn, obj) {
        if (!conn || !conn.connected)
            return false;
        try {
            const line = JSON.stringify(obj) + "\n";
            if (_utf8ByteLength(line) > maxFrameBytes)
                return false;
            conn.write(line);
            conn.flush();
            return true;
        } catch (_) {
            return false;
        }
    }

    function _detachClient(conn, closeSocket) {
        if (conn && _pendingClient === conn) {
            _pendingClient = null;
            helloTimeout.stop();
        }
        if (conn && _client === conn) {
            _client = null;
            _ready = false;
            _sentSeq = ({});
        }
        if (closeSocket && conn && conn.connected) {
            try {
                conn.connected = false;
            } catch (_) {}
        }
    }

    function _statePayload() {
        return {
            type: "state",
            v: protocolVersion,
            epoch: _epoch,
            suppressed: suppressed,
            focused_output: focusedOutput || null,
            top_inset: topInset,
            right_inset: rightInset,
            reduced_motion: reducedMotion
        };
    }

    function _bumpEpochAndSendState() {
        if (!_client || !_ready)
            return;
        _epoch += 1;
        _seq = 0;
        _sentSeq = ({});
        if (!_writeMsg(_client, _statePayload()))
            _detachClient(_client, true);
    }

    function _sendStateSameEpoch() {
        if (!activeRenderer)
            return;
        if (!_writeMsg(_client, _statePayload()))
            _detachClient(_client, true);
    }

    function _pruneTrackedCap() {
        const keys = Object.keys(_sentSeq);
        if (keys.length <= maxTrackedIds)
            return;
        keys.sort((a, b) => _sentSeq[a] - _sentSeq[b]);
        const drop = keys.length - maxTrackedIds;
        for (let i = 0; i < drop; i++)
            delete _sentSeq[keys[i]];
    }

    function _sendRemove(id) {
        if (!activeRenderer)
            return;
        _seq += 1;
        const ok = _writeMsg(_client, {
            type: "remove",
            epoch: _epoch,
            seq: _seq,
            id: Number(id)
        });
        if (!ok)
            _detachClient(_client, true);
    }

    // Single preview routing decision per arrival.
    // Returns true if the Rust overlay took ownership; false means QML handles it.
    function routeArrival(n) {
        if (!n || suppressed || !activeRenderer)
            return false;

        const hint = String(n.hints?.["x-conversation-id"] || n.hints?.["x-thread-id"] || "").trim();
        const urgency = n.urgency === NotificationUrgency.Critical
            ? 2
            : (n.urgency === NotificationUrgency.Low ? 0 : 1);

        _seq += 1;
        const seq = _seq;
        const payload = {
            type: "upsert",
            epoch: _epoch,
            seq: seq,
            id: Number(n.id),
            app_id: _truncate(n.desktopEntry || "", 192),
            app_label: _truncate(Notifs.groupKey(n) || "Notification", 192),
            icon_key: _resolveIconKey(n),
            thread_hint: hint ? _truncate(hint, 256) : null,
            summary: _truncate(Logic.plain(n.summary), 512),
            body: _truncate(Logic.plain(n.body), 2048),
            urgency: urgency
        };

        if (!_writeMsg(_client, payload)) {
            _detachClient(_client, true);
            return false;
        }
        _sentSeq[String(n.id)] = seq;
        _pruneTrackedCap();
        return true;
    }

    function _handleClientLine(conn, rawLine) {
        if (!enabled) {
            _detachClient(conn, true);
            return;
        }
        if (typeof rawLine !== "string" || _utf8ByteLength(rawLine) > maxFrameBytes) {
            _detachClient(conn, true);
            return;
        }
        const trimmed = rawLine.trim();
        if (!trimmed)
            return;

        let msg;
        try {
            msg = JSON.parse(trimmed);
        } catch (_) {
            _detachClient(conn, true);
            return;
        }
        if (!msg || typeof msg !== "object") {
            _detachClient(conn, true);
            return;
        }

        if (msg.type === "hello") {
            if (msg.v !== protocolVersion || msg.ready !== true) {
                _detachClient(conn, true);
                return;
            }
            if (_client !== null && _client !== conn && _client.connected) {
                // Only one active renderer is permitted at a time.
                conn.connected = false;
                return;
            }
            if (_pendingClient === conn)
                _pendingClient = null;
            helloTimeout.stop();
            _client = conn;
            _ready = true;
            _bumpEpochAndSendState();
            return;
        }

        if (_client !== conn || !_ready) {
            _detachClient(conn, true);
            return;
        }

        if (msg.type === "activate") {
            if (!Number.isInteger(msg.epoch) || !Number.isInteger(msg.id) || !Number.isInteger(msg.seq)) {
                _detachClient(conn, true);
                return;
            }
            // Revalidate epoch, suppression, sequence match, and live unread state.
            if (suppressed || msg.epoch !== _epoch)
                return;
            const key = String(msg.id);
            if (_sentSeq[key] !== msg.seq)
                return;
            delete _sentSeq[key];

            // Always clear the clicked toast from the overlay immediately so it never lingers.
            _sendRemove(msg.id);

            if (!Notifs.unread.includes(msg.id))
                return;
            const notice = Notifs.history.find(x => x.id === msg.id);
            if (!notice)
                return;

            if (!Notifs.activate(notice))
                Panels.open("notices", focusedOutput);
            return;
        }

        // Unknown message type -> disconnect and fall back to QML.
        _detachClient(conn, true);
    }

    Connections {
        target: Notifs
        function onUnreadChanged() {
            if (!root.activeRenderer)
                return;
            const keys = Object.keys(root._sentSeq);
            if (keys.length === 0)
                return;
            for (const key of keys) {
                const nid = Number(key);
                if (!Notifs.unread.includes(nid)) {
                    delete root._sentSeq[key];
                    root._sendRemove(nid);
                }
            }
        }
    }

    Timer {
        id: helloTimeout
        interval: 2000
        onTriggered: {
            if (root._pendingClient !== null && root._pendingClient !== root._client)
                root._detachClient(root._pendingClient, true);
        }
    }

    // Create private per-user runtime directory (0700) before binding the Unix socket.
    Process {
        id: dirPrep
        running: root.enabled && !root._dirReady
        command: ["sh", "-c", "mkdir -p -m 700 \"$1\" && chmod 700 \"$1\"", "_", root.socketDir]
        onExited: code => {
            if (code === 0 && root.enabled)
                root._dirReady = true;
        }
    }

    Process {
        id: sockPerms
        command: ["chmod", "600", root.socketPath]
    }

    SocketServer {
        id: server
        path: root.socketPath
        active: root.enabled && root._dirReady

        onActiveStatusChanged: {
            if (active && !sockPerms.running)
                sockPerms.running = true;
        }

        handler: Socket {
            id: conn

            Component.onCompleted: {
                if (!root.enabled) {
                    conn.connected = false;
                    return;
                }
                if (root._client !== null && !root._client.connected)
                    root._detachClient(root._client, false);
                if (root._client !== null && root._client !== conn && root._client.connected) {
                    conn.connected = false;
                    return;
                }
                if (root._pendingClient !== null && root._pendingClient !== conn && root._pendingClient.connected) {
                    conn.connected = false;
                    return;
                }
                root._pendingClient = conn;
                helloTimeout.restart();
            }

            onConnectedChanged: {
                if (!connected)
                    root._detachClient(conn, false);
            }

            onError: root._detachClient(conn, false)

            parser: SplitParser {
                onRead: line => root._handleClientLine(conn, line)
            }
        }
    }
}
