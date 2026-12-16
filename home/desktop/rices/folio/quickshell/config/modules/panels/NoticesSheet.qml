import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import qs.common
import qs.services
import qs.widgets

Item {
    id: root

    implicitHeight: header.implicitHeight + 10 + (!Privacy.screen && Notifs.count ? Math.min(344, ledger.contentHeight) : 64)

    function reset() {
        confirmClear.stop();
        ledger.positionViewAtBeginning();
    }

    function scrollBy(delta) {
        ledger.contentY = ledger.originY + Math.max(0, Math.min(ledger.contentHeight - ledger.height, ledger.contentY - ledger.originY + delta));
    }

    Timer {
        id: confirmClear
        interval: 3000
    }

    Connections {
        target: Notifs
        function onCountChanged() { confirmClear.stop(); }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 10

        RowLayout {
            id: header
            Layout.fillWidth: true
            spacing: 12

            StyledText {
                font.italic: true
                font.weight: Font.Medium; font.pixelSize: 28
                text: "Inbox"
            }
            Small {
                visible: root.width >= 340
                color: Theme.accent
                text: "[" + String(Notifs.count).padStart(2, "0") + "]"
                Accessible.name: Notifs.count + " notifications in history"
            }
            Item { Layout.fillWidth: true }

            Small {
                link: true
                active: Notifs.dnd
                activeColor: Theme.accent
                text: "Quiet" + (Notifs.dnd ? " on" : " off")
                Accessible.role: Accessible.CheckBox
                Accessible.checkable: true
                Accessible.checked: Notifs.dnd
                Accessible.name: Notifs.dnd ? "Do Not Disturb on" : "Do Not Disturb off"
                onPressed: Notifs.toggleDnd()
            }

            Small {
                visible: !Privacy.screen && Notifs.count > 0
                link: true
                lit: false
                active: confirmClear.running
                activeColor: Theme.barAlert
                text: active ? "CLEAR ALL?" : "CLEAR ALL"
                onPressed: {
                    if (confirmClear.running) {
                        confirmClear.stop();
                        Notifs.clearAll();
                    } else {
                        confirmClear.start();
                    }
                }
            }
        }

        ListView {
            id: ledger
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !Privacy.screen && Notifs.count > 0
            clip: true
            model: Privacy.screen ? [] : Notifs.groups
            spacing: 0
            boundsBehavior: Flickable.StopAtBounds

            delegate: NotificationGroup {
                required property var modelData
                required property int index
                width: ledger.width - (scrollbar.visible ? 10 : 0)
                group: modelData
                showTopRule: index > 0
            }

            ScrollBar.vertical: ScrollBar {
                id: scrollbar
                policy: ledger.contentHeight > ledger.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                width: 4
                padding: 0
                contentItem: Rectangle {
                    implicitWidth: 4
                    color: Theme.outline
                }
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: Privacy.screen || Notifs.count === 0

            StyledText {
                anchors.centerIn: parent
                text: Privacy.screen ? "Hidden while sharing." : "You’re all caught up."
                font.pixelSize: 20
                font.italic: true
                color: Theme.dim
            }
        }
    }
}
