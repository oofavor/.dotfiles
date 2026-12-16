import QtQuick
import qs.common

// Hover / press feedback overlay + click handling. Drop inside any rounded item.
// Also the control's keyboard and screen-reader face: it joins the Tab order,
// Enter / Space activate it, it draws a focus ring and it carries the name.
MouseArea {
    id: root

    property color tint: Theme.text
    property real radius: parent ? parent.radius ?? 0 : 0
    property bool disabled: false
    // Accessible name; for icon-only controls this is the only name they have.
    property string label: ""

    // Fires for pointer clicks and for Enter / Space, with a mouse-like object
    // (`button`, `modifiers`) either way. Prefer this over `clicked`.
    signal activated(var mouse)

    anchors.fill: parent
    hoverEnabled: true
    cursorShape: disabled ? Qt.ArrowCursor : Qt.PointingHandCursor
    acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
    activeFocusOnTab: !disabled && visible

    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.focusable: true
    Accessible.onPressAction: if (!disabled) activated({ "button": Qt.LeftButton, "modifiers": Qt.NoModifier })

    onClicked: mouse => {
        if (!disabled)
            activated(mouse);
    }

    Keys.onPressed: event => {
        if (disabled || event.isAutoRepeat)
            return;
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            activated({ "button": Qt.LeftButton, "modifiers": event.modifiers });
            event.accepted = true;
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: root.radius
        color: root.tint
        opacity: root.disabled ? 0 : root.pressed ? 0.14 : root.containsMouse ? 0.07 : 0

        Behavior on opacity {
            NumberAnimation { duration: Theme.durFast }
        }
    }

    // Keyboard focus ring, drawn just outside the control so it reads on
    // accent-filled tiles as well as neutral ones. Mouse clicks never focus a
    // MouseArea, so only Tab shows it.
    Rectangle {
        anchors.fill: parent
        anchors.margins: -3
        radius: root.radius + 3
        color: "transparent"
        border.width: 2
        border.color: Theme.accent
        visible: root.activeFocus
    }
}
