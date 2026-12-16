import QtQuick
import QtQuick.Layouts
import qs.common
import qs.services
import qs.widgets

// Flat editorial notification group separated by 1px hairlines.
ColumnLayout {
    id: root

    required property var group
    property bool expanded: false
    property bool showTopRule: false

    readonly property int count: group.items.length
    readonly property bool stacked: count > 1 && !expanded

    spacing: 0

    Rectangle {
        visible: root.showTopRule
        Layout.fillWidth: true
        implicitHeight: 1
        color: Theme.hairline
    }

    Repeater {
        model: root.stacked ? [root.group.items[0]] : root.group.items

        ColumnLayout {
            required property var modelData
            required property int index
            Layout.fillWidth: true
            spacing: 0

            Rectangle {
                visible: index > 0
                Layout.fillWidth: true
                implicitHeight: 1
                color: Theme.alpha(Theme.text, 0.07)
            }

            NotificationCard {
                Layout.fillWidth: true
                notification: modelData
                showApp: true
            }
        }
    }

    Item {
        visible: root.count > 1
        Layout.fillWidth: true
        implicitHeight: 30

        Small {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 2
            anchors.verticalCenter: parent.verticalCenter
            link: true
            lit: false
            text: root.stacked ? ("+ " + (root.count - 1) + " MORE FROM " + root.group.key) : "COLLAPSE"
            onPressed: root.expanded = !root.expanded
        }
    }
}
