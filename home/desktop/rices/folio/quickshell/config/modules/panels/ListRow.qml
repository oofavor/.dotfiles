import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import qs.common
import qs.widgets

Controls.AbstractButton {
    id: root
    required property int index
    required property string title
    required property string subtitle
    property real strength: -1
    property bool highlighted: false
    implicitHeight: 44
    hoverEnabled: true
    horizontalPadding: 6
    Accessible.name: title + ", " + subtitle
    onActiveFocusChanged: if (activeFocus && ListView.view) ListView.view.currentIndex = index
    Keys.onReturnPressed: click()
    Keys.onEnterPressed: click()
    background: Rectangle {
        color: root.hovered || root.visualFocus ? Theme.surfaceHigh : "transparent"
        border.color: root.visualFocus ? Theme.accent : "transparent"
        Rectangle { width: parent.width; height: 1; anchors.bottom: parent.bottom; color: Theme.hairline }
    }
    contentItem: RowLayout {
        spacing: 12
        Row {
            visible: root.strength >= 0
            spacing: 2
            Repeater {
                model: 4
                Rectangle {
                    required property int index
                    width: 3
                    height: 4 + index * 3
                    y: 13 - height
                    color: index < Math.ceil(root.strength * 4) ? (root.highlighted ? Theme.accent : Theme.dim) : Theme.outline
                }
            }
        }
        StyledText {
            Layout.fillWidth: true
            text: root.title
            textFormat: Text.PlainText
            font.pixelSize: 19
            font.italic: root.highlighted
            color: root.highlighted ? Theme.accent : Theme.fg
            Tooltip { text: parent.truncated ? parent.text : "" }
        }
        Small {
            text: root.subtitle
            color: root.hovered || root.visualFocus ? Theme.secondary : root.highlighted ? Theme.accent : Theme.dim
        }
    }
}
