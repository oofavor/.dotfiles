import QtQuick
import qs.common
import qs.widgets

// Panel surface that fades + slides in from the bar when `open` flips.
// Enter uses durMed with the decelerate curve; exit is shorter (durFast) since
// nobody waits to watch a panel leave. Reduced motion skips both effects.
PanelSurface {
    id: root

    property bool open: false
    // How far it slides in from; 0 for a plain fade.
    property real slideDistance: 10
    // Appear with no enter animation, for surfaces opened many times a day
    // (the launcher). The exit still fades.
    property bool instantOpen: false
    // Current slide-in offset, so PopoutRegion can follow it.
    readonly property real slide: slideIn.y

    readonly property real travel: Theme.reduceMotion ? 0 : slideDistance

    visible: opacity > 0
    enabled: open
    opacity: 0
    transform: Translate {
        id: slideIn
        y: -root.travel
    }

    states: State {
        name: "open"
        when: root.open
        PropertyChanges { target: root; opacity: 1 }
        PropertyChanges { target: slideIn; y: 0 }
    }

    transitions: [
        Transition {
            to: "open"
            NumberAnimation { target: root; property: "opacity"; duration: root.instantOpen || Theme.reduceMotion ? 0 : Theme.durMed; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.curveStandard }
            NumberAnimation { target: slideIn; property: "y"; duration: root.instantOpen || Theme.reduceMotion ? 0 : Theme.durMed; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.curveDecel }
        },
        Transition {
            from: "open"
            NumberAnimation { target: root; property: "opacity"; duration: Theme.reduceMotion ? 0 : Theme.durFast; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.curveStandard }
            NumberAnimation { target: slideIn; property: "y"; duration: Theme.reduceMotion ? 0 : Theme.durFast; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.curveStandard }
        }
    ]
}
