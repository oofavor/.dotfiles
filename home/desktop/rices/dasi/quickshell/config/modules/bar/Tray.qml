import QtQuick
import QtQuick.Effects
import Quickshell
import Quickshell.Services.SystemTray
import Quickshell.Widgets
import qs.common
import qs.widgets

// Tamed, quiet system tray icons in the right rail; folds cleanly to a TRAY link if tight.
Item {
    id: root

    property var barWindow
    property bool collapsed: false
    property bool expanded: false

    readonly property int count: SystemTray.items.values.length
    readonly property real fullWidth: count * 18 + Math.max(0, count - 1) * 6
    readonly property real foldedWidth: foldWord.implicitWidth

    visible: count > 0
    implicitWidth: collapsed ? foldedWidth : fullWidth
    implicitHeight: Theme.barHeight

    onCollapsedChanged: expanded = false

    component TrayButton: Item {
        id: btn

        required property SystemTrayItem modelData
        property var window

        signal used

        width: 18
        height: Theme.barHeight

        IconImage {
            id: iconImg
            anchors.centerIn: parent
            implicitSize: 12
            source: btn.modelData.icon
            visible: false
        }

        MultiEffect {
            anchors.fill: iconImg
            source: iconImg
            saturation: btnMouse.containsMouse ? -0.35 : -1.0
            brightness: Theme.paper ? -0.15 : 0.05
            opacity: btnMouse.containsMouse ? 0.92 : 0.42

            Behavior on opacity {
                NumberAnimation { duration: Theme.durFast }
            }
            Behavior on saturation {
                NumberAnimation { duration: Theme.durFast }
            }
        }

        Tooltip {
            hoverSource: btnMouse
            text: btn.modelData.tooltipTitle || btn.modelData.title
        }

        MouseArea {
            id: btnMouse
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
            cursorShape: Qt.PointingHandCursor
            onClicked: mouse => {
                const m = btn.modelData;
                if (mouse.button === Qt.LeftButton && !m.onlyMenu) {
                    m.activate();
                    btn.used();
                } else if (mouse.button === Qt.MiddleButton) {
                    m.secondaryActivate();
                    btn.used();
                } else if (m.hasMenu) {
                    const p = btn.mapToItem(null, 0, btn.height + 4);
                    m.display(btn.window, p.x, p.y);
                }
            }
        }
    }

    Row {
        anchors.centerIn: parent
        visible: !root.collapsed
        spacing: 6

        Repeater {
            model: root.collapsed ? null : SystemTray.items

            TrayButton {
                window: root.barWindow
            }
        }
    }

    Small {
        id: foldWord
        anchors.centerIn: parent
        visible: root.collapsed
        link: true
        lit: false
        active: root.expanded
        text: "TRAY"
        tooltip: root.count + " tray items"
        onPressed: root.expanded = !root.expanded
    }

    PopupWindow {
        id: drop

        visible: root.collapsed && root.expanded
        anchor.item: foldWord
        anchor.rect: Qt.rect(foldWord.width / 2, Theme.barHeight + 4, 1, 1)
        anchor.edges: Edges.Bottom
        anchor.gravity: Edges.Bottom
        implicitWidth: dropRow.implicitWidth + 18
        implicitHeight: Theme.barHeight + 4
        color: "transparent"

        Rectangle {
            anchors.fill: parent
            radius: Theme.radiusMd
            color: Theme.panelBg
            border.width: 1
            border.color: Theme.outline

            HoverHandler {
                id: dropHover
            }

            Timer {
                interval: 2200
                running: drop.visible && !dropHover.hovered
                onTriggered: root.expanded = false
            }

            Row {
                id: dropRow
                anchors.centerIn: parent
                spacing: 8

                Repeater {
                    model: root.collapsed ? SystemTray.items : null

                    TrayButton {
                        window: drop
                        onUsed: root.expanded = false
                    }
                }
            }
        }
    }
}
