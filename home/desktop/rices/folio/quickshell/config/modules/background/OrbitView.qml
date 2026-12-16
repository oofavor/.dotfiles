import QtQuick
import Quickshell
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

DotView {
    id: orbit

    readonly property real centerX: cols / 2
    readonly property real centerY: rows / 2
    readonly property real squash: 0.44

    readonly property var desks: {
        const list = [];
        for (const ws of Niri.workspaces) {
            const wins = Niri.windowsOn(ws.id);
            if (wins.length === 0)
                continue;
            const slot = ws.name ? (Niri.namedSlots[ws.name]?.key ?? String(ws.idx)) : String(ws.idx);
            if (slot === orbit.here)
                continue;
            list.push({
                id: ws.id,
                desk: slot,
                name: FolioState.deskLabelForWorkspace(ws),
                count: wins.length,
                urgent: !!ws.is_urgent,
                seen: FolioState.lastSeen[slot] || 0
            });
        }
        return list.sort((a, b) => b.seen - a.seen || a.desk.localeCompare(b.desk, undefined, { numeric: true }));
    }

    property var placed: []
    property real time: 0
    property int hovered: -1
    property int dragging: -1
    property point hand: Qt.point(0, 0)

    readonly property var stars: {
        const list = [];
        let seed = 7;
        for (let i = 0; i < 90; i++) {
            seed = (seed * 16807) % 2147483647;
            const x = seed % cols;
            seed = (seed * 16807) % 2147483647;
            list.push([x, seed % rows]);
        }
        return list;
    }

    function place() {
        const most = Math.max(1, desks.length);
        const gap = Math.min(46, (296 - 62) / most);
        placed = desks.map((d, i) => {
            const ring = 62 + i * gap;
            const turn = Number(d.desk) * 2.399 || i * 2.399;
            const angle = turn + time * 0.055 / (1 + i * 0.45);
            const size = 9 + 4.5 * Math.min(d.count, 4);
            const held = i === dragging;
            return Object.assign({}, d, {
                x: held ? hand.x : centerX + ring * Math.cos(angle),
                y: held ? hand.y : centerY + ring * Math.sin(angle) * squash,
                r: size,
                ring: ring
            });
        });
    }

    readonly property var order: placed.map((b, i) => i).sort((a, b) => placed[a].y - placed[b].y)

    function drawn(at) {
        const b = placed[order[at]];
        return b ? Qt.vector4d(b.x, b.y, b.r, b.urgent ? -b.ring : b.ring) : Qt.vector4d(0, 0, 0, 0);
    }

    function under(x, y, except) {
        for (let i = 0; i < placed.length; i++) {
            if (i !== except && Math.hypot(placed[i].x - x, placed[i].y - y) < placed[i].r + 5)
                return i;
        }
        return -1;
    }

    onDesksChanged: place()
    Component.onCompleted: place()

    Timer {
        interval: Theme.tick
        running: orbit.live && orbit.visible && !Theme.reduceMotion
        repeat: true
        onTriggered: {
            if (orbit.hovered === -1 && orbit.dragging === -1)
                orbit.time += Theme.step;
            orbit.place();
        }
    }

    Canvas {
        id: sheet
        readonly property real fine: orbit.screen?.devicePixelRatio ?? 1
        width: orbit.cols / fine
        height: orbit.rows / fine
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        onPaint: {
            const ctx = getContext("2d");
            ctx.reset();
            ctx.scale(1 / fine, 1 / fine);
            ctx.fillStyle = "#000000";
            ctx.fillRect(0, 0, orbit.cols, orbit.rows);
            ctx.fillStyle = "#ffffff";
            for (const s of orbit.stars)
                ctx.fillRect(s[0], s[1], 1, 1);
        }
    }

    ShaderEffect {
        property var stars: ShaderEffectSource {
            sourceItem: sheet
            hideSource: true
            smooth: false
            textureSize: orbit.dots
        }
        property size size: orbit.dots
        property point center: Qt.point(orbit.centerX, orbit.centerY)
        property real squash: orbit.squash
        property real count: Math.min(12, orbit.order.length)
        property real pulse: Math.sin(orbit.time * 3) * 0.8
        property point marked: Qt.point(
            orbit.hovered === -1 ? -1 : orbit.order.indexOf(orbit.hovered),
            orbit.dragging === -1 ? -1 : orbit.order.indexOf(orbit.dragging)
        )
        property vector4d p0: orbit.drawn(0)
        property vector4d p1: orbit.drawn(1)
        property vector4d p2: orbit.drawn(2)
        property vector4d p3: orbit.drawn(3)
        property vector4d p4: orbit.drawn(4)
        property vector4d p5: orbit.drawn(5)
        property vector4d p6: orbit.drawn(6)
        property vector4d p7: orbit.drawn(7)
        property vector4d p8: orbit.drawn(8)
        property vector4d p9: orbit.drawn(9)
        property vector4d p10: orbit.drawn(10)
        property vector4d p11: orbit.drawn(11)
        property color ink: Theme.mix(Theme.bg, Theme.fg, Theme.paper ? 0.58 : 0.64)
        property color paper: Theme.bg
        property color low: Theme.purple
        property color high: Theme.cyan
        property real colour: Theme.colour ? 1 : 0
        property color signal: Theme.signal
        anchors.fill: parent
        fragmentShader: Qt.resolvedUrl("../../shaders/Orbit.frag.qsb")
    }

    Repeater {
        model: orbit.placed.length

        Item {
            id: tag
            required property int index
            readonly property var modelData: orbit.placed[index] ?? ({})
            readonly property bool onRight: modelData.x >= orbit.centerX

            x: onRight ? (modelData.x + modelData.r + 14) * orbit.dot : (modelData.x - modelData.r - 14) * orbit.dot - width
            y: modelData.y * orbit.dot - height / 2
            width: words.width
            height: words.height

            Rectangle {
                anchors.fill: parent
                anchors.margins: -8
                color: Theme.bg
            }

            Column {
                id: words
                Row {
                    anchors.right: tag.onRight ? undefined : parent.right
                    spacing: 5

                    Small {
                        lit: false
                        font.pixelSize: 9
                        text: tag.modelData.desk ?? ""
                    }
                    Small {
                        text: tag.modelData.name ?? ""
                    }
                }
                Small {
                    anchors.right: tag.onRight ? undefined : parent.right
                    lit: !tag.modelData.urgent
                    color: tag.modelData.urgent ? Theme.signal : Theme.dim
                    text: {
                        const c = tag.modelData.count ?? 0;
                        const label = c + (c === 1 ? " window" : " windows");
                        if (tag.modelData.urgent)
                            return label + " · waiting";
                        return label + (tag.modelData.seen ? " · " + Logic.ago(Date.now() - tag.modelData.seen) : "");
                    }
                }
            }
        }
    }

    MouseArea {
        id: mouse
        property int held: -1
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: orbit.hovered !== -1 ? Qt.PointingHandCursor : Qt.ArrowCursor
        onPositionChanged: event => {
            const x = event.x / orbit.dot, y = event.y / orbit.dot;
            orbit.hand = Qt.point(x, y);
            orbit.hovered = orbit.under(x, y, -1);
        }
        onPressed: event => {
            held = orbit.under(event.x / orbit.dot, event.y / orbit.dot, -1);
        }
        onReleased: {
            if (held !== -1 && orbit.placed[held])
                Niri.focusWorkspace(orbit.placed[held].id);
            else
                Panels.open("launcher", orbit.screen?.name ?? "");
            held = -1;
        }
        onExited: orbit.hovered = -1
    }
}
