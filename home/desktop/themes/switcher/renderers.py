"""Render application configuration without touching the filesystem or session."""

import json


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


def render(theme, theme_dir, starship_base):
    accent = theme[theme["accent"]]
    secondary = theme[theme["secondary"]]
    b = {f"base0{i:X}": theme[f"base0{i:X}"] for i in range(16)}
    raw = {k: strip_hash(v) for k, v in b.items()}
    return {
        "active": theme["id"] + "\n",
        "current.json": current(theme, b, accent, secondary),
        "niri.kdl": niri(theme, b),
        "ghostty.conf": ghostty(b, raw),
        "tmux.conf": tmux(b, accent, theme_dir),
        "gitmux.conf": gitmux(b, accent, secondary),
        "starship.toml": starship(b, accent, secondary, starship_base),
        "fish.fish": fish(b, raw, accent, secondary),
        "nvim.lua": nvim(b, accent, secondary),
        "gtk.css": gtk(b, accent),
        "btop.theme": btop(b, accent, secondary),
        "zathura": zathura(b, accent),
    }


def current(theme, b, accent, secondary):
    current_payload = {
        "id": theme["id"],
        "name": theme["name"],
        "category": theme["category"],
        "desc": theme["desc"],
        "mode": theme.get("mode", "dark"),
        "glassStyle": theme.get("glassStyle", "clear"),
        "canvas": theme.get("canvas", b["base00"]),
        "accent": accent,
        "secondary": secondary,
        **b,
    }
    return json.dumps(current_payload, indent=2) + "\n"


def niri(theme, b):
    outlined = theme["category"] == "Dasi"
    mono = theme["id"] == "mono"
    shadow = """    shadow {
        on
        softness 20
        spread 1
        offset x=0 y=5
        color "#00000050"
        inactive-color "#00000036"
    }
""" if outlined and not mono else ""
    radius = theme.get("cornerRadius", 12.0 if outlined else 0.0)
    active = mix_hex(b["base00"], b["base05"], 0.11) if outlined else b["base0F"]
    inactive = mix_hex(b["base00"], b["base05"], 0.07) if outlined else "transparent"
    if mono:
        shadow = "    shadow { off; }\n"
        active, inactive = b["base0F"], b["base02"]
    # Niri exposes the overview backdrop between workspaces during a swipe.
    niri_kdl = f"""overview {{
    backdrop-color "{theme.get('canvas', b['base00'])}"
}}
layout {{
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
    return niri_kdl


def ghostty(b, raw):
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
    return ghostty_conf


def tmux(b, accent, theme_dir):
    tmux_conf = f"""set -g status-style "fg={b['base04']},bg=default"
set -g status-left "#[fg={accent},bg=default,bold]#S#[fg={b['base03']},nobold]  ·  "
set -g window-status-format "#[fg={b['base03']}]#I #[fg={b['base04']}]#W#{{?window_zoomed_flag, 󰊓,}}"
set -g window-status-current-format "#[fg={accent},bold]#I #[fg={b['base06']}]#W#{{?window_zoomed_flag, 󰊓,}}"
set -g window-status-activity-style "fg={b['base0A']}"
set -g window-status-bell-style "fg={b['base08']}"
set -g status-right "#(gitmux -cfg {theme_dir}/gitmux.conf \\"#{{pane_current_path}}\\")  #[fg={b['base03']}]·  #[fg={b['base05']}]%H:%M "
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
    return tmux_conf


def gitmux(b, accent, secondary):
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
    return gitmux_conf


def starship(b, accent, secondary, starship_base):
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
    return starship_base + "\n" + starship_palette


def fish(b, raw, accent, secondary):
    accent_raw = strip_hash(accent)
    secondary_raw = strip_hash(secondary)
    autosug = strip_hash(mix_hex(b["base03"], b["base04"], 0.45))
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
    return fish_script


def nvim(b, accent, secondary):
    nvim_lines = [
        "return {",
        f"  accent = '{accent}',",
        f"  secondary = '{secondary}',",
    ] + [f"  {k} = '{v}'," for k, v in b.items()] + ["}"]
    return "\n".join(nvim_lines) + "\n"


def gtk(b, accent):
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
    return gtk_css


def btop(b, accent, secondary):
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
    return btop_theme


def zathura(b, accent):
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
    return zathura_conf
