pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// Keep the cold-start palette in sync with Dasi Mono until FileView loads.
Singleton {
    id: root

    // ── Bundled Editorial Serif (loaded directly, zero rebuild required) ─
    FontLoader {
        id: newsreaderRegular
        source: Qt.resolvedUrl("../fonts/Newsreader[opsz,wght].ttf")
    }
    FontLoader {
        id: newsreaderItalic
        source: Qt.resolvedUrl("../fonts/Newsreader-Italic[opsz,wght].ttf")
    }

    // ── Mono / Paper Palette State (synced with ~/.config/theme/current.json) ─
    readonly property bool paper: live?.id === "paper" || live?.mode === "light"
    property bool colour: false
    property var live: null

    readonly property var monoPalette: ({
        id: "mono",
        name: "Mono",
        bg: "#050608",
        bgAlt: "#090a0c",
        surface: "#101114",
        fg: "#d4d5da",
        strong: "#f0f0f2",
        dim: "#92959e",
        line: "#242529",
        signal: "#f0f0f2",
        blue: "#aac1dc",
        cyan: "#a6caca",
        magenta: "#c2b8da"
    })

    readonly property var paperPalette: ({
        id: "paper",
        name: "Paper",
        bg: "#f2efe8",
        bgAlt: "#f8f6f1",
        surface: "#e6e2d8",
        fg: "#1d1c1a",
        strong: "#0d0d0c",
        dim: "#68645a",
        line: "#64625e",
        signal: "#ba3119",
        blue: "#5a574f",
        cyan: "#504d46",
        magenta: "#46443e"
    })

    readonly property var schemes: [
        { id: "ember", name: "Ember & Mint" },
        { id: "iris", name: "Iris & Apricot" },
        monoPalette, paperPalette
    ]
    property string lastDark: "mono"
    readonly property bool carbon: !paper && (live?.id === "ember" || live?.id === "iris")
    readonly property var pal: paper ? paperPalette : !live ? monoPalette : ({
        id: live.id, name: live.name, bg: live.base00, bgAlt: live.base00,
        surface: live.base01, fg: live.base05, strong: live.base06, dim: live.base04,
        line: live.id === "mono" ? live.base02 : live.base0F, signal: live.accent, blue: live.base0D, cyan: live.base0C,
        magenta: live.base0E
    })

    FileView {
        id: themeFile
        path: Generated.themeFile
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: root.parseLive(text())
    }

    function parseLive(raw) {
        if (!raw || raw.trim() === "")
            return;
        try {
            const obj = JSON.parse(raw);
            if (!schemes.some(scheme => scheme.id === obj.id)) return;
            if (obj.mode === "dark") lastDark = obj.id;
            root.live = obj;
        } catch (e) {}
    }

    function setScheme(id) {
        if (!schemes.some(scheme => scheme.id === id))
            return;
        applyScheme.requested = id;
        if (!applyScheme.running)
            applyScheme.apply();
    }

    function togglePaper() {
        const current = applyScheme.running ? applyScheme.requested : pal.id;
        setScheme(current === "paper" ? lastDark : "paper");
    }

    Process {
        id: applyScheme

        property string requested
        property string applying

        function apply() {
            applying = requested;
            command = [Generated.themeSwitch, applying, "--quiet"];
            running = true;
        }

        onExited: (exitCode, exitStatus) => {
            if (exitCode === 0)
                root.reload();
            else
                console.warn("Dasi theme switch failed:", applying, exitCode, exitStatus);
            if (requested !== applying)
                apply();
        }
    }

    function reload() {
        themeFile.reload();
    }

    IpcHandler {
        target: "theme"
        function reload(): void { root.reload(); }
    }

    function mix(a, b, t) {
        return Qt.rgba(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t);
    }

    function alpha(c, a) {
        return Qt.rgba(c.r, c.g, c.b, a);
    }

    readonly property string currentThemeId: pal.id
    readonly property bool mono: currentThemeId === "mono"
    readonly property bool iris: currentThemeId === "iris"

    // ── Dasi Color Roles ───────────────────────────────────────────────
    readonly property color bg: mono ? (live?.canvas ?? monoPalette.bg) : Qt.color(pal.bg)
    readonly property color bgAlt: Qt.color(pal.bgAlt)
    readonly property color fg: Qt.color(pal.fg)
    readonly property color dim: Qt.color(pal.dim)
    readonly property color signal: Qt.color(pal.signal)

    readonly property color surface: Qt.color(pal.surface)

    readonly property color hairline: mono ? outline : alpha(fg, 0.14)
    readonly property color outline: Qt.color(pal.line)

    readonly property color text: fg
    readonly property color textStrong: Qt.color(pal.strong)
    readonly property color textMuted: dim

    readonly property color accent: signal
    readonly property color accentMedium: alpha(carbon ? accent : fg, 0.15)

    readonly property color secondary: carbon ? Qt.color(live.secondary) : dim

    readonly property color red: mono ? (live?.base08 ?? "#f59d98") : carbon ? Qt.color(live.base08) : signal
    readonly property color cyan: Qt.color(pal.cyan)
    readonly property color blue: Qt.color(pal.blue)
    readonly property color purple: Qt.color(pal.magenta)

    readonly property color barFocus: mono ? textStrong : iris ? accent : fg
    readonly property color barActivity: iris ? secondary : signal
    readonly property color barAlert: mono || iris ? red : signal
    readonly property color panelBg: mono || carbon ? surface : bg
    readonly property color veilBg: bg
    readonly property color shadow: alpha("#000000", paper ? 0.16 : 0.48)

    // ── Typography (Geist + Geist Mono + Newsreader editorial display) ──
    readonly property string fontMono: Generated.fontMono || "Geist Mono"
    readonly property string fontSans: Generated.fontSans || "Geist"
    readonly property string fontSerif: newsreaderRegular.status === FontLoader.Ready ? newsreaderRegular.font.family : "Newsreader"

    readonly property int fontXs: 10
    readonly property int fontSm: 11
    readonly property int fontMd: 12
    readonly property int fontTechnical: fontSm

    // Scaling helper matching seg6's screen unit.
    function unit(screen) {
        return Math.min((screen?.width ?? 1280) / 1440, (screen?.height ?? 800) / 900);
    }

    // ── Rounded Geometry (aligned with Niri windows & dasi-launcher) ──
    readonly property int radiusSm: mono ? 3 : 6
    readonly property int radiusMd: mono ? 4 : 10
    readonly property int radiusLg: mono ? 6 : 12

    // Niri adds its 8 px layout gap after the exclusive zone.
    // Center the rail in both, but only reserve the rail itself.
    readonly property int barHeight: 28
    readonly property int windowGap: 8
    readonly property int barSide: 18
    readonly property int barTotal: barHeight + windowGap

    // ── Laptop-Smart Motion & Shader Tick ──────────────────────────────
    property bool reduceMotion: false
    property bool onBattery: false

    // Keep the frame rate independent of drift speed; covered views stop their timers.
    readonly property int tick: onBattery ? 50 : 16
    readonly property real step: tick / 1000.0

    Process {
        running: true
        command: ["dconf", "read", "/org/gnome/desktop/interface/enable-animations"]
        stdout: StdioCollector {
            onStreamFinished: root.reduceMotion = text.trim() === "false"
        }
    }

    readonly property int durFast: reduceMotion ? 0 : mono ? 100 : 120
    readonly property int durMed: reduceMotion ? 0 : mono ? 160 : 200

    readonly property list<real> curveDecel: [0.05, 0.7, 0.1, 1, 1, 1]
    readonly property list<real> curveStandard: [0.2, 0, 0, 1, 1, 1]
}
