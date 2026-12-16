import QtQuick
import QtQuick.Layouts
import qs.common
import qs.services
import qs.widgets

// Dynamic exact-week Swiss calendar (inspired by Folio's sheet calendar).
// Only renders 5 rows when the month fits in 5 weeks; solid inverted today cell.
ColumnLayout {
    id: root

    property int year: Time.now.getFullYear()
    property int month: Time.now.getMonth()

    function shift(delta) {
        const d = new Date(year, month + delta, 1);
        year = d.getFullYear();
        month = d.getMonth();
    }

    function reset() {
        year = Time.now.getFullYear();
        month = Time.now.getMonth();
    }

    readonly property var cells: {
        const first = new Date(year, month, 1);
        const offset = (first.getDay() + 6) % 7;
        const daysInMonth = new Date(year, month + 1, 0).getDate();
        const totalCells = Math.ceil((offset + daysInMonth) / 7) * 7;
        const out = [];
        for (let i = 0; i < totalCells; i++) {
            const d = new Date(year, month, 1 - offset + i);
            out.push({
                "day": d.getDate(),
                "inMonth": d.getMonth() === month,
                "today": d.toDateString() === Time.now.toDateString()
            });
        }
        return out;
    }

    spacing: 8

    RowLayout {
        Layout.fillWidth: true
        spacing: 12

        Small {
            Layout.fillWidth: true
            link: true
            lit: true
            text: Qt.formatDate(new Date(root.year, root.month, 1), "MMMM yyyy")
            onPressed: root.reset()
        }

        Small {
            link: true
            lit: false
            text: "‹"
            font.pixelSize: Theme.fontLg
            Accessible.name: "Previous month"
            onPressed: root.shift(-1)
        }

        Small {
            link: true
            lit: false
            text: "›"
            font.pixelSize: Theme.fontLg
            Accessible.name: "Next month"
            onPressed: root.shift(1)
        }
    }

    GridLayout {
        Layout.fillWidth: true
        columns: 7
        rowSpacing: 2
        columnSpacing: 2

        Repeater {
            model: ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]

            Text {
                required property string modelData
                required property int index

                Layout.fillWidth: true
                Layout.preferredHeight: 20
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                text: modelData
                font.family: Theme.fontMono
                font.pixelSize: Theme.fontXs
                font.letterSpacing: 0.4
                color: index >= 5 ? Theme.accent : Theme.textMuted
                renderType: Text.NativeRendering
            }
        }

        Repeater {
            model: root.cells

            Item {
                required property var modelData

                Layout.fillWidth: true
                Layout.preferredHeight: 26

                Rectangle {
                    anchors.centerIn: parent
                    width: 24
                    height: 22
                    color: parent.modelData.today ? Theme.textStrong : "transparent"
                }

                Text {
                    anchors.centerIn: parent
                    text: parent.modelData.day
                    font.family: Theme.fontMono
                    font.pixelSize: Theme.fontSm
                    font.features: ({ "tnum": 1 })
                    font.weight: parent.modelData.today ? Font.Bold : Font.Normal
                    color: parent.modelData.today ? Theme.bg : parent.modelData.inMonth ? Theme.text : Theme.alpha(Theme.textMuted, 0.45)
                    renderType: Text.NativeRendering
                }
            }
        }
    }

    WheelHandler {
        onWheel: event => root.shift(event.angleDelta.y > 0 ? -1 : 1)
    }
}
