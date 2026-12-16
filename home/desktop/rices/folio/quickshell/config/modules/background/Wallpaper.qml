import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

// Living Folio empty-desk canvas (Orbit / Dial / Numeral / Plate / Words) + clean matte overview backdrop.
// Automatically pauses all shaders (0% GPU/CPU) whenever any tiled window occupies the active workspace.
Scope {
    id: root

    required property ShellScreen modelData

    PanelWindow {
        id: page

        readonly property real u: Theme.unit(root.modelData)
        readonly property var activeWs: Niri.workspacesOn(root.modelData.name).find(w => w.is_active) ?? null
        readonly property string here: activeWs ? (activeWs.name ? (Niri.namedSlots[activeWs.name]?.key ?? String(activeWs.idx)) : String(activeWs.idx)) : "1"
        readonly property bool bare: !activeWs || !Niri.windowsOn(activeWs.id).some(w => !w.is_floating)
        readonly property string view: wind.GraphicsInfo.api === GraphicsInfo.Software ? "words" : FolioState.view
        readonly property bool worded: bare && view === "words"
        readonly property bool sung: Lyrics.lines.length > 0 && Media.active
        readonly property bool panelHere: Panels.current !== "" && Panels.screenName(Panels.output) === root.modelData.name

        screen: root.modelData
        anchors {
            top: true
            bottom: true
            left: true
            right: true
        }
        exclusionMode: ExclusionMode.Ignore
        color: Theme.bg
        WlrLayershell.layer: WlrLayer.Background
        WlrLayershell.namespace: "qs-wallpaper"

        // ── WORDS view: undulating dithered waves + spoken headline / live synced lyrics ──
        Picture {
            id: wind
            anchors.fill: parent
            now: Time.now
            live: page.worded && Panels.current === ""
            reach: pointer.containsMouse ? 1 : 0
            pointerX: pointer.mouseX / Math.max(1, width) * size.width
            pointerY: pointer.mouseY / Math.max(1, height) * size.height
            opacity: page.worded ? 0.86 : 0

            Behavior on opacity {
                NumberAnimation { duration: 300; easing.type: Easing.OutCubic }
            }
        }

        // Calm matte sky veil keeps upper reading zone completely free of stray pixel speckles.
        Rectangle {
            visible: page.worded
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: Math.round(parent.height * 0.52)
            gradient: Gradient {
                GradientStop { position: 0.0; color: Theme.bg }
                GradientStop { position: 0.62; color: Theme.alpha(Theme.bg, 0.94) }
                GradientStop { position: 1.0; color: "transparent" }
            }
        }

        MouseArea {
            id: pointer
            anchors.fill: parent
            enabled: page.worded
            hoverEnabled: true
            onPositionChanged: wind.disturb()
            onClicked: Panels.open("launcher", root.modelData.name)
        }

        // Editorial spoken headline when no synced lyrics are showing.
        Column {
            visible: opacity > 0
            opacity: page.worded && !page.sung ? (page.panelHere ? 0.48 : 1) : 0
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.round(page.height * 0.16)
            width: Math.min(Math.round(920 * page.u), page.width * 0.72)
            spacing: 22

            Behavior on opacity {
                NumberAnimation { duration: 300; easing.type: Easing.OutCubic }
            }

            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: Logic.headline(Time.now)
                color: Theme.fg
                lineHeight: 1.14
                font.family: Theme.fontSerif
                font.pixelSize: Math.round(42 * page.u)
                renderType: Text.NativeRendering
            }

            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 44
                height: 1
                color: Theme.dim
            }

            Small {
                anchors.horizontalCenter: parent.horizontalCenter
                lit: false
                text: Media.playing
                    ? ("PLAYING  ·  " + Media.title + (Media.artist ? " — " + Media.artist : ""))
                    : "SUPER + SPACE TO SEARCH"
            }
        }

        // Live synced lyrics over undulating waves (exact seg6 WORDS aesthetic!).
        Column {
            visible: opacity > 0
            opacity: page.worded && page.sung ? (page.panelHere ? 0.48 : 1) : 0
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.round(page.height * 0.11)
            width: Math.min(Math.round(960 * page.u), page.width * 0.78)
            spacing: 14

            Behavior on opacity {
                NumberAnimation { duration: 300; easing.type: Easing.OutCubic }
            }

            Small {
                anchors.horizontalCenter: parent.horizontalCenter
                lit: false
                text: Media.title + (Media.artist ? "  ·  " + Media.artist : "")
            }

            Column {
                width: parent.width
                spacing: 8

                Repeater {
                    model: {
                        const lines = Lyrics.lines;
                        if (!lines || lines.length === 0) return [];
                        const cur = Math.max(0, Lyrics.at);
                        const start = Math.max(0, cur - 3);
                        const end = Math.min(lines.length, cur + 5);
                        const out = [];
                        for (let i = start; i < end; i++)
                            out.push({ idx: i, text: lines[i].text || "·", at: lines[i].at, dist: Math.abs(i - cur), current: i === cur });
                        return out;
                    }

                    Text {
                        required property var modelData
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        text: modelData.text
                        color: modelData.current ? Theme.fg : Theme.dim
                        opacity: modelData.current ? 1.0 : Math.max(0.18, 0.72 - modelData.dist * 0.16)
                        font.family: Theme.fontSerif
                        font.pixelSize: Math.round((modelData.current ? 30 : 22) * page.u)
                        font.italic: !modelData.current
                        renderType: Text.NativeRendering

                        Behavior on opacity {
                            NumberAnimation { duration: 220 }
                        }

                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                if (Media.player?.canSeek)
                                    Media.player.position = modelData.at;
                            }
                        }
                    }
                }
            }
        }

        // ── Other 5 Interactive Canvas Views (ORBIT / COSMOS / DIAL / NUMERAL / PLATE) ──
        Loader {
            anchors.fill: parent
            active: page.bare && page.view !== "words"
            sourceComponent: page.view === "orbit" ? orbitComp
                : page.view === "cosmos" ? cosmosComp
                : page.view === "dial" ? dialComp
                : page.view === "numeral" ? numeralComp
                : plateComp

            Component {
                id: orbitComp
                OrbitView { screen: root.modelData; here: page.here; live: page.bare && Panels.current === "" }
            }
            Component {
                id: cosmosComp
                CosmosView { screen: root.modelData; here: page.here; live: page.bare && Panels.current === "" }
            }
            Component {
                id: dialComp
                DialView { screen: root.modelData; here: page.here; live: page.bare && Panels.current === "" }
            }
            Component {
                id: numeralComp
                NumeralView { screen: root.modelData; here: page.here; live: page.bare && Panels.current === "" }
            }
            Component {
                id: plateComp
                PlateView { screen: root.modelData; here: page.here; live: page.bare && Panels.current === "" }
            }
        }

        // ── Bottom-Center Matte View Switcher (ORBIT COSMOS DIAL NUMERAL PLATE WORDS) ──
        Rectangle {
            visible: turner.visible
            opacity: turner.opacity
            anchors.centerIn: turner
            width: turner.width + 26
            height: turner.height + 14
            color: page.view === "cosmos" ? Theme.alpha(Theme.bg, Theme.paper ? 0.78 : 0.62) : Theme.bg
        }

        Row {
            id: turner
            visible: opacity > 0
            opacity: page.bare && wind.GraphicsInfo.api !== GraphicsInfo.Software ? 1 : 0
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 48
            spacing: 20

            Behavior on opacity {
                NumberAnimation { duration: 260 }
            }

            Repeater {
                model: FolioState.views

                Small {
                    required property string modelData
                    link: true
                    lit: modelData === page.view
                    active: modelData === page.view
                    activeColor: Theme.fg
                    font.pixelSize: 10
                    text: modelData
                    onPressed: FolioState.show(modelData)
                }
            }
        }
    }

    // Solid matte overview backdrop (zero muddy blurred JPEG).
    PanelWindow {
        screen: root.modelData
        anchors {
            top: true
            bottom: true
            left: true
            right: true
        }
        exclusionMode: ExclusionMode.Ignore
        color: Theme.bgAlt
        WlrLayershell.layer: WlrLayer.Background
        WlrLayershell.namespace: "qs-backdrop"
    }
}
