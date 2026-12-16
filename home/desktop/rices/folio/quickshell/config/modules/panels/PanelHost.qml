import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.common
import qs.services
import qs.widgets

PanelWindow {
    id: host

    required property var modelData

    readonly property bool onThisScreen: Panels.screenName(Panels.output) === modelData.name
    readonly property bool dashboardOpen: onThisScreen && Panels.inDashboard
    readonly property bool launcherOpen: onThisScreen && Panels.current === "launcher"
    readonly property bool powerOpen: onThisScreen && Panels.current === "power"
    readonly property bool keysOpen: onThisScreen && Panels.current === "keys"
    readonly property bool fullVeil: powerOpen || keysOpen
    readonly property int sheetTop: FolioState.barHidden ? 0 : Theme.barTotal
    readonly property bool anyOpen: dashboardOpen || launcherOpen || fullVeil

    screen: modelData
    visible: anyOpen || lingering.running
    anchors {
        top: true
        bottom: true
        left: true
        right: true
    }
    exclusionMode: ExclusionMode.Ignore
    color: "transparent"

    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "qs-panels"
    WlrLayershell.keyboardFocus: anyOpen ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None

    // Sheets leave the top rail clickable so one click can switch or toggle them.
    mask: Region {
        y: host.fullVeil || FolioState.barHidden ? 0 : Theme.barTotal
        width: host.anyOpen ? host.width : 0
        height: host.anyOpen ? host.height - y : 0
    }

    onAnyOpenChanged: {
        if (anyOpen)
            sheetFocus.forceActiveFocus();
        else
            lingering.restart();
    }

    Timer {
        id: lingering
        interval: Theme.durMed + 60
    }

    FocusScope {
        id: sheetFocus

        anchors.fill: parent
        focus: true

        Keys.onEscapePressed: Panels.close()

        Rectangle {
            anchors.fill: parent
            color: host.fullVeil ? Theme.veilBg : "transparent"

            Behavior on color {
                ColorAnimation { duration: Theme.reduceMotion ? 0 : Theme.durFast }
            }

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.AllButtons
                onClicked: Panels.close()
            }
        }

        Dashboard {
            anchors.top: parent.top
            x: curtain ? Math.round((parent.width - width) / 2) : parent.width - width - Theme.barSide
            anchors.topMargin: host.sheetTop + 8
            panelWindow: host
            width: Math.min(inbox ? 460 : calendar ? 388 : 800, parent.width - 32)
            availableHeight: Math.max(0, host.height - anchors.topMargin - 16)
            open: host.dashboardOpen
        }

        Launcher {
            anchors.fill: parent
            open: host.launcherOpen
        }

        PowerMenu {
            anchors.fill: parent
            open: host.powerOpen
        }

        KeySheet {
            anchors.fill: parent
            open: host.keysOpen
        }
    }
}
