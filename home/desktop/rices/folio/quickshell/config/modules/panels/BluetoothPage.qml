import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Bluetooth
import qs.common
import qs.services
import qs.widgets

ColumnLayout {
    id: root

    signal back

    property bool showBack: false
    spacing: 10

    Component.onCompleted: BluetoothService.setDiscovering(true)
    Component.onDestruction: BluetoothService.setDiscovering(false)

    Connections {
        target: BluetoothService

        function onEnabledChanged() {
            if (BluetoothService.enabled)
                BluetoothService.setDiscovering(true);
        }
    }

    PageHeader {
        showBack: root.showBack
        onBack: root.back()
        title: "Bluetooth"
        checked: BluetoothService.enabled
        available: BluetoothService.available
        onToggled: BluetoothService.setEnabled(!BluetoothService.enabled)
        onSettings: {
            Panels.close();
            Quickshell.execDetached(["blueman-manager"]);
        }
    }


    ListView {
        id: list
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(contentHeight, 176)
        visible: BluetoothService.enabled
        clip: true
        spacing: 0
        model: BluetoothService.devices
        boundsBehavior: Flickable.StopAtBounds

        ScrollBar.vertical: ScrollBar {
            id: scroll

            width: 4
            padding: 0
            policy: list.contentHeight > list.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            contentItem: Rectangle {
                implicitWidth: 4
                color: Theme.mix(Theme.surfaceHighest, Theme.dim, 0.6)
            }
        }

        delegate: ListRow {
            required property var modelData

            width: list.width - (scroll.visible ? 10 : 0)
            title: modelData.name || modelData.deviceName
            subtitle: {
                const d = modelData;
                if (d.pairing)
                    return "Pairing…";
                if (d.state === BluetoothDeviceState.Connecting)
                    return "Connecting…";
                if (d.connected)
                    return d.batteryAvailable ? "Connected · " + Math.round(d.battery * 100) + "%" : "Connected";
                return d.paired ? "Paired" : "Pair";
            }
            highlighted: modelData.connected

            onClicked: {
                const d = modelData;
                if (d.pairing || d.state === BluetoothDeviceState.Connecting)
                    return;
                if (d.connected)
                    d.disconnect();
                else if (d.paired)
                    d.connect();
                else {
                    d.trusted = true;
                    d.pair();
                }
            }
        }
    }

    StyledText {
        Layout.fillWidth: true
        Layout.topMargin: 13
        Layout.bottomMargin: 13
        visible: !BluetoothService.enabled || BluetoothService.devices.length === 0
        horizontalAlignment: Text.AlignHCenter
        text: !BluetoothService.available ? "No Bluetooth adapter"
            : BluetoothService.starting ? "Turning on Bluetooth…"
            : BluetoothService.powerError || (BluetoothService.enabled ? "Looking for devices…" : "Bluetooth is turned off")
        wrapMode: Text.WordWrap
        font.pixelSize: 19
        font.italic: true
        color: Theme.textMuted
    }
}
