import QtQuick
import Quickshell
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

// Deep-space living Cosmos canvas: two-pass GPU pipeline for low battery draw.
// Pass 1 renders sculpted spiral galaxies & chiaroscuro nebulas at 0.5x res on a slower tick;
// Pass 2 composites razor-sharp native-res parallax starfields, optical diffraction needles,
// rare shooting stars, and interactive Niri workspace beacons.
// Automatically pauses completely (0% GPU/CPU) whenever tiled windows or panels cover the desk.
Item {
    id: cosmos

    required property var screen
    property string here: ""
    property bool live: true

    readonly property real aspect: Math.max(0.5, width / Math.max(1, height))

    // Theme-harmonized astrophotography palette (Iris & Apricot / Ember & Mint / Mono / Paper)
    readonly property color accentColor: Theme.paper
        ? Theme.fg
        : (Theme.currentThemeId === "iris" ? Theme.purple
            : Theme.currentThemeId === "ember" ? Theme.accent
            : Qt.color("#a8a2ba"))
    readonly property color warmColor: Theme.paper
        ? Theme.signal
        : (Theme.currentThemeId === "iris" ? Theme.secondary
            : Theme.currentThemeId === "ember" ? Theme.yellow
            : Qt.color("#e8cea6"))
    readonly property color coolColor: Theme.paper
        ? Theme.dim
        : (Theme.carbon ? Theme.cyan : Qt.color("#98b4cc"))

    // Occupied Niri workspaces other than the current empty desk become clickable star beacons.
    readonly property var desks: {
        const list = [];
        for (const ws of Niri.workspaces) {
            const wins = Niri.windowsOn(ws.id);
            if (wins.length === 0)
                continue;
            const slot = ws.name ? (Niri.namedSlots[ws.name]?.key ?? String(ws.idx)) : String(ws.idx);
            if (slot === cosmos.here)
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
    property real time: 14.0
    property real nebulaTime: 14.0
    property int hovered: -1
    property int nebulaTickSkip: 0

    // Smooth 3D parallax + optional drag-to-explore telescope camera
    property real ptrX: 0.5
    property real ptrY: 0.5
    property real panX: 0.0
    property real panY: 0.0
    property real camX: 0.0
    property real camY: 0.0

    function place() {
        const list = desks;
        const n = Math.min(12, list.length);
        const asp = aspect;
        const tilt = -0.34; // aligns orbital ellipse with hero galaxy major axis
        const cosT = Math.cos(tilt);
        const sinT = Math.sin(tilt);
        const out = [];

        for (let i = 0; i < n; i++) {
            const d = list[i];
            const ring = 0.21 + (i / Math.max(1, n)) * 0.25;
            const baseAngle = (Number(d.desk) * 2.399 || (i + 1) * 2.399) + 0.65;
            const angle = baseAngle + time * 0.022 / (1.0 + i * 0.35);

            // Orbit in tilted galactic plane around hero galaxy center (0.14, -0.05)
            const lx = Math.cos(angle) * ring;
            const ly = Math.sin(angle) * ring * 0.48;
            const wx = 0.14 + (lx * cosT - ly * sinT) + camX * 0.44;
            const wy = -0.05 + (lx * sinT + ly * cosT) + camY * 0.44;

            const u = Math.min(0.88, Math.max(0.12, wx / asp + 0.5));
            const v = Math.min(0.83, Math.max(0.13, wy + 0.5));
            const rad = 7.0 + Math.min(d.count, 4) * 1.4;

            out.push(Object.assign({}, d, {
                u: u,
                v: v,
                px: u * width,
                py: v * height,
                r: rad
            }));
        }
        placed = out;
    }

    function beacon(at) {
        const b = placed[at];
        if (!b)
            return Qt.vector4d(0, 0, 0, 0);
        return Qt.vector4d(b.u, b.v, b.r, b.urgent ? -1.0 : 1.0);
    }

    function hitBeacon(mx, my) {
        for (let i = 0; i < placed.length; i++) {
            const b = placed[i];
            if (Math.hypot(b.px - mx, b.py - my) < b.r + 14)
                return i;
        }
        return -1;
    }

    function refreshNebula() {
        nebulaTime = time;
        nebulaSource.scheduleUpdate();
    }

    onDesksChanged: place()
    onWidthChanged: { place(); refreshNebula(); }
    onHeightChanged: { place(); refreshNebula(); }
    onAccentColorChanged: refreshNebula()
    onWarmColorChanged: refreshNebula()
    onCoolColorChanged: refreshNebula()

    Connections {
        target: Theme
        function onPaperChanged() { cosmos.refreshNebula(); }
        function onBgChanged() { cosmos.refreshNebula(); }
    }

    onLiveChanged: if (live) refreshNebula()

    Component.onCompleted: {
        place();
        refreshNebula();
    }

    // Master animation clock: 30fps on battery, 60fps on AC, completely stopped when covered.
    Timer {
        interval: Theme.tick
        running: cosmos.live && cosmos.visible && !Theme.reduceMotion
        repeat: true
        onTriggered: {
            const dt = Theme.step;
            const pace = Media.playing ? 1.45 : 1.0;
            if (cosmos.hovered === -1)
                cosmos.time += dt * pace;

            // Gentle damped parallax toward pointer + drag pan
            const targetX = (cosmos.ptrX - 0.5) * 0.085 + cosmos.panX;
            const targetY = (cosmos.ptrY - 0.5) * 0.065 + cosmos.panY;
            const dx = targetX - cosmos.camX;
            const dy = targetY - cosmos.camY;
            const moving = Math.abs(dx) > 0.00018 || Math.abs(dy) > 0.00018;
            const alpha = Math.min(1.0, dt * 6.5);
            cosmos.camX += dx * alpha;
            cosmos.camY += dy * alpha;

            // Lock Pass 1 to every frame only while panning/moving; otherwise update at 1/3 rate (~10fps battery / 20fps AC).
            cosmos.nebulaTickSkip = (cosmos.nebulaTickSkip + 1) % 3;
            if (moving || cosmos.nebulaTickSkip === 0) {
                cosmos.nebulaTime = cosmos.time;
                nebulaSource.scheduleUpdate();
            }

            if (cosmos.desks.length > 0)
                cosmos.place();
        }
    }

    // ── Pass 1: Half-resolution offscreen galaxies & volumetric nebulas ──────
    ShaderEffect {
        id: nebulaPass
        width: Math.max(1, Math.round(cosmos.width * 0.5))
        height: Math.max(1, Math.round(cosmos.height * 0.5))

        property real uTime: cosmos.nebulaTime
        property real uPaper: Theme.paper ? 1.0 : 0.0
        property size uSize: Qt.size(Math.max(1, cosmos.width), Math.max(1, cosmos.height))
        property point uCam: Qt.point(cosmos.camX, cosmos.camY)
        property color uBg: Theme.bg
        property color uAccent: cosmos.accentColor
        property color uWarm: cosmos.warmColor
        property color uCool: cosmos.coolColor

        fragmentShader: Qt.resolvedUrl("../../shaders/CosmosNebula.frag.qsb")
    }

    ShaderEffectSource {
        id: nebulaSource
        sourceItem: nebulaPass
        hideSource: true
        smooth: true
        live: false
        textureSize: Qt.size(Math.max(1, Math.round(cosmos.width * 0.5)), Math.max(1, Math.round(cosmos.height * 0.5)))
    }

    // ── Pass 2: Full-resolution starfield, diffraction flares, meteors & beacons ─
    ShaderEffect {
        id: starComposite
        anchors.fill: parent

        property var uNebula: nebulaSource
        property real uTime: cosmos.time
        property real uPaper: Theme.paper ? 1.0 : 0.0
        property real uCount: Math.min(12, cosmos.placed.length)
        property real uHovered: cosmos.hovered
        property real uPulse: 0.5 + 0.5 * Math.sin(cosmos.time * 3.0)
        property size uSize: Qt.size(Math.max(1, cosmos.width), Math.max(1, cosmos.height))
        property point uCam: Qt.point(cosmos.camX, cosmos.camY)
        property point uPointer: Qt.point(cosmos.ptrX, cosmos.ptrY)
        property color uBg: Theme.bg
        property color uFg: Theme.fg
        property color uAccent: cosmos.accentColor
        property color uWarm: cosmos.warmColor
        property color uCool: cosmos.coolColor
        property color uSignal: Theme.signal
        property vector4d b0: cosmos.beacon(0)
        property vector4d b1: cosmos.beacon(1)
        property vector4d b2: cosmos.beacon(2)
        property vector4d b3: cosmos.beacon(3)
        property vector4d b4: cosmos.beacon(4)
        property vector4d b5: cosmos.beacon(5)
        property vector4d b6: cosmos.beacon(6)
        property vector4d b7: cosmos.beacon(7)
        property vector4d b8: cosmos.beacon(8)
        property vector4d b9: cosmos.beacon(9)
        property vector4d b10: cosmos.beacon(10)
        property vector4d b11: cosmos.beacon(11)

        fragmentShader: Qt.resolvedUrl("../../shaders/CosmosStars.frag.qsb")
    }

    // ── Editorial Folio Annotations for Workspace Star Beacons ───────────────
    Repeater {
        model: cosmos.placed.length

        Item {
            id: tag
            required property int index
            readonly property var modelData: cosmos.placed[index] ?? ({})
            readonly property bool onRight: (modelData.u ?? 0.5) < 0.72
            readonly property bool lit: cosmos.hovered === index

            x: onRight
                ? (modelData.px ?? 0) + (modelData.r ?? 8) + 18
                : (modelData.px ?? 0) - (modelData.r ?? 8) - 18 - width
            y: (modelData.py ?? 0) - height / 2
            width: words.width
            height: words.height
            opacity: lit ? 1.0 : 0.78

            Behavior on opacity {
                NumberAnimation { duration: 160 }
            }

            Rectangle {
                anchors.fill: parent
                anchors.margins: -6
                color: Theme.alpha(Theme.bg, Theme.paper ? 0.74 : 0.52)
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
                        lit: tag.lit || !Theme.paper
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

    // ── Pointer Parallax, Telescope Drag-Pan & Workspace Navigation ──────────
    MouseArea {
        id: mouse
        property int heldBeacon: -1
        property bool dragging: false
        property bool moved: false
        property real pressX: 0
        property real pressY: 0
        property real startPanX: 0
        property real startPanY: 0

        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        cursorShape: dragging ? Qt.ClosedHandCursor
            : (cosmos.hovered !== -1 ? Qt.PointingHandCursor : Qt.ArrowCursor)

        onPositionChanged: event => {
            cosmos.ptrX = event.x / Math.max(1, cosmos.width);
            cosmos.ptrY = event.y / Math.max(1, cosmos.height);

            if (dragging) {
                const dx = event.x - pressX;
                const dy = event.y - pressY;
                if (Math.hypot(dx, dy) > 5)
                    moved = true;
                if (moved) {
                    cosmos.panX = Math.max(-0.28, Math.min(0.28, startPanX + (dx / Math.max(1, cosmos.width)) * 0.85));
                    cosmos.panY = Math.max(-0.22, Math.min(0.22, startPanY + (dy / Math.max(1, cosmos.height)) * 0.65));
                }
                return;
            }
            cosmos.hovered = cosmos.hitBeacon(event.x, event.y);
        }

        onPressed: event => {
            if (event.button === Qt.RightButton || event.button === Qt.MiddleButton) {
                cosmos.panX = 0.0;
                cosmos.panY = 0.0;
                return;
            }
            heldBeacon = cosmos.hitBeacon(event.x, event.y);
            pressX = event.x;
            pressY = event.y;
            startPanX = cosmos.panX;
            startPanY = cosmos.panY;
            moved = false;
            dragging = (heldBeacon === -1);
        }

        onReleased: event => {
            if (event.button !== Qt.LeftButton)
                return;
            if (heldBeacon !== -1 && cosmos.placed[heldBeacon]) {
                Niri.focusWorkspace(cosmos.placed[heldBeacon].id);
            } else if (!moved) {
                Panels.open("launcher", cosmos.screen?.name ?? "");
            }
            heldBeacon = -1;
            dragging = false;
            moved = false;
        }

        onExited: {
            cosmos.hovered = -1;
            if (!dragging) {
                cosmos.ptrX = 0.5;
                cosmos.ptrY = 0.5;
            }
        }
    }
}
