import QtQuick
import Quickshell
import qs.common
import qs.services
import qs.widgets

// Full-screen Folio editorial session overlay over live dithered waves.
Item {
    id: root

    property bool open: false
    property int selected: 0
    property int pending: -1

    readonly property var actions: [
        { key: "1", label: "Lock", destructive: false, run: () => Quickshell.execDetached(Generated.lockCommand) },
        { key: "2", label: "Suspend", destructive: false, run: () => Quickshell.execDetached(["systemctl", "suspend"]) },
        { key: "3", label: "Log out", destructive: true, run: () => Quickshell.execDetached(["niri", "msg", "action", "quit", "--skip-confirmation"]) },
        { key: "4", label: "Restart", destructive: true, run: () => Quickshell.execDetached(["systemctl", "reboot"]) },
        { key: "5", label: "Shut down", destructive: true, run: () => Quickshell.execDetached(["systemctl", "poweroff"]) }
    ]

    function choose(i) {
        selected = i;
        if (pending !== i)
            pending = -1;
    }

    function activate(i) {
        choose(i);
        if (actions[i].destructive && pending !== i) {
            pending = i;
            return;
        }
        Panels.close();
        actions[i].run();
    }

    visible: opacity > 0
    enabled: open
    opacity: open ? 1 : 0
    focus: open

    onOpenChanged: {
        pending = -1;
        if (open) {
            selected = 0;
            forceActiveFocus();
        }
    }

    Behavior on opacity { NumberAnimation { duration: Theme.reduceMotion ? 0 : Theme.durFast } }

    Keys.onPressed: event => {
        switch (event.key) {
        case Qt.Key_Backtab:
        case Qt.Key_Up:
        case Qt.Key_Left: choose((selected + actions.length - 1) % actions.length); break;
        case Qt.Key_Down:
        case Qt.Key_Right:
        case Qt.Key_Tab: choose((selected + 1) % actions.length); break;
        case Qt.Key_Return:
        case Qt.Key_Enter:
            if (!event.isAutoRepeat)
                activate(selected);
            break;
        default:
            if (event.key < Qt.Key_1 || event.key > Qt.Key_5)
                return;
            if (!event.isAutoRepeat)
                choose(event.key - Qt.Key_1);
            break;
        }
        event.accepted = true;
    }

    Picture {
        anchors.fill: parent
        now: Time.now
        live: root.open
        opacity: root.open ? 0.34 : 0
    }

    Rectangle {
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: Math.round(parent.height * 0.76)
        gradient: Gradient {
            GradientStop { position: 0.0; color: Theme.bg }
            GradientStop { position: 0.72; color: Theme.alpha(Theme.bg, 0.96) }
            GradientStop { position: 1.0; color: "transparent" }
        }
    }

    Column {
        anchors.centerIn: parent
        width: Math.min(420, parent.width - 44)
        spacing: 12

        Small {
            color: Theme.dim
            text: Time.format("dddd, d MMMM  ·  HH:mm")
        }

        Column {
            width: parent.width
            Repeater {
                model: root.actions

                Item {
                    id: action
                    required property var modelData
                    required property int index
                    readonly property bool chosen: root.selected === index
                    readonly property bool confirming: root.pending === index
                    width: parent.width
                    height: Math.max(34, Math.min(66, root.height * 0.125))
                    Accessible.role: Accessible.Button
                    Accessible.name: (confirming ? "Confirm " : "") + modelData.label
                    Accessible.onPressAction: root.activate(index)

                    Rectangle { width: parent.width; height: 1; color: Theme.hairline }
                    Small {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "[" + action.modelData.key + "]"
                        color: action.confirming ? Theme.barAlert : action.chosen ? Theme.accent : Theme.dim
                    }
                    StyledText {
                        anchors.left: parent.left
                        anchors.leftMargin: 48
                        anchors.verticalCenter: parent.verticalCenter
                        font.family: Theme.fontSerif
                        font.pixelSize: Math.min(40, parent.height * 0.64)
                        font.italic: action.chosen
                        color: action.confirming ? Theme.barAlert : action.chosen ? Theme.accent : Theme.fg
                        text: action.modelData.label + (action.confirming ? "?" : "")
                    }
                    Small {
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        visible: action.chosen
                        color: action.confirming ? Theme.barAlert : Theme.accent
                        text: action.confirming ? "Confirm ↵" : "↵"
                    }
                    MouseArea {
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onPositionChanged: root.choose(action.index)
                        onClicked: root.activate(action.index)
                    }
                }
            }
        }

        Small {
            lit: false
            text: root.pending >= 0 ? "Enter to confirm    Esc to cancel" : "↑ ↓ Select    ↵ Continue    Esc Close"
        }
    }
}
