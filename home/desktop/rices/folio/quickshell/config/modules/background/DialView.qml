import QtQuick
import Quickshell
import Quickshell.Io
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

DotView {
    id: dial

    property date now: Time.now
    readonly property real centerX: cols / 2
    readonly property real centerY: rows / 2 - 2
    property int back: 0
    readonly property date shown: new Date(now.getFullYear(), now.getMonth(), now.getDate() - back, 12)
    property var kept: []
    readonly property var spans: back === 0 ? FolioState.spans : kept
    readonly property var stats: Logic.dayStats(spans)
    readonly property var sky: Logic.sky(shown, "50")
    readonly property var player: Media.player
    property real played: 0
    property var read: null
    property point hand: Qt.point(0, 0)
    readonly property var tones: [0.92, 0.50, 0.28, 0.72, 0.38, 0.84, 0.60, 0.22, 0.45]

    function tone(desk) {
        const n = parseInt(desk);
        return tones[((isNaN(n) ? String(desk).length : n) + 8) % 9];
    }

    onSpansChanged: strip.requestPaint()
    onBackChanged: {
        kept = [];
        read = null;
    }

    FileView {
        path: dial.back > 0 ? Quickshell.statePath("folio-day-" + Logic.dayKey(dial.shown) + ".json") : ""
        printErrors: false
        onLoaded: {
            try {
                const value = JSON.parse(text());
                dial.kept = Array.isArray(value) ? value : [];
            } catch (_) {
                dial.kept = [];
            }
        }
        onLoadFailed: dial.kept = []
    }

    Timer {
        interval: 1000
        running: dial.live && dial.visible
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            dial.now = new Date();
            const length = dial.player?.length ?? 0;
            if (dial.player && length > 0) {
                dial.player.positionChanged();
                dial.played = Math.max(0, Math.min(1, dial.player.position / length));
            } else {
                dial.played = 0;
            }
        }
    }

    Canvas {
        id: strip
        readonly property int minutes: 1440
        width: minutes
        height: 2
        antialiasing: false
        Component.onCompleted: requestPaint()
        onPaint: {
            const ctx = getContext("2d");
            ctx.reset();
            for (const s of dial.spans) {
                const from = Logic.dayPart(s.from);
                const to = Math.max(Logic.dayPart(s.to), from + 1.5 / 1440);
                const v = Math.round(dial.tone(s.desk) * 255);
                ctx.fillStyle = "rgb(" + v + "," + v + "," + v + ")";
                ctx.fillRect(from * minutes, 0, (to - from) * minutes, height);
            }
        }
    }

    ShaderEffect {
        property var spans: ShaderEffectSource {
            sourceItem: strip
            hideSource: true
            smooth: false
            textureSize: Qt.size(strip.minutes, 1)
        }
        property size size: dial.dots
        property point center: Qt.point(dial.centerX, dial.centerY)
        property real rise: dial.sky.rise
        property real set: dial.sky.set
        property real now: dial.back === 0 ? Logic.dayPart(dial.now) : -1
        property real played: dial.player ? dial.played : -1
        property color ink: Theme.mix(Theme.bg, Theme.fg, Theme.paper ? 0.52 : 0.58)
        property color paper: Theme.bg
        property color low: Theme.blue
        property color high: Theme.yellow
        property real colour: Theme.colour ? 1 : 0
        property color signal: Theme.mix(Theme.bg, Theme.signal, 0.62)
        anchors.fill: parent
        scale: 0.74
        fragmentShader: Qt.resolvedUrl("../../shaders/Dial.frag.qsb")
    }

    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        y: dial.centerY * dial.dot - height / 2
        spacing: 4

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: Qt.formatDate(dial.shown, "d MMM")
            color: Theme.fg
            font.family: Theme.fontSerif
            font.pixelSize: Math.round(34 * dial.u)
            renderType: Text.NativeRendering
        }

        Small {
            anchors.horizontalCenter: parent.horizontalCenter
            lit: false
            text: Qt.formatDate(dial.shown, "dddd") + (dial.back === 0 ? " · today" : dial.back === 1 ? " · yesterday" : " · " + dial.back + "d ago")
        }

        Small {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: Media.playing && (dial.player?.trackTitle ?? "") !== ""
            width: Math.min(implicitWidth, Math.round(200 * dial.u))
            lit: false
            text: dial.player?.trackTitle ?? ""
        }
    }

    Column {
        visible: dial.stats.total >= 60000
        x: (dial.centerX - 172) * dial.dot - width
        y: (dial.centerY - 56) * dial.dot
        spacing: 14

        Column {
            anchors.right: parent.right
            Small {
                anchors.right: parent.right
                text: dial.stats.total > 0 ? Logic.lasting(dial.stats.total) + " at work" : "nothing recorded"
            }
            Small {
                anchors.right: parent.right
                lit: false
                text: dial.stats.names.slice(0, 2).map(n => n.name + " " + Logic.lasting(n.ms)).join(" · ")
            }
        }

        Column {
            anchors.right: parent.right
            visible: dial.stats.longest.ms >= 60000
            Small {
                anchors.right: parent.right
                text: "longest stretch"
            }
            Small {
                anchors.right: parent.right
                lit: false
                text: Logic.lasting(dial.stats.longest.ms) + ", from " + Logic.hourMinute(dial.stats.longest.from)
            }
        }
    }

    Rectangle {
        visible: dial.read !== null
        x: dial.hand.x * dial.dot + 14
        y: dial.hand.y * dial.dot - height - 8
        width: reading.width + 18
        height: reading.height + 10
        color: Theme.bg
        border.width: 1
        border.color: Theme.dim

        Small {
            id: reading
            anchors.centerIn: parent
            text: dial.read ? Logic.hourMinute(dial.read.from) + " – " + Logic.hourMinute(dial.read.to) + "  " + dial.read.name : ""
        }
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        function where(event) {
            const x = event.x / dial.dot - dial.centerX, y = event.y / dial.dot - dial.centerY;
            let part = Math.atan2(y, x) / (2 * Math.PI) + 0.25;
            if (part < 0)
                part += 1;
            return { far: Math.hypot(x, y), part: part };
        }
        onPositionChanged: event => {
            const w = where(event);
            dial.hand = Qt.point(event.x / dial.dot, event.y / dial.dot);
            dial.read = w.far >= 93 && w.far <= 115
                ? (dial.spans.find(s => Logic.dayPart(s.from) <= w.part && w.part <= Math.max(Logic.dayPart(s.to), Logic.dayPart(s.from) + 1.5 / 1440)) || null)
                : null;
        }
        onExited: dial.read = null
        onClicked: event => {
            const w = where(event);
            if (dial.read) {
                const ws = Niri.workspaces.find(x => (x.name && Niri.namedSlots[x.name]?.key === dial.read.desk) || String(x.idx) === dial.read.desk);
                if (ws) Niri.focusWorkspace(ws.id);
            } else if (w.far >= 64 && w.far <= 80 && dial.player?.canSeek && dial.player.length > 0) {
                dial.player.position = w.part * dial.player.length;
            } else {
                Panels.open("launcher", dial.screen?.name ?? "");
            }
        }
        onWheel: event => dial.back = Math.max(0, Math.min(60, dial.back + (event.angleDelta.y > 0 ? 1 : -1)))
    }
}
