import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import Quickshell
import qs.common
import qs.services
import qs.widgets

ColumnLayout {
    spacing: 12

    RowLayout {
        Small { Layout.fillWidth: true; text: "Output"; lit: false }
        Small {
            link: true
            text: "Mixer ↗"
            onPressed: { Panels.close(); Quickshell.execDetached(["pwvucontrol"]); }
        }
    }
    ListView {
        id: list
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(contentHeight, 176)
        clip: true
        model: Audio.outputs
        boundsBehavior: Flickable.StopAtBounds
        Controls.ScrollBar.vertical: Controls.ScrollBar { width: 4 }
        delegate: ListRow {
            required property var modelData
            width: list.width - 6
            title: modelData.description || modelData.nickname || modelData.name
            highlighted: modelData === Audio.sink
            subtitle: highlighted ? "Active" : ""
            onClicked: Audio.selectOutput(modelData)
        }
    }
    Small { visible: !list.count; text: "No audio output"; lit: false }
    RowLayout {
        visible: Audio.source?.ready ?? false
        Small { Layout.fillWidth: true; text: "Microphone"; lit: false }
        Small {
            link: true
            text: Audio.micMuted ? "Muted" : "On"
            color: Audio.micMuted ? Theme.dim : Theme.accent
            Accessible.name: "Microphone"
            Accessible.role: Accessible.CheckBox
            Accessible.checkable: true
            Accessible.checked: !Audio.micMuted
            onPressed: Audio.toggleMicMute()
        }
    }
}
