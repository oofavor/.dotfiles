pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// Folio Mono & Paper design system (inspired by seg6/dotfiles).
// Solid matte ink-and-paper planes, Departure Mono uppercase rails,
// Newsreader editorial serif, sharp 0px geometry, vermilion red signal.
Singleton {
    id: root

    // ── Bundled Editorial Fonts (loaded directly, zero rebuild required) ─
    FontLoader {
        id: departureMono
        source: Qt.resolvedUrl("../fonts/DepartureMono-Regular.otf")
    }
    FontLoader {
        id: newsreaderRegular
        source: Qt.resolvedUrl("../fonts/Newsreader[opsz,wght].ttf")
    }
    FontLoader {
        id: newsreaderItalic
        source: Qt.resolvedUrl("../fonts/Newsreader-Italic[opsz,wght].ttf")
    }

    // ── Mono / Paper Palette State (synced with ~/.config/theme/current.json) ─
    property bool paper: false
    property bool colour: false
    property var live: null

    readonly property var monoPalette: ({
        id: "mono",
        name: "Mono",
        bg: "#1a1918",
        bgAlt: "#151413",
        surface: "#242321",
        surfaceHigh: "#262523",
        surfaceHighest: "#343330",
        fg: "#dcd7cb",
        strong: "#f1ede3",
        dim: "#99948a",
        muted: "#5f5c55",
        line: "#6e6b64",
        signal: "#ff6048",
        blue: "#a39f95",
        cyan: "#bdb8ac",
        magenta: "#b7b2a6",
        yellow: "#d9d4c7",
        green: "#c9c4b8"
    })

    readonly property var paperPalette: ({
        id: "paper",
        name: "Paper",
        bg: "#f2efe8",
        bgAlt: "#f8f6f1",
        surface: "#e6e2d8",
        surfaceHigh: "#dcd7cb",
        surfaceHighest: "#cfcabe",
        fg: "#1d1c1a",
        strong: "#0d0d0c",
        dim: "#68645a",
        muted: "#999488",
        line: "#64625e",
        signal: "#ba3119",
        blue: "#5a574f",
        cyan: "#504d46",
        magenta: "#46443e",
        yellow: "#2a2926",
        green: "#3a3834"
    })

    readonly property var schemes: [
        { id: "ember", name: "Ember & Mint" },
        { id: "iris", name: "Iris & Apricot" },
        monoPalette, paperPalette
    ]
    property string lastDark: "mono"
    readonly property bool carbon: !paper && (live?.id === "ember" || live?.id === "iris")
    readonly property var pal: paper ? paperPalette : !carbon ? monoPalette : ({
        id: live.id, name: live.name, bg: live.base00, bgAlt: live.base00,
        surface: live.base01, surfaceHigh: live.base02, surfaceHighest: live.base02,
        fg: live.base05, strong: live.base06, dim: live.base04, muted: live.base03,
        line: live.base0F, signal: live.accent, blue: live.base0D, cyan: live.base0C,
        magenta: live.base0E, yellow: live.base0A, green: live.base0B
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
            if (obj.id === "paper" || obj.mode === "light")
                root.paper = true;
            else if (obj.id === "mono" || obj.mode === "dark")
                root.paper = false;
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
                console.warn("Folio theme switch failed:", applying, exitCode, exitStatus);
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
        function toggle(): void { root.togglePaper(); }
        function set(name: string): void { root.setScheme(name); }
    }

    function mix(a, b, t) {
        return Qt.rgba(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t);
    }

    function alpha(c, a) {
        return Qt.rgba(c.r, c.g, c.b, a);
    }

    readonly property string currentThemeId: pal.id
    readonly property bool iris: currentThemeId === "iris"
    readonly property string currentThemeName: pal.name

    // ── Folio Color Roles (exact seg6 semantics + legacy aliases) ──────
    readonly property color bg: Qt.color(pal.bg)
    readonly property color bgAlt: Qt.color(pal.bgAlt)
    readonly property color fg: Qt.color(pal.fg)
    readonly property color dim: Qt.color(pal.dim)
    readonly property color signal: Qt.color(pal.signal)
    readonly property color faint: alpha(fg, 0.14)

    readonly property color surface: Qt.color(pal.surface)
    readonly property color surfaceHigh: Qt.color(pal.surfaceHigh)
    readonly property color surfaceHighest: Qt.color(pal.surfaceHighest)

    readonly property color hairline: alpha(fg, 0.14)
    readonly property color outline: Qt.color(pal.line)
    readonly property color outlineStrong: fg
    readonly property color innerHighlight: alpha(fg, 0.04)

    readonly property color text: fg
    readonly property color textStrong: Qt.color(pal.strong)
    readonly property color textMuted: dim
    readonly property color textDim: Qt.color(pal.muted)

    readonly property color accent: signal
    readonly property color accentSoft: alpha(fg, 0.08)
    readonly property color accentMedium: alpha(carbon ? accent : fg, 0.15)
    readonly property color accentBorder: outline
    readonly property color onAccent: bg

    readonly property color secondary: carbon ? Qt.color(live.secondary) : dim
    readonly property color secondarySoft: alpha(dim, 0.14)

    readonly property color red: carbon ? Qt.color(live.base08) : signal
    readonly property color dangerSoft: alpha(signal, 0.14)
    readonly property color dangerBorder: alpha(signal, 0.55)
    readonly property color orange: signal
    readonly property color yellow: Qt.color(pal.yellow)
    readonly property color green: Qt.color(pal.green)
    readonly property color cyan: Qt.color(pal.cyan)
    readonly property color blue: Qt.color(pal.blue)
    readonly property color purple: Qt.color(pal.magenta)

    readonly property color barBg: bg
    readonly property color barFocus: iris ? accent : fg
    readonly property color barActivity: iris ? secondary : signal
    readonly property color barAlert: iris ? red : signal
    readonly property color islandBg: "transparent"
    readonly property color panelBg: carbon ? surface : bg
    readonly property color veilBg: bg
    readonly property color toastBg: bg
    readonly property color scrim: alpha(bg, 0.85)
    readonly property color shadow: alpha("#000000", paper ? 0.16 : 0.48)

    // ── Typography (Departure Mono + Newsreader) ───────────────────────
    readonly property string fontMono: departureMono.status === FontLoader.Ready ? departureMono.font.family : "Departure Mono"
    readonly property string fontSerif: newsreaderRegular.status === FontLoader.Ready ? newsreaderRegular.font.family : "Newsreader"
    readonly property string fontSerifBody: fontSerif
    readonly property string fontSans: fontSerif
    readonly property string fontIcon: "Material Symbols Rounded"

    readonly property int fontXs: 9
    readonly property int fontSm: 11
    readonly property int fontMd: 12
    readonly property int fontLg: 14
    readonly property int fontTechnical: fontSm
    readonly property int fontInput: iris ? 28 : 24
    readonly property int fontXl: 18
    readonly property int fontXxl: 24
    readonly property int fontHuge: 44

    // Scaling helper matching seg6's screen unit.
    function unit(screen) {
        return Math.min((screen?.width ?? 1280) / 1440, (screen?.height ?? 800) / 900);
    }

    // ── Sharp 0px Folio Geometry ───────────────────────────────────────
    readonly property int radiusSm: 0
    readonly property int radiusMd: 0
    readonly property int radiusLg: 0
    readonly property int radiusXl: 0

    readonly property int gap: 8
    readonly property int pad: 14

    // Whisper-quiet 30px matte top line.
    readonly property int barHeight: 28
    readonly property int barMargin: 0
    readonly property int barSide: 18
    readonly property int barTotal: barHeight + barMargin

    // ── Laptop-Smart Motion & Shader Tick ──────────────────────────────
    property bool reduceMotion: false
    property bool onBattery: false

    // 20fps on battery (50ms), 60fps on AC (~16ms); shaders pause completely when covered.
    readonly property int tick: onBattery ? 50 : 16
    readonly property real step: tick / 1000.0

    Process {
        running: true
        command: ["dconf", "read", "/org/gnome/desktop/interface/enable-animations"]
        stdout: StdioCollector {
            onStreamFinished: root.reduceMotion = text.trim() === "false"
        }
    }

    readonly property int durFast: 120
    readonly property int durMed: 200
    readonly property int durSlow: 320

    readonly property list<real> curveDecel: [0.05, 0.7, 0.1, 1, 1, 1]
    readonly property list<real> curveStandard: [0.2, 0, 0, 1, 1, 1]
    readonly property list<real> curveAccel: [0.3, 0, 0.8, 0.15, 1, 1]
}
