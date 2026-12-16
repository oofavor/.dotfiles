import QtQuick
import qs.common
import qs.services
import qs.widgets

// Quiet typographic recording & 60s replay buffer readout.
// REC: click stops recording. REPLAY: left-click saves last 60s, right-click stops buffer.
Row {
    id: root

    visible: Recorder.active || Recorder.replayActive
    spacing: 10
    height: Theme.barHeight

    Row {
        visible: Recorder.active
        anchors.verticalCenter: parent.verticalCenter
        spacing: 6

        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: 5
            height: 5
            radius: 0
            color: Theme.barAlert

            SequentialAnimation on opacity {
                running: Recorder.active && !Theme.reduceMotion
                loops: Animation.Infinite
                NumberAnimation { to: 0.25; duration: 900; easing.type: Easing.InOutSine }
                NumberAnimation { to: 1; duration: 900; easing.type: Easing.InOutSine }
            }
        }

        BarText {
            anchors.verticalCenter: parent.verticalCenter
            link: true
            color: Theme.barAlert
            activeColor: Theme.barAlert
            text: "REC " + Recorder.elapsedText
            tooltip: "Screen recording"
            onPressed: Recorder.stop()
        }
    }

    BarText {
        visible: Recorder.replayActive
        anchors.verticalCenter: parent.verticalCenter
        link: true
        lit: false
        color: Theme.barActivity
        activeColor: Theme.barActivity
        text: "REPLAY"
        tooltip: "60-second replay buffer"
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: mouse => {
            if (mouse.button === Qt.RightButton)
                Recorder.stopReplay();
            else
                Recorder.saveReplay();
        }
    }
}
