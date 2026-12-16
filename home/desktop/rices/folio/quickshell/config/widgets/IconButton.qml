import QtQuick
import qs.common

// Minimalist sharp-edged icon trigger. Zero rounded pill bloat.
Item {
    id: root

    property alias icon: glyph.icon
    property alias iconColor: glyph.color
    property alias fill: glyph.fill
    property alias label: state.label
    property int size: 26
    property bool framed: false
    readonly property alias hovered: state.containsMouse

    signal clicked(var mouse)

    implicitWidth: size
    implicitHeight: size

    Rectangle {
        anchors.fill: parent
        color: state.containsMouse ? Theme.surfaceHigh : root.framed ? Theme.surface : "transparent"
        border.width: root.framed ? 1 : 0
        border.color: state.containsMouse ? Theme.outline : Theme.hairline

        Behavior on color {
            ColorAnimation { duration: Theme.durFast }
        }
    }

    Icon {
        id: glyph
        anchors.centerIn: parent
        size: Math.round(root.size * 0.60)
    }

    StateLayer {
        id: state
        radius: 0
        tint: glyph.color
        onActivated: mouse => root.clicked(mouse)
    }
}
