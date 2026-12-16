import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import qs.common
import qs.services
import qs.widgets

// Minimalist matte instrument sheet (0px sharp, 1px structural rules).
// Zero nested cards, zero icon bubbles, unified radio grammar, clear CAP vs DRAW telemetry.
Popout {
    id: root

    readonly property string page: Panels.controlPage

    width: 444
    height: body.implicitHeight
    slideDistance: 6

    FileView {
        id: uptime
        path: "/proc/uptime"
        printErrors: false
    }

    onOpenChanged: if (open)
        uptime.reload()

    ColumnLayout {
        id: body
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 0

        // ── Header Strip: Identity · Active Theme · Session Actions ──
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            Layout.preferredHeight: 44
            Layout.minimumHeight: 44
            Layout.maximumHeight: 44
            spacing: 10

            Row {
                spacing: 8

                Small {
                    anchors.verticalCenter: parent.verticalCenter
                    lit: true
                    font.weight: Font.DemiBold
                    text: Quickshell.env("USER") || "USER"
                }

                Small {
                    anchors.verticalCenter: parent.verticalCenter
                    lit: false
                    text: {
                        const s = parseFloat(uptime.text().split(" ")[0]) || 0;
                        const d = Math.floor(s / 86400), h = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60);
                        return "UP " + (d > 0 ? d + "D " : "") + (h > 0 ? h + "H " : "") + m + "M";
                    }
                }
            }

            Item {
                Layout.fillWidth: true
            }

            // Clickable active theme link with sharp 6x6 accent swatch (zero truncation).
            Row {
                spacing: 6

                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 6
                    height: 6
                    color: Theme.accent
                }

                Small {
                    anchors.verticalCenter: parent.verticalCenter
                    link: true
                    lit: false
                    text: Theme.currentThemeName
                    onPressed: {
                        Panels.launcherPrefix = "@theme ";
                        Panels.open("launcher", Panels.output);
                    }
                }
            }

            Small {
                link: true
                lit: false
                text: "LOCK"
                onPressed: {
                    Panels.close();
                    Quickshell.execDetached(Generated.lockCommand);
                }
            }

            Small {
                link: true
                lit: false
                color: hovered ? Theme.red : Theme.textMuted
                text: "EXIT"
                Accessible.name: "Session and power options"
                onPressed: Panels.open("power", Panels.output)
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: Theme.hairline
        }

        // ── Active Page ──
        Loader {
            Layout.fillWidth: true
            sourceComponent: root.page === "wifi" ? wifiPage : root.page === "bluetooth" ? btPage : mainPage
        }
    }

    Component {
        id: mainPage

        ColumnLayout {
            spacing: 0

            // ── 2x3 Hairline Switch Matrix (1px crisp structural dividers, zero nested cards) ──
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: switchGrid.implicitHeight
                color: Theme.hairline

                GridLayout {
                    id: switchGrid
                    anchors.fill: parent
                    columns: 2
                    rowSpacing: 1
                    columnSpacing: 1

                    QuickTile {
                        Layout.fillWidth: true
                        label: Network.wiredConnected ? "Ethernet" : "Wi-Fi"
                        sublabel: Network.label
                        active: Network.wifiEnabled || Network.wiredConnected
                        hasDetails: true
                        onToggled: Network.setWifiEnabled(!Network.wifiEnabled)
                        onDetailsRequested: Panels.controlPage = "wifi"
                    }

                    QuickTile {
                        Layout.fillWidth: true
                        label: "Bluetooth"
                        sublabel: BluetoothService.label
                        active: BluetoothService.enabled
                        hasDetails: BluetoothService.available
                        onToggled: BluetoothService.setEnabled(!BluetoothService.enabled)
                        onDetailsRequested: Panels.controlPage = "bluetooth"
                    }

                    QuickTile {
                        Layout.fillWidth: true
                        label: "Do Not Disturb"
                        sublabel: Notifs.dnd ? "Silenced" : "Normal"
                        active: Notifs.dnd
                        onToggled: Notifs.dnd = !Notifs.dnd
                    }

                    QuickTile {
                        Layout.fillWidth: true
                        label: "Night Light"
                        sublabel: Toggles.nightLight ? "Warm shift" : "Neutral"
                        active: Toggles.nightLight
                        onToggled: Toggles.nightLight = !Toggles.nightLight
                    }

                    QuickTile {
                        Layout.fillWidth: true
                        label: "Keep Awake"
                        sublabel: Toggles.caffeine ? "Idle inhibited" : "Standard"
                        active: Toggles.caffeine
                        onToggled: Toggles.caffeine = !Toggles.caffeine
                    }

                    QuickTile {
                        Layout.fillWidth: true
                        label: "Microphone"
                        sublabel: Audio.micMuted ? "Muted" : "Live"
                        active: !Audio.micMuted
                        onToggled: Audio.toggleMicMute()
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.hairline
            }

            // ── Precision Hairline Sliders ──
            ColumnLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                Layout.topMargin: 12
                Layout.bottomMargin: 12
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    StyledSlider {
                        Layout.fillWidth: true
                        tag: "VOL"
                        label: "Volume"
                        value: Audio.volume
                        muted: Audio.muted
                        interactiveIcon: true
                        onMoved: Audio.setVolume(value)
                        onIconClicked: Audio.toggleMute()
                    }

                    Small {
                        Layout.preferredWidth: 28
                        horizontalAlignment: Text.AlignRight
                        link: true
                        lit: false
                        text: "MIX"
                        Accessible.name: "Sound mixer"
                        onPressed: {
                            Panels.close();
                            Quickshell.execDetached(["pwvucontrol"]);
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: Brightness.available
                    spacing: 10

                    StyledSlider {
                        Layout.fillWidth: true
                        tag: "BRI"
                        label: "Brightness"
                        value: Brightness.value
                        onMoved: Brightness.set(value)
                    }

                    Item {
                        Layout.preferredWidth: 28
                        Layout.preferredHeight: 1
                    }
                }
            }

            Rectangle {
                visible: PowerMode.available || Display.available
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.hairline
            }

            // ── Unified Typographic Radio Controls (Power Mode & Refresh Rate) ──
            ColumnLayout {
                visible: PowerMode.available || Display.available
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                Layout.topMargin: 13
                Layout.bottomMargin: 14
                spacing: 13

                // Power profile row
                ColumnLayout {
                    visible: PowerMode.available
                    Layout.fillWidth: true
                    spacing: 7

                    RowLayout {
                        Layout.fillWidth: true

                        Small {
                            lit: true
                            text: "POWER"
                        }

                        Item {
                            Layout.fillWidth: true
                        }

                        Small {
                            lit: false
                            text: "CAP " + PowerMode.activeMode.detail
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 26
                        color: Theme.hairline

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 1
                            spacing: 1

                            Repeater {
                                model: PowerMode.modes

                                Rectangle {
                                    id: modeBtn

                                    required property var modelData
                                    readonly property bool selected: PowerMode.current === modelData.id

                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    color: selected ? Theme.textStrong : modeArea.containsMouse ? Theme.surfaceHigh : Theme.panelBg

                                    Behavior on color {
                                        ColorAnimation { duration: Theme.durFast }
                                    }

                                    Text {
                                        anchors.centerIn: parent
                                        text: modeBtn.modelData.name
                                        font.family: Theme.fontMono
                                        font.pixelSize: Theme.fontXs
                                        font.weight: modeBtn.selected ? Font.Bold : Font.Normal
                                        font.capitalization: Font.AllUppercase
                                        font.letterSpacing: 0.65
                                        color: modeBtn.selected ? Theme.bg : Theme.textMuted
                                        renderType: Text.NativeRendering
                                    }

                                    MouseArea {
                                        id: modeArea
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: PowerMode.set(modeBtn.modelData.id)
                                    }
                                }
                            }
                        }
                    }
                }

                // Refresh rate row (exact same structural grammar as Power Mode)
                ColumnLayout {
                    visible: Display.available
                    Layout.fillWidth: true
                    spacing: 7

                    RowLayout {
                        Layout.fillWidth: true

                        Small {
                            lit: true
                            text: "DISPLAY"
                        }

                        Item {
                            Layout.fillWidth: true
                        }

                        Small {
                            lit: false
                            text: Display.hz(Display.activeRate) + " HZ" + (Display.choice === 0 ? " · AUTO" : "")
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 26
                        color: Theme.hairline

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 1
                            spacing: 1

                            Repeater {
                                model: [0, ...Display.rates]

                                Rectangle {
                                    id: rateBtn

                                    required property int modelData
                                    readonly property bool selected: Display.choice === modelData

                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    color: selected ? Theme.textStrong : rateArea.containsMouse ? Theme.surfaceHigh : Theme.panelBg

                                    Behavior on color {
                                        ColorAnimation { duration: Theme.durFast }
                                    }

                                    Text {
                                        anchors.centerIn: parent
                                        text: rateBtn.modelData === 0 ? "AUTO" : Display.hz(rateBtn.modelData) + " HZ"
                                        font.family: Theme.fontMono
                                        font.pixelSize: Theme.fontXs
                                        font.weight: rateBtn.selected ? Font.Bold : Font.Normal
                                        font.letterSpacing: 0.6
                                        font.features: ({ "tnum": 1 })
                                        color: rateBtn.selected ? Theme.bg : Theme.textMuted
                                        renderType: Text.NativeRendering
                                    }

                                    MouseArea {
                                        id: rateArea
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: Display.setChoice(rateBtn.modelData)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Rectangle {
                visible: Battery.available
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.hairline
            }

            // ── Battery Telemetry Footer ──
            ColumnLayout {
                visible: Battery.available
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                Layout.topMargin: 12
                Layout.bottomMargin: 15
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Small {
                        lit: true
                        font.weight: Font.DemiBold
                        color: Battery.critical ? Theme.red : Battery.charging ? Theme.accent : Theme.textStrong
                        text: "BAT " + Math.round(Battery.percent * 100) + "%"
                    }

                    Small {
                        Layout.fillWidth: true
                        lit: false
                        text: Battery.status
                    }

                    Small {
                        visible: Battery.watts > 0.1
                        lit: false
                        text: Battery.watts.toFixed(1) + " W " + (Battery.charging ? "IN" : "DRAW")
                    }
                }

                // Precision 2px sharp hairline charge gauge.
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 2
                    color: Theme.surfaceHighest

                    Rectangle {
                        width: Math.max(2, Math.round(parent.width * Math.min(1, Battery.percent)))
                        height: parent.height
                        color: Battery.charging ? Theme.accent : Battery.critical ? Theme.red : Battery.low ? Theme.yellow : Theme.textStrong

                        Behavior on width {
                            NumberAnimation { duration: Theme.durMed; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.curveDecel }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: wifiPage

        WifiPage {
            Layout.margins: 16
            showBack: true
            onBack: Panels.controlPage = "main"
        }
    }

    Component {
        id: btPage

        BluetoothPage {
            Layout.margins: 16
            showBack: true
            onBack: Panels.controlPage = "main"
        }
    }
}
