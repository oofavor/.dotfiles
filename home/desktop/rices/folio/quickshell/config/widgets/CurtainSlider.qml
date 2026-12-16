import QtQuick
import QtQuick.Controls as Controls
import qs.common

Controls.Slider {
    id: slider
    required property string label
    property color ink: Theme.accent
    property bool graduated: false
    property int trackHeight: 2
    Accessible.name: label
    implicitHeight: graduated ? 38 : 28
    padding: 0
    wheelEnabled: true
    stepSize: 0.01
    snapMode: Controls.Slider.SnapOnRelease
    background: Item {
        Rectangle {
            width: parent.width
            y: Math.round(parent.height / 2) - 1
            height: slider.trackHeight
            color: Theme.outline
            Rectangle { width: parent.width * slider.visualPosition; height: parent.height; color: slider.ink }
        }
        Repeater {
            model: slider.graduated ? 21 : 0
            Rectangle {
                required property int index
                x: Math.round(index * (parent.width - 1) / 20)
                y: parent.height - 8
                width: 1
                height: index % 5 === 0 ? 8 : 4
                color: Theme.textDim
            }
        }
    }
    handle: Rectangle {
        visible: slider.enabled
        x: Math.round(slider.visualPosition * (slider.width - width))
        y: Math.round((slider.height - height) / 2)
        width: slider.graduated ? 4 : 2
        height: slider.graduated ? 22 : 12
        color: slider.visualFocus ? Theme.accent : Theme.fg
    }
    Rectangle {
        anchors.fill: parent
        anchors.margins: -3
        color: "transparent"
        visible: slider.visualFocus
        border.color: Theme.accent
    }
}
