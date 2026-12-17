pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io

// Folio Mono & Paper design system:
// Solid matte ink-and-paper planes, Geist + Geist Mono rails,
// Newsreader editorial serif, 12px rounded floating sheets, vermilion red signal.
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
    property bool paper: false
    property bool colour: false
    property var live: null

    readonly property var monoPalette: ({
        id: "mono",
        name: "Mono",
        bg: "#1a1918",
        bgAlt: "#151413",
        surface: "#242321",
        fg: "#dcd7cb",
        strong: "#f1ede3",
        dim: "#99948a",
        line: "#6e6b64",
        signal: "#ff6048",
        blue: "#a39f95",
        cyan: "#bdb8ac",
        magenta: "#b7b2a6"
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
    readonly property var pal: paper ? paperPalette : !carbon ? monoPalette : ({
        id: live.id, name: live.name, bg: live.base00, bgAlt: live.base00,
        surface: live.base01, fg: live.base05, strong: live.base06, dim: live.base04,
        line: live.base0F, signal: live.accent, blue: live.base0D, cyan: live.base0C,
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
    }

    function mix(a, b, t) {
        return Qt.rgba(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t);
    }

    function alpha(c, a) {
        return Qt.rgba(c.r, c.g, c.b, a);
    }

    readonly property string currentThemeId: pal.id
    readonly property bool iris: currentThemeId === "iris"

    // ── Folio Color Roles ───────────────────────────────────────────────
    readonly property color bg: Qt.color(pal.bg)
    readonly property color bgAlt: Qt.color(pal.bgAlt)
    readonly property color fg: Qt.color(pal.fg)
    readonly property color dim: Qt.color(pal.dim)
    readonly property color signal: Qt.color(pal.signal)

    readonly property color surface: Qt.color(pal.surface)

    readonly property color hairline: alpha(fg, 0.14)
    readonly property color outline: Qt.color(pal.line)

    readonly property color text: fg
    readonly property color textStrong: Qt.color(pal.strong)
    readonly property color textMuted: dim

    readonly property color accent: signal
    readonly property color accentMedium: alpha(carbon ? accent : fg, 0.15)

    readonly property color secondary: carbon ? Qt.color(live.secondary) : dim

    readonly property color red: carbon ? Qt.color(live.base08) : signal
    readonly property color cyan: Qt.color(pal.cyan)
    readonly property color blue: Qt.color(pal.blue)
    readonly property color purple: Qt.color(pal.magenta)

    readonly property color barFocus: iris ? accent : fg
    readonly property color barActivity: iris ? secondary : signal
    readonly property color barAlert: iris ? red : signal
    readonly property color panelBg: carbon ? surface : bg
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

    // ── Rounded Geometry (aligned with Niri 12px windows & folio-launcher) ──
    readonly property int radiusSm: 6
    readonly property int radiusMd: 10
    readonly property int radiusLg: 12

    // Niri adds its 8 px layout gap after the exclusive zone.
    // Center the rail in both, but only reserve the rail itself.
    readonly property int barHeight: 28
    readonly property int windowGap: 8
    readonly property int barSide: 18
    readonly property int barTotal: barHeight + windowGap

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

    readonly property list<real> curveDecel: [0.05, 0.7, 0.1, 1, 1, 1]
    readonly property list<real> curveStandard: [0.2, 0, 0, 1, 1, 1]
}
