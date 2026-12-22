{
  pkgs,
  config,
  lib,
  ...
}:
let
  keys = lib.importJSON ./keys.json;
  inherit (config.ofavor.desktop) lockCommand;
  launcherExe = lib.getExe config.programs.dasi-launcher.package;
  brightnessctlExe = lib.getExe pkgs.brightnessctl;

  isDasi = config.ofavor.desktop.rice == "dasi";
  noctaliaExe = lib.getExe config.programs.noctalia.package;

  # Fast Quickshell IPC via dasi-launcher's Unix-socket bridge (<1ms vs ~112ms
  # for `quickshell ipc call`, with automatic fallback to `quickshell ipc call`).
  qs =
    target: fn: args:
    [
      launcherExe
      "qs"
      target
      fn
    ]
    ++ args;

  # Brightness goes through the active shell so the OSD shows; plain brightnessctl
  # keeps the keys working if the shell isn't running.
  brightness = shellArgs: noctaliaCmd: fallback: [
    "sh"
    "-c"
    (
      if isDasi then
        "${launcherExe} qs brightness ${shellArgs} || ${brightnessctlExe} set ${fallback}"
      else
        "${noctaliaExe} msg ${noctaliaCmd} || ${brightnessctlExe} set ${fallback}"
    )
  ];

  scratchpad = pkgs.writeShellApplication {
    name = "dasi-scratchpad";
    runtimeInputs = [
      config.programs.niri.package
      pkgs.tmux
      pkgs.jq
    ];
    text = builtins.readFile ./scratchpad.sh;
  };

  # Jump-or-spawn with toggle-back: focus matching window, bounce back to previous
  # window if already focused, or spawn the app if not running.
  niriJump = pkgs.writeShellApplication {
    name = "niri-jump";
    runtimeInputs = [
      config.programs.niri.package
      pkgs.gnugrep
      pkgs.jq
    ];
    text = builtins.readFile ./jump.sh;
  };
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    programs.niri.settings = {
      binds = with config.lib.niri.actions; {
        # ── Workspaces ──
        ${keys.overview}.action.toggle-overview = [ ];
        "Mod+WheelScrollDown" = {
          cooldown-ms = 150;
          action.focus-workspace-down = [ ];
        };
        "Mod+WheelScrollUp" = {
          cooldown-ms = 150;
          action.focus-workspace-up = [ ];
        };

        # ── Focus & movement ──
        ${keys.focus.h}.action = focus-column-left;
        ${keys.focus.l}.action = focus-column-right;
        ${keys.focus.j}.action.focus-window-or-workspace-down = [ ];
        ${keys.focus.k}.action.focus-window-or-workspace-up = [ ];
        ${keys.move.h}.action = move-column-left;
        ${keys.move.l}.action = move-column-right;
        ${keys.move.j}.action.move-window-down-or-to-workspace-down = [ ];
        ${keys.move.k}.action.move-window-up-or-to-workspace-up = [ ];

        ${keys.split}.action.consume-or-expel-window-left = [ ];
        ${keys.splitAlt}.action.consume-or-expel-window-right = [ ];

        # ── Monitors ──
        ${keys.focusMonitor.h}.action.focus-monitor-left = [ ];
        ${keys.focusMonitor.l}.action.focus-monitor-right = [ ];
        ${keys.focusMonitor.j}.action.focus-monitor-down = [ ];
        ${keys.focusMonitor.k}.action.focus-monitor-up = [ ];
        ${keys.sendMonitor.h}.action.move-column-to-monitor-left = [ ];
        ${keys.sendMonitor.l}.action.move-column-to-monitor-right = [ ];
        ${keys.sendMonitor.j}.action.move-column-to-monitor-down = [ ];
        ${keys.sendMonitor.k}.action.move-column-to-monitor-up = [ ];
        ${keys.moveWorkspace}.action.move-workspace-to-monitor-next = [ ];

        # ── Sizing ──
        ${keys.resize}.action = set-column-width "-10%";
        ${keys.resizeAlt}.action = set-column-width "+10%";
        ${keys.maximize}.action = maximize-column;
        ${keys.widths}.action.switch-preset-column-width = [ ];
        ${keys.fullscreen}.action.fullscreen-window = [ ];
        ${keys.center}.action.center-column = [ ];
        ${keys.tabs}.action.toggle-column-tabbed-display = [ ];
        ${keys.float}.action = toggle-window-floating;
        ${keys.switchFloat}.action.switch-focus-between-floating-and-tiling = [ ];

        # ── Apps & shell ──
        ${keys.previousWindow}.action.focus-window-previous = [ ];
        ${keys.previousWorkspace}.action.focus-workspace-previous = [ ];
        ${keys.focusRex}.action.spawn = [
          (lib.getExe niriJump)
          "^dev\\.shuv\\.rex-rune$"
          "rex-rune"
        ];
        ${keys.focusZen}.action.spawn = [
          (lib.getExe niriJump)
          "^zen-twilight$"
          "zen-twilight"
        ];
        ${keys.focusT3}.action.spawn = [
          (lib.getExe niriJump)
          "^com\\.t3tools\\.T3Code$"
          "t3code-desktop"
        ];
        ${keys.focusTelegram}.action.spawn = [
          (lib.getExe niriJump)
          "^(org\\.telegram\\.desktop|TelegramDesktop)$"
          "Telegram"
        ];

        ${keys.scratch}.action = spawn (lib.getExe scratchpad);
        ${keys.terminal}.action = spawn "ghostty";
        ${keys.rex}.action = spawn "rex-rune";
        ${keys.files}.action = spawn "strata";
        ${keys.searchAlt}.action.spawn = [
          launcherExe
          "toggle"
        ];
        ${keys.dashboard}.action.spawn = [
          launcherExe
          "toggle"
          "dashboard"
        ];
        ${keys.search}.action.spawn = [
          launcherExe
          "toggle"
        ];
        ${keys.clipboard}.action.spawn = [
          launcherExe
          "toggle"
          ";"
        ];
        ${keys.emoji}.action.spawn = [
          launcherExe
          "toggle"
          ":"
        ];
        ${keys.themes}.action.spawn = [
          launcherExe
          "toggle"
          "@theme "
        ];
        ${keys.projects}.action.spawn = [
          launcherExe
          "toggle"
          "@tmux "
        ];
        ${keys.ssh}.action.spawn = [
          launcherExe
          "toggle"
          "@ssh "
        ];
        ${keys.bar}.action.spawn =
          if isDasi then
            qs "bar" "toggle" [ ]
          else
            [
              noctaliaExe
              "msg"
              "bar-toggle"
            ];
        ${keys.connectors}.action.spawn = [
          launcherExe
          "toggle"
          "@"
        ];
        ${keys.calendar}.action.spawn =
          if isDasi then
            qs "panels" "toggle" [ "calendar" ]
          else
            [
              noctaliaExe
              "msg"
              "panel-toggle"
              "control-center"
            ];
        ${keys.notifications}.action.spawn = [
          launcherExe
          "toggle"
          "@notifications "
        ];
        ${keys.help}.action.spawn =
          if isDasi then
            qs "panels" "toggle" [ "keys" ]
          else
            [
              noctaliaExe
              "msg"
              "settings-toggle"
            ];
        ${keys.index}.action.spawn =
          if isDasi then
            qs "panels" "toggle" [ "index" ]
          else
            [
              noctaliaExe
              "msg"
              "panel-toggle"
              "wallpaper"
            ];
        ${keys.dnd}.action.spawn =
          if isDasi then
            qs "notifications" "toggleDnd" [ ]
          else
            [
              noctaliaExe
              "msg"
              "notification-dnd-toggle"
            ];
        ${keys.session}.action.spawn =
          if isDasi then
            qs "panels" "toggle" [ "powermenu" ]
          else
            [
              noctaliaExe
              "msg"
              "panel-toggle"
              "session"
            ];
        ${keys.lock}.action.spawn = [ lockCommand ];

        ${keys.close}.action = close-window;
        "Mod+Shift+m".action = quit;
        "Mod+Shift+slash".action.show-hotkey-overlay = [ ];

        # ── Screenshots ──
        ${keys.screenshotAlt}.action.screenshot = [ ];
        ${keys.screenshot}.action.screenshot = [ ];
        "Ctrl+Print".action.screenshot-screen = [ ];
        "Alt+Print".action.screenshot-window = [ ];

        # ── Hardware keys ──
        XF86MonBrightnessUp = {
          allow-when-locked = true;
          action.spawn = brightness "increment" "brightness-up" "+5%";
        };

        XF86MonBrightnessDown = {
          allow-when-locked = true;
          action.spawn = brightness "decrement" "brightness-down" "5%-";
        };

        XF86AudioRaiseVolume = {
          allow-when-locked = true;
          action.spawn = [
            "wpctl"
            "set-volume"
            "-l"
            "1.0"
            "@DEFAULT_AUDIO_SINK@"
            "5%+"
          ];
        };

        XF86AudioLowerVolume = {
          allow-when-locked = true;
          action.spawn = [
            "wpctl"
            "set-volume"
            "@DEFAULT_AUDIO_SINK@"
            "5%-"
          ];
        };

        XF86AudioMute = {
          allow-when-locked = true;
          action.spawn = [
            "wpctl"
            "set-mute"
            "@DEFAULT_AUDIO_SINK@"
            "toggle"
          ];
        };

        XF86AudioMicMute = {
          allow-when-locked = true;
          action.spawn = [
            "wpctl"
            "set-mute"
            "@DEFAULT_AUDIO_SOURCE@"
            "toggle"
          ];
        };

        XF86AudioPlay = {
          allow-when-locked = true;
          action.spawn = [
            "playerctl"
            "play-pause"
          ];
        };

        XF86AudioNext = {
          allow-when-locked = true;
          action.spawn = [
            "playerctl"
            "next"
          ];
        };

        XF86AudioPrev = {
          allow-when-locked = true;
          action.spawn = [
            "playerctl"
            "previous"
          ];
        };
      };
    };
  };
}
