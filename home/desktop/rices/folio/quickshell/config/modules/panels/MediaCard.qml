import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import qs.common
import qs.services
import qs.widgets

GridLayout {
    id: root
    readonly property var player: Media.player
    readonly property bool compact: width < 670
    readonly property bool active: Media.active || Media.playing
    readonly property bool timeline: active && player?.positionSupported && player?.lengthSupported && player.length > 0
    readonly property real duration: timeline ? player.length : 0
    property real position: 0
    columns: compact ? 3 : 4
    columnSpacing: compact ? 10 : Math.round(width * 0.024)
    rowSpacing: 12

    function stamp(seconds) {
        if (!timeline) return "–:––";
        return Math.floor(seconds / 60) + ":" + String(Math.floor(seconds % 60)).padStart(2, "0");
    }

    function sync() {
        position = timeline ? Math.max(0, Math.min(duration, player.position)) : 0;
    }

    onVisibleChanged: if (visible) sync()
    onDurationChanged: sync()
    onPlayerChanged: sync()
    Connections {
        target: root.player
        function onPositionChanged() { root.sync(); }
        function onIsPlayingChanged() { root.sync(); }
    }
    Timer {
        interval: 1000
        repeat: true
        running: root.visible && root.timeline && Media.playing
        onTriggered: root.sync()
    }

    component Transport: Controls.AbstractButton {
        id: button
        required property string symbol
        property color ink: Theme.fg
        implicitWidth: root.compact ? 28 : 36
        implicitHeight: 36
        hoverEnabled: true
        Keys.onReturnPressed: click()
        Keys.onEnterPressed: click()
        background: Rectangle { color: "transparent"; border.color: button.visualFocus ? Theme.accent : "transparent" }
        contentItem: Item {
            FolioGlyph {
                anchors.centerIn: parent
                symbol: button.symbol
                ink: !button.enabled ? Theme.outline : button.hovered ? Theme.accent : button.ink
            }
        }
    }

    Rectangle {
        visible: root.active
        implicitWidth: root.compact ? 44 : 52
        implicitHeight: implicitWidth
        color: Theme.accent
        clip: true
        Rectangle {
            width: parent.width * 0.45
            height: width
            radius: width / 2
            x: parent.width * 0.48
            y: parent.height * 0.08
            color: Theme.secondary
        }
        Repeater {
            model: cover.status === Image.Ready ? 0 : 14
            Rectangle {
                required property int index
                rotation: -22
                x: -parent.width * 0.2
                y: parent.height * (0.48 + index * 0.05)
                width: parent.width * 1.5
                height: parent.height * 0.026
                color: Theme.bg
            }
        }
        Image {
            id: cover
            anchors.fill: parent
            source: Media.artUrl
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            sourceSize: Qt.size(192, 192)
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.preferredWidth: 240
        spacing: 5
        StyledText {
            Layout.fillWidth: true
            text: Media.active ? Media.title : "Now playing"
            textFormat: Text.PlainText
            font.italic: root.active
            font.weight: Font.Medium; font.pixelSize: root.compact ? 18 : 21
            Tooltip { text: parent.truncated ? parent.text : "" }
        }
        Small {
            Layout.fillWidth: true
            visible: root.active && text !== ""
            textFormat: Text.PlainText
            lit: false
            font.capitalization: Font.MixedCase
            text: Media.artist
        }
    }

    Row {
        visible: root.active
        Transport {
            text: "Previous track"
            symbol: "previous"
            enabled: root.player?.canGoPrevious ?? false
            onClicked: root.player?.previous()
        }
        Transport {
            text: Media.playing ? "Pause" : "Play"
            symbol: Media.playing ? "pause" : "play"
            ink: Media.playing ? Theme.barActivity : Theme.accent
            enabled: root.player?.canTogglePlaying ?? false
            onClicked: root.player?.togglePlaying()
        }
        Transport {
            text: "Next track"
            symbol: "next"
            enabled: root.player?.canGoNext ?? false
            onClicked: root.player?.next()
        }
    }

    ColumnLayout {
        visible: root.active
        Layout.fillWidth: true
        Layout.preferredWidth: 240
        Layout.columnSpan: root.compact ? 3 : 1
        spacing: 0
        CurtainSlider {
            id: seek
            Layout.fillWidth: true
            label: "Track position"
            trackHeight: 1
            ink: Theme.accent
            enabled: root.timeline && root.player.canSeek
            to: Math.max(1, root.duration)
            stepSize: 1
            live: false
            value: root.position
            onMoved: if (!pressed && enabled) root.player.position = value
            onPressedChanged: if (!pressed && enabled && root.visible) root.player.position = visualPosition * to
        }
        RowLayout {
            Layout.fillWidth: true
            Small { lit: false; text: root.stamp(seek.pressed ? seek.visualPosition * seek.to : root.position) }
            Item { Layout.fillWidth: true }
            Small { lit: false; text: root.stamp(root.duration) }
        }
    }
}
