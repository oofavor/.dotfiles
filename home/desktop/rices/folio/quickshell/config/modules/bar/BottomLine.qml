import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.common
import qs.services
import qs.widgets

PanelWindow {
    id: line

    required property var modelData

    readonly property bool isPrimary: modelData === (Quickshell.screens.find(s => s.name === Niri.focusedOutput) ?? Quickshell.screens[0])
    readonly property var note: (isPrimary && Notifs.popups.length > 0 && !Panels.inDashboard) ? Notifs.popups[0] : null
    screen: modelData
    visible: note !== null
    anchors {
        right: true
        bottom: true
    }
    margins { right: Theme.barSide; bottom: Theme.barSide }
    implicitWidth: Math.min(390, modelData.width - 2 * Theme.barSide)
    implicitHeight: card.implicitHeight + 2
    exclusiveZone: 0
    exclusionMode: ExclusionMode.Ignore
    color: "transparent"

    WlrLayershell.namespace: "qs-notifications"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.None

    // Auto-expire non-critical live notice after 6s (unless hovered).
    Timer {
        running: line.note !== null && !card.hovered && !card.critical
        interval: {
            const t = line.note?.expireTimeout ?? 0;
            return t > 0 ? Math.max(3000, Math.min(12000, t * 1000)) : 6000;
        }
        onTriggered: {
            if (line.note)
                Notifs.removePopup(line.note);
        }
    }

    onNoteChanged: {
        if (note)
            arrive.restart();
    }

    Rectangle {
        id: arrivedPlate
        anchors.fill: parent
        radius: Theme.radiusLg
        color: Theme.bg
        border.color: card.critical ? Theme.barAlert : Theme.hairline
        NotificationCard {
            id: card
            anchors.centerIn: parent
            width: parent.width - 2
            popup: true
            notification: line.note
        }
        NumberAnimation {
            id: arrive
            target: arrivedPlate
            property: "opacity"
            from: 0
            to: 1
            duration: Theme.reduceMotion ? 0 : Theme.durFast
        }
    }
}
