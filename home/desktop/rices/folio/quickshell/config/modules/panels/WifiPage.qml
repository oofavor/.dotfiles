import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import qs.common
import qs.services
import qs.widgets

ColumnLayout {
    id: root

    signal back

    property var pending: null

    property bool showBack: false
    spacing: 10

    Component.onCompleted: Network.setScanning(true)
    Component.onDestruction: Network.setScanning(false)

    onPendingChanged: {
        psk.clear();
        if (pending)
            psk.forceActiveFocus();
        else if (list.visible)
            list.currentItem?.forceActiveFocus(Qt.TabFocusReason);
    }

    Connections {
        target: Network

        function onWifiEnabledChanged() {
            if (!Network.wifiEnabled)
                root.pending = null;
        }
    }

    PageHeader {
        showBack: root.showBack
        onBack: root.back()
        title: "Wi-Fi"
        checked: Network.wifiEnabled
        available: !!Network.wifiDevice
        onToggled: Network.setWifiEnabled(!Network.wifiEnabled)
        onSettings: {
            Panels.close();
            Quickshell.execDetached(["nm-connection-editor"]);
        }
    }


    ListView {
        id: list
        Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, root.pending ? 88 : 176)
        visible: Network.wifiEnabled
        clip: true
        spacing: 0
        model: Network.networks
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
            id: row

            required property var modelData
            width: list.width - (scroll.visible ? 10 : 0)
            strength: modelData.signalStrength
            title: modelData.name
            subtitle: modelData.stateChanging ? "Connecting…" : modelData.connected ? "Connected" : modelData.known ? "Saved" : Network.isSecure(modelData) ? "Secured" : "Open"
            highlighted: modelData.connected || root.pending === modelData

            onClicked: {
                if (modelData.stateChanging)
                    return;
                if (modelData.connected) {
                    root.pending = null;
                    modelData.disconnect();
                } else if (modelData.known || !Network.isSecure(modelData)) {
                    root.pending = null;
                    modelData.connect();
                } else {
                    root.pending = root.pending === modelData ? null : modelData;
                }
            }
        }
    }

    StyledText {
        Layout.fillWidth: true
        Layout.topMargin: 13
        Layout.bottomMargin: 13
        visible: !Network.wifiEnabled || Network.networks.length === 0
        horizontalAlignment: Text.AlignHCenter
        text: !Network.wifiDevice ? "No Wi-Fi adapter"
            : Network.wifiEnabled ? "Scanning for networks…" : "Wi-Fi is turned off"
        font.pixelSize: 19
        font.italic: true
        color: Theme.textMuted
    }

    // Keep credentials outside the list delegates, which can be replaced as the scan updates.
    ColumnLayout {
        visible: root.pending !== null
        Layout.fillWidth: true
        spacing: 5

        StyledText {
            Layout.fillWidth: true
            text: root.pending?.name ?? ""
            font.weight: Font.DemiBold
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 6

            TextField {
                id: psk
                Keys.onEscapePressed: root.pending = null
                Layout.fillWidth: true
                placeholderText: "Password"
                Accessible.name: placeholderText
                echoMode: TextInput.Password
                color: Theme.text
                placeholderTextColor: Theme.dim
                font.family: Theme.fontSans
                font.pixelSize: 18
                leftPadding: 12

                background: Rectangle {
                    implicitHeight: 34
                    color: Theme.surfaceHighest
                    border.width: 1
                    border.color: psk.activeFocus ? Theme.accent : Theme.outline
                }

                onAccepted: {
                    if (text && root.pending) {
                        root.pending.connectWithPsk(text);
                        root.pending = null;
                    }
                }
            }

            Small {
                enabled: psk.length > 0
                link: enabled
                text: "Connect"
                color: enabled ? Theme.accent : Theme.dim
                onPressed: psk.accepted()
            }
            Small {
                link: true
                lit: false
                text: "Cancel"
                onPressed: root.pending = null
            }
        }
    }
}
