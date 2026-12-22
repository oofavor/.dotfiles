import QtQuick
import qs.common
import qs.services

ShaderEffect {
    id: picture

    property bool live: true
    property real elapsed: 0
    property real clock: 0
    property real gale: Media.playing ? 1 : 0
    property real reach: 0
    property real stir: 0
    property real pointerX: 0
    property real pointerY: 0
    property point pointer: Qt.point(pointerX, pointerY)
    property size size: Qt.size(640, Math.max(1, Math.round(640 * height / Math.max(1, width))))
    property color ink: Theme.mix(Theme.bg, Theme.fg, Theme.paper ? 0.44 : 0.50)
    property color paper: Theme.bg

    function disturb() {
        settle.restart();
    }

    visible: GraphicsInfo.api !== GraphicsInfo.Software
    fragmentShader: Qt.resolvedUrl("../shaders/Wind.frag.qsb")
    // Shade once per dot and keep the grid sharp at desktop resolution.
    layer.enabled: true
    layer.textureSize: size
    layer.smooth: false

    Behavior on gale {
        enabled: picture.live && !Theme.reduceMotion
        NumberAnimation { duration: 2500; easing.type: Easing.InOutSine }
    }
    Behavior on reach {
        enabled: !Theme.reduceMotion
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
        interval: Theme.onBattery ? 100 : 40
        running: picture.live && picture.visible && picture.opacity > 0 && !Theme.reduceMotion
        repeat: true
        onTriggered: {
            // Integrate speed rather than scaling absolute time: gusts never jump the field.
            const dt = interval / 1000;
            const t = picture.clock;
            const breeze = 0.50 + 0.26 * Math.sin(t * 0.171) + 0.16 * Math.sin(t * 0.397 + 1.8)
                          + 0.08 * Math.sin(t * 0.073 - 1.2);
            picture.elapsed += dt * (0.32 + 1.65 * breeze * breeze) * (1 + 0.46 * picture.gale);
            picture.clock += dt;
        }
    }
}
