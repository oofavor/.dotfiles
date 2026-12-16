import QtQuick
import qs.common
import qs.services
import "../common/Logic.js" as Logic

ShaderEffect {
    id: picture

    property date now: Time.now
    property bool live: true
    readonly property var sky: Logic.sky(now, "50")

    property real time: 0
    property real clock: 0
    property real progress: sky.progress
    property real light: sky.light
    property real phase: sky.phase
    property real gale: Media.playing ? 1 : 0
    property real reach: 0
    property real stir: 0
    property real pointerX: 0
    property real pointerY: 0
    property point pointer: Qt.point(pointerX, pointerY)
    property size size: Qt.size(640, Math.max(1, Math.round(640 * height / Math.max(1, width))))
    property color ink: Theme.mix(Theme.bg, Theme.fg, Theme.paper ? 0.44 : 0.50)
    property color paper: Theme.bg
    property color low: Theme.blue
    property color high: Theme.cyan
    property real colour: Theme.colour ? 1 : 0

    function disturb() {
        settle.restart();
    }

    visible: GraphicsInfo.api !== GraphicsInfo.Software
    fragmentShader: Qt.resolvedUrl("../shaders/Picture.frag.qsb")

    Behavior on light {
        NumberAnimation { duration: 4000 }
    }
    Behavior on gale {
        NumberAnimation { duration: 2500; easing.type: Easing.InOutSine }
    }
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
        target: picture
        property: "stir"
        from: 1
        to: 0
        duration: 1600
        easing.type: Easing.OutQuad
    }

    Timer {
        interval: Theme.tick
        running: picture.live && picture.visible && picture.opacity > 0 && !Theme.reduceMotion
        repeat: true
        onTriggered: {
            picture.time += Theme.step * (1 + 1.4 * picture.gale);
            picture.clock += Theme.step;
        }
    }
}
