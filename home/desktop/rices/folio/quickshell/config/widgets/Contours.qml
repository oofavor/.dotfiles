import QtQuick
import qs.common

ShaderEffect {
    id: contours

    property bool live: true
    property real phase: 0
    readonly property real aspect: width / Math.max(1, height)
    readonly property color ink: Theme.fg

    visible: GraphicsInfo.api !== GraphicsInfo.Software
    fragmentShader: Qt.resolvedUrl("../shaders/Contours.frag.qsb")

    Timer {
        interval: 100
        repeat: true
        running: contours.live && contours.visible && !Theme.reduceMotion && !Theme.onBattery
        onTriggered: contours.phase = (contours.phase + 0.002) % (2 * Math.PI)
    }
}
