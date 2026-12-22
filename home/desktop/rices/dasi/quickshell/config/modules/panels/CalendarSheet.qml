import QtQuick
import Quickshell
import qs.common
import qs.services
import qs.widgets
import "../../common/RailLogic.js" as RailLogic

Item {
    id: root

    property date selected: Time.now
    readonly property string isoDate: Qt.formatDate(selected, "yyyy-MM-dd")
    readonly property var weeks: RailLogic.monthWeeks(selected.getFullYear(), selected.getMonth(), 1, Time.now)
    readonly property int cell: Math.min(34, Math.max(26, Math.floor((heightBudget - 130) / 6)))
    property real heightBudget: 360
    implicitHeight: body.implicitHeight
    onSelectedChanged: copied.stop()

    function today() { selected = Time.now; }
    function shift(delta) { selected = RailLogic.shiftMonth(selected, delta); }
    function move(days) {
        selected = new Date(selected.getFullYear(), selected.getMonth(), selected.getDate() + days, 12);
    }
    function copyDate() {
        Quickshell.clipboardText = isoDate;
        copied.restart();
    }
    Timer { id: copied; interval: 1400 }

    Column {
        id: body
        width: parent.width
        spacing: 10
        Item {
            width: parent.width
            height: 32
            Small {
                anchors.left: parent.left
                anchors.right: nav.left
                anchors.verticalCenter: parent.verticalCenter
                link: true
                font.family: Theme.mono ? Theme.fontSans : Theme.fontSerif
                font.pixelSize: Theme.mono ? 19 : 23
                font.capitalization: Font.MixedCase
                text: Qt.formatDate(root.selected, "MMMM yyyy")
                tooltip: "Today · Home"
                Accessible.name: text + ", return to today"
                onPressed: root.today()
            }
            Row {
                id: nav
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6
                Repeater {
                    model: [-1, 1]
                    Small {
                        required property int modelData
                        width: 28
                        height: 28
                        link: true
                        lit: hovered || activeFocus
                        horizontalAlignment: Text.AlignHCenter
                        text: modelData < 0 ? "‹" : "›"
                        font.pixelSize: 20
                        Accessible.name: modelData < 0 ? "Previous month" : "Next month"
                        onPressed: root.shift(modelData)
                    }
                }
            }
        }
        Grid {
            id: grid
            width: parent.width
            columns: 8
            readonly property int pitch: Math.floor((width - 30) / 7)
            Repeater {
                model: ["Wk", "Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                Small {
                    required property int index
                    required property string modelData
                    width: index ? grid.pitch : 30
                    height: 24
                    horizontalAlignment: Text.AlignHCenter
                    lit: false
                    text: modelData
                }
            }
            Repeater {
                model: root.weeks.length * 8
                Item {
                    id: dateCell
                    required property int index
                    readonly property int col: index % 8
                    readonly property var week: root.weeks[Math.floor(index / 8)]
                    readonly property var day: col && week ? week.days[col - 1] : null
                    readonly property bool chosen: !!day?.inMonth && day.day === root.selected.getDate()
                    readonly property bool weekend: col >= 6
                    width: col ? grid.pitch : 30
                    height: root.cell
                    Accessible.role: day ? Accessible.Button : Accessible.StaticText
                    Accessible.name: day ? Qt.formatDate(new Date(root.selected.getFullYear(), root.selected.getMonth() + offset, day.day), "dddd, d MMMM yyyy") : "Week " + week?.week
                    Accessible.selected: chosen
                    Accessible.onPressAction: pick()
                    readonly property int offset: day?.inMonth ? 0 : day?.day > 15 ? -1 : 1
                    function pick() {
                        if (day) root.selected = new Date(root.selected.getFullYear(), root.selected.getMonth() + offset, day.day, 12);
                    }
                    Rectangle {
                        anchors.centerIn: parent
                        width: Math.min(30, parent.width - 2, parent.height - 2)
                        height: width
                        radius: Theme.radiusSm
                        color: dateCell.chosen ? Theme.textStrong : hit.containsMouse ? Theme.accentMedium : "transparent"
                        border.width: dateCell.day?.today && !dateCell.chosen ? 1 : 0
                        border.color: Theme.dim
                    }
                    Text {
                        anchors.centerIn: parent
                        text: dateCell.day ? dateCell.day.day : dateCell.week?.week ?? ""
                        font.family: Theme.fontMono
                        font.pixelSize: dateCell.col ? 13 : 11
                        color: dateCell.chosen ? Theme.bg : !dateCell.day?.inMonth ? Theme.dim
                            : dateCell.weekend ? Theme.secondary : Theme.fg
                        font.weight: dateCell.chosen ? Font.Bold : Font.Normal
                    }
                    MouseArea {
                        id: hit
                        anchors.fill: parent
                        enabled: !!dateCell.day
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: dateCell.pick()
                    }
                }
            }
        }
        Rectangle { width: parent.width; height: 1; color: Theme.hairline }
        Item {
            height: 26
            width: parent.width
            Small {
                anchors.verticalCenter: parent.verticalCenter
                text: root.isoDate
                font.pixelSize: 13
            }
            Small {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                link: true
                lit: copied.running || hovered
                text: copied.running ? "Copied" : "Enter  /  Copy"
                onPressed: root.copyDate()
            }
        }
    }
    WheelHandler {
        onWheel: event => {
            if (event.angleDelta.y) root.shift(event.angleDelta.y > 0 ? -1 : 1);
        }
    }
}
