#!/usr/bin/env python3
"""On-the-fly desktop theme switcher for Niri, Quickshell, Ghostty, tmux, Fish, Starship, Neovim, GTK, btop, and Zathura."""

import glob
import json
import os
import random
import subprocess
import sys
import tempfile

THEMES_FILE = os.environ["THEMES_CATALOG"]
STARSHIP_TEMPLATE = os.environ["STARSHIP_TEMPLATE"]
CONFIG_HOME = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
THEME_DIR = os.path.join(CONFIG_HOME, "theme")
ACTIVE_FILE = os.path.join(THEME_DIR, "active")


def load_themes():
    with open(THEMES_FILE, "r", encoding="utf-8") as f:
        return json.load(f)


def current_id(themes):
    try:
        val = open(ACTIVE_FILE, "r", encoding="utf-8").read().strip()
        if any(t["id"] == val for t in themes):
            return val
    except OSError:
        pass
    return themes[0]["id"]


def write_atomic(path, content):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".tmp-")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(content)
        os.replace(tmp, path)
    except Exception:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


def strip_hash(c):
    return c.lstrip("#")


def hex_to_rgb(c):
    h = strip_hash(c)
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def mix_hex(c1, c2, t):
    r1, g1, b1 = hex_to_rgb(c1)
    r2, g2, b2 = hex_to_rgb(c2)
    r = round(r1 * (1 - t) + r2 * t)
    g = round(g1 * (1 - t) + g2 * t)
    b = round(b1 * (1 - t) + b2 * t)
    return f"#{r:02x}{g:02x}{b:02x}"


def run_quiet(cmd):
    try:
        subprocess.run(
            cmd,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=2,
            check=False,
        )
    except Exception:
        pass


def osc_rgb(hex_color):
    h = strip_hash(hex_color)
    return f"rgb:{h[0:2]}/{h[2:4]}/{h[4:6]}"


def push_ghostty_osc(b):
    """Push live OSC color updates directly to every open Ghostty surface PTY."""
    palette = [
        b["base00"], b["base08"], b["base0B"], b["base0A"],
        b["base0D"], b["base0E"], b["base0C"], b["base05"],
        b["base03"], b["base08"], b["base0B"], b["base0A"],
        b["base0D"], b["base0E"], b["base0C"], b["base07"],
    ]
    seqs = [
        f"\033]10;{osc_rgb(b['base05'])}\033\\",
        f"\033]11;{osc_rgb(b['base00'])}\033\\",
        f"\033]12;{osc_rgb(b['base05'])}\033\\",
        f"\033]17;{osc_rgb(b['base02'])}\033\\",
        f"\033]19;{osc_rgb(b['base05'])}\033\\",
    ] + [f"\033]4;{i};{osc_rgb(col)}\033\\" for i, col in enumerate(palette)]
    payload = "".join(seqs).encode("ascii")

    uid = os.getuid()
    ptys = set()
    for proc in glob.glob("/proc/[0-9]*"):
        try:
            if os.stat(proc).st_uid != uid:
                continue
            comm = open(f"{proc}/comm", "r", encoding="utf-8").read().strip()
            if comm not in (".ghostty-wrappe", "ghostty"):
                continue
            for fd_link in glob.glob(f"{proc}/fd/*"):
                try:
                    if os.readlink(fd_link) != "/dev/ptmx":
                        continue
                    info = open(fd_link.replace("/fd/", "/fdinfo/"), "r", encoding="utf-8").read()
                    for line in info.splitlines():
                        if line.startswith("tty-index:"):
                            idx = line.split(":", 1)[1].strip()
                            ptys.add(f"/dev/pts/{idx}")
                except OSError:
                    continue
        except OSError:
            continue

    for pts in sorted(ptys):
        try:
            fd = os.open(pts, os.O_WRONLY | os.O_NOCTTY | os.O_NONBLOCK)
            try:
                os.write(fd, payload)
            finally:
                os.close(fd)
        except OSError:
            pass


def apply_theme(theme, quiet=False):
    os.makedirs(THEME_DIR, exist_ok=True)

    accent = theme[theme["accent"]]
    secondary = theme[theme["secondary"]]
    b = {f"base0{i:X}": theme[f"base0{i:X}"] for i in range(16)}
    raw = {k: strip_hash(v) for k, v in b.items()}
    accent_raw = strip_hash(accent)
    secondary_raw = strip_hash(secondary)
    autosug = strip_hash(mix_hex(b["base03"], b["base04"], 0.45))

    # 1. Active id + Quickshell JSON
    current_payload = {
        "id": theme["id"],
        "name": theme["name"],
        "category": theme["category"],
        "desc": theme["desc"],
        "mode": theme.get("mode", "dark"),
        "glassStyle": theme.get("glassStyle", "clear"),
        "accent": accent,
        "secondary": secondary,
        **b,
    }
    write_atomic(ACTIVE_FILE, theme["id"] + "\n")
    write_atomic(
        os.path.join(THEME_DIR, "current.json"),
        json.dumps(current_payload, indent=2) + "\n",
    )

    # 2. Niri colors (included with optional=true)
    outlined = theme["category"] == "Folio"
    shadow = """    shadow {
        on
        softness 20
        spread 1
        offset x=0 y=5
        color "#00000050"
        inactive-color "#00000036"
    }
""" if outlined else ""
    radius = theme.get("cornerRadius", 12.0 if outlined else 0.0)
    active = mix_hex(b["base00"], b["base05"], 0.11) if outlined else b["base0F"]
    inactive = mix_hex(b["base00"], b["base05"], 0.07) if outlined else "transparent"
    niri_kdl = f"""layout {{
    {"focus-ring { off; }" if outlined else ""}
    {"border" if outlined else "focus-ring"} {{
        on
        width 1
        active-color "{active}"
        inactive-color "{inactive}"
        urgent-color "{b['base08']}"
    }}
{shadow}    tab-indicator {{
        active-color "{b['base05']}"
        inactive-color "{b['base03']}"
    }}
}}
window-rule {{
    geometry-corner-radius {float(radius):.1f}
    clip-to-geometry true
}}
"""
    write_atomic(os.path.join(THEME_DIR, "niri.kdl"), niri_kdl)

    # 3. Ghostty palette (included via config-file = ?...)
    ghostty_conf = f"""background = {raw['base00']}
foreground = {raw['base05']}
cursor-color = {raw['base05']}
selection-background = {raw['base02']}
selection-foreground = {raw['base05']}
palette = 0={b['base00']}
palette = 1={b['base08']}
palette = 2={b['base0B']}
palette = 3={b['base0A']}
palette = 4={b['base0D']}
palette = 5={b['base0E']}
palette = 6={b['base0C']}
palette = 7={b['base05']}
palette = 8={b['base03']}
palette = 9={b['base08']}
palette = 10={b['base0B']}
palette = 11={b['base0A']}
palette = 12={b['base0D']}
palette = 13={b['base0E']}
palette = 14={b['base0C']}
palette = 15={b['base07']}
"""
    write_atomic(os.path.join(THEME_DIR, "ghostty.conf"), ghostty_conf)

    # 4. tmux + gitmux
    tmux_conf = f"""set -g status-style "fg={b['base04']},bg=default"
set -g status-left "#[fg={accent},bg=default,bold]#S#[fg={b['base03']},nobold]  ·  "
set -g window-status-format "#[fg={b['base03']}]#I #[fg={b['base04']}]#W#{{?window_zoomed_flag, 󰊓,}}"
set -g window-status-current-format "#[fg={accent},bold]#I #[fg={b['base06']}]#W#{{?window_zoomed_flag, 󰊓,}}"
set -g window-status-activity-style "fg={b['base0A']}"
set -g window-status-bell-style "fg={b['base08']}"
set -g status-right "#(gitmux -cfg {THEME_DIR}/gitmux.conf \\"#{{pane_current_path}}\\")  #[fg={b['base03']}]·  #[fg={b['base05']}]%H:%M "
set -g pane-border-style "fg={b['base02']}"
set -g pane-active-border-style "fg={b['base04']}"
set -g display-panes-colour "{b['base03']}"
set -g display-panes-active-colour "{accent}"
set -g message-style "fg={b['base05']},bg={b['base01']}"
set -g message-command-style "fg={b['base05']},bg={b['base01']}"
set -g mode-style "fg={b['base00']},bg={accent}"
set -g clock-mode-colour "{accent}"
set -g popup-style "fg={b['base05']},bg=default"
set -g popup-border-style "fg={b['base03']}"
set -g popup-border-lines single
"""
    write_atomic(os.path.join(THEME_DIR, "tmux.conf"), tmux_conf)

    gitmux_conf = f"""tmux:
  symbols:
      branch: ' '
      hashprefix: ':'
      ahead: '^'
      behind: 'v'
      staged: '+'
      conflict: '!'
      modified: '*'
      untracked: '?'
      stashed: '$'
      clean: ""
      insertions: '+'
      deletions: '-'
  styles:
      clear: '#[fg={b['base04']}]'
      state: '#[fg={b['base08']}]'
      branch: '#[fg={secondary}]'
      remote: '#[fg={b['base03']}]'
      divergence: '#[fg={b['base04']}]'
      staged: '#[fg={accent}]'
      conflict: '#[fg={b['base08']}]'
      modified: '#[fg={b['base0A']}]'
      untracked: '#[fg={b['base04']}]'
      stashed: '#[fg={b['base04']}]'
      clean: '#[fg={b['base04']}]'
      insertions: '#[fg={accent}]'
      deletions: '#[fg={b['base08']}]'
  layout: [branch, remote-branch, divergence, flags]
  options:
      branch_max_len: 0
      branch_trim: right
      ellipsis: …
      hide_clean: true
      swap_divergence: false
      divergence_space: false
"""
    write_atomic(os.path.join(THEME_DIR, "gitmux.conf"), gitmux_conf)

    # 5. Starship config (base template + active palette)
    with open(STARSHIP_TEMPLATE, "r", encoding="utf-8") as f:
        starship_base = f.read()
    starship_palette = f"""
[palettes.active]
accent = "{accent}"
secondary = "{secondary}"
red = "{b['base08']}"
yellow = "{b['base0A']}"
green = "{b['base0B']}"
blue = "{b['base0D']}"
purple = "{b['base0E']}"
muted = "{b['base04']}"
dim = "{b['base03']}"
"""
    write_atomic(
        os.path.join(THEME_DIR, "starship.toml"),
        starship_base + "\n" + starship_palette,
    )

    # 6. Fish universal colors + FZF colors (propagates live to all Fish sessions)
    fzf_opts = (
        f"--color bg:{b['base00']},bg+:{b['base01']},fg:{b['base04']},"
        f"fg+:{b['base06']},header:{accent},hl:{accent},hl+:{accent},"
        f"info:{b['base0A']},marker:{secondary},pointer:{accent},"
        f"prompt:{accent},spinner:{secondary}"
    )
    fish_script = f"""set -U fish_color_normal {raw['base05']}
set -U fish_color_command {accent_raw}
set -U fish_color_keyword {accent_raw}
set -U fish_color_param {raw['base05']}
set -U fish_color_option {raw['base04']}
set -U fish_color_quote {raw['base09']}
set -U fish_color_operator {raw['base04']}
set -U fish_color_redirection {secondary_raw}
set -U fish_color_end {raw['base04']}
set -U fish_color_escape {raw['base09']}
set -U fish_color_comment {raw['base04']}
set -U fish_color_autosuggestion {autosug}
set -U fish_color_error {raw['base08']}
set -U fish_color_cancel -r
set -U fish_color_valid_path --underline
set -U fish_color_selection {raw['base06']} --bold --background={raw['base02']}
set -U fish_color_search_match {raw['base07']} --background={raw['base02']}
set -U fish_color_match --background={raw['base03']}
set -U fish_color_history_current --bold
set -U fish_color_cwd {accent_raw}
set -U fish_color_cwd_root {raw['base08']}
set -U fish_color_host {raw['base05']}
set -U fish_color_host_remote {raw['base04']}
set -U fish_color_user {raw['base05']}
set -U fish_color_status {raw['base08']}
set -U fish_pager_color_completion {raw['base05']}
set -U fish_pager_color_description {raw['base04']}
set -U fish_pager_color_prefix {raw['base07']} --bold
set -U fish_pager_color_progress {raw['base00']} --background={accent_raw}
set -U fish_pager_color_selected_background --background={raw['base02']}
set -Ux FZF_DEFAULT_OPTS "{fzf_opts}"
"""
    fish_path = os.path.join(THEME_DIR, "fish.fish")
    write_atomic(fish_path, fish_script)

    # 7. Neovim palette (loaded at startup & on SIGUSR1)
    nvim_lines = [
        "return {",
        f"  accent = '{accent}',",
        f"  secondary = '{secondary}',",
    ] + [f"  {k} = '{v}'," for k, v in b.items()] + ["}"]
    write_atomic(os.path.join(THEME_DIR, "nvim.lua"), "\n".join(nvim_lines) + "\n")

    # 8. GTK3 & GTK4 CSS (imported on line 1 of gtk-3.0/gtk.css & gtk-4.0/gtk.css)
    gtk_css = f"""@define-color accent_color {accent};
@define-color accent_bg_color {accent};
@define-color accent_fg_color {b['base00']};
@define-color destructive_color {b['base08']};
@define-color destructive_bg_color {b['base08']};
@define-color destructive_fg_color {b['base00']};
@define-color success_color {b['base0B']};
@define-color success_bg_color {b['base0B']};
@define-color success_fg_color {b['base00']};
@define-color warning_color {b['base0A']};
@define-color warning_bg_color {b['base0A']};
@define-color warning_fg_color {b['base00']};
@define-color error_color {b['base08']};
@define-color error_bg_color {b['base08']};
@define-color error_fg_color {b['base00']};
@define-color window_bg_color {b['base00']};
@define-color window_fg_color {b['base05']};
@define-color view_bg_color {b['base00']};
@define-color view_fg_color {b['base05']};
@define-color headerbar_bg_color {b['base01']};
@define-color headerbar_fg_color {b['base05']};
@define-color headerbar_border_color rgba(0, 0, 0, 0.35);
@define-color headerbar_backdrop_color @window_bg_color;
@define-color headerbar_shade_color rgba(0, 0, 0, 0.07);
@define-color headerbar_darker_shade_color rgba(0, 0, 0, 0.07);
@define-color sidebar_bg_color {b['base01']};
@define-color sidebar_fg_color {b['base05']};
@define-color sidebar_backdrop_color @window_bg_color;
@define-color sidebar_shade_color rgba(0, 0, 0, 0.07);
@define-color secondary_sidebar_bg_color @sidebar_bg_color;
@define-color secondary_sidebar_fg_color @sidebar_fg_color;
@define-color secondary_sidebar_backdrop_color @sidebar_backdrop_color;
@define-color secondary_sidebar_shade_color @sidebar_shade_color;
@define-color card_bg_color {b['base01']};
@define-color card_fg_color {b['base05']};
@define-color card_shade_color rgba(0, 0, 0, 0.07);
@define-color dialog_bg_color {b['base01']};
@define-color dialog_fg_color {b['base05']};
@define-color popover_bg_color {b['base01']};
@define-color popover_fg_color {b['base05']};
@define-color popover_shade_color rgba(0, 0, 0, 0.07);
@define-color shade_color rgba(0, 0, 0, 0.07);
@define-color scrollbar_outline_color {b['base02']};
"""
    write_atomic(os.path.join(THEME_DIR, "gtk.css"), gtk_css)

    # 9. btop theme
    btop_theme = f"""theme[main_bg]="{b['base00']}"
theme[main_fg]="{b['base05']}"
theme[title]="{b['base06']}"
theme[hi_fg]="{accent}"
theme[selected_bg]="{b['base02']}"
theme[selected_fg]="{accent}"
theme[inactive_fg]="{b['base04']}"
theme[graph_text]="{b['base06']}"
theme[meter_bg]="{b['base02']}"
theme[proc_misc]="{secondary}"
theme[cpu_box]="{b['base03']}"
theme[mem_box]="{b['base03']}"
theme[net_box]="{b['base03']}"
theme[proc_box]="{b['base03']}"
theme[div_line]="{b['base02']}"
theme[temp_start]="{secondary}"
theme[temp_mid]="{b['base0A']}"
theme[temp_end]="{b['base08']}"
theme[cpu_start]="{secondary}"
theme[cpu_mid]="{accent}"
theme[cpu_end]="{b['base08']}"
theme[free_start]="{b['base0A']}"
theme[free_mid]="{secondary}"
theme[free_end]="{accent}"
theme[cached_start]="{secondary}"
theme[cached_mid]="{accent}"
theme[cached_end]="{b['base0A']}"
theme[available_start]="{b['base08']}"
theme[available_mid]="{b['base0A']}"
theme[available_end]="{accent}"
theme[used_start]="{secondary}"
theme[used_mid]="{accent}"
theme[used_end]="{b['base08']}"
theme[download_start]="{secondary}"
theme[download_mid]="{accent}"
theme[download_end]="{b['base07']}"
theme[upload_start]="{b['base04']}"
theme[upload_mid]="{secondary}"
theme[upload_end]="{accent}"
theme[process_start]="{secondary}"
theme[process_mid]="{accent}"
theme[process_end]="{b['base08']}"
"""
    write_atomic(os.path.join(THEME_DIR, "btop.theme"), btop_theme)

    # 10. Zathura colors
    def rgb_css(h):
        r, g, bl = hex_to_rgb(h)
        return f"rgb({r}, {g}, {bl})"

    def rgba_css(h, a):
        r, g, bl = hex_to_rgb(h)
        return f"rgba({r}, {g}, {bl}, {a})"

    zathura_conf = f"""set default-bg "{rgb_css(b['base00'])}"
set default-fg "{rgb_css(b['base05'])}"
set statusbar-bg "{rgb_css(b['base01'])}"
set statusbar-fg "{rgb_css(b['base04'])}"
set inputbar-bg "{rgb_css(b['base00'])}"
set inputbar-fg "{rgb_css(b['base06'])}"
set completion-bg "{rgb_css(b['base01'])}"
set completion-fg "{rgb_css(b['base05'])}"
set completion-highlight-bg "{rgb_css(accent)}"
set completion-highlight-fg "{rgb_css(b['base00'])}"
set highlight-color "{rgba_css(b['base0A'], 0.45)}"
set highlight-active-color "{rgba_css(accent, 0.55)}"
set notification-bg "{rgb_css(b['base01'])}"
set notification-fg "{rgb_css(b['base06'])}"
set notification-error-bg "{rgb_css(b['base01'])}"
set notification-error-fg "{rgb_css(b['base08'])}"
set notification-warning-bg "{rgb_css(b['base01'])}"
set notification-warning-fg "{rgb_css(b['base0A'])}"
set recolor-lightcolor "{rgb_css(b['base00'])}"
set recolor-darkcolor "{rgb_css(b['base05'])}"
"""
    write_atomic(os.path.join(THEME_DIR, "zathura"), zathura_conf)

    # Live reloads (best-effort; safe during activation when session isn't running).
    # NixOS wrappers truncate process comm to 15 chars (e.g. `.ghostty-wrappe`).
    push_ghostty_osc(b)
    run_quiet(["quickshell", "ipc", "call", "theme", "reload"])
    run_quiet(["niri", "msg", "action", "load-config-file"])
    run_quiet(["pkill", "-USR2", "-x", ".ghostty-wrappe"])
    run_quiet(["pkill", "-USR2", "-x", "ghostty"])
    run_quiet(["pkill", "-USR1", "-x", "nvim"])
    run_quiet(["pkill", "-USR1", "-x", ".nvim-wrapped"])
    run_quiet(["fish", "-c", f"source {fish_path}"])

    uid = os.getuid()
    tmux_path = os.path.join(THEME_DIR, "tmux.conf")
    for pattern in (f"/run/user/{uid}/tmux-{uid}/*", f"/tmp/tmux-{uid}/*"):
        for sock in glob.glob(pattern):
            run_quiet(["tmux", "-S", sock, "source-file", tmux_path])

    if not quiet:
        print(f"Switched theme -> {theme['name']} ({theme['id']})")


def main():
    themes = load_themes()
    args = [a for a in sys.argv[1:] if a != "--quiet"]
    quiet = "--quiet" in sys.argv[1:]

    if not args or args[0] == "current":
        cid = current_id(themes)
        t = next(x for x in themes if x["id"] == cid)
        print(f"{t['id']}\t{t['name']}\t{t['category']}")
        return

    cmd = args[0]
    if cmd == "list":
        cid = current_id(themes)
        for t in themes:
            mark = "*" if t["id"] == cid else " "
            print(f"{mark} {t['id']:22s}  [{t['category']:10s}]  {t['name']} — {t['desc']}")
        return

    if cmd == "init":
        cid = current_id(themes)
        t = next(x for x in themes if x["id"] == cid)
        apply_theme(t, quiet=True)
        return

    if cmd in ("next", "prev"):
        cid = current_id(themes)
        idx = next(i for i, x in enumerate(themes) if x["id"] == cid)
        step = 1 if cmd == "next" else -1
        apply_theme(themes[(idx + step) % len(themes)], quiet=quiet)
        return

    if cmd == "random":
        cid = current_id(themes)
        pool = [t for t in themes if t["id"] != cid] or themes
        apply_theme(random.choice(pool), quiet=quiet)
        return

    q = cmd.lower()
    match = next((t for t in themes if t["id"] == q), None)
    if match is None:
        match = next((t for t in themes if t["name"].lower() == q), None)
    if match is None:
        match = next((t for t in themes if q in t["id"] or q in t["name"].lower()), None)
    if match is None:
        print(f"Unknown theme: {cmd}\nRun `theme-switch list` to see available themes.", file=sys.stderr)
        sys.exit(1)

    apply_theme(match, quiet=quiet)


if __name__ == "__main__":
    main()
