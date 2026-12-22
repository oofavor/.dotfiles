pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects

Item {
    id: thread
    required property Item holder
    readonly property int gap: 6
    readonly property int fullHeight: Math.ceil(Math.max(0, list.contentHeight))
    // ListView estimates variable-height content until the last row exists.
    // Use its real edge once it is in range, including after a long flick.
    readonly property real end: {
        const estimate = list.originY + fullHeight;
        const last = list.count && list.contentY + height + list.cacheBuffer >= estimate - 100
            ? list.itemAtIndex(list.count - 1) : null;
        return Math.max(list.originY, (last ? last.y + last.height : estimate) - height);
    }
    readonly property bool overflow: list.contentY < end - 1
    readonly property bool software: GraphicsInfo.api === GraphicsInfo.Software
    // Defer layer toggles one event-loop turn so updates during a DPR walk
    // cannot destroy layer helpers mid-walk.
    property bool fadeLayer: false
    Binding on fadeLayer {
        value: thread.overflow && !thread.software
        delayed: true
    }
    visible: height > 0
    enabled: holder.browsing && !holder.editing

    // Keep an integral number model so replacing a message doesn't recreate
    // every delegate. Only the viewport and a small lookahead are instantiated.
    ListView {
        id: list
        anchors.fill: parent
        anchors.leftMargin: -7
        anchors.rightMargin: -7
        clip: true
        interactive: false
        cacheBuffer: 120
        boundsBehavior: Flickable.StopAtBounds
        model: thread.holder.browsing || thread.visible ? Math.max(0, thread.holder.items.length - 1) : 0
        onCountChanged: if (!count) { scroll.stop(); contentY = originY; }
        delegate: Item {
            id: row
            required property int index
            width: list.width
            height: face.height + thread.gap
            readonly property real rowY: y - list.contentY
            readonly property real phase: Math.max(0, Math.min(1,
                thread.holder.reveal * 1.4 - Math.min(index, 5) * 0.08))
            opacity: phase * (thread.software && thread.overflow
                ? Math.min(1, Math.max(0.1, (list.height - rowY) / height)) : 1)
            NotificationCard {
                id: face
                x: 7
                y: thread.gap - (1 - row.phase) * 14
                slotY: thread.y + row.rowY + y
                holder: thread.holder
                depth: row.index + 1
            }
        }
        layer.enabled: thread.fadeLayer
        layer.effect: MultiEffect {
            maskEnabled: true
            maskSource: fade
            maskSpreadAtMin: 1
        }
    }
    Rectangle {
        id: fade
        anchors.fill: list
        visible: false
        layer.enabled: thread.fadeLayer
        gradient: Gradient {
            GradientStop { position: 0; color: "white" }
            GradientStop { position: 1 - Math.min(0.5, 32 / Math.max(1, list.height)); color: "white" }
            GradientStop { position: 1; color: "transparent" }
        }
    }

    NumberAnimation {
        id: scroll
        target: list; property: "contentY"
        duration: 125; easing.type: Easing.OutCubic
    }
    // Accept wheel events on the pinned message as well as on older rows.
    WheelHandler {
        parent: thread.holder
        target: null
        enabled: thread.enabled && (thread.overflow || list.contentY > list.originY)
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: event => {
            const pixel = event.pixelDelta.y;
            const delta = pixel || event.angleDelta.y * 64 / 120;
            if (!delta) return;
            const base = !pixel && scroll.running ? scroll.to : list.contentY;
            scroll.stop();
            const dest = Math.max(list.originY, Math.min(thread.end, base - delta));
            if (pixel || thread.holder.reduced) list.contentY = dest;
            else { scroll.to = dest; scroll.start(); }
            event.accepted = true;
        }
    }
}
