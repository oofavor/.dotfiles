pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Bluetooth
import Quickshell.Services.UPower
import qs.common
import "../common/Logic.js" as Logic

// Sub-millisecond Unix socket bridge ($XDG_RUNTIME_DIR/folio-qs.sock) for
// folio-launcher and Niri hotkeys — avoids the ~112 ms `quickshell ipc` CLI startup.
Singleton {
    id: root

    readonly property string socketPath: (Quickshell.env("XDG_RUNTIME_DIR") || "/tmp") + "/folio-qs.sock"

    function snapshot() {
        const networks = Network.networks.map(n => ({
            name: n.name || "",
            signal: Math.round((n.signalStrength ?? 0) * 100),
            connected: !!n.connected,
            known: !!n.known,
            secure: Network.isSecure(n),
            changing: !!n.stateChanging,
            icon: Network.signalIcon(n.signalStrength ?? 0)
        }));
        const btDevices = BluetoothService.devices.map(d => ({
            name: d.name || d.deviceName || "",
            address: d.address || "",
            label: BluetoothService.deviceLabel(d),
            paired: !!d.paired,
            connected: !!d.connected,
            pairing: !!d.pairing,
            connecting: d.state === BluetoothDeviceState.Connecting,
            icon: BluetoothService.deviceIcon(d)
        }));
        const notices = Privacy.screen ? [] : Notifs.history.map(n => ({
            id: n.id,
            sender: Notifs.groupKey(n),
            summary: Logic.plain(n.summary),
            body: Logic.plain(n.body),
            unread: Notifs.unread.includes(n.id),
            ago: Notifs.timeAgo(n),
            actions: (n.actions ?? [])
                .filter(a => a.identifier !== "default")
                .map(a => ({ id: a.identifier, text: a.text || a.identifier }))
        }));
        const powerModes = PowerMode.modes.map(m => ({
            id: m.id,
            key: m.key,
            name: m.name,
            detail: m.detail,
            icon: m.icon || "speed",
            active: PowerMode.current === m.id
        }));
        return {
            barHidden: FolioState.barHidden,
            view: FolioState.view,
            themeId: Theme.currentThemeId,
            themeName: Theme.currentThemeName,
            colour: Theme.colour,
            privacy: Privacy.screen,
            battery: Battery.status,
            wifi: {
                available: !!Network.wifiDevice,
                enabled: Network.wifiEnabled,
                active: Network.active?.name || "",
                label: Network.label,
                icon: Network.icon,
                vpnName: Network.vpnName || "Throne",
                networks: networks
            },
            bluetooth: {
                available: BluetoothService.available,
                enabled: BluetoothService.enabled,
                starting: BluetoothService.starting,
                label: BluetoothService.label,
                icon: BluetoothService.icon,
                powerError: BluetoothService.powerError,
                devices: btDevices
            },
            power: {
                available: PowerMode.available,
                activeName: PowerMode.activeMode.name,
                activeIcon: PowerMode.activeMode.icon || "bolt",
                modes: powerModes
            },
            display: {
                available: Display.available,
                choice: Display.choice,
                rates: Display.rates
            },
            audio: {
                muted: Audio.muted,
                micMuted: Audio.micMuted,
                volume: Math.round(Audio.volume * 100),
                deviceName: Audio.deviceName,
                outputs: Privacy.screen ? [] : Audio.outputs.filter(node => node.name).map(node => ({
                    name: node.name,
                    label: node.description || node.nickname || node.name,
                    active: node === Audio.sink
                }))
            },
            media: {
                active: Media.active,
                playing: Media.playing,
                title: Media.title,
                artist: Media.artist
            },
            toggles: {
                nightLight: Toggles.nightLight,
                caffeine: Toggles.caffeine,
                dnd: Notifs.dnd,
                focusSeconds: Notifs.focusSeconds
            },
            notifications: {
                count: Notifs.count,
                unreadCount: Notifs.unread.length,
                items: notices
            }
        };
    }

    function dispatch(target, fn, args) {
        const a0 = args[0] ?? "";
        const a1 = args[1] ?? "";
        switch (target) {
        case "state":
            return JSON.stringify(snapshot());
        case "panels":
            if (fn === "toggle") Panels.toggle(a0, a1);
            else if (fn === "open") Panels.open(a0, a1);
            else if (fn === "close") Panels.close();
            else if (fn === "launcher") {
                if (Panels.current === "launcher") Panels.launcherRequested(a0);
                else { Panels.launcherPrefix = a0; Panels.open("launcher", ""); }
            }
            return "ok";
        case "bar":
            if (fn === "toggle") FolioState.setBarHidden(!FolioState.barHidden);
            else if (fn === "show") FolioState.setBarHidden(false);
            else if (fn === "hide") FolioState.setBarHidden(true);
            return "ok";
        case "folio":
            if (fn === "nextView") FolioState.stepView(1);
            else if (fn === "prevView") FolioState.stepView(-1);
            else if (fn === "setView") FolioState.show(a0);
            else if (fn === "togglePaper") Theme.togglePaper();
            else if (fn === "toggleKeys") Panels.toggle("keys", "");
            else if (fn === "toggleBar") FolioState.setBarHidden(!FolioState.barHidden);
            return "ok";
        case "brightness":
            if (fn === "increment") Brightness.step(0.05);
            else if (fn === "decrement") Brightness.step(-0.05);
            else if (fn === "set") Brightness.set((parseFloat(a0) || 50) / 100);
            return "ok";
        case "notifications":
            if (fn === "toggleDnd") Notifs.toggleDnd();
            else if (fn === "toggleFocus") Notifs.toggleFocus();
            else if (fn === "markRead" && !Privacy.screen) {
                const seen = new Set(a0.split(",").map(Number));
                Notifs.unread = Notifs.unread.filter(id => !seen.has(id));
            } else if (fn === "clear") { if (!Privacy.screen) Notifs.clearAll(); }
            else if (fn === "open" || fn === "dismiss" || fn === "invoke") {
                const nid = parseInt(a0);
                const n = Notifs.history.find(x => x.id === nid);
                if (n && !Privacy.screen) {
                    if (fn === "dismiss") n.dismiss();
                    else if (fn === "open") Notifs.activate(n);
                    else if (fn === "invoke") {
                        const act = (n.actions ?? []).find(x => x.identifier === a1);
                        if (act) act.invoke();
                    }
                }
            }
            return "ok";
        case "toggles":
            if (fn === "nightLight") Toggles.nightLight = !Toggles.nightLight;
            else if (fn === "caffeine") Toggles.caffeine = !Toggles.caffeine;
            return "ok";
        case "power": {
            const k = String(a0).toLowerCase();
            if (fn === "set") {
                if (k === "silent" || k === "power-saver" || k === "saver") PowerMode.set(PowerProfile.PowerSaver);
                else if (k === "balanced" || k === "bal") PowerMode.set(PowerProfile.Balanced);
                else if (k === "performance" || k === "perf") PowerMode.set(PowerProfile.Performance);
            } else if (fn === "cycle") PowerMode.cycle();
            else if (fn === "toggle") PowerMode.toggleSilentPerformance();
            return "ok";
        }
        case "theme":
            if (fn === "reload") Theme.reload();
            else if (fn === "toggle") Theme.togglePaper();
            else if (fn === "set") Theme.setScheme(a0);
            else if (fn === "toggleColour") Theme.colour = !Theme.colour;
            return "ok";
        case "audio":
            if (fn === "toggleMute") Audio.toggleMute();
            else if (fn === "toggleMicMute") Audio.toggleMicMute();
            else if (fn === "mixer") Quickshell.execDetached(["pwvucontrol"]);
            else if (fn === "selectOutput" && a0 && !Privacy.screen) {
                const node = Audio.outputs.find(output => output.name === a0);
                if (node) Audio.selectOutput(node);
            }
            return "ok";
        case "display":
            if (fn === "setChoice") Display.setChoice(parseInt(a0) || 0);
            return "ok";
        case "media":
            if (fn === "togglePlaying") Media.player?.togglePlaying();
            else if (fn === "next") Media.player?.next();
            return "ok";
        case "wifi":
            if (fn === "toggle") Network.setWifiEnabled(!Network.wifiEnabled);
            else if (fn === "enable") Network.setWifiEnabled(true);
            else if (fn === "scan") Network.setScanning(a0 === "1" || a0 === "true");
            else if (fn === "disconnect") Network.active?.disconnect();
            else if (fn === "copyIp") Network.copyIp();
            else if (fn === "connect") {
                const net = Network.networks.find(n => n.name === a0);
                if (net && !net.connected && !net.stateChanging) {
                    if (a1) net.connectWithPsk(a1);
                    else net.connect();
                }
            }
            return "ok";
        case "bluetooth":
            if (fn === "toggle") BluetoothService.setEnabled(!BluetoothService.enabled);
            else if (fn === "enable") BluetoothService.setEnabled(true);
            else if (fn === "discover") BluetoothService.setDiscovering(a0 === "1" || a0 === "true");
            else if (fn === "connect" || fn === "disconnect" || fn === "pair") {
                const dev = BluetoothService.devices.find(d => (d.address && d.address === a0) || d.name === a0 || d.deviceName === a0);
                if (dev && !dev.pairing && dev.state !== BluetoothDeviceState.Connecting) {
                    if (fn === "pair") dev.pair();
                    else if (fn === "disconnect") dev.disconnect();
                    else dev.connect();
                }
            }
            return "ok";
        case "lock":
            if (fn === "lock") Lock.lock();
            else if (fn === "wake") Lock.wake();
            return "ok";
        case "recorder":
            if (fn === "started") { Recorder.startedAt = Date.now(); Recorder.active = true; }
            else if (fn === "stopped") Recorder.active = false;
            else if (fn === "replayStarted") Recorder.replayActive = true;
            else if (fn === "replayStopped") Recorder.replayActive = false;
            return "ok";
        default:
            return "err:unknown-target";
        }
    }

    SocketServer {
        id: server
        path: root.socketPath
        active: true
        handler: Socket {
            id: conn
            parser: SplitParser {
                onRead: msg => {
                    try {
                        const req = JSON.parse(msg);
                        const reply = root.dispatch(
                            String(req.target || ""),
                            String(req.fn || ""),
                            Array.isArray(req.args) ? req.args : []
                        );
                        conn.write(reply + "\n");
                        conn.flush();
                    } catch (e) {
                        conn.write("err:" + String(e) + "\n");
                        conn.flush();
                    }
                    conn.connected = false;
                }
            }
        }
    }
}
