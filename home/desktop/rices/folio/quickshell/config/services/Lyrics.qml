pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import "../common/Logic.js" as Logic

// Fetches time-synced lyrics from lrclib.net ONLY when the empty-desk WORDS
// canvas is active and media is playing. Zero network usage while working.
Singleton {
    id: lyrics

    readonly property var player: Media.player
    readonly property string title: player?.trackTitle ?? ""
    readonly property string artist: player?.trackArtist ?? ""
    readonly property string key: title && artist ? artist + "\n" + title : ""
    readonly property bool wanted: !Privacy.screen && FolioState.view === "words" && FolioState.anyBare() && Media.active
    property var known: ({})
    readonly property var lines: Privacy.screen ? [] : known[key] ?? []
    property real position: 0
    readonly property int at: Logic.lineAt(lines, position)

    function find() {
        if (!wanted || !key || known[key] !== undefined || finder.running)
            return;
        finder.key = key;
        finder.length = player?.length ?? 0;
        finder.command = [
            "curl", "-s", "--max-time", "8", "-A", "folio-niri-shell",
            "https://lrclib.net/api/search?track_name=" + encodeURIComponent(title.normalize("NFC"))
                + "&artist_name=" + encodeURIComponent(artist.normalize("NFC"))
        ];
        finder.running = true;
    }

    onKeyChanged: {
        position = 0;
        find();
    }
    onWantedChanged: find()

    Process {
        id: finder
        property string key: ""
        property real length: 0
        stdout: StdioCollector {
            onStreamFinished: {
                let answers = null;
                try { answers = JSON.parse(text); } catch (_) {}
                const next = Object.assign({}, lyrics.known);
                next[finder.key] = answers ? Logic.bestLyrics(answers, finder.length) : [];
                lyrics.known = next;
            }
        }
        onExited: lyrics.find()
    }

    Timer {
        interval: 220
        running: lyrics.wanted && lyrics.lines.length > 0 && lyrics.player !== null
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            if (lyrics.player) {
                lyrics.player.positionChanged();
                lyrics.position = lyrics.player.position;
            }
        }
    }
}
