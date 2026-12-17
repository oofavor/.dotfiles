import QtQuick
import Quickshell
import qs.common

// Measure at the final text width before the compositor places the popup.
Item {
    id: root

    property string text: ""
    property int delay: 350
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
        id: popup
        readonly property int padX: 10
        readonly property int padY: 7
        readonly property int maxTextWidth: Math.max(1, Math.min(300, (root.Screen.width || 360) - 2 * padX - 24))

        visible: root.hovered && !wait.running && root.text !== ""
        anchor.item: root
        anchor.edges: Edges.Bottom
        anchor.gravity: Edges.Bottom
        anchor.adjustment: PopupAdjustment.SlideX | PopupAdjustment.FlipY | PopupAdjustment.SlideY
        anchor.margins.top: 12
        implicitWidth: label.width + 2 * padX
        implicitHeight: Math.ceil(label.contentHeight) + 2 * padY
        color: "transparent"
        mask: Region {}

        Rectangle {
            anchors.fill: parent
            radius: Theme.radiusSm
            color: Theme.panelBg
            border.color: Theme.hairline

            Text {
                id: label
                x: popup.padX
                y: popup.padY
                width: Math.min(Math.ceil(implicitWidth), popup.maxTextWidth)
                text: root.text
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.textStrong
                font.family: Theme.fontSans
                font.pixelSize: 13
                font.weight: Font.Normal
                renderType: Text.NativeRendering
            }
        }
    }
}
