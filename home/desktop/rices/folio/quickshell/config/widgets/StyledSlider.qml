import QtQuick
import QtQuick.Layouts
import qs.common

// Precision architectural hairline slider with machined vertical tick thumb
// and tabular mono percentage. Zero bloated circle knobs.
RowLayout {
    id: root

    property string tag: ""
    property string icon: ""
    property string label: ""
    property int labelWidth: 34
    property real value: 0
    property color fillColor: Theme.accent
    property bool muted: false
    property bool interactiveIcon: false
    readonly property bool meter: Theme.iris && icon !== ""

    signal moved(real value)
    signal iconClicked

    spacing: 12
    implicitHeight: 26

    // Left uppercase mono channel label (clickable when interactiveIcon=true, e.g. mute).
    Item {
        Layout.preferredWidth: root.labelWidth
        Layout.preferredHeight: 24

        FolioGlyph {
            id: glyph
            anchors.verticalCenter: parent.verticalCenter
            visible: root.icon !== ""
            symbol: root.icon
            ink: root.muted ? Theme.dim : root.fillColor
        }

        Text {
            id: channel

            anchors.left: parent.left
            anchors.leftMargin: glyph.visible ? glyph.width + 8 : 0
            anchors.verticalCenter: parent.verticalCenter
            text: root.tag || root.label.slice(0, 3).toUpperCase()
            font.family: Theme.fontMono
            font.pixelSize: Theme.fontSm
            font.weight: Font.Medium
            font.capitalization: Font.AllUppercase
            font.letterSpacing: 0.7
            color: root.muted ? Theme.textMuted : tagArea.containsMouse || tagArea.activeFocus ? Theme.accent : Theme.fg
            renderType: Text.NativeRendering
        }

        Rectangle {
            anchors.left: channel.left
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 3
            width: root.interactiveIcon && (tagArea.containsMouse || tagArea.activeFocus) ? channel.width : 0
            height: 1
            color: Theme.accent
            Behavior on width {
                NumberAnimation { duration: 130; easing.type: Easing.OutCubic }
            }
        }

        MouseArea {
            id: tagArea
            anchors.fill: parent
            enabled: root.interactiveIcon
            hoverEnabled: true
            cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
            activeFocusOnTab: enabled
            Accessible.role: Accessible.Button
            Accessible.name: "Toggle mute"
            Accessible.onPressAction: if (enabled) root.iconClicked()
            Keys.onReturnPressed: event => { if (!event.isAutoRepeat) root.iconClicked(); }
            Keys.onSpacePressed: event => { if (!event.isAutoRepeat) root.iconClicked(); }
            onClicked: root.iconClicked()
        }
    }

    Item {
        id: trackArea
        Layout.fillWidth: true
        Layout.preferredHeight: 24

        readonly property real clamped: Math.max(0, Math.min(1, root.value))
        activeFocusOnTab: enabled
        Accessible.role: Accessible.Slider
        Accessible.name: root.label || root.tag
        Accessible.description: Math.round(clamped * 100) + "%"

        function step(delta) {
            root.moved(Math.max(0, Math.min(1, root.value + delta)));
        }

        Keys.onLeftPressed: step(-0.05)
        Keys.onRightPressed: step(0.05)
        Accessible.onIncreaseAction: step(0.05)
        Accessible.onDecreaseAction: step(-0.05)

        Repeater {
            id: meterTicks
            model: root.meter ? Math.max(1, Math.floor(trackArea.width / 5)) : 0
            Rectangle {
                required property int index
                readonly property real pitch: trackArea.width / Math.max(1, meterTicks.count)
                readonly property bool lit: index < Math.round(trackArea.clamped * meterTicks.count)
                x: Math.round(index * pitch)
                width: Math.max(1, Math.round((index + 1) * pitch) - x - 2)
                anchors.verticalCenter: parent.verticalCenter
                height: index % 5 === 0 ? 16 : 10
                color: !lit ? Theme.mix(Theme.surfaceHigh, Theme.dim, 0.24) : root.muted ? Theme.textDim : root.fillColor
            }
        }

        Rectangle {
            visible: !root.meter
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            height: 2
            color: trackArea.activeFocus ? Theme.outline : Theme.mix(Theme.surfaceHighest, Theme.dim, 0.42)
        }

        // Solid active fill bar.
        Rectangle {
            visible: !root.meter
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            width: Math.round(parent.width * trackArea.clamped)
            height: 2
            color: root.muted ? Theme.textDim : root.fillColor
        }

        // Machined vertical tick-mark cursor (2px x 12px).
        Rectangle {
            visible: !root.meter || drag.containsMouse || drag.pressed || trackArea.activeFocus
            x: Math.max(0, Math.min(parent.width - width, Math.round(parent.width * trackArea.clamped - width / 2)))
            anchors.verticalCenter: parent.verticalCenter
            width: drag.pressed || drag.containsMouse ? 3 : 2
            height: root.meter ? 22 : drag.pressed || drag.containsMouse ? 14 : 11
            color: trackArea.activeFocus ? Theme.accent : root.muted ? Theme.textMuted : Theme.textStrong

            Behavior on height {
                NumberAnimation { duration: Theme.durFast }
            }
        }

        MouseArea {
            id: drag
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            function update(mx) {
                root.moved(Math.max(0, Math.min(1, mx / Math.max(1, width))));
            }
            onPressed: mouse => update(mouse.x)
            onPositionChanged: mouse => {
                if (pressed)
                    update(mouse.x);
            }
            onWheel: wheel => {
                if (wheel.angleDelta.y !== 0)
                    trackArea.step(wheel.angleDelta.y > 0 ? 0.05 : -0.05);
            }
        }
    }

    Text {
        Layout.preferredWidth: 36
        horizontalAlignment: Text.AlignRight
        text: root.muted ? "MUTE" : Math.round(root.value * 100) + "%"
        font.family: Theme.fontMono
        font.pixelSize: Theme.fontSm
        font.features: ({ "tnum": 1 })
        color: root.muted ? Theme.textDim : Theme.textStrong
        renderType: Text.NativeRendering
    }
}
