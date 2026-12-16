import QtQuick
import qs.common

// Pure borderless segment inside the minimalist top rail.
// Quiet at rest; indicates hover or open panel solely with a razor 1px underline.
Item {
    id: root

    default property alias content: row.data
    property alias spacing: row.spacing
    property int padding: 0
    property bool interactive: false
    property bool highlighted: false
    property alias tooltip: tip.text

    signal clicked(var mouse)
    signal scrolled(var wheel)

    readonly property real naturalWidth: row.implicitWidth + padding * 2

    implicitHeight: Theme.barHeight
    implicitWidth: naturalWidth

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 10
    }

    // Precision 1px underline under the text when hovered or open.
    Rectangle {
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 4
        anchors.horizontalCenter: parent.horizontalCenter
        width: (root.highlighted || (root.interactive && area.containsMouse)) ? row.implicitWidth : 0
        height: 1
        color: root.highlighted ? Theme.accent : Theme.textStrong

        Behavior on width {
            NumberAnimation {
                duration: Theme.reduceMotion ? 0 : 150
                easing.type: Easing.OutCubic
            }
        }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        anchors.leftMargin: -4
        anchors.rightMargin: -4
        enabled: root.interactive
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        cursorShape: root.interactive ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: mouse => root.clicked(mouse)
        onWheel: wheel => root.scrolled(wheel)
    }

    Tooltip {
        id: tip
    }
}
