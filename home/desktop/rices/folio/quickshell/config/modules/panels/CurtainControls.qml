import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import qs.common
import qs.services
import qs.widgets

GridLayout {
    id: root
    readonly property alias wifiAnchor: wifi
    readonly property alias bluetoothAnchor: bluetooth
    readonly property alias refreshAnchor: refresh
    readonly property alias audioAnchor: output
    columns: width < 600 ? 1 : 2
    columnSpacing: 36
    rowSpacing: 18

    function focusControl(key) {
        const target = key === Qt.Key_Up ? (Brightness.available ? brightness : night)
            : key === Qt.Key_Down ? (PowerMode.available ? profiles.itemAt(Math.max(0, PowerMode.modes.findIndex(m => m.id === PowerMode.current))) : refresh)
            : key === Qt.Key_Left ? wifi : bluetooth;
        if (target?.visible && target.enabled) target.forceActiveFocus(Qt.TabFocusReason);
    }

    component Group: ColumnLayout {
        Layout.fillWidth: true
        Layout.preferredWidth: (root.width - (root.columns - 1) * root.columnSpacing) / root.columns
        Layout.alignment: Qt.AlignTop
        spacing: 6
    }

    component Heading: RowLayout {
        required property string title
        required property string symbol
        property string hint: ""
        Layout.fillWidth: true
        spacing: 9
        FolioGlyph { symbol: parent.symbol; ink: Theme.fg }
        Small { text: parent.title; font.pixelSize: 13; color: Theme.fg }
        Small { text: parent.hint; color: Theme.dim; visible: text !== "" }
        Item { Layout.fillWidth: true }
    }

    component Meter: RowLayout {
        required property string title
        required property string symbol
        required property string reading
        Layout.fillWidth: true
        Layout.preferredHeight: 50
        FolioGlyph { symbol: parent.symbol; ink: Theme.fg; Layout.rightMargin: 5 }
        StyledText { text: parent.title; font.pixelSize: 26; color: Theme.textStrong }
        Item { Layout.fillWidth: true }
        StyledText {
            text: parent.reading
            font.pixelSize: 46
            font.features: ({ "tnum": 1 })
            color: Theme.textStrong
        }
        StyledText { text: "%"; font.pixelSize: 24; color: Theme.accent }
    }

    component Rule: Rectangle {
        Layout.columnSpan: root.columns
        Layout.fillWidth: true
        implicitHeight: 1
        color: Theme.hairline
    }

    component Picker: Controls.AbstractButton {
        id: picker
        required property string destination
        required property string label
        property string status: ""
        property bool connected: false
        property bool compact: false
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.preferredWidth: 1
        implicitHeight: compact ? 30 : 36
        hoverEnabled: true
        Accessible.name: destination + ": " + label + " " + status
        Keys.onReturnPressed: click()
        Keys.onEnterPressed: click()
        onClicked: Panels.open(Panels.current === destination ? "dashboard" : destination, Panels.output)
        background: Rectangle {
            color: "transparent"
            border.color: picker.visualFocus ? Theme.accent : "transparent"
        }
        contentItem: RowLayout {
            spacing: 10
            Rectangle {
                visible: !picker.compact
                implicitWidth: 8
                implicitHeight: 8
                radius: 4
                color: picker.connected ? Theme.accent : "transparent"
                border.color: picker.connected ? Theme.accent : Theme.dim
            }
            StyledText {
                id: titleText
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                textFormat: Text.PlainText
                text: picker.label
                font.family: Theme.fontSerif
                font.pixelSize: picker.compact ? 19 : 26
                color: picker.hovered || Panels.current === picker.destination ? Theme.accent : picker.compact || picker.connected ? Theme.fg : Theme.dim
            }
            Small { text: picker.status; visible: text !== ""; lit: false }
            Small { visible: picker.enabled; text: Panels.current === picker.destination ? "↑" : "↓"; color: Theme.accent }
        }
        Controls.ToolTip.visible: hovered && titleText.truncated && Panels.current !== destination
        Controls.ToolTip.text: label
    }

    component Action: Controls.AbstractButton {
        id: action
        property bool selected: false
        property string tooltip: ""
        property bool solid: false
        implicitHeight: 32
        implicitWidth: label.implicitWidth + 18
        hoverEnabled: true
        Accessible.name: text
        Accessible.checked: selected
        Keys.onReturnPressed: click()
        Keys.onEnterPressed: click()
        background: Rectangle {
            color: action.selected ? (action.solid ? Theme.accent : Theme.accentMedium)
                : action.hovered ? Theme.hairline : Theme.accentSoft
            border.color: action.visualFocus ? Theme.textStrong : "transparent"
        }
        contentItem: Small {
            id: label
            text: action.text
            horizontalAlignment: Text.AlignHCenter
            color: action.selected ? (action.solid ? Theme.bg : Theme.accent) : Theme.fg
        }
        Controls.ToolTip.visible: hovered && tooltip !== ""
        Controls.ToolTip.text: tooltip
    }

    component SwitchLink: Action {
        Accessible.role: Accessible.CheckBox
        Accessible.checkable: true
    }

    Group {
        Meter {
            title: "Volume"
            symbol: Audio.muted ? "muted" : "volume"
            reading: Audio.ready ? Math.round(Audio.volume * 100).toString() : "–"
        }
        CurtainSlider {
            Layout.fillWidth: true
            enabled: Audio.ready
            label: "Volume"
            trackHeight: 6
            ink: Audio.muted ? Theme.dim : Theme.accent
            value: Audio.volume
            onMoved: Audio.setVolume(value)
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Picker {
                id: output
                compact: true
                destination: "audio"
                label: Audio.ready ? Audio.deviceName.replace(/ HD Audio Controller /i, " · ") : "No audio output"
                status: "A"
            }
            SwitchLink {
                enabled: Audio.ready
                selected: Audio.muted
                text: selected ? "Muted" : "Mute"
                onClicked: Audio.toggleMute()
            }
            SwitchLink {
                visible: Audio.source?.ready ?? false
                selected: Audio.micMuted
                text: selected ? "Mic off" : "Mic on"
                onClicked: Audio.toggleMicMute()
            }
        }
    }

    Group {
        Meter {
            title: "Brightness"
            symbol: "brightness"
            reading: Brightness.available ? Math.round(Brightness.value * 100).toString() : "–"
        }
        CurtainSlider {
            id: brightness
            Layout.fillWidth: true
            enabled: Brightness.available
            label: "Brightness"
            trackHeight: 6
            from: 0.01
            value: Brightness.value
            onMoved: Brightness.set(value)
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Picker {
                id: refresh
                compact: true
                destination: "refresh"
                enabled: Display.available
                label: Display.activeRate ? Display.hz(Display.activeRate) + " Hz" : "Display"
                status: Display.choice ? "Manual · R" : "Auto · R"
            }
            SwitchLink {
                id: night
                selected: Toggles.nightLight
                text: "Night light " + (selected ? "on" : "off")
                tooltip: "N · Toggle night light"
                onClicked: Toggles.nightLight = !Toggles.nightLight
            }
        }
    }

    Rule {}
    Group {
        Heading { title: Network.wiredConnected ? "Network" : "Wi-Fi"; symbol: Network.wiredConnected ? "wired" : "wifi"; hint: "W" }
        Picker {
            id: wifi
            destination: "wifi"
            connected: !!Network.active || Network.wiredConnected
            label: Network.label
            status: Network.active && !Network.wiredConnected ? Math.round(Network.strength * 100) + "% signal" : "Networks"
        }
    }

    Group {
        Heading { title: "Bluetooth"; symbol: "bluetooth"; hint: "B" }
        Picker {
            id: bluetooth
            enabled: BluetoothService.available
            destination: "bluetooth"
            connected: BluetoothService.connected.length > 0
            label: BluetoothService.label
            status: !enabled ? "" : BluetoothService.connected.length ? "Connected" : "Devices"
        }
    }

    Rule {}
    Group {
        Heading { title: "Power"; symbol: "power_sheet"; hint: "P" }
        RowLayout {
            Layout.fillWidth: true
            Layout.minimumHeight: 36
            spacing: 4
            Repeater {
                id: profiles
                model: PowerMode.available ? PowerMode.modes : []
                Action {
                    Layout.fillWidth: true
                    Accessible.role: Accessible.RadioButton
                    Accessible.checkable: true
                    solid: true
                    required property var modelData
                    required property int index
                    selected: modelData.id === PowerMode.current
                    activeFocusOnTab: selected
                    text: modelData.name
                    tooltip: modelData.detail || ""
                    onClicked: PowerMode.set(modelData.id)
                    Keys.onLeftPressed: selectStep(-1)
                    Keys.onRightPressed: selectStep(1)
                    function selectStep(delta) {
                        const next = profiles.itemAt((index + delta + profiles.count) % profiles.count);
                        next.forceActiveFocus(Qt.TabFocusReason);
                        PowerMode.set(next.modelData.id);
                    }
                }
            }
            Small { visible: !PowerMode.available; text: "Profiles unavailable"; lit: false }
        }
    }

    Group {
        Heading { title: "System"; symbol: "awake" }
        RowLayout {
            Layout.fillWidth: true
            Layout.minimumHeight: 36
            spacing: 4
            Action {
                Layout.fillWidth: true
                selected: Network.vpnActive
                text: (selected ? "VPN on" : "VPN off") + " ↗"
                tooltip: Network.vpnName || "Open Throne"
                Accessible.name: "Open Throne, " + text
                onClicked: Panels.open("vpn", Panels.output)
            }
            SwitchLink {
                Layout.fillWidth: true
                selected: Toggles.caffeine
                text: selected ? "Awake on" : "Awake off"
                onClicked: Toggles.caffeine = !Toggles.caffeine
            }
            SwitchLink {
                Layout.fillWidth: true
                selected: Notifs.dnd
                text: selected ? "DND on" : "DND off"
                onClicked: Notifs.toggleDnd()
            }
        }
    }
}
