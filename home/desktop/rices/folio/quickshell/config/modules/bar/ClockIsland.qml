import QtQuick
import qs.common
import qs.services
import qs.widgets

// Far-right editorial clock + unread/quiet links.
// Left-click: dashboard · Shift-click: calendar · Right-click: toggle quiet (DND) · Middle-click: toggle Mono/Paper.
Row {
    id: root

    property string screenName: ""

    spacing: 13

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        link: true
        lit: true
        active: Panels.inDashboard && Panels.current !== "notices" && Panels.output === root.screenName
        activeColor: Theme.barFocus
        text: Time.format("HH:mm")
        tooltip: Time.format("dddd, d MMMM") + " · Shift-click calendar · Right-click quiet mode"
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        onPressed: mouse => {
            if (mouse.button === Qt.RightButton)
                Notifs.toggleDnd();
            else if (mouse.button === Qt.MiddleButton)
                Theme.togglePaper();
            else if (mouse.modifiers & Qt.ShiftModifier)
                Panels.toggle("calendar", root.screenName);
            else
                active ? Panels.close() : Panels.open("dashboard", root.screenName);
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
        readonly property string count: unread ? String(unread).padStart(2, "0") : ""
        link: true
        active: Panels.isOpenOn("notices", root.screenName)
        activeColor: Theme.barFocus
        color: active || hovered || activeFocus ? Theme.barFocus : unread ? Theme.barActivity : Theme.dim
        text: "[" + (Notifs.dnd ? "/" + count : count || "–") + "]"
        tooltip: "Notifications · " + unread + " unread" + (Notifs.dnd ? " · Do not disturb" : "")
            + (Notifs.focusSeconds ? " · Focusing" : " · Ctrl-click for 25 min focus")
        Accessible.name: tooltip
        onPressed: mouse => {
            if (mouse.modifiers & Qt.ControlModifier) Notifs.toggleFocus();
            else Panels.toggle("notices", root.screenName);
        }
    }
}
