import QtQuick
import QtQuick.Controls
import qs.common
import qs.services
import qs.widgets
import "Shortcuts.js" as Index

// A lookup, not a second launcher. Only destinations marked with ↵ can be opened.
FocusScope {
    id: sheet
    property bool open: false
    property int group: 0
    readonly property var shortcuts: Index.entries(Generated.keys, Generated.workspaces)
    readonly property var matches: Index.find(shortcuts, query.text, group)
    readonly property bool wide: desk.width >= 700
    readonly property int rowHeight: desk.width < 525 ? 54 : 38
    readonly property bool runnable: matches[list.currentIndex]?.[3] != null

    visible: opacity > 0
    enabled: open
    opacity: open ? 1 : 0
    focus: open
    Behavior on opacity { NumberAnimation { duration: Theme.durFast } }

    function reset() {
        group = 0;
        query.clear();
        query.forceActiveFocus();
    }
    function selectGroup(i) {
        group = (i + Index.groups.length) % Index.groups.length;
        query.forceActiveFocus();
    }
    function step(n) {
        if (matches.length)
            list.currentIndex = Math.max(0, Math.min(matches.length - 1, list.currentIndex + n));
    }
    function run() {
        if (!runnable || !open) return;
        const route = matches[list.currentIndex][3];
        if (route === "calendar" || route === "index") Panels.open(route, Panels.output);
        else Panels.openLauncher(route);
    }
    onOpenChanged: if (open) reset()
    onMatchesChanged: {
        list.currentIndex = matches.length ? 0 : -1;
        list.positionViewAtBeginning();
    }

    MouseArea { anchors.fill: parent; onClicked: Panels.close() }
    Item {
        id: desk
        anchors.centerIn: parent
        width: Math.min(912, parent.width - Math.min(96, parent.width * 0.1))
        height: Math.min(626, parent.height - Math.min(96, parent.height * 0.14))
        MouseArea { anchors.fill: parent; onClicked: query.forceActiveFocus() }

        Row {
            id: categories
            anchors.left: parent.left
            anchors.top: parent.top
            spacing: 20
            Repeater {
                model: Index.groups
                Small {
                    required property int index
                    required property string modelData
                    visible: desk.width >= 418 || active
                    height: 28
                    text: modelData
                    active: sheet.group === index
                    activeColor: Theme.barFocus
                    link: true
                    lit: hovered
                    Accessible.selected: active
                    onPressed: sheet.selectGroup(index)
                }
            }
        }
        Small {
            anchors.right: parent.right
            anchors.verticalCenter: categories.verticalCenter
            visible: categories.width + width + 24 < desk.width
            lit: false
            text: "Tab  /  Filter"
        }
        TextInput {
            id: query
            anchors { top: categories.bottom; topMargin: 16; left: parent.left; right: tally.left; rightMargin: 18 }
            height: 48
            verticalAlignment: TextInput.AlignVCenter
            focus: true
            clip: true
            font.family: Theme.fontSans
            font.pixelSize: sheet.wide ? 26 : 20
            color: Theme.textStrong
            selectionColor: Theme.accent
            selectedTextColor: Theme.bg
            selectByMouse: true
            Accessible.name: "Find a keyboard shortcut"
            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                leftPadding: 4
                visible: !query.text && !query.preeditText
                text: "Find a shortcut"
                font: query.font
                color: Theme.dim
                elide: Text.ElideRight
            }
            Keys.onPressed: event => {
                const ctrl = event.modifiers & Qt.ControlModifier;
                const page = Math.max(1, Math.floor(list.height / sheet.rowHeight));
                if (event.key === Qt.Key_Escape) {
                    if (text || sheet.group) sheet.reset();
                    else Panels.close();
                } else if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) {
                    sheet.selectGroup(sheet.group + (event.key === Qt.Key_Backtab || (event.modifiers & Qt.ShiftModifier) ? -1 : 1));
                } else if (event.key === Qt.Key_Down || (ctrl && event.key === Qt.Key_J)) sheet.step(1);
                else if (event.key === Qt.Key_Up || (ctrl && event.key === Qt.Key_K)) sheet.step(-1);
                else if (event.key === Qt.Key_PageDown) sheet.step(page);
                else if (event.key === Qt.Key_PageUp) sheet.step(-page);
                else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                    if (!event.isAutoRepeat && !inputMethodComposing) sheet.run();
                } else return;
                event.accepted = true;
            }
        }
        Small {
            id: tally
            anchors.right: parent.right
            anchors.verticalCenter: query.verticalCenter
            text: sheet.matches.length + (sheet.matches.length === 1 ? " match" : " matches")
            lit: false
        }
        Rectangle {
            id: rule
            anchors.top: query.bottom
            anchors.topMargin: 10
            width: parent.width
            height: 1
            color: Theme.hairline
        }
        ListView {
            id: list
            anchors { left: parent.left; right: parent.right; top: rule.bottom; topMargin: 10 }
            height: Math.max(0, Math.floor((footer.y - y - 10) / sheet.rowHeight) * sheet.rowHeight)
            snapMode: ListView.SnapToItem
            model: sheet.matches
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            highlightMoveDuration: Theme.durFast
            keyNavigationEnabled: false
            ScrollBar.vertical: ScrollBar {
                width: 4
                policy: list.contentHeight > list.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                id: scroll
                padding: 1
                contentItem: Rectangle { implicitWidth: 2; color: scroll.pressed ? Theme.barFocus : Theme.dim }
                background: null
            }
            delegate: Item {
                id: row
                required property int index
                required property var modelData
                readonly property bool selected: ListView.isCurrentItem
                readonly property bool stacked: sheet.rowHeight > 40
                readonly property bool destination: modelData[3] != null
                width: ListView.view.width - 6
                height: sheet.rowHeight
                Accessible.role: destination ? Accessible.Button : Accessible.ListItem
                Accessible.name: modelData[1] + ", " + modelData[2]
                Accessible.selected: selected
                Accessible.onPressAction: { list.currentIndex = index; sheet.run(); }
                Rectangle {
                    anchors.fill: parent
                    color: row.selected ? Theme.surface : hit.containsMouse ? Theme.alpha(Theme.fg, 0.045) : "transparent"
                }
                Rectangle { visible: row.selected; width: 2; height: parent.height; color: Theme.barFocus }
                Small {
                    x: 16
                    visible: sheet.wide && (row.index === 0 || sheet.matches[row.index - 1]?.[0] !== row.modelData[0]
                        || (row.y >= list.contentY && row.y - list.contentY < row.height))
                    anchors.verticalCenter: parent.verticalCenter
                    text: Index.groups[row.modelData[0]]
                    lit: false
                }
                Text {
                    x: sheet.wide ? 138 : 14
                    y: row.stacked ? 5 : Math.round((row.height - height) / 2)
                    width: (row.stacked ? row.width - 32 : chord.x - 12) - x
                    font.family: Theme.fontSans
                    font.pixelSize: 14
                    elide: Text.ElideRight
                    text: row.modelData[1]
                    color: row.selected ? Theme.textStrong : Theme.fg
                }
                Small {
                    id: chord
                    x: row.stacked ? 14 : row.width - width - 46
                    y: row.stacked ? 29 : Math.round((row.height - height) / 2)
                    text: row.modelData[2]
                    color: row.selected ? Theme.barFocus : Theme.dim
                }
                Small {
                    anchors.right: parent.right
                    anchors.rightMargin: 14
                    anchors.verticalCenter: parent.verticalCenter
                    text: "↵"
                    visible: row.destination
                    lit: row.selected || hit.containsMouse
                }
                MouseArea {
                    id: hit
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: row.destination ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: {
                        list.currentIndex = row.index;
                        query.forceActiveFocus();
                        sheet.run();
                    }
                }
            }
        }
        Column {
            anchors.centerIn: list
            visible: !sheet.matches.length
            spacing: 12
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: "No matching shortcuts"
                font.family: Theme.fontSans
                font.pixelSize: 16
                color: Theme.fg
            }
            Small {
                anchors.horizontalCenter: parent.horizontalCenter
                text: "Clear filters"
                link: true
                lit: false
                onPressed: sheet.reset()
            }
        }
        Item {
            id: footer
            anchors.bottom: parent.bottom
            width: parent.width
            height: 36
            Rectangle { width: parent.width; height: 1; color: Theme.hairline }
            Small {
                anchors.bottom: parent.bottom
                text: sheet.runnable ? "↑ ↓  Select     ↵  Open" : "↑ ↓  Select"
                lit: false
            }
            Small {
                anchors.bottom: parent.bottom
                anchors.right: parent.right
                link: true
                lit: false
                text: query.text || sheet.group ? "Esc  Clear" : "Esc  Close"
                onPressed: query.text || sheet.group ? sheet.reset() : Panels.close()
            }
        }
    }
}
