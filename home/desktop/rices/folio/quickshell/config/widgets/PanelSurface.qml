import QtQuick
import QtQuick.Effects
import qs.common

// Shared sheet surface for the launcher, dashboard and OSD.
Item {
    id: root

    default property alias content: body.data
    property alias radius: bg.radius
    property alias color: bg.color
    property alias borderColor: bg.border.color

    RectangularShadow {
        anchors.fill: bg
        radius: bg.radius
        blur: 14
        spread: 0
        offset.y: 4
        color: Theme.shadow
    }

    Rectangle {
        id: bg
        anchors.fill: parent
        radius: Theme.radiusLg
        color: Theme.panelBg
        border.width: 1
        border.color: Theme.outline
    }

    MouseArea {
        anchors.fill: bg
        acceptedButtons: Qt.AllButtons
    }

    Item {
        id: body
        anchors.fill: parent
    }
}
