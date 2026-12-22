import QtQuick
import QtQuick.Controls
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic
import "WindowList.js" as Windows

FocusScope {
    id: root
    property bool open: false
    property string desk: ""
    property var selected: null
    readonly property var rows: open ? Windows.collect(Niri.windows, Niri.workspaces, Niri.namedSlots,
        Niri.focusOrder, Niri.focusedWindowId, Privacy.screen,
        app => Logic.proper(Niri.appEntry(app)?.name || app)) : []
    readonly property var desks: Windows.desks(rows)
    readonly property var matches: Windows.filter(rows, query.text, desk)
    readonly property bool split: Theme.mono && width >= 980 && width < height * 3.2
    readonly property int pitch: body.width < 478 ? 64 : 56
    readonly property int capacity: Math.max(1, Math.min(9, Math.floor((height - 208) / pitch)))
    readonly property int position: matches.length ? Math.max(0, matches.findIndex(r => r.id === selected)) : -1
    visible: open
    enabled: open
    focus: open
    onOpenChanged: {
        desk = "";
        selected = null;
        query.clear();
        if (open) query.forceActiveFocus();
    }
    onDesksChanged: if (!desks.includes(desk)) desk = ""
    function step(n) {
        const count = matches.length;
        if (count) selected = matches[(position + n + count) % count].id;
    }
    function chooseDesk(name) {
        desk = name;
        selected = null;
        query.forceActiveFocus();
    }
    function cycle(n) {
        chooseDesk(desks[(desks.indexOf(desk) + n + desks.length) % desks.length]);
    }
    function activate(row) {
        if (!open || !row || !Niri.windows[row.id]) return;
        const id = row.id;
        Panels.close();
        Niri.focusWindow(id);
    }

    MouseArea { anchors.fill: parent; onClicked: Panels.close() }
    // A still detail of the wind field. No screenshots of running apps.
    Item {
        visible: root.split
        anchors.right: parent.right
        width: Math.floor(parent.width * 0.36)
        height: parent.height
        clip: true
        Picture {
            live: false
            gale: 0
            height: parent.height
            width: height * 2
            x: Math.round(parent.width / 2 - width * 0.618)
        }
        Rectangle { width: 1; height: parent.height; color: Theme.hairline }
    }
    Item {
        id: body
        readonly property int available: root.split ? parent.width * 0.64 : parent.width
        width: Math.floor(Math.min(800, available - Math.min(136, available * 0.14)))
        x: Math.round((available - width) / 2)
        anchors.verticalCenter: parent.verticalCenter
        height: 156 + Math.min(root.capacity, Math.max(4, root.rows.length)) * root.pitch
        MouseArea { anchors.fill: parent; onClicked: query.forceActiveFocus() }

        Row {
            id: tabs
            spacing: 22
            visible: implicitWidth + countLabel.width + 24 <= body.width
            Repeater {
                model: root.desks
                Small {
                    required property string modelData
                    height: 30
                    text: modelData || "All desks"
                    link: root.desks.length > 1
                    active: root.desk === modelData
                    lit: active
                    Accessible.selected: active
                    onPressed: root.chooseDesk(modelData)
                }
            }
        }
        Small {
            visible: !tabs.visible
            height: 30
            text: (root.desk || "All desks") + "   /   Tab"
            link: true
            width: parent.width - countLabel.width - 24
            Accessible.name: "Filter by workspace: " + (root.desk || "All desks")
            onPressed: root.cycle(1)
        }
        Small {
            id: countLabel
            height: 30
            anchors.right: parent.right
            text: Privacy.screen ? "Titles hidden" : root.matches.length + (root.matches.length === 1 ? " window" : " windows")
            lit: false
        }
        TextInput {
            id: query
            width: parent.width
            y: 34
            height: 55
            clip: true
            focus: true
            selectByMouse: true
            color: Theme.textStrong
            selectionColor: Theme.accent
            selectedTextColor: Theme.bg
            verticalAlignment: TextInput.AlignVCenter
            font.family: Theme.fontSans
            font.pixelSize: body.width >= 500 ? 30 : 23
            Accessible.name: "Find a window"
            Accessible.description: root.matches[root.position]?.title || "No matches"
            onTextChanged: root.selected = null
            Text {
                anchors.verticalCenter: parent.verticalCenter
                leftPadding: 5
                visible: !query.text && !query.preeditText
                text: "Find a window"
                color: Theme.dim
                font: query.font
            }
            Keys.onPressed: event => {
                if (inputMethodComposing) return;
                const ctrl = event.modifiers & Qt.ControlModifier;
                const k = event.key;
                if (k === Qt.Key_Escape) {
                    if (text) clear();
                    else if (root.desk) root.chooseDesk("");
                    else Panels.close();
                } else if (k === Qt.Key_Tab || k === Qt.Key_Backtab)
                    root.cycle(k === Qt.Key_Backtab || (event.modifiers & Qt.ShiftModifier) ? -1 : 1);
                else if (k === Qt.Key_Down || (ctrl && k === Qt.Key_J)) root.step(1);
                else if (k === Qt.Key_Up || (ctrl && k === Qt.Key_K)) root.step(-1);
                else if (k === Qt.Key_Return || k === Qt.Key_Enter) {
                    if (!event.isAutoRepeat) root.activate(root.matches[root.position]);
                } else return;
                event.accepted = true;
            }
        }
        Rectangle { y: 94; height: 1; width: parent.width; color: Theme.hairline }
        Small {
            y: 130
            width: parent.width
            visible: !root.matches.length
            text: !root.rows.length ? "No open windows" : "No matches   /   Esc to reset"
        }
        ListView {
            id: list
            anchors { top: parent.top; topMargin: 106; bottom: footer.top; bottomMargin: 12 }
            width: parent.width
            clip: true
            model: root.matches
            currentIndex: root.position
            highlightMoveDuration: Theme.reduceMotion ? 0 : Theme.durFast
            boundsBehavior: Flickable.StopAtBounds
            snapMode: ListView.SnapToItem
            ScrollBar.vertical: ScrollBar { width: 3; policy: list.contentHeight > list.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff }
            delegate: Rectangle {
                id: row
                required property int index
                required property var modelData
                readonly property bool chosen: index === root.position
                width: list.width
                height: root.pitch
                color: chosen ? (Theme.mono ? Theme.panelBg : Theme.accentMedium) : hover.hovered ? Theme.bgAlt : "transparent"
                Accessible.role: Accessible.ListItem
                Accessible.name: [modelData.title, modelData.app, modelData.desk, modelData.location].join(", ")
                Accessible.selected: chosen
                Accessible.onPressAction: root.activate(modelData)
                Rectangle { width: 2; height: parent.height; color: Theme.barFocus; visible: row.chosen }
                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 15
                    anchors.right: location.left
                    anchors.rightMargin: 16
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 3
                    Text {
                        text: row.modelData.title
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        width: parent.width
                        font.family: Theme.fontSans
                        font.pixelSize: 15
                        color: row.chosen ? Theme.textStrong : Theme.text
                    }
                    Small {
                        width: parent.width
                        text: [row.modelData.app !== row.modelData.title ? row.modelData.app : "", row.modelData.desk,
                            row.modelData.current ? "Current" : ""].filter(Boolean).join("   /   ")
                        lit: false
                    }
                }
                Small {
                    id: location
                    anchors.right: parent.right
                    anchors.rightMargin: 16
                    anchors.verticalCenter: parent.verticalCenter
                    text: body.width < 478 ? (row.chosen ? "↵" : "") : row.modelData.location
                    lit: row.chosen
                }
                HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: root.activate(row.modelData) }
            }
        }
        Small {
            id: footer
            anchors.bottom: parent.bottom
            height: 38
            width: parent.width
            lit: false
            text: !root.matches.length ? "Esc  Back" : width < 410 ? "↑ ↓  Select    ↵  Focus    Esc  Back"
                : "↑ ↓  Select     ↵  Focus     Esc  Back" + (root.desks.length > 1 ? "     Tab  Desk" : "")
            Rectangle { width: parent.width; height: 1; color: Theme.hairline }
        }
    }
}
