import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Wayland
import qs.common
import qs.services
import qs.widgets

// Minimalist sharp-edged bottom-center OSD slip (Folio grammar).
PanelWindow {
    id: root

    property string kind: "volume"
    property bool shown: false
    property bool armed: false

    readonly property real value: kind === "volume" ? Audio.volume : Brightness.value
    readonly property bool dimmed: kind === "volume" && Audio.muted

    function show(k) {
        if (!armed)
            return;
        kind = k;
        shown = true;
        hideTimer.restart();
    }

    screen: Quickshell.screens.find(s => s.name === Niri.focusedOutput) ?? Quickshell.screens[0]
    visible: shown || plate.opacity > 0
    anchors.bottom: true
    margins.bottom: 48
    exclusionMode: ExclusionMode.Ignore
    implicitWidth: 242
    implicitHeight: 40
    color: "transparent"
    mask: Region {}

    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "qs-osd"

    Timer {
        running: true
        interval: 1500
        onTriggered: root.armed = true
    }

    Timer {
        id: hideTimer
        interval: 1400
        onTriggered: root.shown = false
    }

    Connections {
        target: Audio.sink?.audio ?? null
        function onVolumeChanged() { root.show("volume"); }
        function onMutedChanged() { root.show("volume"); }
    }

    Connections {
        target: Brightness
        function onChangedByUser() { root.show("brightness"); }
    }

    PanelSurface {
        id: plate
        borderColor: Theme.hairline
        anchors.fill: parent
        opacity: root.shown ? 1 : 0

        Behavior on opacity {
            NumberAnimation { duration: Theme.reduceMotion ? 0 : Theme.durFast }
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 14
            anchors.rightMargin: 14
            spacing: 12

            Small {
                Layout.preferredWidth: 72
                lit: !root.dimmed
                text: root.kind === "volume" ? "Volume" : "Brightness"
            }

            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: 14

                Rectangle {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    height: 2
                    color: Theme.outline
                }

                Rectangle {
                    anchors.left: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.round(parent.width * Math.max(0, Math.min(1, root.value)))
                    height: 2
                    color: root.dimmed ? Theme.dim : Theme.accent
                }

                Rectangle {
                    x: Math.max(0, Math.min(parent.width - 2, Math.round(parent.width * Math.max(0, Math.min(1, root.value)) - 1)))
                    anchors.verticalCenter: parent.verticalCenter
                    width: 2
                    height: 10
                    color: root.dimmed ? Theme.textMuted : Theme.textStrong
                }
            }

            Small {
                Layout.preferredWidth: 36
                font.family: Theme.fontMono
                font.pixelSize: Theme.fontTechnical
                font.weight: Font.Normal
                horizontalAlignment: Text.AlignRight
                lit: !root.dimmed
                text: root.dimmed ? "MUTE" : Math.round(root.value * 100) + "%"
            }
        }
    }
}
