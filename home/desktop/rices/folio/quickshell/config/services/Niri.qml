pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// Live niri state from the IPC event stream, plus a request socket for actions.
Singleton {
    id: root

    property var workspaces: []
    property var windows: ({})
    property var focusedWindowId: null
    property var focusOrder: ({})
    property int _focusSeq: 0
    property var keyboardLayouts: []
    property int keyboardLayoutIdx: 0
    property bool overviewOpen: false
    property int _reorderRetries: 0
    property string _lastReorderSig: ""

    // Canonical top-to-bottom order matching Mod+1..5 in home/desktop/niri/default.nix.
    readonly property var namedSlots: ({
        "code":  { key: "1", order: 1, label: "Code" },
        "web":   { key: "2", order: 2, label: "Web" },
        "chat":  { key: "3", order: 3, label: "Chat" },
        "notes": { key: "4", order: 4, label: "Notes" },
        "misc":  { key: "5", order: 5, label: "Misc" }
    })

    signal configLoaded
    signal windowOpened(var window)

    readonly property var focusedWindow: focusedWindowId !== null ? (windows[focusedWindowId] ?? null) : null
    readonly property string focusedOutput: workspaces.find(w => w.is_focused)?.output ?? ""
    // niri's IPC has no fullscreen flag, so infer it: a tiled focused window
    // that covers its whole output.
    readonly property bool focusedFullscreen: {
        const w = focusedWindow;
        const size = w?.layout?.window_size;
        if (!w || w.is_floating || !size)
            return false;
        const output = workspaces.find(ws => ws.id === w.workspace_id)?.output;
        const screen = Quickshell.screens.find(s => s.name === output);
        return !!screen && size[0] >= screen.width && size[1] >= screen.height;
    }
    readonly property string keyboardLayout: shortLayout(keyboardLayouts[keyboardLayoutIdx] ?? "")

    function shortLayout(name) {
        const known = {
            "English (US)": "EN",
            "Russian": "RU"
        };
        return known[name] ?? name.slice(0, 2).toUpperCase();
    }

    function workspacesOn(output) {
        return workspaces.filter(w => w.output === output);
    }

    function windowCount(workspaceId) {
        let n = 0;
        for (const id in windows)
            if (windows[id].workspace_id === workspaceId)
                n++;
        return n;
    }

    // Windows on a workspace ordered left-to-right by scrolling column, then row.
    function windowsOn(workspaceId) {
        const list = [];
        for (const id in windows) {
            const w = windows[id];
            if (w.workspace_id === workspaceId)
                list.push(w);
        }
        list.sort((a, b) => {
            const pa = a.layout?.pos_in_scrolling_layout;
            const pb = b.layout?.pos_in_scrolling_layout;
            if (pa && pb)
                return pa[0] !== pb[0] ? pa[0] - pb[0] : pa[1] - pb[1];
            if (pa)
                return -1;
            if (pb)
                return 1;
            return a.id - b.id;
        });
        return list;
    }

    // Wayland app_ids whose .desktop / icon names differ from app_id.
    readonly property var appIconAliases: ({
        "com.t3tools.t3code": "t3code",
        "code": "vscode",
        "antigravity": "antigravity",
        "antigravity ide": "antigravity-ide",
        "md.obsidian.obsidian": "obsidian",
        "obsidian": "obsidian",
        "vesktop": "vesktop",
        "throne": "Throne"
    })

    function appEntry(appId) {
        if (!appId)
            return null;
        const direct = DesktopEntries.heuristicLookup(appId);
        if (direct)
            return direct;
        const alias = appIconAliases[appId.toLowerCase()];
        return alias ? DesktopEntries.heuristicLookup(alias) : null;
    }

    function appIcon(appId) {
        if (!appId)
            return Quickshell.iconPath("application-x-executable");
        const entry = appEntry(appId);
        const alias = appIconAliases[appId.toLowerCase()] ?? "";
        return Quickshell.iconPath(entry?.icon || alias || appId, "application-x-executable");
    }

    function _cleanId(s) {
        return (s ?? "").trim().toLowerCase().replace(/\.desktop$/, "");
    }

    function _normId(s) {
        return _cleanId(s).replace(/[^a-z0-9]/g, "");
    }

    function _words(s) {
        return _cleanId(s).split(/[^a-z0-9]+/).filter(w => w.length > 0);
    }

    function _wordPrefix(a, b) {
        return a.length > 0 && a.length <= b.length && a.every((t, i) => b[i] === t);
    }

    // Meaningful app segment from reverse-DNS app_id:
    // "org.telegram.desktop" -> "telegram", "com.mitchellh.ghostty" -> "ghostty".
    function _appIdStem(appId) {
        const parts = _cleanId(appId).split(".").filter(p => p.length > 0);
        if (parts.length < 2)
            return "";
        const generic = ["desktop", "app", "client", "gtk", "qt", "gui", "main"];
        for (let i = parts.length - 1; i >= 1; i--) {
            if (!generic.includes(parts[i]))
                return parts[i];
        }
        return "";
    }

    // Match a notification's sender metadata ({ pid, desktopEntry, appName, appIcon })
    // against an open niri window; higher score means stronger confidence.
    function scoreWindowMatch(w, query) {
        if (!w || !query)
            return 0;

        const pid = Number(query.pid ?? 0);
        if (pid > 0 && w.pid === pid)
            return 100;

        const wAppId = _cleanId(w.app_id);
        if (!wAppId)
            return 0;

        const nDesktop = _cleanId(query.desktopEntry);
        const nApp = _cleanId(query.appName);
        const rawIcon = query.appIcon ?? "";
        const iconStr = rawIcon.startsWith("image://icon/") ? rawIcon.slice(13) : rawIcon;
        const genericIcon = /^(dialog|notification|preferences|system|network|battery|audio|video|emblem|status)-/;
        const nIcon = iconStr && !iconStr.includes("/") && !iconStr.includes("://") && !genericIcon.test(iconStr.toLowerCase()) ? _cleanId(iconStr) : "";

        if (!nDesktop && !nApp && !nIcon)
            return 0;

        if (nDesktop && wAppId === nDesktop)
            return 90;

        const wAlias = _cleanId(appIconAliases[wAppId]);
        const wEntry = appEntry(w.app_id);
        const wAliasEntry = wAlias ? DesktopEntries.heuristicLookup(wAlias) : null;
        const wStem = _appIdStem(wAppId);

        const nEntry = (nDesktop ? DesktopEntries.heuristicLookup(nDesktop) : null) || (nApp ? DesktopEntries.heuristicLookup(nApp) : null);

        const uniq = arr => arr.filter((v, i) => v && arr.indexOf(v) === i);

        const wIds = uniq([wAppId, wAlias, _cleanId(wEntry?.id), _cleanId(wEntry?.startupClass), _cleanId(wAliasEntry?.id), _cleanId(wAliasEntry?.startupClass)]);
        const wNames = uniq([_cleanId(wEntry?.name), _cleanId(wEntry?.icon), _cleanId(wAliasEntry?.name), _cleanId(wAliasEntry?.icon), wStem]);
        const wIdNorms = uniq(wIds.map(_normId));
        const wAllNorms = uniq([...wIdNorms, ...wNames.map(_normId)]);

        const nIds = uniq([nDesktop, _cleanId(nEntry?.id), _cleanId(nEntry?.startupClass)]);
        const nIdNorms = uniq(nIds.map(_normId));

        if (nIds.some(id => wIds.includes(id)))
            return 80;
        if (nIdNorms.some(id => wIdNorms.includes(id)))
            return 70;
        if (nApp && (wIds.includes(nApp) || wNames.includes(nApp)))
            return 60;

        const nAppNorm = _normId(nApp);
        if (nAppNorm && wAllNorms.includes(nAppNorm))
            return 50;

        const nOtherNorms = uniq([_normId(nEntry?.name), _normId(nIcon)]);
        if (nOtherNorms.some(v => wAllNorms.includes(v)))
            return 40;

        // Word-prefix fallback for variants like "Zen" / "Zen Browser" vs "Zen Browser (Twilight)"
        // or "Telegram Desktop" vs "Telegram", without false matches like "Code" vs "T3 Code".
        const nAppWords = _words(nApp);
        if (nAppWords.length > 0 && nAppNorm.length >= 3) {
            const wCandidates = uniq([wAppId, wAlias, _cleanId(wEntry?.name), _cleanId(wAliasEntry?.name)]);
            for (const cand of wCandidates) {
                if (_normId(cand).length < 3)
                    continue;
                const cw = _words(cand);
                if (_wordPrefix(nAppWords, cw) || _wordPrefix(cw, nAppWords))
                    return 30;
            }
        }

        return 0;
    }

    function findWindow(query) {
        let best = null;
        let bestScore = 0;
        let bestUrgent = false;
        let bestOrder = -1;

        for (const id in windows) {
            const w = windows[id];
            const score = scoreWindowMatch(w, query);
            if (score <= 0)
                continue;
            const urgent = !!w.is_urgent;
            const order = focusOrder[w.id] ?? 0;
            if (score > bestScore || (score === bestScore && urgent !== bestUrgent && urgent) || (score === bestScore && urgent === bestUrgent && order > bestOrder)) {
                best = w;
                bestScore = score;
                bestUrgent = urgent;
                bestOrder = order;
            }
        }
        return best;
    }

    function send(request) {
        requests.write(JSON.stringify(request) + "\n");
        requests.flush();
    }

    function action(name, args) {
        send({
            "Action": {
                [name]: args ?? {}
            }
        });
    }

    // Launch through niri so the process lives in its own scope instead of
    // quickshell.service's cgroup, which systemd kills when the shell restarts.
    function spawn(command) {
        action("Spawn", {
            "command": command
        });
    }

    function focusWindow(id) {
        if (overviewOpen)
            action("CloseOverview");
        action("FocusWindow", {
            "id": id
        });
    }

    function focusWorkspace(id) {
        action("FocusWorkspace", {
            "reference": {
                "Id": id
            }
        });
    }

    function focusWorkspaceRelative(delta) {
        action(delta > 0 ? "FocusWorkspaceDown" : "FocusWorkspaceUp");
    }

    function moveWorkspaceToIndex(name, index) {
        action("MoveWorkspaceToIndex", {
            "index": index,
            "reference": {
                "Name": name
            }
        });
    }

    function _workspaceGroups(list) {
        const byOutput = ({});
        for (const w of list) {
            if (!w.output)
                continue;
            if (!byOutput[w.output])
                byOutput[w.output] = [];
            byOutput[w.output].push(w);
        }
        return byOutput;
    }

    function _hasOutOfOrderNamed(list) {
        const byOutput = _workspaceGroups(list);
        for (const output in byOutput) {
            const named = byOutput[output]
                .filter(w => w.name && namedSlots[w.name])
                .sort((a, b) => namedSlots[a.name].order - namedSlots[b.name].order);
            for (let i = 0; i < named.length; i++) {
                if (named[i].idx !== i + 1)
                    return true;
            }
        }
        return false;
    }

    function scheduleNamedWorkspaceReorder() {
        if (!_hasOutOfOrderNamed(workspaces)) {
            _reorderRetries = 0;
            _lastReorderSig = "";
            reorderTimer.stop();
            return;
        }
        if (!requests.connected)
            return;
        const sig = workspaces.map(w => w.output + ":" + w.idx + ":" + (w.name || "")).join("|");
        if (sig !== _lastReorderSig) {
            _lastReorderSig = sig;
            _reorderRetries = 0;
        }
        if (_reorderRetries < 3)
            reorderTimer.restart();
    }

    // Niri inserts newly declared named workspaces at the top on live config
    // reload and can scramble their indices on monitor hotplug. Keep 1..5 in
    // strict top-to-bottom order on whichever output(s) they occupy.
    function enforceNamedWorkspaceOrder() {
        if (!requests.connected)
            return;
        const byOutput = _workspaceGroups(workspaces);
        const focusedWs = workspaces.find(w => w.is_focused) ?? null;
        const dirtyActive = [];
        let movedAny = false;

        for (const output in byOutput) {
            const group = byOutput[output];
            const named = group
                .filter(w => w.name && namedSlots[w.name])
                .sort((a, b) => namedSlots[a.name].order - namedSlots[b.name].order);
            let outOfOrder = false;
            for (let i = 0; i < named.length; i++) {
                if (named[i].idx !== i + 1) {
                    outOfOrder = true;
                    break;
                }
            }
            if (!outOfOrder)
                continue;

            movedAny = true;
            const activeWs = group.find(w => w.is_active) ?? null;
            if (activeWs && (!focusedWs || output !== focusedWs.output))
                dirtyActive.push(activeWs.id);

            // Place all named slots on this output at 1..k in ascending order.
            for (let i = 0; i < named.length; i++)
                moveWorkspaceToIndex(named[i].name, i + 1);
        }

        if (!movedAny)
            return;

        _reorderRetries++;
        // Restore each affected monitor's active workspace and original focus.
        for (const id of dirtyActive)
            focusWorkspace(id);
        if (focusedWs)
            focusWorkspace(focusedWs.id);
    }

    function switchLayout() {
        action("SwitchLayout", {
            "layout": "Next"
        });
    }

    function focusWorkspaceUp() {
        action("FocusWorkspaceUp");
    }

    function focusWorkspaceDown() {
        action("FocusWorkspaceDown");
    }

    function focusColumnLeft() {
        action("FocusColumnLeft");
    }

    function focusColumnRight() {
        action("FocusColumnRight");
    }

    // Returns { total, active } for tiled scrolling columns on workspaceId.
    function columnsOn(workspaceId) {
        const cols = [];
        let focusedCol = -1;
        let activeCol = -1;
        const ws = workspaces.find(w => w.id === workspaceId);
        const activeId = ws?.active_window_id ?? null;
        for (const id in windows) {
            const w = windows[id];
            if (w.workspace_id !== workspaceId || w.is_floating)
                continue;
            const c = w.layout?.pos_in_scrolling_layout?.[0];
            if (c == null) continue;
            if (cols.indexOf(c) === -1)
                cols.push(c);
            if (focusedWindowId !== null && w.id === focusedWindowId)
                focusedCol = c;
            if (activeId !== null && w.id === activeId)
                activeCol = c;
        }
        cols.sort((a, b) => a - b);
        const chosen = focusedCol >= 0 ? focusedCol : activeCol;
        return {
            total: cols.length,
            active: chosen >= 0 ? cols.indexOf(chosen) : -1
        };
    }

    function toggleOverview() {
        action("ToggleOverview");
    }

    function quit() {
        action("Quit", {
            "skip_confirmation": true
        });
    }

    function sortWorkspaces(list) {
        return list.slice().sort((a, b) => a.output === b.output ? a.idx - b.idx : a.output.localeCompare(b.output));
    }

    function handle(event) {
        if (event.WorkspacesChanged) {
            workspaces = sortWorkspaces(event.WorkspacesChanged.workspaces);
            scheduleNamedWorkspaceReorder();
        } else if (event.WorkspaceActivated) {
            const {
                id,
                focused
            } = event.WorkspaceActivated;
            const output = workspaces.find(w => w.id === id)?.output;
            workspaces = workspaces.map(w => Object.assign({}, w, {
                    "is_active": w.output === output ? w.id === id : w.is_active,
                    "is_focused": focused ? w.id === id : w.is_focused
                }));
        } else if (event.WorkspaceActiveWindowChanged) {
            const e = event.WorkspaceActiveWindowChanged;
            workspaces = workspaces.map(w => w.id === e.workspace_id ? Object.assign({}, w, {
                    "active_window_id": e.active_window_id
                }) : w);
        } else if (event.WorkspaceUrgencyChanged) {
            const e = event.WorkspaceUrgencyChanged;
            workspaces = workspaces.map(w => w.id === e.id ? Object.assign({}, w, {
                    "is_urgent": e.urgent
                }) : w);
        } else if (event.WindowsChanged) {
            const list = event.WindowsChanged.windows;
            const map = {};
            const order = {};
            const byTime = list.slice().sort((a, b) => {
                const ta = a.focus_timestamp ? a.focus_timestamp.secs + a.focus_timestamp.nanos / 1e9 : 0;
                const tb = b.focus_timestamp ? b.focus_timestamp.secs + b.focus_timestamp.nanos / 1e9 : 0;
                return ta - tb;
            });
            for (const w of byTime) {
                map[w.id] = w;
                if (w.focus_timestamp)
                    order[w.id] = ++_focusSeq;
                if (w.is_focused)
                    focusedWindowId = w.id;
            }
            windows = map;
            focusOrder = order;
        } else if (event.WindowOpenedOrChanged) {
            const w = event.WindowOpenedOrChanged.window;
            const isNew = !(w.id in windows);
            const map = Object.assign({}, windows);
            map[w.id] = w;
            windows = map;
            if (w.is_focused) {
                focusedWindowId = w.id;
                focusOrder[w.id] = ++_focusSeq;
            }
            if (isNew)
                windowOpened(w);
        } else if (event.WindowClosed) {
            const map = Object.assign({}, windows);
            delete map[event.WindowClosed.id];
            delete focusOrder[event.WindowClosed.id];
            windows = map;
            if (focusedWindowId === event.WindowClosed.id)
                focusedWindowId = null;
        } else if (event.WindowLayoutsChanged) {
            const map = Object.assign({}, windows);
            for (const [id, layout] of event.WindowLayoutsChanged.changes) {
                if (map[id])
                    map[id] = Object.assign({}, map[id], {
                        "layout": layout
                    });
            }
            windows = map;
        } else if (event.WindowUrgencyChanged) {
            const e = event.WindowUrgencyChanged;
            if (windows[e.id]) {
                const map = Object.assign({}, windows);
                map[e.id] = Object.assign({}, map[e.id], {
                    "is_urgent": e.urgent
                });
                windows = map;
            }
        } else if (event.WindowFocusChanged) {
            const fid = event.WindowFocusChanged.id;
            focusedWindowId = fid;
            if (fid !== null)
                focusOrder[fid] = ++_focusSeq;
            const map = {};
            for (const id in windows) {
                const w = windows[id];
                const shouldFocus = fid !== null && w.id === fid;
                map[id] = w.is_focused === shouldFocus ? w : Object.assign({}, w, { "is_focused": shouldFocus });
            }
            windows = map;
        } else if (event.KeyboardLayoutsChanged) {
            keyboardLayouts = event.KeyboardLayoutsChanged.keyboard_layouts.names;
            keyboardLayoutIdx = event.KeyboardLayoutsChanged.keyboard_layouts.current_idx;
        } else if (event.KeyboardLayoutSwitched) {
            keyboardLayoutIdx = event.KeyboardLayoutSwitched.idx;
        } else if (event.OverviewOpenedOrClosed) {
            overviewOpen = event.OverviewOpenedOrClosed.is_open;
        } else if (event.ConfigLoaded && !event.ConfigLoaded.failed) {
            configLoaded();
        }
    }

    Process {
        id: stream
        running: true
        command: ["niri", "msg", "--json", "event-stream"]
        stdout: SplitParser {
            onRead: line => {
                try {
                    root.handle(JSON.parse(line));
                } catch (e) {
                    console.warn("niri: bad event", e);
                }
            }
        }
        // Reconnect if niri restarts or the stream dies.
        onExited: restart.start()
    }

    Timer {
        id: restart
        interval: 1000
        onTriggered: stream.running = true
    }

    Socket {
        id: requests
        path: Quickshell.env("NIRI_SOCKET")
        connected: true
        onConnectedChanged: {
            if (connected)
                root.scheduleNamedWorkspaceReorder();
            else
                reconnect.start();
        }
        parser: SplitParser {
            onRead: line => {
                if (!line.includes("\"Ok\""))
                    console.warn("niri:", line);
            }
        }
    }

    Timer {
        id: reconnect
        interval: 1000
        onTriggered: requests.connected = true
    }

    Timer {
        id: reorderTimer
        interval: 80
        onTriggered: root.enforceNamedWorkspaceOrder()
    }
}
