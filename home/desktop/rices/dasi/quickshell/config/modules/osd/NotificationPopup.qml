pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Wayland
import Quickshell.Services.Notifications
import qs.common
import qs.services
import "../../common/Logic.js" as Logic

PanelWindow {
    id: root

    // Keep each conversation on the same item while it moves. Its timer, hover
    // state and any pending press belong to that conversation, not its position.
    readonly property var pool: [first, second, third]
    property var order: []
    property var expanded: null
    property var editor: null
    property int serial: 0
    readonly property bool reduced: Theme.reduceMotion || Quickshell.env("DASI_REDUCED_MOTION") === "1"
    readonly property int available: screen.height - margins.top - 24
    readonly property int gap: 12
    readonly property int capacity: Math.max(0, Math.min(3, Math.floor((available + gap) / (114 + gap))))
    readonly property int spare: available - order.reduce((sum, d) => sum + d.restHeight + gap, -gap)

    function arrive(n) {
        if (Notifs.previewsSuppressed || !capacity) return;
        const hint = String(n.hints?.["x-conversation-id"] || n.hints?.["x-thread-id"] || "").trim();
        const summary = Logic.plain(n.summary);
        const app = (n.desktopEntry || Notifs.groupKey(n)).trim().toLowerCase();
        const key = JSON.stringify([app, hint ? "thread" : summary ? "title" : "id", hint || summary || n.id]);
        // A replacement may change its title or thread. Remove the old ID
        // everywhere before inserting, without resetting unrelated deadlines.
        let deck = order.find(d => d.key === key);
        for (const d of order.slice()) {
            if (d === deck || !d.items.some(item => item.id === n.id)) continue;
            if (!deck && d.items.length === 1) deck = d;
            else {
                if (editor === d && d.items[0]?.id === n.id) d.cancelReply();
                d.items = d.items.filter(item => item.id !== n.id);
                if (!d.items.length) removeDeck(d);
            }
        }
        if (deck && editor === deck) {
            // Never redirect a draft to a new sender, even in the same thread.
            if (deck.items[0]?.id !== n.id) return;
            deck.cancelReply();
        }
        const fresh = !deck;
        const update = deck?.items[0]?.id === n.id;
        if (fresh) {
            if (order.length >= capacity) {
                // Don't replace a button under the pointer during a burst.
                const victim = order.find(d => d.exiting) ?? order.filter(d => d !== expanded)
                    .sort((a, b) => a.arrival - b.arrival)[0];
                if (!victim) return;
                removeDeck(victim);
            }
            deck = pool.find(d => !order.includes(d));
        }
        if (fresh && !reduced) deck.presence = 0;
        deck.arrival = ++serial;
        deck.key = key;
        deck.items = [{id: n.id, notice: n}, ...deck.items.filter(item => item.id !== n.id)];
        const others = order.filter(d => d !== deck);
        // Progress updates and background arrivals cannot move a hovered target.
        if (expanded || update) {
            if (fresh) order = [...others, deck];
        } else order = [deck, ...others];
        deck.refresh(n.urgency === NotificationUrgency.Critical ? 10000 : 5000, fresh, update);
    }

    function removeDeck(deck) {
        if (editor === deck) deck.cancelReply();
        if (expanded === deck) expanded = null;
        order = order.filter(d => d !== deck);
        deck.clear();
    }

    onCapacityChanged: {
        for (const d of order.slice(capacity)) removeDeck(d);
    }
    Connections {
        target: Notifs
        function onArrived(n) { root.arrive(n); }
        function onPreviewsSuppressedChanged() {
            if (Notifs.previewsSuppressed)
                for (const d of root.order.slice()) root.removeDeck(d);
        }
        function onUnreadChanged() {
            for (const d of root.order.slice()) {
                const unread = d.items.filter(item => Notifs.unread.includes(item.id));
                if (unread.length !== d.items.length) {
                    if (root.editor === d && unread[0] !== d.items[0]) d.cancelReply();
                    d.items = unread;
                }
                if (!d.items.length) root.removeDeck(d);
            }
        }
    }

    screen: Quickshell.screens.find(s => s.name === Niri.focusedOutput) ?? Quickshell.screens[0]
    visible: order.length > 0 && !Notifs.previewsSuppressed
    anchors { top: true; right: true }
    margins.top: DasiState.barHidden ? Theme.barSide : Theme.barTotal + 6
    margins.right: Math.max(0, Theme.barSide - 12)
    exclusionMode: ExclusionMode.Ignore
    implicitWidth: Math.min(400, screen.width - 2 * margins.right)
    // Reserve room once for the largest possible expansion, not a new
    // Wayland buffer for each animation frame. The mask excludes empty space.
    readonly property int neededHeight: order.reduce((sum, d) => sum + d.restHeight + gap, 18 - gap)
        + Math.max(0, ...order.map(d => d.maxExpansion))
    // Shrink only after the cards have settled, never during a collapse.
    property int reserved: 1
    implicitHeight: Math.min(available + 18, Math.max(neededHeight, reserved))
    onNeededHeightChanged: {
        if (neededHeight >= reserved) {
            shrink.stop();
            reserved = neededHeight;
        } else shrink.restart();
    }
    Timer { id: shrink; interval: 220; onTriggered: root.reserved = root.neededHeight }
    color: "transparent"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "qs-notification"
    WlrLayershell.keyboardFocus: editor ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None

    // Only the visible cards receive pointer input or compositor blur.
    mask: Region {
        DeckRegion { deck: first }
        DeckRegion { deck: second }
        DeckRegion { deck: third }
    }
    BackgroundEffect.blurRegion: mask
    component DeckRegion: Region {
        required property Deck deck
        CardRegion { card: deck.front; radius: Theme.mono ? Theme.radiusLg : 18 }
        CardRegion { card: deck.badge; radius: Theme.mono ? Theme.radiusSm : 13; badge: true }
        CardRegion { card: deck.older; radius: Theme.mono ? Theme.radiusLg : 16 }
        CardRegion { card: deck.oldest; radius: Theme.mono ? Theme.radiusLg : 14 }
        // Include the gaps while browsing so slow pointer moves between rows
        // don't dismiss the conversation. The viewport clips offscreen rows.
        CardRegion { card: deck.thread; radius: Theme.mono ? Theme.radiusLg : 14 }
    }
    component CardRegion: Region {
        required property Item card
        property bool badge: false
        readonly property Item face: badge ? card.parent : card
        x: face.parent.x + face.x + (badge ? card.x : 0)
        y: face.parent.y + face.y + (badge ? card.y : 0)
        readonly property bool active: card.visible && face.parent.presence > 0.1
        width: active ? card.width : 0
        height: active ? card.height : 0
    }

    Deck { id: first }
    Deck { id: second }
    Deck { id: third }

    component Settle: NumberAnimation { duration: 155; easing.type: Easing.OutCubic }
    component Deck: Item {
        id: deck
        property int arrival: 0
        property string key: ""
        property var items: []
        property double deadline: 0
        property int remaining: 0
        readonly property int slot: root.order.indexOf(deck)
        readonly property int rears: Math.max(0, Math.min(2, items.length - 1))
        readonly property bool reduced: root.reduced
        readonly property bool inspecting: root.expanded === deck
        readonly property bool exiting: exit.running
        readonly property int restHeight: front.baseHeight + 14 + 9 * rears
        readonly property int stackLip: 9 * rears
        readonly property int limit: Math.max(restHeight, Math.floor(root.screen.height * 0.45))
        readonly property int maxExpansion: rears ? limit - restHeight
            : (front.hasActions ? 46 : 0) + (front.rich ? 150 : 0) + front.moreLines * 20
        readonly property int room: Math.min(maxExpansion, Math.max(0, root.spare))
        // Leave at least one full older message below the pinned card before
        // spending any of the available space on expanded artwork.
        readonly property int extra: inspecting ? Math.max(0, room - (rears ? 46 - stackLip : 0)) : 0
        readonly property bool editing: root.editor === deck
        readonly property int actionSpace: front.hasActions && extra >= 46 ? 46 : 0
        readonly property int artSpace: front.rich && extra >= 150 + actionSpace ? 150 : 0
        // Deck-local coordinates stay fixed as the painted cards lean.
        readonly property bool tracking: pointer.hovered && !reduced && !editing && !swiping && !exiting
        readonly property point cursor: pointer.point.position
        property real swipe: 0
        property bool swiping: false
        Behavior on swipe { enabled: !deck.swiping && !deck.reduced; Settle {} }
        readonly property int lines: Math.min(front.moreLines, Math.floor((extra - actionSpace - artSpace) / 20))
        readonly property int targetExtra: actionSpace + artSpace + lines * 20
        readonly property int threadRoom: Math.max(0, room + stackLip - targetExtra)
        readonly property bool browsing: inspecting && rears > 0 && threadRoom >= 46
        readonly property int threadHeight: browsing ? Math.min(threadRoom, thread.fullHeight) : 0
        readonly property int targetHeight: restHeight + targetExtra + Math.max(0, threadHeight - stackLip)
        property real reveal: browsing ? 1 : 0
        property real viewport: threadHeight
        property real extension: targetExtra
        property real presence: 1
        property real change: 1
        property alias front: front
        property alias badge: front.badge
        property alias older: older
        property alias oldest: oldest
        property alias thread: thread

        function editReply() {
            if (!front.notice?.hasInlineReply || exiting || root.editor) return;
            root.editor = deck;
            root.expanded = deck;
            leave.stop();
            expiry.stop();
        }
        function cancelReply() {
            if (root.editor === deck) root.editor = null;
            if (!pointer.hovered && visible && !exiting) leave.restart();
        }
        function refresh(ms, fresh, update) {
            const returning = exiting;
            exit.stop();
            leave.stop();
            expiry.stop();
            deadline = Date.now() + ms;
            remaining = ms;
            if (!pointer.hovered || (root.editor && !editing)) {
                if (inspecting) root.expanded = null;
                expiry.start();
            } else root.expanded = deck;
            if (reduced) return;
            if (fresh || returning) enter.restart();
            else if (!update && !enter.running) replace.restart();
        }
        function clear() {
            expiry.stop();
            leave.stop();
            enter.stop();
            replace.stop();
            exit.stop();
            swiping = true;
            swipe = 0;
            swiping = false;
            presence = change = 1;
            items = [];
            key = "";
        }
        function dismissPreview() {
            if (editing) cancelReply();
            if (reduced) root.removeDeck(deck);
            else if (!exiting) {
                expiry.stop();
                leave.stop();
                enter.stop();
                exit.start();
            }
        }
        function activate(item, action) {
            if (editing || exiting || !item?.notice || !items.includes(item) || Notifs.previewsSuppressed) return;
            const n = item.notice;
            if (action) {
                if (!(n.actions ?? []).includes(action)) return;
                dismissPreview();
                action.invoke();
            } else {
                root.removeDeck(deck);
                if (!Notifs.activate(n)) Panels.open("notices", root.screen.name);
            }
        }
        Timer {
            id: expiry
            interval: deck.remaining
            onTriggered: deck.dismissPreview()
        }
        HoverHandler {
            id: pointer
            onHoveredChanged: {
                if (!deck.visible || deck.exiting || root.editor || deck.swiping) return;
                if (hovered) {
                    leave.stop();
                    if (expiry.running) {
                        expiry.stop();
                        deck.remaining = Math.max(1, deck.deadline - Date.now());
                    }
                    root.expanded = deck;
                } else leave.restart();
            }
        }
        Timer {
            id: leave
            interval: 100
            onTriggered: {
                if (deck.editing || deck.swiping) return;
                if (root.expanded === deck) root.expanded = null;
                deck.deadline = Date.now() + deck.remaining;
                expiry.restart();
            }
        }

        // A single phase moves the glass, content and pointer regions together.
        // Animate toward final positions, not another deck's per-frame height.
        property real stackY: slot <= 0 ? 0 : root.order.slice(0, slot).reduce((sum, d) => sum + d.targetHeight + root.gap, 0)
        x: 12 + Math.round(swipe + (1 - presence) * (Theme.mono ? 4 : 12))
        y: Math.round(stackY)
        opacity: presence * Math.max(0.25, 1 - Math.abs(swipe) / width)
        enabled: presence > 0.5 && !exiting && (!root.editor || editing)
        z: 3 - slot
        visible: slot >= 0 && items.length > 0
        width: root.width - 24
        height: restHeight + extension + Math.max(0, viewport - stackLip)
        Behavior on stackY { enabled: !deck.reduced && deck.visible; Settle {} }
        Behavior on viewport { enabled: !deck.reduced && deck.visible; Settle {} }
        Behavior on reveal { enabled: !deck.reduced && deck.visible; Settle {} }
        Behavior on extension { enabled: !deck.reduced && deck.visible; Settle {} }
        SequentialAnimation {
            id: enter
            // Give the outgoing top card room before fading the new text in.
            PauseAnimation { duration: deck.slot === 0 && root.order.length > 1 ? 45 : 0 }
            NumberAnimation {
                target: deck; property: "presence"; to: 1
                duration: Theme.mono ? Theme.durMed : 185; easing.type: Easing.OutCubic
            }
        }
        NumberAnimation {
            id: replace
            target: deck; property: "change"; from: 0; to: 1
            duration: 155; easing.type: Easing.OutCubic
        }
        NumberAnimation {
            id: exit
            target: deck; property: "presence"; to: 0
            duration: Theme.mono ? Theme.durFast : 145; easing.type: Easing.InQuad
            onFinished: root.removeDeck(deck)
        }
        // Resting stack edges need no text, images or pointer handlers.
        Rectangle {
            id: oldest
            x: 24; width: deck.width - 48; height: 54; radius: Theme.mono ? Theme.radiusLg : 14
            y: front.y + front.height - height + 18
            visible: deck.rears === 2 && opacity > 0
            color: Theme.mono ? Theme.panelBg : "#19191f"; border.color: Theme.mono ? Theme.outline : "#27e6e4ff"
            opacity: 0.56 * (1 - deck.reveal)
        }
        Rectangle {
            id: older
            x: 12; width: deck.width - 24; height: 54; radius: Theme.mono ? Theme.radiusLg : 16
            y: front.y + front.height - height + 9
            visible: deck.rears > 0 && opacity > 0
            color: Theme.mono ? Theme.panelBg : "#19191f"; border.color: Theme.mono ? Theme.outline : "#27e6e4ff"
            opacity: 0.78 * (1 - deck.reveal)
        }
        NotificationThread {
            id: thread
            holder: deck
            y: front.y + front.height
            width: deck.width
            height: Math.round(deck.viewport)
        }
        NotificationCard { id: front; depth: 0; holder: deck }
    }
}
