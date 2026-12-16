import QtQuick
import qs.common
import qs.services
import qs.widgets

// Quiet Folio playback link (PLAYING · TITLE) with 12s pause grace period.
// Left-click play/pause, right-click next track, middle-click previous track.
Island {
    id: root

    property string screenName: ""
    property bool compact: false
    property bool recentlyPaused: false

    readonly property bool shouldShow: Media.active && (Media.playing || recentlyPaused)
    readonly property real fullWidth: stateWord.implicitWidth + spacing + Math.min(titleWord.implicitWidth, 140)
    readonly property real compactWidth: stateWord.implicitWidth

    visible: shouldShow
    tooltip: [Media.title, Media.artist].filter(Boolean).join(" · ")
    spacing: 7
    padding: 0
    interactive: true
    onClicked: mouse => {
        if (mouse.button === Qt.LeftButton)
            Media.player?.togglePlaying();
        else if (mouse.button === Qt.RightButton)
            Media.player?.next();
        else if (mouse.button === Qt.MiddleButton)
            Media.player?.previous();
    }

    Connections {
        target: Media
        function onPlayingChanged() {
            if (Media.playing) {
                pauseGrace.stop();
                root.recentlyPaused = false;
            } else if (Media.active) {
                root.recentlyPaused = true;
                pauseGrace.restart();
            }
        }
    }

    Timer {
        id: pauseGrace
        interval: 12000
        onTriggered: root.recentlyPaused = false
    }

    Small {
        id: stateWord
        anchors.verticalCenter: parent.verticalCenter
        lit: false
        text: Media.playing ? "PLAYING" : "PAUSED"
    }

    Small {
        id: titleWord
        anchors.verticalCenter: parent.verticalCenter
        visible: !root.compact
        width: Math.min(implicitWidth, 140)
        lit: Media.playing
        text: Media.title
    }
}
