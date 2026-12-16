import QtQuick
import qs.common

// Tracked uppercase Departure Mono word / link primitive (Folio editorial grammar).
// Interactive links reveal a razor 1px animated underline on hover or active state.
Text {
    id: word

    property bool link: false
    property alias acceptedButtons: mouse.acceptedButtons
    property bool lit: true
    property bool active: false
    property string tooltip: ""
    property color activeColor: Theme.fg
    readonly property bool hovered: mouse.containsMouse

    signal pressed(var event)
    signal wheeled(var event)

    color: active ? activeColor : lit ? Theme.mix(Theme.bg, Theme.fg, 0.92) : Theme.dim
    textFormat: Text.PlainText
    elide: Text.ElideRight
    verticalAlignment: Text.AlignVCenter
    renderType: Text.NativeRendering

    font {
        family: Theme.fontMono
        pixelSize: Theme.fontSm
        capitalization: Font.AllUppercase
        weight: Font.Normal
        letterSpacing: 0.2
        features: ({ "tnum": 1 })
    }

    activeFocusOnTab: link
    Accessible.role: link ? Accessible.Button : Accessible.StaticText
    Accessible.name: text
    Accessible.focusable: link
    Accessible.onPressAction: if (link) pressed({ button: Qt.LeftButton, modifiers: Qt.NoModifier })

    Keys.onPressed: event => {
        if (link && !event.isAutoRepeat && [Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space].includes(event.key)) {
            pressed({ button: Qt.LeftButton, modifiers: event.modifiers });
            event.accepted = true;
        }
    }

    Behavior on color {
        ColorAnimation { duration: Theme.durFast }
    }

    Rectangle {
        id: underline
        readonly property real labelWidth: Math.min(word.width, word.contentWidth)
        x: word.effectiveHorizontalAlignment === Text.AlignRight ? word.width - labelWidth
            : word.effectiveHorizontalAlignment === Text.AlignHCenter ? (word.width - labelWidth) / 2 : 0
        y: Math.round((word.height + word.contentHeight) / 2) + 2
        width: labelWidth
        height: 1
        color: word.active ? word.activeColor : word.color

        transform: Scale {
            xScale: word.link && (word.hovered || word.activeFocus || word.active) ? 1 : 0
            Behavior on xScale {
                NumberAnimation {
                    duration: Theme.reduceMotion || !word.hovered ? 0 : Theme.durFast
                    easing.type: Easing.OutCubic
                }
            }
        }
    }

    MouseArea {
        id: mouse
        x: underline.x - 4
        width: underline.labelWidth + 8
        height: Math.max(24, word.height)
        anchors.verticalCenter: parent.verticalCenter
        enabled: word.link
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton
        cursorShape: word.link ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: event => word.pressed(event)
        onWheel: event => {
            if (event.angleDelta.y !== 0)
                word.wheeled(event);
        }
    }

    Tooltip {
        z: -1
        hoverSource: word.link ? mouse : null
        text: word.tooltip
    }
}
