{
  pkgs,
  lib,
  config,
  ...
}:
let
  c = config.lib.stylix.colors.withHashtag;

  projectIndex = import ./project-index.nix { inherit pkgs; };

  # Accept named bookmarks without running TMS's second repository scanner.
  tmux-sessionizer = pkgs.tmux-sessionizer.overrideAttrs (old: {
    patches = (old.patches or [ ]) ++ [ ./tms-relative-names.patch ];
  });

  tms = pkgs.writeShellApplication {
    name = "tms";
    runtimeInputs = with pkgs; [
      coreutils
      projectIndex
      jq
    ];
    runtimeEnv = {
      TMS_BIN = "${tmux-sessionizer}/bin/tms";
      TMS_THEME = "${config.xdg.configHome}/theme/current.json";
      BASE06 = c.base06;
      BASE00 = c.base00;
      BASE03 = c.base03;
      BASE04 = c.base04;
      BASE05 = c.base05;
    };
    text = builtins.readFile ./tms.sh;
  };
in
{
  home.packages = [
    projectIndex
    (pkgs.writeShellApplication {
      name = "worktrees";
      runtimeInputs = [
        pkgs.git
        pkgs.fzf
        projectIndex
      ];
      text = ''
        exec ${lib.getExe pkgs.python3} ${./worktrees.py} "$@"
      '';
    })
    tms
    pkgs.gitmux
  ];

  home.file.".gitmux.conf" = lib.mkIf (!config.ofavor.desktop.enable) {
    text = ''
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
  };

  # Status bar is styled by hand below.
  stylix.targets.tmux.enable = false;

  # Reload any running tmux server so theme/config updates take effect immediately.
  # Check both XDG_RUNTIME_DIR (/run/user/<uid>) and /tmp since NixOS HM activation
  # runs without XDG_RUNTIME_DIR exported.
  home.activation.reloadTmux = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    uid="$(${lib.getExe' pkgs.coreutils "id"} -u)"
    for sock in "/run/user/$uid"/tmux-"$uid"/* "/tmp"/tmux-"$uid"/*; do
      case "$sock" in */dasi-scratch) continue ;; esac
      if [ -S "$sock" ]; then
        run ${lib.getExe pkgs.tmux} -S "$sock" source-file "${config.xdg.configHome}/tmux/tmux.conf" 2>/dev/null || true
      fi
    done
  '';

  programs.tmux = {
    enable = true;
    baseIndex = 1;
    newSession = true;
    clock24 = true;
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
