import QtQuick
import QtQuick.Layouts
import qs.common
import qs.widgets

ColumnLayout {
    id: root
    required property string title
    required property bool checked
    property bool showBack: false
    property bool available: true
    signal back
    signal toggled
    signal settings

    spacing: 10
    Layout.alignment: Qt.AlignTop
    Layout.fillWidth: true

    Small {
        visible: root.showBack
        link: true
        text: "← Back"
        onPressed: root.back()
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 10
        FolioGlyph { symbol: root.title === "Wi-Fi" ? "wifi" : "bluetooth"; ink: Theme.accent }
        StyledText { text: root.title; font.weight: Font.Medium; font.pixelSize: 22; font.italic: true }
        Item { Layout.fillWidth: true }
        Small {
            link: true
            lit: false
            text: "Settings ↗"
            Accessible.name: root.title + " settings"
            onPressed: root.settings()
        }
        Small {
            visible: root.available
            link: true
            text: root.checked ? "On" : "Off"
            color: root.checked ? Theme.secondary : Theme.dim
            Accessible.name: root.title + " " + text
            onPressed: root.toggled()
        }
    }
}
