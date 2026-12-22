pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects
import Quickshell
import Quickshell.Services.Notifications
import qs.common
import qs.services
import "../../common/Logic.js" as Logic

Item {
    id: card
    required property int depth
    required property var holder
    readonly property var entry: holder.items[depth] ?? null
    readonly property var notice: entry?.notice ?? null
    readonly property bool front: depth === 0
    readonly property bool urgent: notice?.urgency === NotificationUrgency.Critical
    property real slotY: y
    readonly property real peek: front ? 1 : holder.reveal
    readonly property string sender: notice ? Logic.plain(Notifs.groupKey(notice)) : ""
    readonly property string summary: Logic.plain(notice?.summary)
    readonly property string body: Logic.plain(notice?.body)
    readonly property bool twoLines: summary !== "" && body !== "" && body !== summary
        && summary.toLowerCase() !== sender.toLowerCase()
    readonly property bool repeated: !front && summary === Logic.plain(holder.items[0]?.notice?.summary)
    readonly property bool titled: twoLines && !repeated
    readonly property var actions: front ? (notice?.actions ?? []).filter(a => !["default", "inline-reply"].includes(a.identifier) && a.text).slice(0, 2) : []
    readonly property bool hasActions: front && (actions.length > 0 || !!notice?.hasInlineReply)
    readonly property bool chat: String(notice?.hints?.category ?? "").startsWith("im.") || notice?.hasInlineReply === true
    readonly property string artwork: {
        if (!front || !notice || notice.archived) return "";
        // Never fetch network URLs from notifications or player metadata.
        const supplied = String(notice.image || "");
        // A named theme icon belongs in the badge, not a 140px attachment.
        const themed = supplied.startsWith("image://icon/") && !supplied.startsWith("image://icon//");
        if ((!themed && supplied.startsWith("image://")) || supplied.startsWith("file:///")) return supplied;
        const player = Media.player;
        if (!player) return "";
        const match = (notice.desktopEntry && notice.desktopEntry === player.desktopEntry)
            || (sender && sender.toLowerCase() === player.identity.toLowerCase());
        const url = String(player.trackArtUrl || "");
        return match && url.startsWith("file:///") ? url : "";
    }
    // Defer Image.Ready updates one event-loop turn so DPR reloads inside
    // QQuickWindow::physicalDpiChanged cannot destroy layer helpers mid-walk.
    property bool illustrated: false
    Binding on illustrated {
        value: picture.status === Image.Ready
        delayed: true
    }
    readonly property bool rich: illustrated && !chat
    readonly property int inset: illustrated ? 70 : 20
    readonly property var progress: notice?.hints?.value
    readonly property bool meter: front && typeof progress === "number" && progress >= 0 && progress <= 100
    readonly property int baseHeight: (titled ? 74 : 60) + (meter ? 8 : 0)
    readonly property int moreLines: Math.max(0, measure.lineCount - 1)
    readonly property color signalColor: urgent ? (Theme.mono ? Theme.red : "#ff9389") : (Theme.mono ? Theme.dim : "#c2b9f5")
    property alias badge: identity

    // Port the Rust card pose. Use the untransformed slot for pointer math
    // and hit regions so the surface doesn't chase the cursor at the edges.
    readonly property bool tracking: !Theme.mono && visible && holder.tracking && peek > 0.9
        && holder.cursor.y >= (front ? 0 : slotY) && holder.cursor.y < slotY + height
        && holder.cursor.x >= x && holder.cursor.x < x + width
    property real lift: tracking ? 1 : 0
    property real press: !Theme.mono && pointer.pressed && !holder.reduced && !holder.swiping ? 1 : 0
    readonly property real elevation: lift * (1 - press)
    property real leanX: tracking ? (holder.cursor.x - x) / width - 0.5 : 0
    property real leanY: tracking ? Math.max(-0.5, (holder.cursor.y - slotY) / height - 0.5) : 0
    Behavior on lift { enabled: !card.holder.reduced; NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
    Behavior on press { enabled: !card.holder.reduced; NumberAnimation { duration: 75; easing.type: Easing.OutCubic } }
    Behavior on leanX { enabled: !card.holder.reduced; NumberAnimation { duration: 50; easing.type: Easing.OutQuad } }
    Behavior on leanY { enabled: !card.holder.reduced; NumberAnimation { duration: 50; easing.type: Easing.OutQuad } }
    scale: (1 + (front ? 0.012 : 0.016) * elevation) * (1 - 0.016 * press)
    transform: Translate {
        x: card.leanX * (card.front ? 4.4 : 5.2) * card.elevation
        y: ((card.front ? -1.6 : -1.1) + card.leanY * (card.front ? 2.4 : 2)) * card.elevation + 1.2 * card.press
    }

    visible: notice !== null
    y: front ? 14 : 0
    width: holder.width
    height: front ? baseHeight + Math.round(holder.extension) : 20 * (1 + measure.lineCount + (titled ? 1 : 0))
    Accessible.role: Accessible.Button
    Accessible.ignored: !visible || peek < 0.5
    Accessible.name: [urgent ? "Urgent" : "", sender, titled ? summary : "", message.text, meter ? progress + "%" : ""].filter(Boolean).join(". ")
    Accessible.onPressAction: holder.activate(entry)

    // Match the launcher sheet, with the selection color appearing on interaction.
    RectangularShadow {
        visible: !Theme.mono
        anchors.fill: glass
        radius: glass.radius
        blur: card.front ? 14 : 8
        offset.x: -card.leanX * 4.4 * card.elevation
        offset.y: 4 + (2 - card.leanY * 2.4) * card.elevation
        color: "#60000000"
    }
    Rectangle {
        id: glass
        anchors.fill: parent
        radius: Theme.mono ? Theme.radiusLg : card.front ? 18 : 15
        gradient: Gradient {
            GradientStop { position: 0; color: Theme.mono ? Theme.panelBg : "#f01c1c22" }
            GradientStop { position: 1; color: Theme.mono ? Theme.panelBg : "#f7141419" }
        }
        border.color: card.front && card.holder.inspecting ? Theme.mono ? Theme.dim : "#56c2b9f5" : Theme.mono ? Theme.outline : "#27e6e4ff"
        Behavior on border.color { enabled: !card.holder.reduced; ColorAnimation { duration: 180 } }
        Rectangle {
            x: glass.radius; width: parent.width - x * 2; height: 1
            visible: !Theme.mono
            color: "#13efeff2"
        }
        Rectangle {
            anchors.fill: parent
            radius: glass.radius
            color: "#d3cef4"
            opacity: pointer.pressed ? 0.14 : pointer.containsMouse ? 0.065 : 0
            Behavior on opacity { enabled: !card.holder.reduced; NumberAnimation { duration: 100 } }
        }
        Rectangle {
            x: 5; width: Theme.mono ? 1 : 3; radius: Theme.mono ? 0 : 1.5
            y: (card.baseHeight - height) / 2 + 3
            height: 16 + 14 * card.elevation
            visible: card.front
            color: card.signalColor
        }
    }
    component Line: Text {
        textFormat: Text.PlainText
        elide: Text.ElideRight
        maximumLineCount: 1
        font.family: Theme.fontSans
        font.pixelSize: 14
        color: "#efeff2"
        renderType: Text.NativeRendering
        verticalAlignment: Text.AlignVCenter
        height: 20
    }

    // Opaque chip straddles the rim so the label stays legible on bright desktops.
    Rectangle {
        id: identity
        visible: card.front
        x: 10; y: -14
        width: Math.min(card.width - 96, app.implicitWidth + 46)
        height: 26
        radius: Theme.mono ? Theme.radiusSm : 13
        color: Theme.mono ? Theme.bgAlt : "#25252c"
        border.color: card.urgent ? "#80ff9389" : Theme.mono ? Theme.outline : "#30e6e4ff"
        Image {
            id: icon
            x: 9; y: 4
            width: 18; height: 18
            sourceSize: Qt.size(36, 36)
            fillMode: Image.PreserveAspectFit
            source: {
                const n = card.notice;
                if (!n || !card.front) return "";
                const desktop = Niri.appEntry(n.desktopEntry) ?? Niri.appEntry(n.appName);
                if (desktop?.icon?.startsWith("/")) return "file://" + desktop.icon;
                // Only trusted desktop files can name an absolute path.
                for (const value of [desktop?.icon, n.appIcon, n.desktopEntry, card.sender.toLowerCase()]) {
                    const name = String(value || "").replace(/^image:\/\/icon\//, "");
                    if (name && !name.includes("/") && Quickshell.hasThemeIcon(name))
                        return Quickshell.iconPath(name);
                }
                return "";
            }
        }
        Line {
            anchors.centerIn: icon
            visible: icon.status !== Image.Ready
            text: Array.from(card.sender)[0]?.toUpperCase() ?? ""
            color: Theme.mono ? Theme.fg : "#c2b9f5"
            font.weight: Font.DemiBold
            font.pixelSize: 12
        }
        Line {
            id: app
            x: 34; y: 3
            width: parent.width - x - 12
            text: (card.urgent ? "Urgent · " : "") + card.sender
            color: card.urgent ? card.signalColor : "#ffffff"
            font.family: Theme.mono ? Theme.fontMono : Theme.fontSans
            font.weight: Font.Medium
            font.pixelSize: 12
        }
    }
    Image {
        id: picture
        x: 20; y: card.titled ? 19 : 15
        width: 40; height: 40
        asynchronous: true
        source: card.artwork
        sourceSize: Qt.size(512, 320)
        fillMode: Image.PreserveAspectCrop
        layer.enabled: card.illustrated
        layer.effect: MultiEffect {
            maskEnabled: true
            maskSource: photoMask
        }
    }
    Rectangle {
        id: photoMask
        width: 40; height: 40
        radius: card.chat ? 20 : 8
        visible: false; layer.enabled: card.illustrated
    }
    Image {
        x: 20; width: parent.width - 40
        y: card.baseHeight + card.holder.lines * 20
        height: 140
        visible: card.holder.artSpace > 0 && card.rich
        opacity: Math.max(0, 1 - (card.holder.targetExtra - card.holder.extension) / 40)
        asynchronous: true
        source: visible ? card.artwork : ""
        sourceSize: Qt.size(768, 384)
        fillMode: Image.PreserveAspectFit
    }
    Text {
        id: measure
        visible: false
        text: message.text
        width: card.columnWidth
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        font: message.font
        renderType: message.renderType
        maximumLineCount: 3
    }
    // The title and body share the same column even when the close button appears.
    readonly property int columnWidth: Math.max(1, width - inset - 16 - (front ? 30 : 0))
    readonly property int textTop: front ? (titled ? 20 : 24) : 10
    Item {
        x: card.inset
        y: card.textTop + (card.front ? Math.round((card.holder.change - 1) * 5) : 0)
        width: card.columnWidth
        height: card.front ? (card.titled ? 40 : 20) + Math.min(card.moreLines * 20, card.holder.extension) : card.height - 20
        clip: true
        opacity: card.front ? 0.35 + card.holder.change * 0.65 : 1
        Line {
            visible: card.titled
            width: parent.width
            text: card.summary
            font.weight: Font.DemiBold
            color: card.urgent && !card.front ? card.signalColor : "#ffffff"
        }
        Line {
            id: message
            y: card.titled ? 20 : 0
            width: parent.width
            height: maximumLineCount * 20
            horizontalAlignment: Text.AlignLeft
            lineHeightMode: Text.FixedHeight
            lineHeight: 20
            maximumLineCount: card.front ? 1 + card.holder.lines : measure.lineCount
            wrapMode: Text.Wrap
            text: card.body || card.summary || card.sender
            color: card.titled ? "#d3d2db" : card.front ? "#efeff2" : "#d3d2db"
        }
    }
    Line {
        id: count
        anchors.right: parent.right
        anchors.rightMargin: 17
        y: card.textTop
        text: card.front && card.holder.items.length > 1 ? String(card.holder.items.length) : ""
        font.family: Theme.fontMono
        font.pixelSize: 12
        color: card.signalColor
        opacity: card.hasActions && card.holder.inspecting ? 0 : 1
        Behavior on opacity { enabled: !card.holder.reduced; NumberAnimation { duration: 90 } }
    }
    Rectangle {
        x: 20; width: card.width - 40; height: 3; radius: 1.5
        y: card.baseHeight - 14 + Math.min(card.holder.extension, card.holder.lines * 20)
        visible: card.meter
        color: Theme.mono ? Theme.outline : "#303038"
        Rectangle {
            height: 3; radius: 1.5
            width: card.meter ? parent.width * card.progress / 100 : 0
            color: card.progress === 100 ? "#76dcaf" : card.signalColor
            Behavior on width { enabled: card.meter && !card.holder.reduced; NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
        }
    }
    MouseArea {
        id: pointer
        anchors.fill: parent
        anchors.topMargin: card.front ? -14 : 0
        enabled: card.peek > 0.5
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        property var pressedEntry: null
        property real pressX: 0
        onPressed: mouse => {
            pressedEntry = card.entry;
            pressX = mouse.x + card.holder.x;
        }
        onPositionChanged: mouse => {
            if (!pressed || !(pressedButtons & Qt.LeftButton) || card.holder.editing) return;
            const delta = mouse.x + card.holder.x - pressX;
            if (delta > 10 || card.holder.swiping) {
                card.holder.swiping = true;
                card.holder.swipe = Math.max(0, delta);
                pressedEntry = null;
            }
        }
        onReleased: {
            if (!card.holder.swiping) return;
            card.holder.swiping = false;
            if (card.holder.swipe > card.width * 0.22) {
                card.holder.swipe = card.width;
                card.holder.dismissPreview();
            } else card.holder.swipe = 0;
        }
        onCanceled: {
            pressedEntry = null;
            card.holder.swiping = false;
            card.holder.swipe = 0;
        }
        onClicked: mouse => {
            if (!pressedEntry || pressedEntry !== card.entry) return;
            if (mouse.button === Qt.RightButton) card.holder.dismissPreview();
            else card.holder.activate(pressedEntry);
            pressedEntry = null;
        }
    }

    Loader {
        active: card.hasActions && card.visible
        anchors.fill: parent
        sourceComponent: NotificationControls { face: card }
    }
}
