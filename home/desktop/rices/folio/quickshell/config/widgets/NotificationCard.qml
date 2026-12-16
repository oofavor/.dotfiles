import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import Quickshell.Services.Notifications
import qs.common
import qs.services
import "../common/Logic.js" as Logic

Item {
    id: root

    required property var notification
    property bool popup: false
    property bool showApp: true
    readonly property bool hovered: hover.hovered
    readonly property bool critical: notification?.urgency === NotificationUrgency.Critical
    readonly property string sender: notification?.appName || notification?.desktopEntry || "Notification"
    readonly property string headline: Logic.plain(notification?.summary) || sender
    readonly property string body: Logic.plain(notification?.body)
    implicitHeight: content.implicitHeight + 24

    HoverHandler { id: hover }

    Controls.AbstractButton {
        id: message
        anchors.fill: parent
        hoverEnabled: true
        text: [root.sender, root.headline, root.body].filter(Boolean).join(" · ")
        onClicked: Notifs.activate(root.notification)
        Keys.onReturnPressed: click()
        Keys.onEnterPressed: click()
        background: Rectangle {
            radius: root.popup ? Theme.radiusLg : Theme.radiusSm
            color: message.hovered || message.visualFocus ? (root.popup ? Theme.surfaceHigh : Theme.alpha(Theme.fg, 0.04)) : "transparent"
            border.color: message.visualFocus ? Theme.accent : "transparent"
        }
        TapHandler {
            acceptedButtons: Qt.MiddleButton
            onTapped: root.notification?.dismiss()
        }
    }

    ColumnLayout {
        id: content
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: root.popup ? 16 : 0
        anchors.rightMargin: anchors.leftMargin
        anchors.verticalCenter: parent.verticalCenter
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            Layout.rightMargin: root.popup ? 94 : 30
            spacing: 10
            Small {
                visible: root.showApp
                Layout.fillWidth: true
                color: root.critical ? Theme.barAlert : Theme.accent
                text: root.sender
                tooltip: truncated ? text : ""
            }
            Small {
                lit: false
                text: Logic.hourMinute(Notifs.receivedAt[root.notification?.id] ?? Date.now())
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 5
            StyledText {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: root.headline
                font.pixelSize: 20
                font.weight: Font.Medium
                wrapMode: Text.Wrap
                maximumLineCount: 2
            }
            StyledText {
                Layout.fillWidth: true
                visible: text !== ""
                textFormat: Text.PlainText
                text: root.body
                color: Theme.alpha(Theme.fg, 0.88)
                font.pixelSize: 17
                lineHeight: 1.15
                wrapMode: Text.Wrap
                maximumLineCount: root.popup ? 2 : 3
            }
        }
    }

    Small {
        anchors.right: parent.right
        anchors.rightMargin: root.popup ? 16 : 0
        y: 10
        link: true
        lit: false
        font.pixelSize: root.popup ? Theme.fontSm : 16
        text: !root.popup ? "×" : Notifs.popups.length > 1 ? "Later +" + (Notifs.popups.length - 1) : "Later"
        Accessible.name: (root.popup ? "Hide popup " : "Dismiss ") + root.headline
        onPressed: {
            if (root.popup) Notifs.removePopup(root.notification);
            else root.notification?.dismiss();
        }
    }
}
