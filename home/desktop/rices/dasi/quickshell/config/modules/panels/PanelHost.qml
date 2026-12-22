import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.common
import qs.services

PanelWindow {
    id: host

    required property var modelData

    readonly property bool onThisScreen: Panels.screenName(Panels.output) === modelData.name
    readonly property bool calendarOpen: onThisScreen && Panels.current === "calendar"
    readonly property bool powerOpen: onThisScreen && Panels.current === "power"
    readonly property bool keysOpen: onThisScreen && Panels.current === "keys"
    readonly property bool indexOpen: onThisScreen && Panels.current === "index"
    readonly property bool fullVeil: powerOpen || keysOpen || indexOpen
    readonly property int sheetTop: DasiState.barHidden ? 0 : Theme.barTotal
    readonly property bool anyOpen: calendarOpen || fullVeil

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
        y: host.fullVeil ? 0 : host.sheetTop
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

        Popout {
            id: calendarPopover

            anchors.top: parent.top
            anchors.right: parent.right
            anchors.topMargin: DasiState.barHidden ? Theme.windowGap : host.sheetTop
            anchors.rightMargin: Theme.barSide
            width: Math.min(360, parent.width - 32)
            height: calendarSheet.implicitHeight + 36
            slideDistance: 8
            borderColor: Theme.hairline
            open: host.calendarOpen

            onOpenChanged: {
                if (open) {
                    calendarSheet.today();
                    forceActiveFocus();
                }
            }

            Keys.onPressed: event => {
                switch (event.key) {
                case Qt.Key_Home: calendarSheet.today(); break;
                case Qt.Key_PageUp: calendarSheet.shift(-1); break;
                case Qt.Key_PageDown: calendarSheet.shift(1); break;
                case Qt.Key_Left: calendarSheet.move(-1); break;
                case Qt.Key_Right: calendarSheet.move(1); break;
                case Qt.Key_Up: calendarSheet.move(-7); break;
                case Qt.Key_Down: calendarSheet.move(7); break;
                case Qt.Key_Return:
                case Qt.Key_Enter:
                    if (!event.isAutoRepeat) calendarSheet.copyDate();
                    break;
                default: return;
                }
                event.accepted = true;
            }

            CalendarSheet {
                id: calendarSheet
                heightBudget: host.height - host.sheetTop - 48
                anchors {
                    left: parent.left
                    right: parent.right
                    top: parent.top
                    margins: 18
                }
            }
        }

        PowerMenu {
            anchors.fill: parent
            open: host.powerOpen
        }

        WindowIndex {
            anchors.fill: parent
            open: host.indexOpen
        }

        KeySheet {
            anchors.fill: parent
            open: host.keysOpen
        }
    }
}
