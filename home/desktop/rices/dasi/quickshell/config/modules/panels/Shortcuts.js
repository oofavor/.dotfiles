.pragma library

const groups = ["All", "Open", "Windows", "Capture", "System", "In Dasi"];
const names = { Mod: "Super", Return: "Enter", Escape: "Esc", grave: "`", slash: "/",
    period: ".", comma: ",", minus: "-", equal: "=" };

function label(chord) {
    return chord.split("+").map(k => names[k] || (k.length === 1 ? k.toUpperCase() : k)).join(" ");
}

function alternatives(a, b) {
    return label(a) + " / " + label(b);
}

function directions(keys) {
    return [keys.h, keys.j, keys.k, keys.l].map((key, i) =>
        i ? label(key).split(" ").pop() : label(key)).join(" ");
}

// Optional fourth field opens a destination, never executes a shortcut or command.
function entries(keys, workspaces) {
    const range = "1–" + workspaces.length;
    return [
        [1, "Search apps and windows", alternatives(keys.search, keys.searchAlt), "", "launcher"],
        [1, "Window index", label(keys.index), "index", "switch recent workspace focus"],
        [1, "Tmux sessions and projects", label(keys.projects), "@tmux ", "git worktrees code repos"],
        [1, "Rex sessions", null, "@rex ", "rex rune remote hosts mux"],
        [1, "Scratch terminal", label(keys.scratch), null, "ghostty scratchpad"],
        [1, "Terminal", label(keys.terminal), null, "ghostty"],
        [1, "Rex Rune", label(keys.rex)],
        [1, "File manager", label(keys.files), null, "strata"],
        [1, "Clipboard history", label(keys.clipboard), ";", "paste"],
        [1, "SSH and Tailscale", label(keys.ssh), "@ssh ", "remote"],
        [1, "Connectors", label(keys.connectors), "@"],
        [1, "Dashboard", label(keys.dashboard), "dashboard"],
        [1, "Emoji", label(keys.emoji), ":"],
        [1, "Focus or open Rex Rune", label(keys.focusRex)],
        [1, "Focus or open Zen", label(keys.focusZen), null, "browser"],
        [1, "Focus or open T3 Code", label(keys.focusT3)],
        [1, "Focus or open Telegram", label(keys.focusTelegram)],
        [2, "Overview", label(keys.overview)],
        [2, "Previous window", label(keys.previousWindow)],
        [2, "Previous workspace", label(keys.previousWorkspace)],
        [2, "Switch workspace", "Super " + range, null, workspaces.join(" ") + " desk"],
        [2, "Send column to workspace", "Super Shift " + range],
        [2, "Focus left, down, up or right", directions(keys.focus)],
        [2, "Move left, down, up or right", directions(keys.move)],
        [2, "Focus another monitor", directions(keys.focusMonitor), null, "screen"],
        [2, "Send column to monitor", directions(keys.sendMonitor)],
        [2, "Send workspace to next monitor", label(keys.moveWorkspace)],
        [2, "Join or split columns", alternatives(keys.split, keys.splitAlt)],
        [2, "Cycle column widths", label(keys.widths), null, "resize"],
        [2, "Adjust width by 10%", alternatives(keys.resize, keys.resizeAlt), null, "resize"],
        [2, "Center column", label(keys.center)],
        [2, "Maximize column", label(keys.maximize)],
        [2, "Toggle fullscreen", label(keys.fullscreen)],
        [2, "Toggle tabs", label(keys.tabs)],
        [2, "Toggle floating", label(keys.float)],
        [2, "Switch floating and tiled focus", label(keys.switchFloat)],
        [2, "Close window", label(keys.close)],
        [3, "Screenshot selector", alternatives(keys.screenshot, keys.screenshotAlt)],
        [3, "Copy region to clipboard", label(keys.copyRegion), null, "screenshot"],
        [3, "Copy temporary image path", label(keys.copyPath), null, "screenshot"],
        [3, "Annotate region", label(keys.annotate), null, "satty screenshot"],
        [3, "Copy text from screen", label(keys.ocr), null, "ocr english russian"],
        [3, "Pick a color", label(keys.color), null, "colour hex"],
        [3, "Start or stop recording", label(keys.record), null, "video"],
        [3, "Arm or stop instant replay", label(keys.replay)],
        [3, "Save the last 60 seconds", label(keys.saveReplay), null, "replay"],
        [4, "Calendar", label(keys.calendar), "calendar", "date month"],
        [4, "Notifications", label(keys.notifications), "@notifications ", "inbox"],
        [4, "Do not disturb", label(keys.dnd), null, "quiet dnd"],
        [4, "Themes", label(keys.themes), "@theme ", "mono paper"],
        [4, "Show or hide bar", label(keys.bar)],
        [4, "Lock screen", label(keys.lock)],
        [4, "Session menu", label(keys.session), null, "power shutdown logout restart suspend"],
        [4, "Keyboard shortcuts", label(keys.help), null, "help"],
        [5, "Next or previous result", "Ctrl J / K"],
        [5, "Actions for selection", "Ctrl O", null, "git worktrees"],
        [5, "Search files", "?"],
        [5, "Calculator", "="],
        [5, "Shell command", ">"],
        [5, "Quick note", "+"],
        [5, "Go back", "Ctrl H"],
        [5, "Close launcher", "Esc / Ctrl C"]
    ];
}

function find(rows, query, group) {
    const words = query.toLowerCase().trim().split(/\s+/).filter(Boolean);
    return rows.filter(e => {
        if (group && e[0] !== group) return false;
        const text = [groups[e[0]], e[1], e[2], e[4] || ""].join(" ").toLowerCase();
        return words.every(word => text.includes(word));
    });
}
