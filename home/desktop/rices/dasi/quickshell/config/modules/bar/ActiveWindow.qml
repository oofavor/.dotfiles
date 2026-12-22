import QtQuick
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

// Clean deduplicated active window readout on the left of the top rail.
// Click opens launcher; right-click toggles Niri overview; scroll cycles Niri columns.
Item {
    id: root

    property string output: ""
    property string screenName: ""
    property real maxWidth: 380

    readonly property var workspace: Niri.workspacesOn(output).find(w => w.is_active) ?? null
    readonly property var window: workspace?.active_window_id != null ? Niri.windows[workspace.active_window_id] ?? null : null
    readonly property var entry: window ? Niri.appEntry(window.app_id) : null
    readonly property var parts: window ? Logic.inFocus(entry?.name || window.app_id || "", Privacy.screen ? "" : window.title || "") : ["", ""]
    readonly property string appLabel: parts[0]
    readonly property string titleLabel: parts[1]
    readonly property var cols: workspace ? Niri.columnsOn(workspace.id) : ({ total: 0, active: -1 })

    implicitWidth: Math.min(maxWidth, Math.max(window ? contentRow.implicitWidth : 54, 48))
    implicitHeight: Theme.barHeight
    Accessible.role: Accessible.Button
    Accessible.name: appLabel ? appLabel + ", open search" : "Open search"
    Accessible.onPressAction: Panels.toggle("launcher", screenName)
    clip: true

    Timer {
        id: scrollCooldown
        interval: 140
    }

    Row {
        id: contentRow
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        spacing: 10

        Small {
            id: appWord
            anchors.verticalCenter: parent.verticalCenter
            lit: root.window !== null
            text: root.window ? root.appLabel : (area.containsMouse ? "LAUNCH" : "")
            visible: text !== ""
            width: Math.min(implicitWidth, Math.max(60, root.maxWidth * 0.45))
        }

        Small {
            anchors.verticalCenter: parent.verticalCenter
            visible: area.containsMouse && root.titleLabel !== "" && root.maxWidth - appWord.width > 80
            lit: false
            text: root.titleLabel
            width: Math.min(implicitWidth, Math.max(0, root.maxWidth - appWord.width - 12))
        }
    }

    Rectangle {
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 4
        width: area.containsMouse ? Math.min(root.width, Math.max(appWord.width, contentRow.implicitWidth)) : 0
        height: 1
        color: Theme.fg

        Behavior on width {
            NumberAnimation { duration: Theme.reduceMotion ? 0 : 150; easing.type: Easing.OutCubic }
        }
    }

    Tooltip {
        hoverSource: area
        text: root.window
            ? root.appLabel + (root.cols.total > 1 && root.cols.active >= 0 ? " · Column " + (root.cols.active + 1) + "/" + root.cols.total : "") + "\nMiddle-click for window index"
            : ""
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        cursorShape: Qt.PointingHandCursor
        onClicked: mouse => {
            if (mouse.button === Qt.RightButton)
                Niri.toggleOverview();
            else if (mouse.button === Qt.MiddleButton)
                Panels.toggle("index", root.screenName);
            else
                Panels.toggle("launcher", root.screenName);
        }
        onWheel: wheel => {
            if (scrollCooldown.running || !root.window || (!wheel.angleDelta.x && !wheel.angleDelta.y))
                return;
            scrollCooldown.restart();
            if (wheel.angleDelta.y > 0 || wheel.angleDelta.x < 0)
                Niri.focusColumnLeft();
            else
                Niri.focusColumnRight();
        }
    }
}
