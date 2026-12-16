import QtQuick
import Quickshell
import qs.common

// Sharp matte editorial tooltip anchored cleanly to its parent.
Item {
    id: root

    property string text: ""
    property int delay: 450
    property MouseArea hoverSource: null
    readonly property bool hovered: hoverSource ? hoverSource.containsMouse : hover.hovered

    anchors.fill: parent

    HoverHandler {
        id: hover
        enabled: !root.hoverSource && root.text !== ""
    }

    Timer {
        id: wait
        interval: root.delay
        running: root.hovered && root.text !== ""
    }

    PopupWindow {
        visible: root.hovered && !wait.running && root.text !== ""
        anchor.item: root
        anchor.edges: Edges.Bottom
        anchor.gravity: Edges.Bottom
        anchor.margins.top: 6
        implicitWidth: Math.min(label.implicitWidth + 18, 320)
        implicitHeight: label.implicitHeight + 12
        color: "transparent"
        mask: Region {}

        Rectangle {
            anchors.fill: parent
            color: Theme.panelBg
            border.width: 1
            border.color: Theme.outline

            Text {
                id: label
                anchors.centerIn: parent
                width: parent.width - 18
                text: root.text
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.textStrong
                font.family: Theme.fontMono
                font.pixelSize: Theme.fontSm
                font.capitalization: Font.AllUppercase
                font.letterSpacing: 0.5
                renderType: Text.NativeRendering
            }
        }
    }
}
