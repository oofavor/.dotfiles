import QtQuick
import qs.common
import qs.services

// Far-right clock + unread/quiet links.
// Left-click: calendar · Right-click: toggle quiet (DND) · Middle-click: toggle dark/Paper.
Row {
    id: root

    property string screenName: ""

    spacing: 13

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Timers.remaining > 0
        color: Theme.barActivity
        text: "· " + Timers.countdown
        Accessible.name: "Next timer: " + Timers.countdown
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        link: true
        lit: true
        active: Panels.isOpenOn("calendar", root.screenName)
        activeColor: Theme.barFocus
        text: Time.format("HH:mm")
        tooltip: Time.format("dddd, d MMMM") + "\nClick for calendar · Right-click for quiet mode"
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        onPressed: mouse => {
            if (mouse.button === Qt.RightButton)
                Notifs.toggleDnd();
            else if (mouse.button === Qt.MiddleButton)
                Theme.togglePaper();
            else
                Panels.toggle("calendar", root.screenName);
        }
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Notifs.focusSeconds > 0
        link: true
        color: Theme.barActivity
        text: "[" + String(Math.floor(Notifs.focusSeconds / 60)).padStart(2, "0")
            + ":" + String(Notifs.focusSeconds % 60).padStart(2, "0") + "]"
        tooltip: "End focus session"
        Accessible.name: tooltip + " · " + text
        onPressed: Notifs.toggleFocus()
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        readonly property int unread: Notifs.unread.length
        readonly property string count: String(unread).padStart(2, "0")
        width: Math.max(24, implicitWidth)
        horizontalAlignment: Text.AlignHCenter
        link: true
        color: hovered || activeFocus ? Theme.barFocus : unread && !Notifs.dnd ? Theme.barActivity : Theme.dim
        text: "[" + (Notifs.dnd ? "/" : "") + count + "]"
        tooltip: (unread ? unread + (unread === 1 ? " unread notification" : " unread notifications") : "No unread notifications")
            + (Notifs.dnd ? " · Do not disturb" : "")
            + (Notifs.focusSeconds ? "\nFocus active" : "\nCtrl-click to focus for 25 min")
        Accessible.name: tooltip
        onPressed: mouse => {
            if (mouse.modifiers & Qt.ControlModifier) Notifs.toggleFocus();
            else Panels.toggle("notices", root.screenName);
        }
    }
}
