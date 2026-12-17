import QtQuick
import QtQuick.Layouts
import qs.common
import qs.services
import qs.widgets
import "../../common/RailLogic.js" as RailLogic

Item {
    id: root

    implicitHeight: body.implicitHeight

    property date month: new Date()
    readonly property var weeks: RailLogic.monthWeeks(month.getFullYear(), month.getMonth(), 1, Time.now)

    function shift(delta) {
        month = new Date(month.getFullYear(), month.getMonth() + delta, 1);
    }

    ColumnLayout {
        id: body
        width: parent.width
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 10

            Small {
                Layout.fillWidth: true
                link: true
                lit: true
                font.family: Theme.fontSerif
                font.weight: Font.Normal; font.pixelSize: 30
                font.italic: true
                font.capitalization: Font.MixedCase
                text: Qt.formatDate(root.month, "MMMM yyyy")
                tooltip: "Return to today"
                onPressed: root.month = new Date()
            }

            Small {
                link: true
                lit: false
                text: "‹"
                font.pixelSize: 20
                Layout.preferredWidth: 24
                horizontalAlignment: Text.AlignHCenter
                Accessible.name: "Previous month"
                onPressed: root.shift(-1)
            }

            Small {
                link: true
                lit: false
                text: "›"
                font.pixelSize: 20
                Layout.preferredWidth: 24
                horizontalAlignment: Text.AlignHCenter
                Accessible.name: "Next month"
                onPressed: root.shift(1)
            }
        }

        // Weekday header + ISO week gutter
        GridLayout {
            Layout.fillWidth: true
            columns: 8
            rowSpacing: 4
            columnSpacing: 4

            Item { Layout.preferredWidth: 22; Layout.preferredHeight: 18 }

            Repeater {
                model: ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
                Small {
                    required property string modelData
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    lit: false
                    font.pixelSize: Theme.fontSm
                    text: modelData
                }
            }

            Repeater {
                model: root.weeks.length * 8

                Item {
                    required property int index
                    readonly property int row: Math.floor(index / 8)
                    readonly property int col: index % 8
                    readonly property var weekObj: root.weeks[row]
                    readonly property var dayObj: col > 0 ? weekObj.days[col - 1] : null

                    Layout.fillWidth: col > 0
                    Layout.preferredWidth: col === 0 ? 22 : 24
                    Layout.preferredHeight: 26

                    Rectangle {
                        visible: dayObj?.today ?? false
                        anchors.centerIn: parent
                        width: 28
                        height: 24
                        radius: Theme.radiusSm
                        color: Theme.accentMedium
                    }

                    Text {
                        anchors.centerIn: parent
                        text: col === 0 ? ("W" + weekObj.week) : String(dayObj.day)
                        font.family: Theme.fontMono
                        font.pixelSize: col === 0 ? Theme.fontXs : Theme.fontMd
                        font.features: ({ "tnum": 1 })
                        color: col === 0 ? Theme.dim
                            : dayObj.today ? Theme.accent
                            : dayObj.inMonth ? Theme.fg
                            : Theme.dim
                        renderType: Text.NativeRendering
                    }
                }
            }
        }

    }

    WheelHandler {
        onWheel: event => {
            if (event.angleDelta.y !== 0)
                root.shift(event.angleDelta.y > 0 ? -1 : 1);
        }
    }
}
