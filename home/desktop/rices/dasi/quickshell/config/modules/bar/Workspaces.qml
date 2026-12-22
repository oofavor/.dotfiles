import QtQuick
import qs.common
import qs.services

// Dead-center dynamic Dasi workspace strip (exact seg6 TopLine aesthetic).
// with a gliding 1px underline (or segmented hairline column pips when >1 Niri columns exist).
Item {
    id: root

    property string output: ""
    required property real maxWidth
    readonly property int tabGap: Theme.mono ? 21 : 16
    readonly property int keyGap: Theme.mono ? 6 : 2
    // Budget the whole row. Dividing the remaining width by the number of tabs
    // truncated long names even when shorter neighbors had space left over.
    FontMetrics {
        id: metrics
        font.family: Theme.fontMono
        font.pixelSize: Theme.fontTechnical
        font.weight: Font.Medium
        font.letterSpacing: 0.4
    }
    function label(ws) {
        if (ws?.name && namedSlots[ws.name]) return namedSlots[ws.name].label;
        return ws && Niri.windowsOn(ws.id).length ? DasiState.deskLabelForWorkspace(ws) : ws?.name || "Desk";
    }
    readonly property bool compact: {
        let want = Math.max(0, visibleWorkspaces.length - 1) * tabGap;
        for (const ws of visibleWorkspaces)
            want += keyGap + Math.ceil(metrics.advanceWidth("0" + label(ws).toUpperCase())) + 2;
        return want > maxWidth;
    }

    readonly property var namedSlots: Niri.namedSlots
    readonly property var allOnOutput: Niri.workspacesOn(output)
    readonly property bool hasNamed: allOnOutput.some(w => w.name && namedSlots[w.name])

    readonly property var visibleWorkspaces: {
        const out = [];
        for (let i = 0; i < allOnOutput.length; i++) {
            const ws = allOnOutput[i];
            const meta = ws.name ? (namedSlots[ws.name] ?? null) : null;
            const wins = Niri.windowsOn(ws.id);
            if (meta !== null || ws.is_active || ws.is_urgent || wins.length > 0)
                out.push(ws);
        }
        return out;
    }

    readonly property int focusedIdx: {
        for (let i = 0; i < visibleWorkspaces.length; i++) {
            if (visibleWorkspaces[i].is_focused)
                return i;
        }
        for (let i = 0; i < visibleWorkspaces.length; i++) {
            if (visibleWorkspaces[i].is_active)
                return i;
        }
        return -1;
    }

    implicitWidth: deskRow.implicitWidth
    implicitHeight: Theme.barHeight

    Timer {
        id: wsScrollCooldown
        interval: 150
    }

    WheelHandler {
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: event => {
            if (wsScrollCooldown.running)
                return;
            if (event.angleDelta.y === 0)
                return;
            wsScrollCooldown.restart();
            Panels.close();
            if (event.angleDelta.y > 0)
                Niri.focusWorkspaceUp();
            else
                Niri.focusWorkspaceDown();
        }
    }

    Row {
        id: deskRow
        anchors.centerIn: parent
        spacing: root.compact ? 12 : root.tabGap

        // Integer model keeps delegate Items alive across focus changes so underlineHost
        // tracks the focused tab's x/width with zero stale-delegate glitches.
        Repeater {
            id: deskItems
            model: root.visibleWorkspaces.length

            Item {
                id: tab

                required property int index
                readonly property var ws: root.visibleWorkspaces[index] ?? null
                readonly property var meta: (ws && ws.name) ? (root.namedSlots[ws.name] ?? null) : null
                readonly property string keyLabel: meta ? meta.key : (root.hasNamed && !root.compact ? "·" : (ws ? String(ws.idx) : ""))
                readonly property bool active: ws ? ws.is_active : false
                readonly property bool focused: ws ? ws.is_focused : false
                readonly property bool urgent: ws ? (ws.is_urgent && !focused) : false
                readonly property var wins: ws ? Niri.windowsOn(ws.id) : []
                readonly property bool occupied: wins.length > 0
                readonly property real nameOffset: deskName.visible ? labelRow.x + deskName.x : 0
                readonly property real nameWidth: deskName.visible ? Math.min(deskName.width, deskName.paintedWidth) : width

                readonly property string displayName: root.label(ws)

                implicitWidth: Math.max(12, labelRow.implicitWidth)
                Accessible.role: Accessible.Button
                Accessible.name: keyLabel + " " + displayName
                Accessible.selected: active
                Accessible.onPressAction: activate()
                function activate() {
                    if (!ws) return;
                    Panels.close();
                    Niri.focusWorkspace(ws.id);
                }
                implicitHeight: Theme.barHeight

                Row {
                    id: labelRow
                    anchors.centerIn: parent
                    spacing: root.keyGap

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: tab.keyLabel
                        font.family: Theme.fontMono
                        font.pixelSize: Theme.mono || root.compact ? Theme.fontTechnical : 9
                        font.weight: Font.Medium
                        font.features: ({ "tnum": 1 })
                        color: tab.urgent ? Theme.barAlert
                            : (tab.focused || tab.active) ? Theme.barFocus
                            : Theme.dim
                        renderType: Text.NativeRendering
                    }

                    Text {
                        id: deskName
                        visible: !root.compact
                        anchors.verticalCenter: parent.verticalCenter
                        text: tab.displayName
                        font.family: Theme.fontMono
                        font.pixelSize: Theme.fontTechnical
                        font.capitalization: Font.AllUppercase
                        font.weight: Font.Medium
                        font.letterSpacing: 0.4
                        color: tab.urgent ? Theme.barAlert
                            : (tab.focused || tab.active) ? Theme.barFocus
                            : hover.containsMouse ? Theme.fg
                            : tab.occupied ? Theme.fg
                            : Theme.dim
                        renderType: Text.NativeRendering

                        Behavior on color {
                            ColorAnimation { duration: Theme.durFast }
                        }
                    }

                    Text {
                        visible: tab.urgent
                        anchors.verticalCenter: parent.verticalCenter
                        text: "·"
                        font.family: Theme.fontMono
                        font.pixelSize: Theme.fontMd
                        color: Theme.barAlert
                        renderType: Text.NativeRendering
                    }
                }

                MouseArea {
                    id: hover
                    anchors.fill: parent
                    anchors.leftMargin: -6
                    anchors.rightMargin: -6
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: tab.activate()
                }
            }
        }
    }

    // Active desk indicator: glides smoothly as a 1px underline for 1 column,
    // or splits into whisper-quiet hairline column pips when >1 Niri columns exist
    // so off-screen windows left/right are immediately visible at a glance.
    Item {
        id: underlineHost
        readonly property Item under: (root.focusedIdx >= 0 && deskItems.count > root.focusedIdx)
            ? deskItems.itemAt(root.focusedIdx)
            : null
        readonly property var activeWs: root.focusedIdx >= 0 ? (root.visibleWorkspaces[root.focusedIdx] ?? null) : null
        readonly property var cols: {
            Niri.workspaces;
            Niri.windows;
            Niri.focusedWindowId;
            return activeWs ? Niri.columnsOn(activeWs.id) : ({ total: 0, active: -1 });
        }

        visible: under !== null
        x: Math.round(deskRow.x + (under ? under.x + under.nameOffset : 0))
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 4
        width: under ? Math.floor(under.nameWidth) : 0
        height: 2

        Behavior on x {
            NumberAnimation { duration: Theme.reduceMotion ? 0 : Theme.durMed; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.curveDecel }
        }
        Behavior on width {
            NumberAnimation { duration: Theme.reduceMotion ? 0 : Theme.durMed; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.curveDecel }
        }

        // Single-column / empty desk: clean continuous 1px underline
        Rectangle {
            visible: underlineHost.cols.total <= 1
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 1
            color: Theme.mono || underlineHost.under?.occupied ? Theme.barFocus : Theme.dim
        }

        // Multi-column Niri ribbon: segmented hairline ticks (bright = focused column, dim = off-screen siblings)
        Item {
            id: ticks
            readonly property int count: Math.min(underlineHost.cols.total, 8, Math.max(1, Math.floor((width + 2) / 4)))
            readonly property int first: Math.max(0, underlineHost.cols.active - count + 1)
            visible: underlineHost.cols.total > 1
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom

            Repeater {
                model: underlineHost.cols.total > 1 ? ticks.count : 0

                Rectangle {
                    required property int index
                    readonly property real pitch: (Math.floor(ticks.width) + 2) / Math.max(1, ticks.count)
                    readonly property bool isCurrent: index + ticks.first === underlineHost.cols.active
                    x: Math.round(index * pitch)
                    width: Math.round((index + 1) * pitch) - x - 2
                    height: isCurrent ? 2 : 1
                    anchors.bottom: parent.bottom
                    color: isCurrent ? Theme.barFocus : Theme.alpha(Theme.dim, 0.45)

                    Behavior on color {
                        ColorAnimation { duration: Theme.durFast }
                    }
                }
            }
        }
    }
}
