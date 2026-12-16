import QtQuick
import qs.common
import qs.services
import qs.widgets
import "../../common/Logic.js" as Logic

DotView {
    id: numeral

    onHereChanged: scatter.restart()

    Item {
        id: shape
        width: numeral.cols
        height: numeral.rows

        Text {
            id: figure
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.verticalCenter: parent.verticalCenter
            anchors.verticalCenterOffset: 14
            text: numeral.here || "1"
            color: "#ffffff"
            font.family: Theme.fontSerif
            font.pixelSize: (numeral.here || "1").length > 2 ? 150 : 300
        }
    }

    ShaderEffect {
        id: weather
        property var mask: ShaderEffectSource {
            sourceItem: shape
            hideSource: true
            smooth: false
            textureSize: numeral.dots
        }
        property real time: 0
        property real clock: 0
        property real reach: mouse.containsMouse ? 1 : 0
        property real stir: 0
        property real burst: 0
        property real pointerX: mouse.mouseX / numeral.dot
        property real pointerY: mouse.mouseY / numeral.dot
        property point pointer: Qt.point(pointerX, pointerY)
        property size size: numeral.dots
        property color ink: Theme.fg
        property color paper: Theme.bg
        property color low: Theme.purple
        property color high: Theme.yellow
        property real colour: Theme.colour ? 1 : 0
        anchors.fill: parent
        fragmentShader: Qt.resolvedUrl("../../shaders/Numeral.frag.qsb")

        Behavior on reach {
            NumberAnimation { duration: 500; easing.type: Easing.OutCubic }
        }
        Behavior on pointerX {
            SmoothedAnimation { velocity: 520 }
        }
        Behavior on pointerY {
            SmoothedAnimation { velocity: 520 }
        }

        NumberAnimation {
            id: settle
            target: weather
            property: "stir"
            from: 1
            to: 0
            duration: 1600
            easing.type: Easing.OutQuad
        }

        NumberAnimation {
            id: scatter
            target: weather
            property: "burst"
            from: 1
            to: 0
            duration: 900
            easing.type: Easing.OutCubic
        }

        Timer {
            interval: Theme.tick
            running: numeral.live && numeral.visible && !Theme.reduceMotion
            repeat: true
            onTriggered: {
                weather.time += Theme.step * (Media.playing ? 2.4 : 1);
                weather.clock += Theme.step;
            }
        }
    }

    Rectangle {
        x: said.x - 10
        y: said.y - 8
        width: said.width + 20
        height: said.height + 16
        color: Theme.bg
    }

    Column {
        id: said
        x: (numeral.cols / 2 + Math.max(70, figure.width / 2 + 26)) * numeral.dot
        y: (numeral.rows / 2 - 26) * numeral.dot
        spacing: 6

        Small {
            text: "desk " + (/^\d+$/.test(numeral.here) ? Logic.count(Number(numeral.here)) : numeral.here)
        }
        Small {
            lit: false
            text: {
                const seen = FolioState.lastSeen[numeral.here];
                return seen ? "last used " + Logic.ago(Date.now() - seen) + " ago" : "not used today";
            }
        }
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        onPositionChanged: settle.restart()
        onClicked: Panels.open("launcher", numeral.screen?.name ?? "")
    }
}
