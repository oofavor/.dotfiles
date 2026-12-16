import QtQuick
import QtQuick.Layouts
import qs.common

// Hairline-grid matrix cell for Control Center toggles.
// Zero rounded cards, zero icon bubbles, zero inactive micro-dots.
// Active state speaks through crisp accent ink, subtle flat wash, and clear ON/OFF mono signal.
Rectangle {
    id: root

    property string icon: ""
    property string label: ""
    property string sublabel: ""
    property bool active: false
    property bool hasDetails: false

    signal toggled
    signal detailsRequested

    implicitHeight: 54
    radius: 0
    color: active ? Theme.accentSoft : Theme.panelBg

    Behavior on color {
        ColorAnimation { duration: Theme.durFast }
    }

    StateLayer {
        radius: 0
        tint: root.active ? Theme.accent : Theme.text
        label: root.label
        Accessible.role: Accessible.CheckBox
        Accessible.checkable: true
        Accessible.checked: root.active
        onActivated: root.toggled()
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 14
        anchors.rightMargin: root.hasDetails ? 6 : 14
        spacing: 8

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                StyledText {
                    Layout.fillWidth: true
                    text: root.label
                    font.pixelSize: Theme.fontMd
                    font.weight: root.active ? Font.DemiBold : Font.Normal
                    color: root.active ? Theme.textStrong : Theme.text
                }

                // Crisp editorial ON/OFF indicator when no details chevron is present.
                Text {
                    visible: !root.hasDetails
                    text: root.active ? "ON" : "OFF"
                    font.family: Theme.fontMono
                    font.pixelSize: Theme.fontXs
                    font.weight: root.active ? Font.DemiBold : Font.Normal
                    font.letterSpacing: 0.6
                    color: root.active ? Theme.accent : Theme.textMuted
                    renderType: Text.NativeRendering
                }
            }

            StyledText {
                Layout.fillWidth: true
                visible: text !== ""
                text: root.sublabel
                font.family: Theme.fontMono
                font.pixelSize: Theme.fontXs
                font.weight: Font.Normal
                color: root.active ? Theme.text : Theme.textMuted
            }
        }

        // Clean typographic arrow to drill into Wi-Fi / Bluetooth sheet.
        Item {
            visible: root.hasDetails
            Layout.preferredWidth: 26
            Layout.preferredHeight: 34

            Text {
                anchors.centerIn: parent
                text: "→"
                font.family: Theme.fontMono
                font.pixelSize: Theme.fontLg
                color: detailsArea.containsMouse ? Theme.textStrong : root.active ? Theme.accent : Theme.textMuted
                renderType: Text.NativeRendering
            }

            MouseArea {
                id: detailsArea
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: root.detailsRequested()
            }
        }
    }
}
