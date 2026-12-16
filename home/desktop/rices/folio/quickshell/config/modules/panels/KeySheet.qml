import QtQuick
import QtQuick.Controls
import Quickshell
import qs.common
import qs.services
import qs.widgets

// Two-column editorial Folio keybind reference (exact seg6 KeySheet.qml).
Item {
    id: sheet

    property bool open: false
    readonly property var parts: [
        {
            name: "Anywhere",
            rows: [
                ["SUPER R / SPACE", "Search apps, windows and actions"],
                ["SUPER TAB", "Ping-pong last window (Shift: desk)"],
                ["SUPER SHIFT G/B/E/D", "Jump-or-spawn Ghostty, Zen, T3, Telegram"],
                ["SUPER E", "Open Strata file manager"],
                ["SUPER 1 – 5", "Jump to desk one through five"],
                ["SUPER O", "Toggle Niri overview"],
                ["CAPS / RALT", "Tap Esc · Hold Ctrl / Home-row arrows"],
                ["SUPER ESC", "End session / power options"]
            ]
        },
        {
            name: "Launcher",
            rows: [
                ["↵", "Open · Shift+↵ for alternate action"],
                ["CTRL J / K", "Select next or previous result"],
                ["ALT ENTER / TAB", "Result actions / commands"],
                ["SUPER CTRL V / ;", "Clipboard · Shift+↵ twice to delete"],
                ["SUPER P / @", "Connectors · ? to find files"],
                ["@TMS  @SSH", "Projects & tmux sessions · SSH & Tailscale"],
                ["=  >  +  :", "Calculator, shell command, quick note, emoji"],
                ["CTRL H / ESC", "Back / close (Ctrl+C also closes)"]
            ]
        },
        {
            name: "Capture",
            rows: [
                ["SUPER SHIFT X", "Quick snap image to clipboard"],
                ["SUPER ALT X", "Quick snap /tmp path for CLI agents"],
                ["SUPER SHIFT A", "Annotate region in Satty"],
                ["SUPER SHIFT T", "OCR region (EN + RU) to clipboard"],
                ["SUPER ALT R", "Arm / stop 60s GPU replay buffer"],
                ["SUPER CTRL R", "Save last 60s replay clip"]
            ]
        },
        {
            name: "The top line",
            rows: [
                ["HOVER AN APP", "Reveal the window title"],
                ["CLICK A DESK", "Go there"],
                ["CTRL-CLICK INDEX", "Toggle 25-minute focus"],
                ["SCROLL BATTERY", "Adjust brightness"],
                ["CLICK BATTERY", "Power mode & refresh rate"],
                ["SUPER A / B / N", "Dashboard · Calendar · Inbox"],
                ["CLICK THE TIME", "Dashboard · Shift-click calendar · right-click quiet"],
                ["EMPTY DESK", "Orbit · Cosmos · Dial · Numeral · Plate · Words"]
            ]
        }
    ]

    visible: opacity > 0
    enabled: open
    opacity: open ? 1 : 0
    focus: open

    Behavior on opacity { NumberAnimation { duration: Theme.reduceMotion ? 0 : Theme.durFast } }

    onOpenChanged: if (open) {
        page.contentY = 0;
        forceActiveFocus();
    }

    Keys.onEscapePressed: Panels.close()
    Keys.onUpPressed: page.contentY = Math.max(0, page.contentY - 48)
    Keys.onDownPressed: page.contentY = Math.min(Math.max(0, page.contentHeight - page.height), page.contentY + 48)

    MouseArea {
        anchors.fill: parent
        onClicked: Panels.close()
    }

    Flickable {
        id: page

        anchors.centerIn: parent
        width: Math.min(1016, parent.width - 44)
        height: Math.min(contentHeight, parent.height - 44)
        contentWidth: width
        contentHeight: reference.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        ScrollBar.vertical: ScrollBar {
            width: 3
            padding: 0
            policy: page.contentHeight > page.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            contentItem: Rectangle {
                implicitWidth: 3
                color: Theme.outline
            }
        }

        onVisibleChanged: if (!visible) contentY = 0

        Column {
            id: reference

            width: parent.width
            spacing: 24

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: "Keyboard shortcuts"
                color: Theme.fg
                font.family: Theme.fontSerif
                font.pixelSize: 36
                renderType: Text.NativeRendering
            }

            Rectangle {
                width: parent.width
                height: 1
                color: Theme.hairline
            }

            Flow {
                id: groups

                readonly property bool twoColumns: width >= 800
                readonly property real columnWidth: twoColumns ? (width - spacing) / 2 : width

                width: parent.width
                spacing: 36

                Repeater {
                    model: [sheet.parts.slice(0, 2), sheet.parts.slice(2)]

                    Column {
                        required property var modelData
                        width: groups.columnWidth
                        spacing: 24

                        Repeater {
                            model: modelData

                            Column {
                                id: part

                                required property var modelData
                                width: parent.width
                                spacing: 9

                                Text {
                                    text: part.modelData.name
                                    color: Theme.fg
                                    bottomPadding: 4
                                    font.family: Theme.fontSerif
                                    font.weight: Font.Normal; font.pixelSize: 25
                                    font.italic: true
                                    renderType: Text.NativeRendering
                                }

                                Repeater {
                                    model: part.modelData.rows

                                    Row {
                                        id: row

                                        required property var modelData
                                        width: parent.width
                                        spacing: 12

                                        Small {
                                            width: Math.min(140, row.width * 0.4)
                                            topPadding: 4
                                            wrapMode: Text.Wrap
                                            font.pixelSize: 10
                                            text: row.modelData[0]
                                        }

                                        Text {
                                            width: row.width - x
                                            text: row.modelData[1]
                                            color: Theme.mix(Theme.dim, Theme.fg, 0.48)
                                            wrapMode: Text.Wrap
                                            font.family: Theme.fontSerif
                                            font.pixelSize: 19
                                            renderType: Text.NativeRendering
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Small {
                anchors.horizontalCenter: parent.horizontalCenter
                color: Theme.mix(Theme.dim, Theme.fg, 0.48)
                font.pixelSize: 10
                text: "ESC CLOSE"
            }
        }
    }
}
