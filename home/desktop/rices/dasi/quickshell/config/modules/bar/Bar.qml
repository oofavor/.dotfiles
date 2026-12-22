import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.common
import qs.services

// Transparent rail between the screen edge and the first tiled window.
PanelWindow {
    id: bar

    required property var modelData

    screen: modelData
    visible: !DasiState.barHidden
    anchors {
        top: true
        left: true
        right: true
    }
    implicitHeight: Theme.barTotal
    exclusiveZone: DasiState.barHidden ? 0 : Theme.barHeight
    color: "transparent"

    WlrLayershell.namespace: "qs-bar"
    WlrLayershell.layer: WlrLayer.Top

    IdleInhibitor {
        window: bar
        enabled: Toggles.caffeine && bar.modelData === Quickshell.screens[0]
    }

    Item {
        id: content

        readonly property real gap: width < 720 ? 10 : 18
        readonly property real centerHalf: workspaces.implicitWidth / 2
        readonly property real leftBudget: Math.max(0, workspaces.x - gap)
        anchors.fill: parent
        anchors.leftMargin: Theme.barSide
        anchors.rightMargin: Theme.barSide

        ActiveWindow {
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            output: bar.modelData.name
            screenName: bar.modelData.name
            maxWidth: content.leftBudget
        }

        Workspaces {
            id: workspaces
            maxWidth: content.width - rightRow.width - 2 * content.gap
            x: Math.max(0, Math.floor(Math.min(content.width / 2 - content.centerHalf, rightRow.x - content.gap - width)))
            anchors.verticalCenter: parent.verticalCenter
            output: bar.modelData.name
        }

        Row {
            id: rightRow
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            spacing: content.width < 720 ? 8 : 13

            RecordingIndicator {
                id: recording
                anchors.verticalCenter: parent.verticalCenter
            }

            Tray {
                id: tray
                anchors.verticalCenter: parent.verticalCenter
                barWindow: bar
                collapsed: count > 4 || fullWidth > content.width * 0.14
            }

            StatusIsland {
                id: status
                anchors.verticalCenter: parent.verticalCenter
                screenName: bar.modelData.name
            }

            ClockIsland {
                id: clock
                anchors.verticalCenter: parent.verticalCenter
                screenName: bar.modelData.name
            }
        }
    }
}
