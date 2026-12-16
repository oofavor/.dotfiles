{
  pkgs,
  lib,
  config,
  ...
}:
let
  c = config.lib.stylix.colors.withHashtag;

  # Name nested repos and bookmarks relative to their search_dir root
  # (e.g. `mobile/koma` instead of flattening to `koma`).
  tmux-sessionizer = pkgs.tmux-sessionizer.overrideAttrs (old: {
    patches = (old.patches or [ ]) ++ [ ./tms-relative-names.patch ];
  });

  # `tms` wrapper: regenerates the config on every run so each directory in
  # ~/projects shows up. Git repos come from search_dirs; anything that is
  # not a repo gets bookmarked (bookmarking repos too would duplicate them).
  tms = pkgs.writeShellApplication {
    name = "tms";
    runtimeInputs = with pkgs; [
      coreutils
      findutils
      jq
    ];
    text = ''
      config_file="''${XDG_RUNTIME_DIR:-/tmp}/tms.toml"
      tmp_file="$config_file.$$"

      theme_json="${config.xdg.configHome}/theme/current.json"
      hl="${c.base06}"; hl_txt="${c.base00}"; bdr="${c.base03}"; info="${c.base04}"; prmpt="${c.base05}"
      if [ -r "$theme_json" ]; then
        hl="$(jq -r '.accent // empty' "$theme_json" 2>/dev/null || true)"; hl="''${hl:-${c.base06}}"
        hl_txt="$(jq -r '.base00 // empty' "$theme_json" 2>/dev/null || true)"; hl_txt="''${hl_txt:-${c.base00}}"
        bdr="$(jq -r '.base03 // empty' "$theme_json" 2>/dev/null || true)"; bdr="''${bdr:-${c.base03}}"
        info="$(jq -r '.base04 // empty' "$theme_json" 2>/dev/null || true)"; info="''${info:-${c.base04}}"
        prmpt="$(jq -r '.secondary // empty' "$theme_json" 2>/dev/null || true)"; prmpt="''${prmpt:-${c.base05}}"
      fi

      {
        cat <<'TOML'
      display_full_path = false
      search_submodules = true
      recursive_submodules = false
      switch_filter_unknown = false
      session_sort_order = "Alphabetical"
      vcs_providers = ["git"]

      bookmarks = [
      TOML

        if [ -d "$HOME/projects" ]; then
          find "$HOME/projects" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -print \
            | sort \
            | while IFS= read -r project; do
                [ -e "$project/.git" ] && continue
                printf '  %s,\n' "$(printf '%s' "$project" | jq -R .)"
              done
        fi

        printf ']\n'
        cat <<TOML

      [picker_colors]
      highlight_color = "$hl"
      highlight_text_color = "$hl_txt"
      border_color = "$bdr"
      info_color = "$info"
      prompt_color = "$prmpt"

      [[search_dirs]]
      path = "~/obsidian"
      depth = 10

      [[search_dirs]]
      path = "~/.dotfiles"
      depth = 10

      [[search_dirs]]
      path = "~/projects"
      depth = 10
      TOML
      } > "$tmp_file"

      mv "$tmp_file" "$config_file"
      TMS_CONFIG_FILE="$config_file" exec ${tmux-sessionizer}/bin/tms "$@"
    '';
  };
in
{
  home.packages = [
    tms
    pkgs.gitmux
  ];

  home.file.".gitmux.conf".text = ''
    tmux:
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
          clear: '#[fg=${c.base04}]'
          state: '#[fg=${c.base08}]'
          branch: '#[fg=${c.base05}]'
          remote: '#[fg=${c.base03}]'
          divergence: '#[fg=${c.base04}]'
          staged: '#[fg=${c.base06}]'
          conflict: '#[fg=${c.base08}]'
          modified: '#[fg=${c.base04}]'
          untracked: '#[fg=${c.base04}]'
          stashed: '#[fg=${c.base04}]'
          clean: '#[fg=${c.base04}]'
          insertions: '#[fg=${c.base06}]'
          deletions: '#[fg=${c.base08}]'
      layout: [branch, remote-branch, divergence, flags]
      options:
          branch_max_len: 0
          branch_trim: right
          ellipsis: …
          hide_clean: true
          swap_divergence: false
          divergence_space: false
  '';

  # Status bar is styled by hand below.
  stylix.targets.tmux.enable = false;

  # Reload any running tmux server so theme/config updates take effect immediately.
  # Check both XDG_RUNTIME_DIR (/run/user/<uid>) and /tmp since NixOS HM activation
  # runs without XDG_RUNTIME_DIR exported.
  home.activation.reloadTmux = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    uid="$(${pkgs.coreutils}/bin/id -u)"
    for sock in "/run/user/$uid"/tmux-"$uid"/* "/tmp"/tmux-"$uid"/*; do
      if [ -S "$sock" ]; then
        ${pkgs.tmux}/bin/tmux -S "$sock" source-file "${config.xdg.configHome}/tmux/tmux.conf" 2>/dev/null || true
      fi
    done
  '';

  programs.tmux = {
    enable = true;
    baseIndex = 1;
    newSession = true;
    clock24 = false;
    terminal = "tmux-256color";

    # Stop tmux+escape craziness.
    escapeTime = 0;

    plugins = with pkgs.tmuxPlugins; [
      sensible
      {
        plugin = resurrect;
        extraConfig = ''
          set -g @resurrect-strategy-nvim 'session'
        '';
      }
      {
        plugin = continuum;
        extraConfig = ''
          set-option -g @continuum-restore 'on'
        '';
      }
      yank
      vim-tmux-navigator
    ];

    extraConfig = ''
      unbind C-b
      set -g prefix C-\;
      bind C-\; send-prefix
      setw -g mode-keys vi
      bind v copy-mode
      bind -T copy-mode-vi v send-keys -X begin-selection
      set-option -g mouse on
      set -g renumber-windows on

      set -as terminal-features ",xterm-ghostty:RGB,xterm-256color:RGB"
      set -ga terminal-overrides '*:Ss=\E[%p1%d q:Se=\E[ q'
      set-environment -g COLORTERM "truecolor"

      bind c new-window -c "#{pane_current_path}"
      bind C-o display-popup -E "tms"
      bind C-w command-prompt -p "Rename active session to: " "run-shell 'tms rename %1'"

      set -g status on
      set -g status-position bottom
      set -g status-interval 30
      set -g status-justify left
      set -g status-style "fg=${c.base04},bg=default"

      # Session pill on the left, windows as soft tabs, git + clock on the right.
      set -g status-left-length 40
      set -g status-left "#[fg=${c.base06},bg=default,bold]#S#[fg=${c.base03},nobold]  ·  "

      set -g window-status-style "default"
      set -g window-status-current-style "default"
      set -g window-status-separator " "
      set -g window-status-format "#[fg=${c.base03}]#I #[fg=${c.base04}]#W#{?window_zoomed_flag, 󰊓,}"
      set -g window-status-current-format "#[fg=${c.base06},bold]#I #[fg=${c.base06}]#W#{?window_zoomed_flag, 󰊓,}"
      set -g window-status-activity-style "fg=${c.base0A}"
      set -g window-status-bell-style "fg=${c.base08}"

      set -g status-right-length 80
      set -g status-right "#(gitmux -cfg $HOME/.gitmux.conf \"#{pane_current_path}\")  #[fg=${c.base03}]·  #[fg=${c.base05}]%H:%M "

      set -g pane-border-lines single
      set -g pane-border-style "fg=${c.base02}"
      set -g pane-active-border-style "fg=${c.base04}"
      set -g display-panes-colour "${c.base03}"
      set -g display-panes-active-colour "${c.base06}"

      set -g message-style "fg=${c.base05},bg=${c.base01}"
      set -g message-command-style "fg=${c.base05},bg=${c.base01}"
      set -g mode-style "fg=${c.base00},bg=${c.base06}"
      set -g clock-mode-colour "${c.base06}"
      set -g popup-style "fg=${c.base05},bg=default"
      set -g popup-border-lines single
      set -g popup-border-style "fg=${c.base03}"

      # Live theme overrides written by `theme-switch`.
      source-file -q "${config.xdg.configHome}/theme/tmux.conf"
    '';
  };
}
