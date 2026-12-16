import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Bluetooth
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

FocusScope {
    id: root

    property bool open: false
    property int selected: 0
    property string activePrefix: ""
    property string armed: ""
    property bool showPassword: false

    readonly property bool clipboard: mode === "clip"
    readonly property int barOffset: FolioState.barHidden ? 0 : Theme.barTotal
    readonly property int topY: Math.max(barOffset + 24, Math.round(height * 0.16))
    readonly property int activeRowHeight: inbox && !actionNotice ? 58 : 44
    readonly property int chromeHeight: 122
    readonly property int maxRows: Math.max(3, Math.min(8, Math.floor((height - topY - chromeHeight - 28) / activeRowHeight)))
    readonly property bool loading: (clipboard && cliphist.running) || (lockedSection === "tms" && tmuxProbe.running) || (lockedSection === "ssh" && sshProbe.running)

    readonly property var prefixModes: ({
        "=": "calc",
        ">": "run",
        "+": "note",
        ":": "emoji",
        ";": "clip",
        "@": "controls"
    })

    readonly property string mode: prefixModes[activePrefix] ?? (activePrefix || "search")
    readonly property string arg: input.text.trim()
    readonly property bool directoryMode: lockedSection === "tms" || lockedSection === "ssh"
    readonly property bool inbox: mode === "controls" && lockedSection === "notifications"
    readonly property bool monoInput: mode === "run" || mode === "calc"

    readonly property var prompts: ({
        search: "Search apps, windows, or math…",
        windows: "Filter open windows…",
        actions: "Search system actions…",
        calc: "Expression (e.g. 240 * 1.15, 100 usd to eur)…",
        run: "Run a shell command…",
        note: "Append a note to " + noteName + "…",
        emoji: "Search symbols & emoji…",
        clip: "Search clipboard history…",
        controls: "Search connectors…",
        tmux: "Filter projects & tmux sessions…",
        ssh: "Filter SSH hosts & Tailscale peers…"
    })

    readonly property bool looksLikeMath: mode === "search" && arg.length >= 2 && (
        (/^[-(.\d]/.test(arg) && /[+*\/^%=]/.test(arg.slice(1)))
        || (/^[-(.\d]/.test(arg) && /\d\s*-\s*\d/.test(arg))
        || (/^\d+(?:\.\d+)?\s*[a-zA-Z%€$£¥]+\s+(?:to|in)\s+[a-zA-Z%€$£¥]+$/i.test(arg))
        || (/^(?:sqrt|sin|cos|tan|log|ln|abs|ceil|floor|round|0x[0-9a-f]+|0b[01]+)\b/i.test(arg) && /[(\s]/.test(arg))
    )
    readonly property bool calcActive: mode === "calc" || looksLikeMath
    property string calcFor: ""
    property string calcResult: ""
    readonly property bool calcReady: calcActive && arg !== "" && calcFor === arg && calcResult !== ""
        && !(mode === "search" && calcResult.toLowerCase() === arg.toLowerCase())

    readonly property string noteName: Generated.notesFile.split("/").pop()

    readonly property var icons: ({
        app: "apps", window: "web_asset", command: "bolt", setting: "tune", scheme: "palette",
        sum: "calculate", clip: "content_paste", run: "terminal", note: "edit_note",
        emoji: "mood", tmux: "terminal", project: "folder", ssh: "dns", tailnet: "lan",
        mode: "chevron_right", hint: "more_horiz"
    })

    readonly property string modeIcon: {
        if (pendingNetwork) return "lock";
        if (calcActive) return "calculate";
        if (inbox) return "notifications";
        if (lockedSection === "wifi") return Network.icon;
        if (lockedSection === "bluetooth") return BluetoothService.icon;
        if (lockedSection === "power") return "bolt";
        if (lockedSection === "display") return "monitor";
        if (lockedSection === "audio") return "graphic_eq";
        if (lockedSection === "theme") return "palette";
        if (lockedSection === "tms") return "terminal";
        if (lockedSection === "ssh") return "dns";
        return ({
            search: "search",
            windows: "web_asset",
            actions: "bolt",
            calc: "calculate",
            run: "terminal",
            note: "edit_note",
            emoji: "mood",
            clip: "content_paste",
            controls: "tune"
        })[mode] ?? "search";
    }

    readonly property string modeChip: {
        if (mode === "controls") return lockedSection ? "" : "Controls";
        return ({
            actions: "Actions",
            windows: "Windows",
            calc: "Calc",
            run: "Run",
            note: "Note",
            emoji: "Emoji",
            clip: "Clip"
        })[mode] ?? "";
    }

    readonly property string heading: {
        if (pendingNetwork) return "Wi-Fi authentication";
        if (mode === "search") return calcReady && items.length === 1 ? "Calculator" : arg ? "Results" : "Quick access";
        if (inbox) return actionNotice ? "Notification actions" : "Notifications";
        if (lockedSection === "tms") return "Projects & tmux";
        if (lockedSection === "ssh") return "SSH & Tailscale";
        if (mode === "controls") {
            if (lockedAction) return ({ wifi: "Networks", bluetooth: "Devices", power: "Power profiles" })[lockedSection] ?? "Options";
            if (lockedSection) return controls.sectionTitle(lockedSection);
            return "Controls";
        }
        return ({
            windows: "Open windows",
            actions: "Actions",
            calc: "Calculator",
            run: "Run command",
            note: "Quick note",
            emoji: "Symbols & emoji",
            clip: "Clipboard"
        })[mode] ?? mode;
    }

    readonly property bool canStepBack: !!pendingNetwork || !!actionNotice || !!activePrefix

    function titleFor(item) {
        if (!item) return "";
        const prefix = item.kind === "command" && item.verb ? item.verb + " " : "";
        return prefix + String(item.name ?? "").replace(/\s+/g, " ");
    }

    function iconFor(item) {
        if (!item) return "search";
        if (item.icon) return item.icon;
        if (inbox) return "notifications";
        return icons[item.kind] ?? "search";
    }

    function currentPrefixSig() {
        if (!activePrefix) return "";
        if (activePrefix === "@")
            return "@" + (lockedSection ? lockedSection + " " : "") + (lockedAction ? lockedAction + " " : "");
        return activePrefix;
    }

    property var emojis: []
    property var clipEntries: []
    property var tmuxEntries: []
    property var sshEntries: []

    // Sequential thumbnail cache for clipboard images (avoids spawning magick on every keystroke/scroll).
    property var thumbCache: ({})
    property var _thumbQueue: []
    property var _thumbPending: ({})

    function requestThumb(clipId, format) {
        if (!clipId || !format || Privacy.screen) return;
        if (thumbCache[clipId] || _thumbPending[clipId]) return;
        _thumbPending[clipId] = true;
        _thumbQueue.push({ id: clipId, format: format });
        if (!thumbProc.running) _drainThumbQueue();
    }

    function _drainThumbQueue() {
        if (!open || !clipboard || !_thumbQueue.length) return;
        const job = _thumbQueue.shift();
        thumbProc.clipId = job.id;
        thumbProc.command = [
            "sh", "-c",
            'printf "%s" "$1" | "$2" decode | "$3" -limit time 3 -limit disk 0 "$4:-[0]" -thumbnail 96x64 -strip png:- | base64 -w0',
            "sh", job.id, Generated.cliphist, Generated.magick, job.format
        ];
        thumbProc.running = true;
    }

    function clearThumbCache() {
        if (thumbProc.running) thumbProc.running = false;
        _thumbQueue = [];
        _thumbPending = ({});
        thumbCache = ({});
    }

    Process {
        id: thumbProc
        property string clipId: ""
        stdout: StdioCollector {
            onStreamFinished: {
                if (root.open && root.clipboard && text) {
                    const next = Object.assign({}, root.thumbCache);
                    next[thumbProc.clipId] = "data:image/png;base64," + text;
                    root.thumbCache = next;
                }
                root._drainThumbQueue();
            }
        }
        onExited: if (!stdout.text) root._drainThumbQueue()
    }

    // Multi-tier fuzzy scorer: exact -> prefix -> word-start -> acronym -> multi-word -> compact subsequence.
    function fuzzyScore(q, texts) {
        if (!q) return 0;
        let best = Infinity;
        const words = q.split(/\s+/).filter(w => w !== "");
        const singleWord = words.length === 1;
        for (let tIdx = 0; tIdx < texts.length; tIdx++) {
            const hay = String(texts[tIdx] || "").toLowerCase();
            if (!hay) continue;
            const offset = tIdx * 12;
            if (hay === q) {
                best = Math.min(best, offset);
                continue;
            }
            if (hay.startsWith(q)) {
                best = Math.min(best, 4 + offset);
                continue;
            }
            const hayWords = hay.split(/[\s\-_./·:]+/).filter(Boolean);
            if (singleWord && hayWords.some(w => w.startsWith(q))) {
                best = Math.min(best, 10 + offset);
                continue;
            }
            if (singleWord && q.length >= 2 && hayWords.length >= q.length) {
                let wi = 0;
                for (let ci = 0; ci < hayWords.length && wi < q.length; ci++) {
                    if (hayWords[ci].charAt(0) === q.charAt(wi)) wi++;
                }
                if (wi === q.length) {
                    best = Math.min(best, 16 + offset);
                    continue;
                }
            }
            if (words.every(w => hay.includes(w))) {
                best = Math.min(best, 22 + offset);
                continue;
            }
            if (tIdx === 0 && singleWord && q.length >= 2) {
                let qi = 0;
                let firstIdx = -1;
                let gaps = 0;
                let prev = -1;
                for (let hi = 0; hi < hay.length && qi < q.length; hi++) {
                    if (hay.charAt(hi) === q.charAt(qi)) {
                        if (firstIdx < 0) firstIdx = hi;
                        if (prev >= 0 && hi > prev + 1) gaps += (hi - prev - 1);
                        prev = hi;
                        qi++;
                    }
                }
                if (qi === q.length && gaps <= Math.max(6, q.length * 3))
                    best = Math.min(best, 32 + Math.min(18, gaps) + (firstIdx === 0 ? -2 : 0));
            }
        }
        return best;
    }

    function slotLabelForWorkspace(wsId) {
        const ws = Niri.workspaces.find(w => w.id === wsId);
        if (!ws) return "";
        const slot = Niri.namedSlots[ws.name];
        const key = ws.name ? (slot?.key ?? String(ws.idx)) : String(ws.idx);
        return slot ? slot.label + " · " + key : "Desk " + key;
    }

    function buildActions() {
        const list = [
            { kind: "setting", verb: "Open", name: "Open Dashboard", icon: "dashboard", detail: "Super+A", words: "control center settings brightness", keepOpen: true, run: () => Panels.open("dashboard", Panels.output) },
            { kind: "setting", verb: "Open", name: "VPN settings", badge: "Network", icon: "vpn_lock", detail: Network.vpnName || "Throne", words: "vpn tunnel throne", run: () => Panels.open("vpn", Panels.output) },
            { kind: "command", verb: "Copy", name: "IP address", badge: "Network", icon: "content_copy", detail: Network.label, words: "ip network local address", run: () => Network.copyIp() },
            ...Theme.schemes.filter(scheme => scheme.id !== Theme.currentThemeId).map(scheme => ({
                kind: "scheme", verb: "Use", name: scheme.name, badge: "Theme",
                swatch: controls.themeSwatches[scheme.id] ?? null,
                detail: scheme.id === "paper" ? "Light theme" : "Dark theme",
                words: "theme scheme colour color switch appearance",
                run: () => Theme.setScheme(scheme.id)
            })),
            { kind: "setting", verb: "Toggle", name: "Colour pictures", badge: "Theme", icon: "tonality", detail: Theme.colour ? "Tinted" : "Monochrome", words: "colour color tint shaders pictures", run: () => { Theme.colour = !Theme.colour; } },
            { kind: "command", verb: Notifs.focusSeconds ? "End" : "Start", name: "focus mode", badge: "Focus", icon: "timer", detail: Notifs.focusSeconds ? Math.ceil(Notifs.focusSeconds / 60) + " min left" : "25 min · hide the bar", words: "pomodoro focus work timer", run: () => Notifs.toggleFocus() },
            { kind: "setting", verb: Notifs.dnd ? "Allow" : "Hold", name: "Quiet mode", badge: Notifs.dnd ? "On" : "Off", icon: Notifs.dnd ? "notifications_off" : "notifications", detail: Notifs.dnd ? "Notifications silenced" : "Do Not Disturb", words: "quiet dnd do not disturb mute notifications", run: () => { Notifs.toggleDnd(); } },
            { kind: "setting", verb: "Toggle", connector: "display", name: Toggles.nightLight ? "Turn off night light" : "Turn on night light", badge: Toggles.nightLight ? "On" : "Off", icon: "nightlight", detail: Toggles.nightLight ? "Warm" : "Neutral", words: "night light warm redshift wlsunset", run: () => { Toggles.nightLight = !Toggles.nightLight; } },
            { kind: "setting", verb: "Toggle", name: "Keep Awake", badge: Toggles.caffeine ? "On" : "Off", icon: "coffee", detail: Toggles.caffeine ? "Idle inhibited" : "Prevent sleep", words: "keep awake caffeine stay awake sleep idle", run: () => { Toggles.caffeine = !Toggles.caffeine; } },
            { kind: "setting", verb: Audio.micMuted ? "Unmute" : "Mute", connector: "audio", name: Audio.micMuted ? "Unmute microphone" : "Mute microphone", badge: Audio.micMuted ? "Muted" : "Live", icon: Audio.micMuted ? "mic_off" : "mic", detail: Audio.micMuted ? "Currently muted" : "Currently live", words: "mic microphone mute audio", run: () => Audio.toggleMicMute() },
            { kind: "setting", verb: Audio.muted ? "Unmute" : "Mute", connector: "audio", name: Audio.muted ? "Unmute audio" : "Mute audio", badge: Audio.muted ? "Muted" : Math.round(Audio.volume * 100) + "%", icon: Audio.muted ? "volume_off" : "volume_up", detail: Privacy.screen ? "" : Audio.deviceName, words: "volume sound mute audio", run: () => Audio.toggleMute() },
            { kind: "setting", verb: "Open", name: "Open Calendar", icon: "calendar_today", detail: Time.format("dddd d MMMM"), words: "calendar date month week", keepOpen: true, run: () => Panels.open("calendar", Panels.output) },
            { kind: "command", verb: "Show", name: "Keyboard shortcuts", badge: "Help", icon: "keyboard", detail: "Key & mouse bindings", words: "keys keybinds shortcuts help sheet", keepOpen: true, run: () => Panels.open("keys", Panels.output) },
            { kind: "command", verb: FolioState.barHidden ? "Show" : "Hide", name: "the top bar", badge: "View", icon: "web_asset", detail: "Zen full-height mode", words: "bar top rail hide show zen fullscreen", run: () => { FolioState.setBarHidden(!FolioState.barHidden); } },
            { kind: "command", verb: "Next", name: "desk view", badge: "Canvas", icon: "wallpaper", detail: "Currently " + FolioState.view, words: "next view canvas wallpaper turn desk", run: () => FolioState.stepView(1) },
            { kind: "command", verb: "Show", name: "Orbit view", badge: "Canvas", icon: "blur_circular", detail: "Workspaces in orbit", words: "orbit view planets desk", run: () => FolioState.show("orbit") },
            { kind: "command", verb: "Show", name: "Cosmos view", badge: "Canvas", icon: "auto_awesome", detail: "Galaxies, nebulas & stars", words: "cosmos universe galaxy galaxies nebula nebulas stars space view desk", run: () => FolioState.show("cosmos") },
            { kind: "command", verb: "Show", name: "Dial view", badge: "Canvas", icon: "schedule", detail: "24-hour activity ring", words: "dial view clock ring day", run: () => FolioState.show("dial") },
            { kind: "command", verb: "Show", name: "Numeral view", badge: "Canvas", icon: "tag", detail: "Particle desk number", words: "numeral view number desk", run: () => FolioState.show("numeral") },
            { kind: "command", verb: "Show", name: "Plate view", badge: "Canvas", icon: "waves", detail: "Interference waves", words: "plate view generative waves art", run: () => FolioState.show("plate") },
            { kind: "command", verb: "Show", name: "Words view", badge: "Canvas", icon: "format_quote", detail: "Spoken time & live lyrics", words: "words view lyrics waves", run: () => FolioState.show("words") },
            { kind: "command", verb: "Lock", name: "screen", badge: "Power", icon: "lock", detail: "Session lock", words: "lock screen desk", run: () => Quickshell.execDetached(Generated.lockCommand) },
            { kind: "command", verb: "Suspend", name: "machine", badge: "Power", icon: "bedtime", detail: "Sleep", words: "suspend sleep hibernate", run: () => Quickshell.execDetached(["systemctl", "suspend"]) },
            { kind: "command", verb: "Log out", name: "of niri", badge: "Power", icon: "logout", detail: "End session", words: "logout log out quit exit niri", confirm: true, run: () => Quickshell.execDetached(["niri", "msg", "action", "quit", "--skip-confirmation"]) },
            { kind: "command", verb: "Restart", name: "machine", badge: "Power", icon: "restart_alt", detail: "Reboot", words: "restart reboot", confirm: true, run: () => Quickshell.execDetached(["systemctl", "reboot"]) },
            { kind: "command", verb: "Shut down", name: "machine", badge: "Power", icon: "power_settings_new", detail: "Power off", words: "shutdown shut down poweroff power off", confirm: true, run: () => Quickshell.execDetached(["systemctl", "poweroff"]) }
        ];
        if (mode !== "controls") {
            const words = {
                wifi: "wifi network internet connect", bluetooth: "bt headphones devices",
                display: "monitor screen", audio: "sound output speakers headphones volume",
                power: "battery profiles performance session", theme: "palette colors appearance",
                notifications: "inbox notices history", tms: "tmux sessions projects", ssh: "hosts tailnet"
            };
            for (const section of controls.sections) {
                list.push({
                    kind: "mode", connector: section.key, alias: section.alias,
                    name: section.title, icon: section.icon, badge: "@" + section.alias,
                    detail: Privacy.screen && ["wifi", "bluetooth", "audio"].includes(section.key) ? "" : section.status,
                    prefix: "@" + section.key + " ", words: section.key + " " + words[section.key]
                });
            }
        }
        if (!Privacy.screen) {
            const outputs = Audio.outputs.filter(node => node.name).map(node => ({
                kind: "setting", connector: "audio", verb: "Select output",
                name: "Use " + (node.description || node.nickname || node.name),
                badge: node === Audio.sink ? "Current" : "", detail: "Audio output",
                icon: "graphic_eq", words: "audio sound output speakers headphones",
                run: () => Audio.selectOutput(node)
            }));
            list.unshift(...outputs);
        }
        list.push({ kind: "setting", connector: "audio", name: "Open audio mixer",
            icon: "tune", words: "volume mixer pwvucontrol", run: () => Quickshell.execDetached(["pwvucontrol"]) });
        if (PowerMode.available) {
            for (const m of PowerMode.modes) {
                list.push({
                    kind: "setting",
                    verb: "Set",
                    connector: "power",
                    name: "Enable " + m.name + " mode",
                    badge: PowerMode.current === m.id ? "Current" : "",
                    icon: m.icon || "speed",
                    detail: m.detail,
                    words: "power mode cpu " + m.name + " " + m.key + " tdp battery",
                    run: () => PowerMode.set(m.id)
                });
            }
        }
        if (BluetoothService.enabled && !Privacy.screen) {
            for (const device of BluetoothService.devices) {
                const name = BluetoothService.deviceLabel(device);
                if (!name || !device.paired || device.pairing || device.state === BluetoothDeviceState.Connecting) continue;
                const connected = device.connected;
                const icon = BluetoothService.deviceIcon(device);
                list.push({
                    kind: "setting", connector: "bluetooth", icon: icon,
                    name: (connected ? "Disconnect " : "Connect ") + name,
                    badge: connected ? "Connected" : "Paired", confirm: connected,
                    words: "bluetooth " + icon + " " + name,
                    run: () => connected ? device.disconnect() : device.connect()
                });
            }
        }
        if (Display.available) {
            for (const r of [0, ...Display.rates]) {
                const hz = Display.hz(r);
                list.push({
                    kind: "setting", connector: "display", verb: "Apply", hz: hz,
                    name: "Set refresh rate to " + (r ? hz + " Hz" : "Auto"),
                    badge: Display.choice === r ? "Current" : "",
                    icon: "monitor", detail: r ? "" : "Lower on battery",
                    words: "refresh rate hz display screen monitor " + (r ? hz + "hz " + hz + " hz" : "automatic adaptive"),
                    run: () => Display.setChoice(r)
                });
            }
        }
        if (Media.active) {
            list.push({
                kind: "command",
                verb: Media.playing ? "Pause" : "Play",
                name: Media.title,
                badge: "Media",
                icon: Media.playing ? "pause" : "play_arrow",
                detail: Media.artist,
                words: "play pause music media track song",
                run: () => Media.player?.togglePlaying()
            });
            list.push({
                kind: "command",
                verb: "Next",
                name: "track",
                badge: "Media",
                icon: "skip_next",
                detail: Media.title,
                words: "next skip track song music",
                run: () => Media.player?.next()
            });
        }
        list.push(
            { kind: "mode", name: "Connectors", badge: "@", icon: "tune", detail: "Browse system controls", prefix: "@", words: "controls settings connectors" },
            { kind: "mode", name: "Clipboard history", badge: ";", icon: "content_paste", detail: "Search & paste recent copies", prefix: ";", words: "clip clipboard history paste copy" },
            { kind: "mode", name: "Symbols & emoji", badge: ":", icon: "mood", detail: "Search Unicode symbols", prefix: ":", words: "emoji symbol unicode" },
            { kind: "mode", name: "Calculator", badge: "=", icon: "calculate", detail: "Math & unit conversions", prefix: "=", words: "calc calculator math convert currency" },
            { kind: "mode", name: "Run shell command", badge: ">", icon: "terminal", detail: "Execute in Ghostty or background", prefix: ">", words: "run shell command exec terminal" },
            { kind: "mode", name: "Append quick note", badge: "+", icon: "edit_note", detail: "Save to " + noteName, prefix: "+", words: "note append dump obsidian" }
        );
        return list;
    }

    property var pendingNetwork: null
    onPendingNetworkChanged: {
        showPassword = false;
        password.clear();
        if (pendingNetwork) password.forceActiveFocus();
        else if (open) input.forceActiveFocus();
    }

    property string lockedSection: ""
    property string lockedAction: ""
    readonly property string lockedPath: lockedSection + (lockedSection ? " " : "")
        + lockedAction + (lockedAction ? " " : "")

    // Commit control tokens only on explicit delimiter (whitespace) so typing
    // "@w" -> "@wi" -> "@wifi" or "@wifi c" -> "@wifi co" never jumps lists.
    function lockTokens() {
        if (mode !== "controls") return;
        let rest = input.text.replace(/^\s+/, "");
        let section = lockedSection;
        let action = lockedAction;

        if (!section) {
            const m = rest.match(/^(\S+)\s+([\s\S]*)$/);
            if (m) {
                const matched = controls.matchSection(m[1]);
                if (matched) {
                    section = matched;
                    rest = m[2];
                }
            }
        }
        if (section && !action && section !== "theme" && section !== "tms" && section !== "ssh" && section !== "notifications") {
            const m2 = rest.match(/^(\S+)\s+([\s\S]*)$/);
            if (m2) {
                const matchedAct = controls.matchAction(section, m2[1]);
                if (matchedAct) {
                    action = matchedAct;
                    rest = m2[2];
                }
            }
        }

        if (lockedSection !== section) lockedSection = section;
        if (lockedAction !== action) lockedAction = action;
        if (input.text !== rest) {
            input.text = rest;
            input.cursorPosition = rest.length;
        }
    }

    LauncherControls {
        id: controls
        section: root.mode === "controls" ? root.lockedSection : ""
        action: root.mode === "controls" ? root.lockedAction : ""
        filter: root.mode === "controls" ? input.text : ""
        onPasswordRequested: network => root.pendingNetwork = network
    }

    property var actionNotice: null
    property int noticeIndex: 0

    function closeNoticeActions() {
        actionNotice = null;
        selected = Math.min(noticeIndex, Math.max(items.length - 1, 0));
    }

    Connections {
        target: Privacy
        function onScreenChanged() {
            if (Privacy.screen && root.inbox) root.start("@notifications ");
        }
    }

    // Use Qt's clipboard so notification text never enters a process argument.
    TextEdit {
        id: copyBuffer
        visible: false
        textFormat: TextEdit.PlainText
    }

    function performNotice(n, op, action) {
        if (Privacy.screen || !n || !Notifs.history.includes(n)) return;
        actionNotice = null;
        if (op === "copy") {
            copyBuffer.text = [Logic.plain(n.summary), Logic.plain(n.body)].filter(Boolean).join("\n");
            copyBuffer.selectAll();
            copyBuffer.copy();
            copyBuffer.clear();
            Panels.close();
        } else if (op === "dismiss") {
            n.dismiss();
        } else if (op === "invoke") {
            Panels.close();
            action.invoke();
        } else {
            Notifs.activate(n);
        }
    }

    function notificationRows() {
        const q = arg.toLowerCase();
        if (q === "dnd") {
            return [{
                kind: "setting", name: "Do Not Disturb", badge: Notifs.dnd ? "On" : "Off",
                detail: Notifs.dnd ? "Turn off" : "Turn on",
                icon: "do_not_disturb_on", keepOpen: true, run: () => Notifs.toggleDnd()
            }];
        }
        if (Privacy.screen) return [];
        const n = actionNotice;
        if (n) {
            const rows = [{ kind: "notice", notice: n, name: "Open notification", icon: "open_in_new" }];
            for (const action of n.actions ?? []) {
                if (action.identifier !== "default") {
                    rows.push({
                        kind: "notice", notice: n, name: action.text || action.identifier,
                        op: "invoke", action: action, icon: "bolt"
                    });
                }
            }
            rows.push(
                { kind: "notice", notice: n, name: "Copy text", op: "copy", icon: "content_copy", badge: "^C" },
                { kind: "notice", notice: n, name: "Dismiss", op: "dismiss", icon: "delete", badge: "Del" }
            );
            return rows;
        }
        if (q === "clear") {
            return !Notifs.count ? [] : [{
                kind: "setting", name: "Clear all notifications", badge: String(Notifs.count),
                detail: "Remove all from history",
                verb: "Clear all", icon: "delete_sweep", confirm: true, keepOpen: true,
                run: () => { if (!Privacy.screen) Notifs.clearAll(); start("@notifications "); }
            }];
        }
        const words = q.split(/\s+/).filter(Boolean);
        const unreadOnly = words[0] === "unread";
        if (unreadOnly) words.shift();
        const rows = [];
        for (const notice of Notifs.history) {
            const unread = Notifs.unread.includes(notice.id);
            if (unreadOnly && !unread) continue;
            const sender = Notifs.groupKey(notice);
            const summary = Logic.plain(notice.summary);
            const body = Logic.plain(notice.body);
            const hay = [sender, summary, body].join(" ").toLowerCase();
            if (!words.every(word => hay.includes(word))) continue;
            rows.push({
                kind: "notice", notice: notice, name: summary || sender, body: body,
                badge: unread ? "Unread" : "",
                detail: sender + " · " + Notifs.timeAgo(notice),
                icon: unread ? "mark_email_unread" : "drafts"
            });
        }
        return rows;
    }

    readonly property var items: {
        const out = [];
        if (!open || pendingNetwork) return out;
        const q = arg.toLowerCase();

        if (mode === "clip") {
            if (Privacy.screen) return out;
            const words = q.split(/\s+/).filter(w => w !== "");
            const matched = clipEntries.filter(l => {
                const preview = l.slice(l.indexOf("\t") + 1).toLowerCase();
                return words.every(w => preview.includes(w));
            }).slice(0, 40);
            for (const line of matched) {
                const tab = line.indexOf("\t");
                const clipId = tab > 0 ? line.slice(0, tab) : "";
                const preview = line.slice(tab + 1).replace(/\s+/g, " ").trim();
                const image = preview.match(/^\[\[ binary data .* (png|jpe?g|webp) (\d+x\d+) \]\]$/i);
                const link = preview.match(/^https?:\/\/([^/?#\s]+)/i);
                const swatch = /^#(?:[\da-f]{3}|[\da-f]{6})$/i.test(preview);
                const code = /^(?:const |let |var |function |def |class |import |fn |#include |#!)|=>|[{};]$/.test(preview);
                const kindLabel = image ? "Image" : link ? "Link" : swatch ? "Color" : code ? "Code" : "Text";
                out.push({
                    kind: "clip",
                    verb: "Copy",
                    clipId: clipId,
                    line: line,
                    label: kindLabel,
                    badge: kindLabel,
                    icon: image ? "image" : link ? "link" : code ? "code" : "content_paste",
                    name: image ? image[1].toUpperCase() + "  ·  " + image[2] : preview,
                    detail: link ? link[1] : "",
                    format: image?.[1].toLowerCase() ?? ""
                });
            }
            return out;
        }

        if (mode === "run") {
            if (arg) out.push({ kind: "run", verb: "Run", name: arg, badge: "Shell", detail: "in Ghostty", icon: "terminal" });
            return out;
        }

        if (mode === "note") {
            if (arg) out.push({ kind: "note", verb: "Note", name: arg, badge: noteName, detail: "Append bullet", icon: "edit_note" });
            return out;
        }

        if (mode === "emoji") {
            const words = q.split(/\s+/).filter(w => w !== "");
            for (const e of emojis.filter(x => words.every(w => x.name.includes(w))).slice(0, 48)) {
                const pretty = e.name.charAt(0).toUpperCase() + e.name.slice(1);
                out.push({ kind: "emoji", verb: "Copy", name: pretty, detail: "", emoji: e.char });
            }
            return out;
        }

        if (mode === "calc") {
            if (calcReady)
                out.push({ kind: "sum", verb: "Copy", name: calcResult, detail: arg, badge: "Result", value: calcResult });
            else if (arg !== "")
                out.push({ kind: "hint", verb: "", name: calcFor === arg ? "Unable to evaluate expression" : "Calculating…", detail: arg });
            return out;
        }

        if (inbox) return notificationRows();
        if (directoryMode) {
            const entries = lockedSection === "tms" ? tmuxEntries : sshEntries;
            if (!q) return entries.slice(0, 28);
            const scored = [];
            for (const entry of entries) {
                const s = fuzzyScore(q, [entry.name, entry.detail, entry.path, entry.copyValue]);
                if (isFinite(s)) scored.push(Object.assign({}, entry, { score: s }));
            }
            scored.sort((a, b) => a.score - b.score || a.name.localeCompare(b.name));
            return scored.slice(0, 28);
        }
        const scoped = mode === "controls" && ["audio", "display"].includes(lockedSection);
        if (mode === "controls" && !scoped) return controls.rows;

        const actionRows = [];
        if (q || mode === "actions" || scoped) {
            for (const action of buildActions()) {
                if (scoped && action.connector !== lockedSection) continue;
                let score = fuzzyScore(q, [action.name, action.verb, action.words, action.detail]);
                if (action.hz && q.replace(/ *hz$/, "") === String(action.hz)) score = -25;
                else if (action.hz !== undefined && ["refresh rate", "refresh", "display", "hz"].includes(q)) score = 0;
                else if (q.length >= 2 && action.kind === "mode" && action.connector
                    && (action.connector.startsWith(q) || action.name.toLowerCase().startsWith(q)
                        || action.alias === q || (action.connector === "tms" && "tmux".startsWith(q)))) score = -50;
                if (isFinite(score)) actionRows.push(Object.assign({}, action, { score: score + 5, order: actionRows.length }));
            }
            if (q) actionRows.sort((left, right) => left.score - right.score || left.order - right.order);
            if (mode === "actions" || scoped) return actionRows;
        }

        const windows = [];
        const runningApps = new Set();
        for (const win of Object.values(Niri.windows)) {
            const app = Niri.appEntry(win.app_id);
            if (app) runningApps.add(app.id);
            if ((!q || mode === "windows") && win.id === Niri.focusedWindowId) continue;
            const [name, title] = Logic.inFocus(app?.name || win.app_id || "", Privacy.screen ? "" : win.title || "");
            const desk = slotLabelForWorkspace(win.workspace_id);
            const score = fuzzyScore(q, [name, title, win.app_id, desk]);
            if (!isFinite(score)) continue;
            windows.push({
                kind: "window",
                name: name,
                badge: "Open",
                detail: [title, desk].filter(Boolean).join(" · "),
                winId: win.id,
                app: app,
                score: score,
                recent: Niri.focusOrder[win.id] ?? 0
            });
        }
        windows.sort((left, right) => left.score - right.score || right.recent - left.recent);
        if (mode === "windows") return windows;

        const apps = [];
        for (const app of DesktopEntries.applications.values) {
            if (runningApps.has(app.id) && (!q || windows.some(win => win.app?.id === app.id))) continue;
            const detail = app.genericName && app.genericName.toLowerCase() !== app.name.toLowerCase() ? app.genericName : "";
            const score = fuzzyScore(q, [app.name, detail, app.id, (app.keywords || []).join(" ")]);
            if (isFinite(score)) {
                const count = usage.counts[app.id] ?? 0;
                if (!q && (!count || Privacy.screen)) continue;
                const boost = count > 0 ? Math.min(5, Math.log(1 + count) * 1.4) : 0;
                apps.push({
                    kind: "app",
                    name: app.name,
                    detail: detail,
                    app: app,
                    score: score + 2 - boost,
                    count: count
                });
            }
        }
        apps.sort((left, right) => left.score - right.score || right.count - left.count || left.name.localeCompare(right.name));
        if (!q) return [...apps.slice(0, 5), ...windows.slice(0, 3)];

        const projects = q.length < 2 ? [] : tmuxEntries.map(entry => Object.assign({}, entry, {
            score: fuzzyScore(q, [entry.name, entry.name.replace(/^\./, "")]) + 3
        })).filter(entry => isFinite(entry.score));

        const combined = [...windows, ...apps, ...projects, ...actionRows];
        combined.forEach((item, index) => item.order = index);
        combined.sort((left, right) => left.score - right.score || left.order - right.order);

        const top = combined.slice(0, 32);
        if (looksLikeMath) {
            if (calcReady) {
                top.unshift({ kind: "sum", verb: "Copy", name: calcResult, detail: arg, badge: "Calc", value: calcResult });
            } else if (!top.length && calcFor !== arg) {
                top.push({ kind: "hint", name: "Calculating…", detail: arg });
            }
        }
        return top;
    }

    readonly property var first: items[selected] ?? null

    function inTerminal(command) {
        return Generated.terminal.concat(["-e"], command);
    }

    function openProject(item, here) {
        if (!here && item.windowId != null && Niri.windows[item.windowId]) {
            Niri.focusWindow(item.windowId);
            return;
        }
        const code = Niri.workspaces.find(ws => ws.name === "code");
        if (!here && code) Niri.focusWorkspace(code.id);
        const command = item.kind === "tmux"
            ? ["attach-session", "-t", "=" + item.name]
            : ["new-session", "-As", item.sessionName, "-c", item.path];
        Niri.spawn(Generated.terminal.concat(["--gtk-single-instance=false", "-e", "tmux"], command));
    }

    function activate(i, shift) {
        const item = items[i];
        if (!item || item.kind === "hint") return;

        selected = i;
        if (item.kind === "clip" && shift && armed !== "Delete") {
            armed = "Delete";
            return;
        }
        if (item.confirm) {
            const token = item.verb || item.name;
            if (armed !== token) {
                armed = token;
                return;
            }
        }
        armed = "";

        switch (item.kind) {
        case "notice":
            performNotice(item.notice, item.op, item.action);
            return;
        case "mode":
            start(item.prefix);
            return;
        case "window":
        case "app": {
            if (item.kind === "window" && (!shift || !item.app)) {
                Niri.focusWindow(item.winId);
                Panels.close();
                return;
            }
            const counts = Object.assign({}, usage.counts);
            counts[item.app.id] = (counts[item.app.id] ?? 0) + 1;
            usage.counts = counts;
            Niri.spawn(item.app.runInTerminal ? inTerminal(item.app.command) : item.app.command);
            Panels.close();
            return;
        }
        case "setting":
        case "command":
        case "scheme":
            if (!item.keepOpen) Panels.close();
            if (item.run) item.run();
            return;
        case "sum":
            Niri.spawn([Generated.wlCopy, item.value]);
            Panels.close();
            return;
        case "clip":
            if (shift) {
                Quickshell.execDetached(["sh", "-c", 'printf "%s" "$1" | "$2" delete', "sh", item.line, Generated.cliphist]);
                clipEntries = clipEntries.filter(l => l !== item.line);
                return;
            }
            Quickshell.execDetached(["sh", "-c", 'printf "%s" "$1" | "$2" decode | "$3"', "sh", item.line, Generated.cliphist, Generated.wlCopy]);
            Panels.close();
            return;
        case "run":
            if (!arg) return;
            Niri.spawn(shift ? ["sh", "-c", arg] : inTerminal(["sh", "-c", arg + '; exec "${SHELL:-sh}"']));
            Panels.close();
            return;
        case "note":
            if (!arg) return;
            Quickshell.execDetached(["sh", "-c", 'printf -- "- %s\\n" "$1" >> "$2"', "sh", arg, Generated.notesFile]);
            Panels.close();
            return;
        case "emoji":
            Niri.spawn([Generated.wlCopy, item.emoji]);
            Panels.close();
            return;
        case "tmux":
        case "project":
            openProject(item, shift);
            Panels.close();
            return;
        case "ssh":
        case "tailnet":
            if (shift) Niri.spawn([Generated.wlCopy, item.copyValue || item.host]);
            else Niri.spawn(inTerminal(["ssh", item.host]));
            Panels.close();
            return;
        }
    }

    function move(delta) {
        if (items.length <= 0) return;
        selected = (selected + delta + items.length) % items.length;
        list.positionViewAtIndex(selected, ListView.Contain);
    }

    function stepBack() {
        if (armed) {
            armed = "";
        } else if (pendingNetwork) {
            pendingNetwork = null;
        } else if (inbox && actionNotice) {
            closeNoticeActions();
        } else if (mode === "controls") {
            start(controls.parentQuery);
        } else if (activePrefix) {
            start("");
        } else {
            Panels.close();
        }
    }

    visible: opacity > 0
    enabled: open
    focus: open
    opacity: open ? 1 : 0

    // Instant open for high-frequency command menu; brisk exit fade.
    Behavior on opacity {
        enabled: !root.open && !Theme.reduceMotion
        NumberAnimation { duration: 85; easing.type: Easing.OutCubic }
    }

    function start(pref) {
        const raw = String(pref || "");
        actionNotice = null;
        pendingNetwork = null;
        armed = "";
        const prefix = ["windows", "actions"].includes(raw) ? raw : prefixModes[raw.charAt(0)] ? raw.charAt(0) : "";
        lockedAction = "";
        lockedSection = "";
        activePrefix = prefix;
        input.text = raw.slice(prefix.length);
        lockTokens();
        selected = 0;
        list.positionViewAtBeginning();
        input.forceActiveFocus();
    }

    onInboxChanged: if (!inbox && !Privacy.screen) Notifs.unread = []

    onOpenChanged: {
        if (open) {
            start(Panels.launcherPrefix);
            Panels.launcherPrefix = "";
        } else {
            armed = "";
            pendingNetwork = null;
            actionNotice = null;
            activePrefix = "";
            lockedAction = "";
            lockedSection = "";
            input.clear();
            clipEntries = [];
            clearThumbCache();
        }
    }

    Connections {
        target: Panels
        enabled: root.open
        function onLauncherRequested(prefix) {
            if (prefix === root.currentPrefixSig()) Panels.close();
            else root.start(prefix);
        }
    }

    onModeChanged: {
        selected = 0;
        armed = "";
    }

    readonly property string probeMode: !open ? "" : directoryMode ? lockedSection : mode
    onProbeModeChanged: Qt.callLater(refreshEntries)
    function refreshEntries() {
        if (probeMode === "clip") {
            clearThumbCache();
            clipEntries = [];
            cliphist.running = true;
        } else if (probeMode === "tms" || probeMode === "search") {
            tmuxProbe.running = true;
        } else if (probeMode === "ssh") {
            sshProbe.running = true;
        }
    }

    onSelectedChanged: {
        armed = "";
        if (selected >= 0 && selected < items.length)
            list.positionViewAtIndex(selected, ListView.Contain);
    }
    onItemsChanged: {
        selected = Math.min(selected, Math.max(0, items.length - 1));
        armed = "";
    }
    onArgChanged: {
        selected = 0;
        calcDebounce.restart();
    }
    onCalcActiveChanged: calcDebounce.restart()

    Timer {
        id: calcDebounce
        interval: 95
        onTriggered: {
            if (qalc.running || !root.calcActive || root.arg === "") return;
            qalc.expr = root.arg;
            qalc.running = true;
        }
    }

    Process {
        id: qalc
        property string expr: ""
        command: [Generated.qalc, "-t", expr]
        stdout: StdioCollector {
            onStreamFinished: {
                const res = text.trim();
                root.calcFor = qalc.expr;
                root.calcResult = /^error:/i.test(res) ? "" : res;
            }
        }
        onExited: if (root.calcActive && root.arg !== expr) calcDebounce.restart()
    }

    Process {
        id: cliphist
        command: [Generated.cliphist, "list"]
        stdout: StdioCollector {
            onStreamFinished: if (root.open && root.clipboard) root.clipEntries = text.split("\n").filter(line => line !== "")
        }
    }

    // A shared Ghostty process can own several windows. Only reuse an unambiguous client.
    function terminalForClient(pid, parents) {
        const windows = Object.values(Niri.windows);
        for (let depth = 0; pid && depth < 16; ++depth, pid = parents[pid]) {
            const matches = windows.filter(w => w.pid === Number(pid) && w.app_id === "com.mitchellh.ghostty");
            if (matches.length) return matches.length === 1 ? matches[0].id : null;
        }
        return null;
    }

    Process {
        id: tmuxProbe
        command: ["sh", "-c",
            "tmux list-clients -F 'C\t#{session_name}\t#{client_pid}' 2>/dev/null; ps -eo pid=,ppid= | awk '{print \"A\\t\" $1 \"\\t\" $2}'; " +
            "tmux list-sessions -F 'S\t#{session_name}\t#{session_windows}w\t#{session_path}' 2>/dev/null; " +
            "[ -d \"$HOME/.dotfiles\" ] && printf 'P\t.dotfiles\t%s\n' \"$HOME/.dotfiles\"; " +
            "if [ -d \"$HOME/projects\" ]; then " +
            "  for d in \"$HOME/projects\"/*; do [ -d \"$d\" ] && printf 'P\t%s\t%s\n' \"$(basename \"$d\")\" \"$d\"; done | sort; " +
            "fi"
        ]
        stdout: StdioCollector {
            onStreamFinished: {
                const seen = Object.create(null);
                const clients = Object.create(null);
                const parents = {};
                const out = [];
                for (const line of text.split("\n")) {
                    if (!line) continue;
                    const p = line.split("\t");
                    if (p[0] === "C") clients[p[1]] = p[2];
                    else if (p[0] === "A") parents[p[1]] = p[2];
                    else if (p[0] === "S") {
                        seen[p[1]] = true;
                        out.push({
                            kind: "tmux",
                            verb: "Switch to",
                            badge: "Tmux",
                            icon: "terminal",
                            windowId: root.terminalForClient(clients[p[1]], parents),
                            name: p[1],
                            detail: (p[2] || "") + (p[3] ? " · " + p[3].replace(/^\/home\/[^/]+/, "~") : ""),
                            path: p[3] || ""
                        });
                    } else if (p[0] === "P") {
                        const sName = p[1].replace(/[^a-zA-Z0-9_-]/g, "_");
                        if (seen[p[1]] || seen[sName]) continue;
                        out.push({
                            kind: "project",
                            verb: "Open",
                            badge: "Project",
                            icon: "folder",
                            name: p[1],
                            sessionName: sName,
                            detail: (p[2] || "").replace(/^\/home\/[^/]+/, "~"),
                            path: p[2] || ""
                        });
                    }
                }
                root.tmuxEntries = out;
            }
        }
    }

    Process {
        id: sshProbe
        command: ["sh", "-c",
            "awk '/^[[:space:]]*Host[[:space:]]+/ { for (i=2; i<=NF; i++) if ($i !~ /[*?!]/) print \"H\t\" $i }' " +
            "\"$HOME/.ssh/config\" \"$HOME/.ssh/hosts\" \"$HOME/.ssh/config.local\" 2>/dev/null | sort -u; " +
            "tailscale status --json 2>/dev/null | jq -r '.Peer[]? | \"T\t\" + .HostName + \"\t\" + (.TailscaleIPs[0] // \"\") + \"\t\" + (if .Online then \"online\" else \"offline\" end)' 2>/dev/null | sort -u"
        ]
        stdout: StdioCollector {
            onStreamFinished: {
                const out = [];
                const seen = {};
                for (const line of text.split("\n")) {
                    if (!line) continue;
                    const p = line.split("\t");
                    if (p[0] === "H" && p[1] && !seen[p[1]]) {
                        seen[p[1]] = true;
                        out.push({
                            kind: "ssh",
                            verb: "SSH",
                            badge: "SSH",
                            icon: "dns",
                            name: p[1],
                            host: p[1],
                            copyValue: p[1],
                            detail: "ssh config"
                        });
                    } else if (p[0] === "T" && p[1]) {
                        out.push({
                            kind: "tailnet",
                            verb: "SSH",
                            badge: p[3] === "online" ? "Online" : "Offline",
                            icon: "lan",
                            active: p[3] === "online",
                            name: p[1],
                            host: p[2] || p[1],
                            copyValue: p[2] || p[1],
                            detail: p[2] || "tailnet"
                        });
                    }
                }
                root.sshEntries = out;
            }
        }
    }

    FileView {
        path: Generated.emojiFile
        onLoaded: root.emojis = text().split("\n").filter(l => l !== "").map(l => {
            const tab = l.indexOf("\t");
            return { char: l.slice(0, tab), name: l.slice(tab + 1).toLowerCase() };
        })
    }

    FileView {
        path: Quickshell.statePath("launcher.json")
        blockLoading: true
        printErrors: false
        onAdapterUpdated: writeAdapter()
        JsonAdapter {
            id: usage
            property var counts: ({})
        }
    }

    function toggleActions() {
        const query = mode === "search" || mode === "actions" ? input.text : "";
        start(mode === "actions" ? "" : "actions");
        input.text = query;
        input.cursorPosition = query.length;
    }

    readonly property string completion: {
        if (mode !== "controls") return "";
        if (inbox && lockedSection) return "";
        if (directoryMode) return first ? "@" + lockedPath + first.name : "";
        if (first?.prefix) return first.prefix;
        return "";
    }

    readonly property string suggestion: {
        if (mode !== "controls" || !input.text || !first) return "";
        const typed = input.text.toLowerCase();
        const candidate = directoryMode ? first.name : (first.key || first.name || "");
        if (candidate && candidate.toLowerCase().startsWith(typed) && candidate.length > typed.length)
            return candidate.slice(typed.length);
        return "";
    }

    readonly property string footerHint: {
        if (pendingNetwork) return "↵ Connect   ·   ALT+H Show / hide";
        if (armed) return armed === "Delete"
            ? "SHIFT+↵ Confirm delete   ·   CTRL+H Cancel"
            : "↵ Confirm " + armed.toLowerCase() + "   ·   CTRL+H Cancel";
        if (arg && (mode === "search" || mode === "actions") && first?.connector)
            return "@" + first.connector + "  More options";
        if (inbox && actionNotice) return "↵ Run action";
        if (inbox) return "↵ Open   ·   TAB Actions   ·   DEL Dismiss   ·   CTRL+Y Copy";
        if (mode === "clip") return "↵ Copy   ·   SHIFT+↵ ×2 Delete";
        if (mode === "calc") return calcReady ? "↵ Copy result   ·   CTRL+Y Copy" : "Type an expression";
        if (mode === "run") return "↵ Run in Ghostty   ·   SHIFT+↵ Background";
        if (mode === "note") return "↵ Append to " + noteName;
        if (mode === "emoji") return "↵ Copy symbol";
        if (lockedSection === "tms") return "↵ Attach / open   ·   SHIFT+↵ Open here";
        if (lockedSection === "ssh") return "↵ SSH in Ghostty   ·   SHIFT+↵ Copy host";
        if (mode === "controls") {
            if (lockedSection === "theme") return "↵ Switch theme";
            if (lockedAction === "connect") return "↵ Connect";
            if (lockedAction === "pair") return "↵ Pair device";
            if (lockedAction === "disconnect") return "↵ Disconnect";
            if (lockedAction === "profile") return "↵ Set power profile";
            return lockedSection ? "↵ Select   ·   TAB Complete" : "↵ Enter section   ·   SPACE / TAB Complete";
        }
        if (first?.kind === "window") return "↵ Focus window   ·   SHIFT+↵ New instance";
        if (first?.kind === "sum") return "↵ Copy result   ·   CTRL+Y Copy";
        if (first?.kind === "mode") return "↵ Enter mode";
        if (first?.kind === "tmux" || first?.kind === "project") return "↵ Open project   ·   SHIFT+↵ Open here";
        return "↵ Open   ·   ↑↓ Navigate   ·   @ Connectors";
    }

    function handleKey(event) {
        const ctrl = !!(event.modifiers & Qt.ControlModifier);
        const shift = !!(event.modifiers & Qt.ShiftModifier);

        if (event.key === Qt.Key_Escape || (ctrl && event.key === Qt.Key_C)) {
            Panels.close();
        } else if (ctrl && event.key === Qt.Key_H) {
            if (!event.isAutoRepeat) stepBack();
        } else if (inbox && actionNotice && [Qt.Key_Backspace, Qt.Key_Tab, Qt.Key_Backtab].includes(event.key)) {
            closeNoticeActions();
        } else if (inbox && first?.notice && (event.key === Qt.Key_Delete || (ctrl && event.key === Qt.Key_Y))) {
            if (!event.isAutoRepeat) performNotice(first.notice, ctrl && event.key === Qt.Key_Y ? "copy" : "dismiss");
        } else if (ctrl && event.key === Qt.Key_Y && !input.selectedText) {
            if (first?.kind === "sum") {
                Niri.spawn([Generated.wlCopy, first.value]);
                Panels.close();
            } else if (first?.kind === "ssh" || first?.kind === "tailnet") {
                Niri.spawn([Generated.wlCopy, first.copyValue || first.host]);
                Panels.close();
            } else return;
        } else if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) {
            if (inbox && first?.notice && event.key === Qt.Key_Tab) {
                noticeIndex = selected;
                actionNotice = first.notice;
                selected = 0;
            } else if (mode !== "controls") {
                toggleActions();
            } else if (event.key === Qt.Key_Backtab) {
                move(-1);
            } else if (completion) {
                start(completion);
            }
        } else if (event.key === Qt.Key_Right && suggestion && input.cursorPosition === input.length && !event.modifiers) {
            start(completion);
        } else if (ctrl && event.key === Qt.Key_U) {
            selected = Math.max(0, selected - Math.max(1, Math.floor(maxRows / 2)));
        } else if (ctrl && event.key === Qt.Key_D) {
            selected = Math.max(0, Math.min(items.length - 1, selected + Math.max(1, Math.floor(maxRows / 2))));
        } else if (event.key === Qt.Key_Backspace && !input.text && activePrefix) {
            if (!event.isAutoRepeat) {
                if (lockedAction) start("@" + lockedSection + " ");
                else if (lockedSection) start("@");
                else start("");
            }
        } else if (event.key === Qt.Key_PageDown || event.key === Qt.Key_PageUp) {
            const delta = event.key === Qt.Key_PageDown ? maxRows : -maxRows;
            selected = Math.max(0, Math.min(items.length - 1, selected + delta));
        } else if (event.key === Qt.Key_Down || (ctrl && [Qt.Key_J, Qt.Key_N].includes(event.key))) {
            move(1);
        } else if (event.key === Qt.Key_Up || (ctrl && [Qt.Key_K, Qt.Key_P].includes(event.key))) {
            move(-1);
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || (ctrl && event.key === Qt.Key_L)) {
            if (!event.isAutoRepeat) activate(selected, shift);
        } else {
            return;
        }
        event.accepted = true;
    }

    Keys.onPressed: event => {
        if (root.open && !root.pendingNetwork) handleKey(event);
    }

    // Scrim below the top bar so the Folio rail stays clean and legible.
    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.top: parent.top
        anchors.topMargin: root.barOffset
        color: Qt.rgba(0, 0, 0, Theme.paper ? 0.14 : 0.34)
    }

    PanelSurface {
        id: sheet
        width: Math.min(640, parent.width - 32)
        height: layout.implicitHeight + 3
        anchors.horizontalCenter: parent.horizontalCenter
        y: root.topY
        radius: Theme.radiusLg
        color: Theme.panelBg
        borderColor: root.armed ? Theme.barAlert : Theme.outline

        // Signature Folio 2px top accent rule.
        Rectangle {
            z: 2
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: 2
            color: root.armed ? Theme.barAlert : Theme.accent
        }

        ColumnLayout {
            id: layout
            y: 2
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 1
            anchors.rightMargin: 1
            spacing: 0

            // ── Search / Input Bar ─────────────────────────────────────────
            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 14
                Layout.minimumHeight: 56
                Layout.maximumHeight: 56
                spacing: 10

                Item {
                    Layout.preferredWidth: 28
                    Layout.preferredHeight: 28
                    Accessible.role: root.canStepBack ? Accessible.Button : Accessible.Graphic
                    Accessible.name: root.canStepBack ? "Go back" : "Search"

                    Icon {
                        anchors.centerIn: parent
                        size: 21
                        color: root.armed ? Theme.barAlert : Theme.accent
                        icon: root.canStepBack && backMouse.containsMouse ? "arrow_back" : root.modeIcon
                    }
                    MouseArea {
                        id: backMouse
                        anchors.fill: parent
                        enabled: root.canStepBack
                        hoverEnabled: true
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: root.stepBack()
                    }
                    Tooltip {
                        hoverSource: root.canStepBack ? backMouse : null
                        text: "Back (Ctrl+H)"
                    }
                }

                // Active mode chip (e.g. CLIP, EMOJI, CALC, RUN, NOTE, ACTIONS, CONTROLS)
                Rectangle {
                    visible: !!root.modeChip && !root.pendingNetwork
                    implicitWidth: modeChipLabel.implicitWidth + 14
                    implicitHeight: 24
                    radius: Theme.radiusSm
                    color: Theme.alpha(Theme.accent, 0.14)
                    border.width: 1
                    border.color: Theme.alpha(Theme.accent, 0.34)
                    Small {
                        id: modeChipLabel
                        anchors.centerIn: parent
                        text: root.modeChip
                        font.pixelSize: 10
                        color: Theme.accent
                    }
                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.start("")
                    }
                }

                // Controls breadcrumb chips ([WI-FI] › [CONNECT] or [NOTIFICATIONS] › [Sender])
                Row {
                    visible: (!!root.lockedSection || !!root.pendingNetwork)
                    spacing: 6

                    Repeater {
                        model: root.pendingNetwork
                            ? ["Wi-Fi", root.pendingNetwork.name]
                            : root.actionNotice
                                ? ["Notifications", Notifs.groupKey(root.actionNotice)]
                                : [root.lockedSection, root.lockedAction]
                        delegate: Row {
                            required property string modelData
                            required property int index
                            visible: !!modelData
                            spacing: 6

                            Small {
                                visible: parent.index > 0
                                anchors.verticalCenter: parent.verticalCenter
                                text: "›"
                                color: Theme.dim
                            }

                            Rectangle {
                                implicitWidth: Math.min(180, tokenLabel.implicitWidth + 14)
                                implicitHeight: 24
                                radius: Theme.radiusSm
                                color: tokenMouse.containsMouse ? Theme.alpha(Theme.accent, 0.22) : Theme.alpha(Theme.accent, 0.13)
                                border.width: 1
                                border.color: Theme.alpha(Theme.accent, 0.34)

                                Small {
                                    id: tokenLabel
                                    anchors.centerIn: parent
                                    width: Math.min(implicitWidth, 166)
                                    text: parent.parent.modelData
                                    font.pixelSize: 10
                                    color: Theme.accent
                                }

                                MouseArea {
                                    id: tokenMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: {
                                        if (root.pendingNetwork) {
                                            root.pendingNetwork = null;
                                        } else if (root.actionNotice) {
                                            if (parent.parent.index === 0) root.start("@");
                                            else root.closeNoticeActions();
                                        } else {
                                            root.start(parent.parent.index ? "@" + root.lockedSection + " " : "@");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Wi-Fi password input
                TextInput {
                    id: password
                    visible: !!root.pendingNetwork
                    Layout.fillWidth: true
                    Layout.preferredHeight: 42
                    verticalAlignment: TextInput.AlignVCenter
                    echoMode: root.showPassword ? TextInput.Normal : TextInput.Password
                    color: Theme.textStrong
                    selectionColor: Theme.accent
                    selectedTextColor: Theme.bg
                    font.family: Generated.fontMono
                    font.pixelSize: 16
                    clip: true
                    Accessible.role: Accessible.EditableText
                    Accessible.name: "Wi-Fi password for " + (root.pendingNetwork?.name ?? "")
                    Keys.onEscapePressed: Panels.close()
                    Keys.onPressed: event => {
                        if ((event.modifiers & Qt.ControlModifier) && [Qt.Key_C, Qt.Key_H].includes(event.key)) {
                            root.handleKey(event);
                        } else if ((event.modifiers & Qt.AltModifier) && event.key === Qt.Key_H) {
                            root.showPassword = !root.showPassword;
                            event.accepted = true;
                        }
                    }
                    onAccepted: {
                        if (!text || !root.pendingNetwork) return;
                        root.pendingNetwork.connectWithPsk(text);
                        root.pendingNetwork = null;
                    }
                    Text {
                        anchors.fill: parent
                        verticalAlignment: Text.AlignVCenter
                        visible: !password.text
                        color: Theme.dim
                        font: password.font
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        renderType: Text.NativeRendering
                        text: "Enter Wi-Fi password…"
                    }
                }

                // Show/hide password toggle
                Item {
                    visible: !!root.pendingNetwork
                    Layout.preferredWidth: 28
                    Layout.preferredHeight: 28
                    Accessible.role: Accessible.Button
                    Accessible.name: root.showPassword ? "Hide password" : "Show password"
                    Icon {
                        anchors.centerIn: parent
                        size: 18
                        icon: root.showPassword ? "visibility_off" : "visibility"
                        color: pwVisMouse.containsMouse ? Theme.fg : Theme.dim
                    }
                    MouseArea {
                        id: pwVisMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.showPassword = !root.showPassword
                    }
                }

                // Main query input
                TextInput {
                    id: input
                    readOnly: !!root.actionNotice
                    visible: !root.pendingNetwork
                    Layout.fillWidth: true
                    Layout.preferredHeight: 42
                    verticalAlignment: TextInput.AlignVCenter
                    clip: true
                    color: Theme.textStrong
                    selectionColor: Theme.iris ? Theme.accent : Theme.fg
                    selectedTextColor: Theme.bg
                    font.family: root.monoInput ? Generated.fontMono : Theme.fontSerif
                    font.pixelSize: root.monoInput ? 16 : 21
                    renderType: Text.NativeRendering
                    Accessible.role: Accessible.EditableText
                    Accessible.name: root.heading
                    onVisibleChanged: if (visible && root.open) forceActiveFocus()
                    onTextEdited: {
                        root.armed = "";
                        if (!root.activePrefix && root.prefixModes[text.charAt(0)]) root.start(text);
                        else root.lockTokens();
                    }
                    Keys.onPressed: event => root.handleKey(event)

                    // Inline ghost completion
                    Text {
                        visible: !!root.suggestion && input.cursorPosition === input.length && !input.selectedText
                        x: Math.min(input.cursorRectangle.x + 1, input.width)
                        anchors.verticalCenter: parent.verticalCenter
                        textFormat: Text.PlainText
                        renderType: Text.NativeRendering
                        text: root.suggestion
                        font: input.font
                        color: Theme.alpha(Theme.dim, 0.72)
                    }

                    // Placeholder
                    Text {
                        anchors.fill: parent
                        verticalAlignment: Text.AlignVCenter
                        visible: !input.text
                        text: root.actionNotice ? "Choose an action…"
                            : root.inbox ? "Filter notifications (or type unread / dnd / clear)…"
                            : root.lockedAction ? "Filter " + root.heading.toLowerCase() + "…"
                            : root.lockedSection === "tms" ? root.prompts.tmux
                            : root.lockedSection === "ssh" ? root.prompts.ssh
                            : root.lockedSection === "theme" ? "Search themes…"
                            : root.lockedSection ? "Filter " + controls.sectionTitle(root.lockedSection).toLowerCase() + " actions…"
                            : root.prompts[root.mode] ?? "Search…"
                        font: input.font
                        color: Theme.dim
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        renderType: Text.NativeRendering
                    }
                }

                // Clear query button
                Item {
                    visible: !root.pendingNetwork && input.text !== "" && !root.actionNotice
                    Layout.preferredWidth: 26
                    Layout.preferredHeight: 26
                    Accessible.role: Accessible.Button
                    Accessible.name: "Clear search"
                    Icon {
                        anchors.centerIn: parent
                        size: 16
                        icon: "close"
                        color: clearMouse.containsMouse ? Theme.fg : Theme.dim
                    }
                    MouseArea {
                        id: clearMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            input.clear();
                            input.forceActiveFocus();
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.hairline
            }

            // ── Password Prompt Info Body ──────────────────────────────────
            RowLayout {
                visible: !!root.pendingNetwork
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                Layout.preferredHeight: 46
                spacing: 10
                Icon {
                    icon: "wifi_lock"
                    size: 18
                    color: Theme.dim
                }
                StyledText {
                    Layout.fillWidth: true
                    text: "Connecting to " + (root.pendingNetwork?.name ?? "") + " — password is sent directly to NetworkManager."
                    color: Theme.dim
                    font.pixelSize: 14
                }
            }

            // ── Section & Quick-Mode Rail ──────────────────────────────────
            RowLayout {
                visible: !root.pendingNetwork
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                Layout.preferredHeight: 30
                Layout.maximumHeight: 30
                spacing: 12

                Small {
                    text: root.heading
                    font.pixelSize: 10
                    font.letterSpacing: 1.1
                    color: Theme.dim
                    Layout.fillWidth: true
                }

                // Subtle Folio quick-jump links when idle on main search
                Row {
                    visible: root.mode === "search" && !root.arg && layout.width >= 480
                    spacing: 14
                    Repeater {
                        model: [
                            { label: "@", prefix: "@" },
                            { label: "; Clip", prefix: ";" },
                            { label: ": Emoji", prefix: ":" },
                            { label: "= Calc", prefix: "=" },
                            { label: "> Run", prefix: ">" }
                        ]
                        delegate: Small {
                            required property var modelData
                            link: true
                            lit: false
                            font.pixelSize: 10
                            text: modelData.label
                            activeColor: Theme.accent
                            onPressed: root.start(modelData.prefix)
                        }
                    }
                }

                // Live status / scanning cue
                Small {
                    visible: root.loading || controls.scanning || controls.discovering
                    font.pixelSize: 10
                    color: Theme.accent
                    text: controls.scanning ? "Scanning…" : controls.discovering ? "Discovering…" : "Loading…"
                }

                // Tabular position counter when browsing active results
                Small {
                    visible: root.items.length > 0 && !(root.mode === "search" && !root.arg && layout.width >= 480)
                    font.pixelSize: 10
                    color: Theme.dim
                    text: String(root.selected + 1).padStart(2, "0") + " / " + String(root.items.length).padStart(2, "0")
                }
            }

            // ── Results List ───────────────────────────────────────────────
            ListView {
                id: list
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(root.items.length, root.maxRows) * root.activeRowHeight
                Layout.maximumHeight: Layout.preferredHeight
                visible: count > 0 && !root.pendingNetwork
                clip: true
                model: root.items
                currentIndex: root.selected
                keyNavigationEnabled: false
                highlightMoveDuration: 0
                highlightMoveVelocity: -1
                boundsBehavior: Flickable.StopAtBounds

                Controls.ScrollBar.vertical: Controls.ScrollBar {
                    id: listScroll
                    width: 3
                    padding: 0
                    policy: list.contentHeight > list.height ? Controls.ScrollBar.AlwaysOn : Controls.ScrollBar.AlwaysOff
                    contentItem: Rectangle {
                        implicitWidth: 3
                        color: Theme.outline
                    }
                }

                highlight: Rectangle {
                    readonly property bool danger: root.armed !== ""
                    width: list.width
                    height: root.activeRowHeight
                    color: danger ? Theme.alpha(Theme.barAlert, 0.14) : Theme.alpha(Theme.accent, 0.11)
                    visible: root.first?.kind !== "hint"

                    Rectangle {
                        anchors.left: parent.left
                        anchors.top: parent.top
                        anchors.bottom: parent.bottom
                        width: 2
                        color: parent.danger ? Theme.barAlert : Theme.accent
                    }
                }

                delegate: Rectangle {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property bool selected: index === root.selected && modelData.kind !== "hint"
                    readonly property bool danger: selected && root.armed !== ""
                    readonly property color accentInk: danger ? Theme.barAlert : Theme.accent
                    readonly property bool isSwatch: !!modelData.swatch
                    readonly property bool isColorClip: modelData.label === "Color"
                    readonly property bool isThumb: !!modelData.format && !Privacy.screen
                    readonly property bool isEmoji: modelData.kind === "emoji"

                    width: list.width - (listScroll.visible ? 4 : 0)
                    height: root.activeRowHeight
                    color: !selected && pointer.containsMouse ? Theme.alpha(Theme.fg, 0.045) : "transparent"

                    Accessible.role: Accessible.ListItem
                    Accessible.name: root.titleFor(modelData) + (modelData.detail ? ", " + modelData.detail : "")

                    Component.onCompleted: {
                        if (isThumb && modelData.clipId)
                            root.requestThumb(modelData.clipId, modelData.format);
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 16
                        anchors.rightMargin: 14
                        spacing: 12

                        // 1. Standard icon / App icon / Emoji glyph
                        Item {
                            visible: !row.isSwatch && !row.isColorClip && !row.isThumb
                            Layout.preferredWidth: 28
                            Layout.preferredHeight: 28

                            Text {
                                visible: row.isEmoji
                                anchors.centerIn: parent
                                text: row.modelData.emoji ?? ""
                                font.pixelSize: 21
                                renderType: Text.NativeRendering
                            }

                            Image {
                                id: appIcon
                                visible: !row.isEmoji && !!row.modelData.app?.icon
                                anchors.centerIn: parent
                                width: 24
                                height: 24
                                source: row.modelData.app?.icon ? Quickshell.iconPath(row.modelData.app.icon, true) : ""
                                sourceSize: Qt.size(48, 48)
                                fillMode: Image.PreserveAspectFit
                                smooth: true
                                mipmap: true
                            }

                            Icon {
                                anchors.centerIn: parent
                                visible: !row.isEmoji && appIcon.status !== Image.Ready
                                icon: root.iconFor(row.modelData)
                                size: 20
                                color: row.selected ? row.accentInk : row.modelData.active ? Theme.accent : Theme.dim
                            }

                            // Active open-window dot
                            Rectangle {
                                visible: row.modelData.kind === "window"
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                width: 8
                                height: 8
                                radius: 4
                                color: Theme.secondary
                                border.width: 1.5
                                border.color: Theme.panelBg
                            }
                        }

                        // 2. Theme 3-band palette preview swatch
                        Rectangle {
                            visible: row.isSwatch
                            Layout.preferredWidth: 26
                            Layout.preferredHeight: 22
                            color: row.modelData.swatch?.bg ?? "transparent"
                            border.width: 1
                            border.color: row.selected ? Theme.accent : Theme.outline
                            Row {
                                anchors.fill: parent
                                anchors.margins: 1
                                Rectangle { width: parent.width * 0.5; height: parent.height; color: row.modelData.swatch?.bg ?? "transparent" }
                                Rectangle { width: parent.width * 0.25; height: parent.height; color: row.modelData.swatch?.fg ?? "transparent" }
                                Rectangle { width: parent.width * 0.25; height: parent.height; color: row.modelData.swatch?.accent ?? "transparent" }
                            }
                        }

                        // 3. Clipboard #hex color swatch
                        Rectangle {
                            visible: row.isColorClip
                            Layout.preferredWidth: 24
                            Layout.preferredHeight: 22
                            color: visible ? row.modelData.name : "transparent"
                            border.width: 1
                            border.color: Theme.outline
                        }

                        // 4. Cached clipboard image thumbnail
                        Rectangle {
                            visible: row.isThumb
                            Layout.preferredWidth: 36
                            Layout.preferredHeight: 24
                            color: Theme.surface
                            border.width: 1
                            border.color: Theme.hairline
                            clip: true
                            Image {
                                anchors.fill: parent
                                anchors.margins: 1
                                fillMode: Image.PreserveAspectFit
                                source: row.isThumb ? (root.thumbCache[row.modelData.clipId] ?? "") : ""
                                smooth: true
                            }
                            Icon {
                                anchors.centerIn: parent
                                visible: !(root.thumbCache[row.modelData.clipId])
                                icon: "image"
                                size: 14
                                color: Theme.dim
                            }
                        }

                        // 5a. Two-line notification layout
                        ColumnLayout {
                            visible: row.modelData.kind === "notice" && !!row.modelData.body
                            Layout.fillWidth: true
                            Layout.minimumWidth: 100
                            spacing: 2
                            StyledText {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: row.modelData.name
                                color: row.selected ? Theme.textStrong : Theme.fg
                                font.pixelSize: 16
                            }
                            StyledText {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: row.modelData.body ?? ""
                                font.pixelSize: 13
                                color: Theme.dim
                            }
                        }

                        // 5b. Standard primary title
                        StyledText {
                            visible: row.modelData.kind !== "notice" || !row.modelData.body
                            Layout.fillWidth: true
                            Layout.minimumWidth: 90
                            font.family: row.modelData.kind === "sum" || row.modelData.label === "Code" || row.modelData.kind === "run"
                                ? Generated.fontMono : Theme.fontSerif
                            font.features: row.modelData.kind === "sum" ? ({ "tnum": 1 }) : ({})
                            font.weight: row.modelData.kind === "sum" ? Font.DemiBold : Font.Medium
                            font.pixelSize: row.modelData.kind === "sum" ? 19
                                : (row.modelData.label === "Code" || row.modelData.kind === "run") ? 13 : 17
                            textFormat: Text.PlainText
                            text: root.titleFor(row.modelData)
                            color: row.selected ? Theme.textStrong
                                : row.modelData.kind === "hint" ? Theme.dim : Theme.fg
                        }

                        // 6. Secondary detail / armed confirmation text
                        StyledText {
                            id: detail
                            visible: !!text && (row.danger || row.width >= 360)
                            Layout.maximumWidth: row.danger ? 180 : Math.round(row.width * 0.36)
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                            text: row.danger
                                ? (root.armed === "Delete" ? "Press Shift+↵ to delete" : "Press ↵ to confirm")
                                : row.modelData.kind === "sum" ? "= " + (row.modelData.detail ?? "")
                                : row.modelData.detail ?? ""
                            font.family: row.modelData.kind === "sum" ? Generated.fontMono : Theme.fontSerif
                            font.pixelSize: row.modelData.kind === "sum" ? 12 : 13
                            color: row.danger ? Theme.barAlert : Theme.dim
                            horizontalAlignment: Text.AlignRight
                        }

                        // 7. Compact sharp Folio badge (type / alias / signal / status)
                        Rectangle {
                            visible: !!badgeLabel.text && row.width >= 380
                            implicitWidth: badgeLabel.implicitWidth + 12
                            implicitHeight: 19
                            radius: Theme.radiusSm
                            border.width: 1
                            border.color: row.danger ? Theme.barAlert
                                : row.selected ? Theme.alpha(Theme.accent, 0.45)
                                : row.modelData.active ? Theme.alpha(Theme.accent, 0.35)
                                : Theme.hairline
                            color: row.danger ? Theme.alpha(Theme.barAlert, 0.16)
                                : row.selected ? Theme.alpha(Theme.accent, 0.12)
                                : "transparent"

                            Small {
                                id: badgeLabel
                                anchors.centerIn: parent
                                font.pixelSize: 9
                                text: row.danger ? (root.armed === "Delete" ? "Delete" : "Confirm") : (row.modelData.badge || "")
                                color: row.danger ? Theme.barAlert
                                    : (row.selected || row.modelData.active) ? Theme.accent : Theme.dim
                            }
                        }

                        // 8. Action affordance glyph
                        Icon {
                            Layout.preferredWidth: 16
                            size: 16
                            icon: row.danger ? "warning"
                                : row.modelData.kind === "mode" ? "chevron_right"
                                : (row.modelData.kind === "sum" || row.modelData.kind === "emoji" || row.modelData.kind === "clip") ? "content_copy"
                                : "keyboard_return"
                            color: row.accentInk
                            opacity: row.selected ? 1 : 0
                        }
                    }

                    MouseArea {
                        id: pointer
                        anchors.fill: parent
                        enabled: row.modelData.kind !== "hint"
                        hoverEnabled: true
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: mouse => root.activate(row.index, !!(mouse.modifiers & Qt.ShiftModifier))
                    }
                }
            }

            // ── Helpful Empty State ────────────────────────────────────────
            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: 54
                visible: !root.items.length && !root.pendingNetwork

                StyledText {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    anchors.verticalCenter: parent.verticalCenter
                    textFormat: Text.PlainText
                    text: root.inbox && Privacy.screen ? "Notifications are hidden while screen sharing."
                        : root.inbox && !Notifs.count ? "Inbox is empty — you’re all caught up."
                        : root.inbox && root.arg.toLowerCase() === "unread" ? "No unread notifications."
                        : controls.scanning && !Network.networks.length ? "Scanning for nearby Wi-Fi networks…"
                        : controls.discovering ? "Searching for nearby Bluetooth devices…"
                        : root.clipboard && Privacy.screen ? "Clipboard history is hidden while screen sharing."
                        : root.loading ? "Loading…"
                        : root.arg ? "No matches for “" + root.arg + "”."
                        : root.mode === "search" ? "Type an app or command, or press @ to browse connectors."
                        : root.mode === "windows" ? "No other open windows."
                        : root.clipboard ? "Clipboard history is empty."
                        : root.lockedSection === "tms" ? "No tmux sessions or projects found."
                        : root.lockedSection === "ssh" ? "No SSH hosts or Tailscale peers found."
                        : root.mode === "run" ? "Type a command — ↵ runs in Ghostty, Shift+↵ runs in background."
                        : root.mode === "note" ? "Type a note to append to " + root.noteName + "."
                        : root.mode === "calc" ? "Try 240 * 1.15, sqrt(144), or 100 usd to eur."
                        : "No results."
                    color: Theme.dim
                    font.pixelSize: 14
                    font.italic: true
                }
            }

            // ── Contextual Keyhint Footer Rail ─────────────────────────────
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.hairline
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 30
                color: Theme.bgAlt

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    spacing: 12

                    Small {
                        Layout.fillWidth: true
                        font.pixelSize: 10
                        color: root.armed ? Theme.barAlert : Theme.dim
                        text: root.footerHint
                    }

                    Small {
                        visible: (root.mode === "search" || root.mode === "actions") && !root.pendingNetwork && !root.armed
                        link: true
                        lit: false
                        font.pixelSize: 10
                        text: root.mode === "actions" ? "Tab Search" : "Tab Actions"
                        activeColor: Theme.accent
                        onPressed: root.toggleActions()
                    }

                    Small {
                        visible: !root.armed
                        link: true
                        lit: false
                        font.pixelSize: 10
                        text: root.pendingNetwork ? "Ctrl+H Cancel" : root.canStepBack ? "Ctrl+H Back" : "Esc Close"
                        activeColor: Theme.accent
                        onPressed: root.stepBack()
                    }
                }
            }
        }
    }
}
