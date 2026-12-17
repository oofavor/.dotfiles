import QtQuick
import Quickshell
import Quickshell.Wayland
import Quickshell.Services.Notifications
import qs.common
import qs.services
import "../../common/Logic.js" as Logic

PanelWindow {
    id: root

    // Newest conversation first. Only the inbox owns notification lifetimes.
    property var groups: []
    readonly property bool suppressed: Notifs.previewsSuppressed
    readonly property int capacity: Math.max(1, Math.min(3, Math.floor((screen.height - margins.top) / 72)))

    function arrive(n) {
        if (suppressed) return;
        const thread = n.hints?.["x-conversation-id"] || n.hints?.["x-thread-id"]
            || Logic.plain(n.summary) || n.id;
        const key = JSON.stringify([n.desktopEntry || Notifs.groupKey(n), thread]);
        // A replacement updates the same ID, even when its title changes.
        const next = prune(id => id !== n.id);
        const previous = next.find(g => g.key === key);
        const items = [n, ...(previous?.items ?? [])];
        const group = {key, items, until: Date.now() + (n.urgency === NotificationUrgency.Critical ? 10000 : 5000)};
        groups = [group, ...next.filter(g => g !== previous)].slice(0, capacity);
    }

    function prune(keep) {
        return groups.map(g => {
            const items = g.items.filter(n => n && keep(n.id));
            return items.length === g.items.length ? g : {key: g.key, items, until: g.until};
        }).filter(g => g.items.length);
    }

    function hide(group) {
        groups = groups.filter(g => g !== group);
    }

    onSuppressedChanged: if (suppressed) groups = []
    Connections {
        target: NotifyBridge
        function onActiveRendererChanged() {
            if (NotifyBridge.activeRenderer && root.groups.length)
                root.groups = [];
        }
    }
    Connections {
        target: Notifs
        function onArrived(n) {
            if (Notifs.previewsSuppressed) return;
            if (NotifyBridge.routeArrival(n)) return;
            root.arrive(n);
        }
        function onUnreadChanged() {
            if (root.groups.length) root.groups = root.prune(id => Notifs.unread.includes(id));
        }
    }

    screen: Quickshell.screens.find(s => s.name === Niri.focusedOutput) ?? Quickshell.screens[0]
    visible: groups.length > 0 && !suppressed
    anchors { top: true; right: true }
    margins.top: FolioState.barHidden ? Theme.barSide : Theme.barTotal + 6
    margins.right: Theme.barSide
    exclusionMode: ExclusionMode.Ignore
    implicitWidth: Math.min(388, screen.width - 2 * Theme.barSide)
    implicitHeight: Math.max(1, stack.implicitHeight)
    color: "transparent"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "qs-notification"
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.None

    Column {
        id: stack
        width: parent.width
        spacing: 6
        Repeater {
            model: Math.min(root.capacity, root.groups.length)
            delegate: Preview {
                required property int index
                group: root.groups[index] ?? null
            }
        }
    }

    component Line: Text {
        textFormat: Text.PlainText
        elide: Text.ElideRight
        font.family: Theme.fontSans
        font.pixelSize: 13
        color: "#efeff2"
        renderType: Text.NativeRendering
        verticalAlignment: Text.AlignVCenter
    }

    component Preview: Rectangle {
        id: card
        required property var group
        readonly property Notification notice: group?.items[0] ?? null
        readonly property int count: group?.items.length ?? 0
        readonly property bool critical: notice?.urgency === NotificationUrgency.Critical
        readonly property string sender: notice ? Notifs.groupKey(notice) : ""
        readonly property string summary: Logic.plain(notice?.summary)
        readonly property string body: Logic.plain(notice?.body)
        readonly property string title: summary !== sender && body && body !== summary ? summary : ""

        function openNotice() {
            const n = notice;
            if (!n || root.suppressed) return;
            root.hide(group);
            if (!Notifs.activate(n)) Panels.open("notices", root.screen.name);
        }

        // Moving to a different slot must not extend another chat's timeout.
        function schedule() {
            expiry.stop();
            if (!group || hover.hovered) return;
            expiry.interval = Math.max(1, group.until - Date.now());
            expiry.start();
        }
        onGroupChanged: schedule()
        Timer {
            id: expiry
            onTriggered: root.hide(card.group)
        }
        HoverHandler {
            id: hover
            onHoveredChanged: {
                if (!hovered && card.group)
                    card.group.until = Date.now() + (card.critical ? 10000 : 5000);
                card.schedule();
            }
        }

        width: stack.width
        height: 66
        radius: 20
        // Launcher Obsidian, with a translucent edge over the desktop.
        gradient: Gradient {
            GradientStop { position: 0; color: "#eb303038" }
            GradientStop { position: 0.45; color: "#e61c1c22" }
            GradientStop { position: 1; color: "#ef19191f" }
        }
        border.color: hover.hovered ? "#52e6e4ff" : "#27e6e4ff"
        Accessible.role: Accessible.Button
        Accessible.name: [header.text, summary, body !== summary ? body : "", badge.text].filter(Boolean).join(". ")
        Accessible.onPressAction: openNotice()
        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onClicked: mouse => {
                if (mouse.button === Qt.RightButton) root.hide(card.group);
                else card.openNotice();
            }
        }

        Image {
            id: icon
            x: 16; y: 11
            width: 18; height: 18
            sourceSize: Qt.size(36, 36)
            fillMode: Image.PreserveAspectFit
            source: {
                const n = card.notice;
                if (!n) return "";
                const entry = Niri.appEntry(n.desktopEntry) ?? Niri.appEntry(n.appName);
                for (const name of [entry?.icon, n.appIcon, n.desktopEntry, n.appName.toLowerCase()]) {
                    if (!name) continue;
                    if (name.startsWith("/")) return "file://" + name;
                    if (/^(file|image):\/\//.test(name)) return name;
                    if (Quickshell.hasThemeIcon(name)) return Quickshell.iconPath(name);
                }
                return "";
            }
        }
        Rectangle {
            anchors.fill: icon
            visible: icon.status !== Image.Ready
            radius: 6
            color: "#30c2b9f5"
            Line {
                anchors.centerIn: parent
                text: card.sender.charAt(0).toUpperCase()
                color: "#c2b9f5"
                font.weight: Font.DemiBold
                font.pixelSize: 12
            }
        }
        Line {
            id: header
            x: 41; y: 10; height: 20
            width: badge.x - x - 8
            text: (card.critical ? "Urgent · " : "") + card.sender
            color: card.critical ? "#ff9389" : "#ffffff"
            font.weight: Font.DemiBold
        }
        Line {
            id: badge
            anchors.right: closeButton.left
            anchors.verticalCenter: header.verticalCenter
            text: card.count > 1 ? "×" + card.count : ""
            font.family: Theme.fontMono
            font.pixelSize: 12
            color: "#c2b9f5"
        }
        Line {
            x: 16; y: 33; height: 21
            width: parent.width - 32
            text: (card.title ? card.title + ": " : "") + (card.body || card.summary)
            font.pixelSize: 14
        }
        MouseArea {
            id: closeButton
            anchors.right: parent.right
            anchors.rightMargin: 6
            anchors.verticalCenter: header.verticalCenter
            width: 32; height: 32
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            Accessible.role: Accessible.Button
            Accessible.name: "Hide notification preview"
            Accessible.onPressAction: root.hide(card.group)
            onClicked: root.hide(card.group)
            Line {
                anchors.centerIn: parent
                text: "×"
                font.pixelSize: 16
                color: closeButton.containsMouse ? "#ffffff" : "#b0afb9"
            }
        }
    }
}
