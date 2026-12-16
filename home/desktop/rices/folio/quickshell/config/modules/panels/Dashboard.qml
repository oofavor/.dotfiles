import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import qs.common
import qs.services
import qs.widgets
import qs.modules.bar

Popout {
    id: root
    required property var panelWindow
    required property real availableHeight
    property string section: ""
    readonly property bool calendar: section === "calendar"
    readonly property bool curtain: !calendar
    readonly property int inset: Math.max(18, Math.round(width * 0.046))
    readonly property int gap: Math.min(42, Math.max(16, Math.round(width * 0.024)))
    height: Math.min(availableHeight, body.implicitHeight + gap + 2)
    slideDistance: 8
    borderColor: Theme.hairline

    // The exit transition briefly sets opacity to zero before fading out.
    // Keep the last section until another dashboard page opens.
    onOpenChanged: if (open) showSection()
    Connections {
        target: Panels
        function onCurrentChanged() {
            if (root.open && Panels.inDashboard && root.section !== Panels.current)
                root.showSection();
        }
    }

    function showSection() {
        section = Panels.current;
        if (calendar && details.item) details.item.month = new Date();
        forceActiveFocus();
        page.contentY = 0;
    }

    Keys.onPressed: event => {
        if (curtain && event.modifiers === Qt.NoModifier && !event.isAutoRepeat) {
            event.accepted = true;
            switch (event.key) {
            case Qt.Key_A: Panels.open("audio", Panels.output); break;
            case Qt.Key_W: Panels.open("wifi", Panels.output); break;
            case Qt.Key_B: if (BluetoothService.available) Panels.open("bluetooth", Panels.output); break;
            case Qt.Key_R: if (Display.available) Panels.open("refresh", Panels.output); break;
            case Qt.Key_N: Toggles.nightLight = !Toggles.nightLight; break;
            case Qt.Key_P: controls.focusControl(Qt.Key_Down); break;
            default: event.accepted = false;
            }
            if (event.accepted) return;
        }
        if (curtain && (event.modifiers & Qt.ControlModifier) && [Qt.Key_Tab, Qt.Key_Backtab].includes(event.key)) {
            Panels.open("notices", Panels.output);
        } else if (calendar && details.item && [Qt.Key_Left, Qt.Key_Right, Qt.Key_Home].includes(event.key)) {
            if (event.key === Qt.Key_Home) details.item.month = new Date();
            else details.item.shift(event.key === Qt.Key_Left ? -1 : 1);
        } else if (curtain && [Qt.Key_Left, Qt.Key_Right, Qt.Key_Up, Qt.Key_Down].includes(event.key)) {
            controls.focusControl(event.key);
        } else if ([Qt.Key_PageUp, Qt.Key_PageDown].includes(event.key)) {
            page.scrollTo(page.contentY + (event.key === Qt.Key_PageUp ? -1 : 1) * page.height * 0.8);
        } else return;
        event.accepted = true;
    }

    Flickable {
        id: page
        anchors.fill: parent
        clip: true
        contentWidth: width
        contentHeight: body.implicitHeight + root.gap + 2
        boundsBehavior: Flickable.StopAtBounds
        Controls.ScrollBar.vertical: Controls.ScrollBar { width: 4; padding: 0 }
        function scrollTo(offset) {
            contentY = Math.max(0, Math.min(contentHeight - height, offset));
        }
        Connections {
            target: page.Window.window
            function onActiveFocusItemChanged() {
                const item = page.Window.window?.activeFocusItem;
                let ancestor = item;
                while (ancestor && ancestor !== body) ancestor = ancestor.parent;
                if (!ancestor) return;
                const top = item.mapToItem(body, 0, 0).y;
                if (top < page.contentY) page.scrollTo(top - 6);
                else if (top + item.height > page.contentY + page.height) page.scrollTo(top + item.height + 6 - page.height);
            }
        }
        ColumnLayout {
            id: body
            y: root.curtain ? 0 : 10
            x: root.inset
            width: root.width - 2 * root.inset
            spacing: root.gap

            RowLayout {
                visible: root.curtain
                Layout.fillWidth: true
                Layout.preferredHeight: 44
                spacing: body.width < 560 ? 12 : 24
                Small {
                    link: true
                    color: Theme.dim
                    text: Time.format("ddd, d MMM")
                    onPressed: Panels.open("calendar", Panels.output)
                }
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.hairline }
                Tray {
                    visible: count > 0 && body.width >= 550
                    barWindow: root.panelWindow
                    collapsed: fullWidth > body.width * 0.2
                }
                Small {
                    visible: Battery.available
                    color: Battery.critical ? Theme.red : Theme.dim
                    text: Math.round(Battery.percent * 100) + "%" + (body.width >= 560 && Battery.timeLeft ? " · " + Battery.timeLeft : "")
                    tooltip: Battery.status + (Battery.watts > 0.1 ? " · " + Battery.watts.toFixed(1) + " W" : "")
                }
                Small {
                    link: true
                    color: Notifs.unread.length ? Theme.barActivity : Theme.dim
                    text: "Inbox" + (Notifs.unread.length ? " · " + Notifs.unread.length : "")
                    onPressed: Panels.open("notices", Panels.output)
                }
            }

            CurtainControls {
                id: controls
                visible: root.curtain
                Layout.fillWidth: true
                Layout.minimumHeight: 154
            }
            Loader {
                id: details
                visible: active
                active: root.calendar
                Layout.fillWidth: true
                Layout.minimumHeight: 154
                sourceComponent: CalendarSheet {}
            }
            Rectangle { visible: player.visible; Layout.fillWidth: true; implicitHeight: 1; color: Theme.hairline }
            MediaCard { id: player; visible: root.curtain && active; Layout.fillWidth: true }
        }
    }
}
