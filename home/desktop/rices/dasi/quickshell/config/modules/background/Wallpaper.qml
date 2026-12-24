import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

// Living Dasi empty-desk canvas + clean matte overview backdrop.
// Automatically pauses shaders (0% GPU/CPU) whenever any tiled window occupies the active workspace.
Scope {
    id: root

    required property ShellScreen modelData

    PanelWindow {
        id: page

        readonly property real u: Theme.unit(root.modelData)
        readonly property var activeWs: Niri.workspacesOn(root.modelData.name).find(w => w.is_active) ?? null
        readonly property bool bare: !activeWs || !Niri.windowsOn(activeWs.id).some(w => !w.is_floating)
        readonly property color canvasColor: bare && !Theme.paper && !Theme.mono ? "#050608" : Theme.bg
        readonly property real windOpacity: Theme.mono ? 0.91 : 0.86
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
        color: page.canvasColor
        WlrLayershell.layer: WlrLayer.Background
        WlrLayershell.namespace: "qs-wallpaper"

        // Crossfade to a still horizon when tiled windows pause Wind.
        Image {
            anchors.fill: parent
            source: Theme.mono ? Qt.resolvedUrl("Lune.png") : ""
            fillMode: Image.PreserveAspectCrop
            smooth: false
            opacity: wind.visible ? 1 - wind.opacity / page.windOpacity : 1
            visible: Theme.mono && opacity > 0
        }

        Picture {
            id: wind
            paper: page.canvasColor
            anchors.fill: parent
            live: page.bare && Panels.current === "" && !Lock.locked && !Niri.overviewOpen
            reach: !Theme.reduceMotion && pointer.containsMouse ? 1 : 0
            pointerX: Theme.reduceMotion ? 0 : pointer.mouseX / Math.max(1, width) * size.width
            pointerY: Theme.reduceMotion ? 0 : (pointer.mouseY - y) / Math.max(1, height) * size.height
            opacity: page.bare ? page.windOpacity : 0

            Behavior on opacity {
                NumberAnimation { duration: Theme.durMed; easing.type: Easing.OutCubic }
            }
        }

        // Calm matte sky veil keeps upper reading zone completely free of stray pixel speckles.
        Rectangle {
            visible: page.bare
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: Math.round(parent.height * 0.52)
            gradient: Gradient {
                GradientStop { position: 0.0; color: page.canvasColor }
                GradientStop { position: 0.62; color: Theme.alpha(page.canvasColor, 0.94) }
                GradientStop { position: 1.0; color: "transparent" }
            }
        }

        MouseArea {
            id: pointer
            anchors.fill: parent
            enabled: page.bare
            hoverEnabled: page.bare
            onPositionChanged: if (page.bare && !Theme.reduceMotion) wind.disturb()
            onClicked: Panels.open("launcher", root.modelData.name)
        }

        // Editorial spoken headline when no synced lyrics are showing.
        Column {
            visible: opacity > 0
            opacity: page.bare && !page.sung ? (page.panelHere ? 0.48 : 1) : 0
            anchors.horizontalCenter: parent.horizontalCenter
            y: Theme.mono ? Math.max(54, Math.round(page.height * 0.085)) : Math.round(page.height * 0.16)
            width: Math.min(Math.round(920 * page.u), page.width * 0.72)
            spacing: Theme.mono ? 16 : 22

            Behavior on opacity {
                NumberAnimation { duration: Theme.durMed; easing.type: Easing.OutCubic }
            }

            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                visible: !Theme.mono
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
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                lit: false
                text: !Privacy.screen && Media.playing
                    ? ("PLAYING  ·  " + Media.title + (Media.artist ? " — " + Media.artist : ""))
                    : "SUPER + SPACE TO SEARCH"
            }
        }

        // Live synced lyrics over undulating waves (exact seg6 WORDS aesthetic!).
        Column {
            visible: !Privacy.screen && opacity > 0
            opacity: page.bare && page.sung ? (page.panelHere ? 0.48 : 1) : 0
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.round(page.height * 0.11)
            width: Math.min(Math.round(960 * page.u), page.width * 0.78)
            spacing: 14

            Behavior on opacity {
                NumberAnimation { duration: Theme.durMed; easing.type: Easing.OutCubic }
            }

            Small {
                anchors.horizontalCenter: parent.horizontalCenter
                lit: false
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: Privacy.screen ? "" : Media.title + (Media.artist ? "  ·  " + Media.artist : "")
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
                            out.push({ text: lines[i].text || "·", at: lines[i].at, dist: Math.abs(i - cur), current: i === cur });
                        return out;
                    }

                    Text {
                        required property var modelData
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                        text: modelData.text
                        color: modelData.current ? Theme.fg : Theme.dim
                        opacity: modelData.current ? 1.0 : Math.max(0.18, 0.72 - modelData.dist * 0.16)
                        font.family: Theme.mono ? Theme.fontSans : Theme.fontSerif
                        font.pixelSize: Math.round((modelData.current ? 30 : 22) * page.u)
                        font.italic: !Theme.mono && !modelData.current
                        renderType: Text.NativeRendering

                        Behavior on opacity {
                            NumberAnimation { duration: Theme.durMed }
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
        visible: Niri.overviewOpen
        color: Theme.bgAlt
        WlrLayershell.layer: WlrLayer.Background
        WlrLayershell.namespace: "qs-backdrop"
    }
}
