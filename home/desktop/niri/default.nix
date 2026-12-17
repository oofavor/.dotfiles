{
  pkgs,
  config,
  lib,
  ...
}:
let
  colors = config.lib.stylix.colors.withHashtag;
  inherit (config.ofavor.desktop) lockCommand;
  niriMsg = "${lib.getExe config.programs.niri.package} msg";

  # Fast Quickshell IPC via folio-launcher's Unix-socket bridge (<1ms vs ~112ms
  # for `quickshell ipc call`, with automatic fallback to `quickshell ipc call`).
  qs =
    target: fn: args:
    [
      "folio-launcher"
      "qs"
      target
      fn
    ]
    ++ args;

  # Brightness goes through the shell so the OSD shows; plain brightnessctl
  # keeps the keys working if the shell isn't running.
  brightness = shellArgs: fallback: [
    "sh"
    "-c"
    "folio-launcher qs brightness ${shellArgs} || brightnessctl set ${fallback}"
  ];

  # Auto-suspend when idle on battery only (leave AC sessions awake).
  suspendOnBattery = pkgs.writeShellApplication {
    name = "suspend-on-battery";
    runtimeInputs = [ pkgs.systemd ];
    text = ''
      read -r status < /sys/class/power_supply/BAT0/status 2>/dev/null || exit 0
      [ "$status" = "Discharging" ] || exit 0
      exec systemctl suspend-then-hibernate
    '';
  };

  # Login layout: Ghostty on "code", Zen on "web", Throne on "misc". Window rules
  # place each app on its slot; focus returns to Ghostty once Throne has opened.
  startupApps = pkgs.writeShellApplication {
    name = "niri-startup-apps";
    runtimeInputs = [
      config.programs.niri.package
      pkgs.coreutils
      pkgs.jq
    ];
    text = ''
      window_id() {
        niri msg --json windows | jq -er --arg app "$1" 'first(.[] | select(.app_id == $app) | .id)'
      }

      wait_for() {
        for _ in $(seq 100); do
          window_id "$1" && return 0
          sleep 0.1
        done
        return 1
      }

      ghostty &
      zen-twilight &
      Throne &

      # Throne takes focus when it opens; hand it back to the terminal.
      wait_for com.mitchellh.ghostty >/dev/null || true
      wait_for Throne >/dev/null || true
      if term=$(window_id com.mitchellh.ghostty); then
        niri msg action focus-window --id "$term"
      fi
    '';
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
    text = ''
      pattern="$1"
      shift

      focused_app=$(niri msg --json focused-window 2>/dev/null | jq -r '.app_id // empty')
      if [ -n "$focused_app" ] && printf '%s' "$focused_app" | grep -Eq "$pattern"; then
        exec niri msg action focus-window-previous
      fi

      target_id=$(niri msg --json windows 2>/dev/null | jq -r --arg re "$pattern" '
        first(.[] | select((.app_id // "") | test($re)) | .id) // empty
      ')
      if [ -n "$target_id" ]; then
        exec niri msg action focus-window --id "$target_id"
      fi

      exec "$@"
    '';
  };
in
{
  config = lib.mkIf config.ofavor.desktop.enable {

    home.packages = with pkgs; [
      brightnessctl
      xwayland-satellite # niri starts it on demand for X11 apps
    ];

    # Append optional live theme include to niri's generated config so `theme-switch`
    # updates border and tab-indicator colors on the fly without a rebuild.
    xdg.configFile.niri-config.source = lib.mkForce (
      pkgs.runCommand "niri-config.kdl" { } ''
        cat ${pkgs.writeText "niri-base.kdl" config.programs.niri.finalConfig} > $out
        # Blur the windows under Folio. The client supplies the rounded region.
        cat >> "$out" <<'KDL'

        layer-rule {
            match namespace="^folio-launcher$"
            background-effect {
                xray false
            }
        }

        layer-rule {
            match namespace="^folio-notify$"
            block-out-from "screencast"
            background-effect {
                xray false
            }
        }
        KDL
        printf '\ninclude optional=true "%s/theme/niri.kdl"\n' "${config.xdg.configHome}" >> $out
        ${lib.getExe config.programs.niri.package} validate -c $out
      ''
    );

    services.swayidle = {
      enable = true;
      timeouts = [
        {
          timeout = 150;
          command = "${pkgs.brightnessctl}/bin/brightnessctl -s set 10";
          resumeCommand = "${pkgs.brightnessctl}/bin/brightnessctl -r";
        }
        {
          timeout = 300;
          command = lockCommand;
        }
        {
          timeout = 330;
          command = "${niriMsg} action power-off-monitors";
          resumeCommand = "${niriMsg} action power-on-monitors";
        }
        {
          timeout = 720;
          command = lib.getExe suspendOnBattery;
        }
      ];
      events = {
        before-sleep = "${lockCommand} --before-sleep";
        # Rearm the fingerprint reader for the lock screen.
        after-resume = "${lib.getExe config.programs.quickshell.package} ipc call lock resume";
        lock = lockCommand;
      };
    };

    programs.swaylock = {
      enable = true;
      settings = {
        image = "${../../../assets/background.jpg}";
        scaling = "fill";
        show-failed-attempts = true;
        # Override Stylix's base0B green highlights with crisp monochrome off-white.
        key-hl-color = lib.mkForce config.lib.stylix.colors.base06;
        ring-ver-color = lib.mkForce config.lib.stylix.colors.base06;
      };
    };

    programs.niri.settings = {
      outputs."BOE 0x0AF2 Unknown" = {
        scale = 2;
        position = {
          x = 0;
          y = 0;
        };
        mode = {
          width = 2560;
          height = 1600;
          refresh = 120.000;
        };
      };

      outputs."PNP(AOC) 24G1WG4 0x00000E96" = {
        # 16px gap after eDP-1 (1280) creates a velocity-based sticky edge:
        # normal movement stops at the left edge for Zen's compact sidebar,
        # while a brisk swipe jumps across to the laptop.
        position = {
          x = 1296;
          y = 0;
        };
        mode = {
          width = 1920;
          height = 1080;
          refresh = 144.001;
        };
      };

      # Dual-monitor role split: main focus (code, web) lives on the external
      # 24" display; companion slots (chat, notes, misc) stay on the laptop.
      # When HDMI-A-1 is unplugged, niri automatically moves code & web to eDP-1.
      workspaces = {
        "01" = {
          name = "code";
          open-on-output = "HDMI-A-1";
        };
        "02" = {
          name = "web";
          open-on-output = "HDMI-A-1";
        };
        "03" = {
          name = "chat";
          open-on-output = "eDP-1";
        };
        "04" = {
          name = "notes";
          open-on-output = "eDP-1";
        };
        "05" = {
          name = "misc";
          open-on-output = "eDP-1";
        };
      };

      spawn-at-startup = [ { argv = [ (lib.getExe startupApps) ]; } ];

      prefer-no-csd = true;
      hotkey-overlay.skip-at-startup = true;
      screenshot-path = "~/Pictures/Screenshots/%Y-%m-%d_%H-%M-%S.png";

      cursor.hide-when-typing = true;

      layout = {
        gaps = 8;
        center-focused-column = "on-overflow";
        always-center-single-column = true;
        background-color = "transparent";

        default-column-width.proportion = 0.5;
        preset-column-widths = [
          { proportion = 1.0 / 3.0; }
          { proportion = 0.5; }
          { proportion = 2.0 / 3.0; }
          { proportion = 0.85; }
          { proportion = 1.0; }
        ];

        # Match Folio before the live palette is generated.
        focus-ring.enable = false;
        border = {
          enable = true;
          width = 1;
          active.color = colors.base02;
          inactive.color = colors.base01;
          urgent.color = colors.base08;
        };

        shadow.enable = false;

        tab-indicator = {
          hide-when-single-tab = true;
          place-within-column = true;
          width = 4;
          gap = 4;
          corner-radius = 2;
          active.color = colors.base06;
          inactive.color = colors.base03;
        };
      };

      overview = {
        zoom = 0.45;
        workspace-shadow.enable = true;
      };

      window-rules = [
        {
          geometry-corner-radius =
            let
              r = 12.0;
            in
            {
              top-left = r;
              top-right = r;
              bottom-left = r;
              bottom-right = r;
            };
          clip-to-geometry = true;
          draw-border-with-background = false;
        }
        {
          # Dialogs and small utilities float instead of taking a column.
          matches = [
            { app-id = "^pwvucontrol$"; }
            { app-id = "^com\\.saivert\\.pwvucontrol$"; }
            { app-id = "^nm-connection-editor$"; }
            { app-id = "^\\.?blueman-manager(-wrapped)?$"; }
            { app-id = "^org\\.gnome\\.Calculator$"; }
            { app-id = "^nomacs$"; }
            { title = "^Picture-in-Picture$"; }
            { app-id = "^org\\.kde\\.polkit-kde-authentication-agent-1$"; }
            { title = "^(Open|Save) (File|Folder|As)"; }
          ];
          open-floating = true;
        }
        {
          # Slot 1 (code): login terminal + IDEs always land on "code".
          # Ad-hoc terminals (Mod+Return) still open on the active workspace.
          matches = [
            {
              app-id = "^com\\.mitchellh\\.ghostty$";
              at-startup = true;
            }
            { app-id = "^com\\.t3tools\\.T3Code$"; }
            { app-id = "^(code|Code)$"; }
            { app-id = "^[Aa]ntigravity"; }
          ];
          open-on-workspace = "code";
        }
        {
          # Slot 2 (web): browsers.
          matches = [
            { app-id = "^zen-twilight$"; }
            { app-id = "^(chromium|chromium-browser)$"; }
          ];
          open-on-workspace = "web";
        }
        {
          # Slot 3 (chat): messengers.
          matches = [
            { app-id = "^(org\\.telegram\\.desktop|TelegramDesktop)$"; }
            { app-id = "^[Vv]esktop$"; }
          ];
          open-on-workspace = "chat";
        }
        {
          # Slot 4 (notes): knowledge base & document reader.
          matches = [
            { app-id = "^(obsidian|md\\.obsidian\\.Obsidian)$"; }
            { app-id = "^org\\.pwmt\\.zathura$"; }
          ];
          open-on-workspace = "notes";
        }
        {
          # Slot 5 (misc): background utilities.
          matches = [
            { app-id = "^Throne$"; }
            { app-id = "^(org\\.qbittorrent\\.qBittorrent|qbittorrent)$"; }
          ];
          open-on-workspace = "misc";
        }
      ];

      layer-rules = [
        {
          # Blurred wallpaper copy drawn by Quickshell sits behind the overview.
          matches = [ { namespace = "^qs-backdrop$"; } ];
          place-within-backdrop = true;
        }
      ];

      input = {
        keyboard = {
          xkb = {
            layout = "us,ru";
            options = "ctrl:nocaps,grp:alt_shift_toggle";
          };
        };
        touchpad = {
          tap = true;
          natural-scroll = true;
          accel-speed = -0.2;
          scroll-factor = 0.6;
        };
      };

      environment = {
        QT_QPA_PLATFORM = "wayland";
      };

      binds = with config.lib.niri.actions; {
        # ── Workspaces ──
        "Mod+1".action = focus-workspace "code";
        "Mod+2".action = focus-workspace "web";
        "Mod+3".action = focus-workspace "chat";
        "Mod+4".action = focus-workspace "notes";
        "Mod+5".action = focus-workspace "misc";

        "Mod+Shift+1".action = spawn "niri" "msg" "action" "move-column-to-workspace" "code";
        "Mod+Shift+2".action = spawn "niri" "msg" "action" "move-column-to-workspace" "web";
        "Mod+Shift+3".action = spawn "niri" "msg" "action" "move-column-to-workspace" "chat";
        "Mod+Shift+4".action = spawn "niri" "msg" "action" "move-column-to-workspace" "notes";
        "Mod+Shift+5".action = spawn "niri" "msg" "action" "move-column-to-workspace" "misc";

        "Mod+o".action.toggle-overview = [ ];
        "Mod+WheelScrollDown" = {
          cooldown-ms = 150;
          action.focus-workspace-down = [ ];
        };
        "Mod+WheelScrollUp" = {
          cooldown-ms = 150;
          action.focus-workspace-up = [ ];
        };

        # ── Focus & movement ──
        "Mod+h".action = focus-column-left;
        "Mod+l".action = focus-column-right;
        "Mod+j".action.focus-window-or-workspace-down = [ ];
        "Mod+k".action.focus-window-or-workspace-up = [ ];
        "Mod+Shift+h".action = move-column-left;
        "Mod+Shift+l".action = move-column-right;
        "Mod+Shift+j".action.move-window-down-or-to-workspace-down = [ ];
        "Mod+Shift+k".action.move-window-up-or-to-workspace-up = [ ];

        "Mod+comma".action.consume-or-expel-window-left = [ ];
        "Mod+period".action.consume-or-expel-window-right = [ ];

        # ── Monitors ──
        "Mod+Ctrl+h".action.focus-monitor-left = [ ];
        "Mod+Ctrl+l".action.focus-monitor-right = [ ];
        "Mod+Ctrl+j".action.focus-monitor-down = [ ];
        "Mod+Ctrl+k".action.focus-monitor-up = [ ];
        "Mod+Ctrl+Shift+h".action.move-column-to-monitor-left = [ ];
        "Mod+Ctrl+Shift+l".action.move-column-to-monitor-right = [ ];
        "Mod+Ctrl+Shift+j".action.move-column-to-monitor-down = [ ];
        "Mod+Ctrl+Shift+k".action.move-column-to-monitor-up = [ ];
        "Mod+Ctrl+m".action.move-workspace-to-monitor-next = [ ];

        # ── Sizing ──
        "Mod+minus".action = set-column-width "-10%";
        "Mod+equal".action = set-column-width "+10%";
        "Mod+s".action = maximize-column;
        "Mod+w".action.switch-preset-column-width = [ ];
        "Mod+f".action.fullscreen-window = [ ];
        "Mod+Shift+c".action.center-column = [ ];
        "Mod+t".action.toggle-column-tabbed-display = [ ];
        "Mod+v".action = toggle-window-floating;
        "Mod+Shift+v".action.switch-focus-between-floating-and-tiling = [ ];

        # ── Apps & shell ──
        "Mod+Tab".action.focus-window-previous = [ ];
        "Mod+Shift+Tab".action.focus-workspace-previous = [ ];
        "Mod+Shift+g".action.spawn = [
          (lib.getExe niriJump)
          "^com\\.mitchellh\\.ghostty$"
          "ghostty"
        ];
        "Mod+Shift+b".action.spawn = [
          (lib.getExe niriJump)
          "^zen-twilight$"
          "zen-twilight"
        ];
        "Mod+Shift+e".action.spawn = [
          (lib.getExe niriJump)
          "^com\\.t3tools\\.T3Code$"
          "t3code-desktop"
        ];
        "Mod+Shift+d".action.spawn = [
          (lib.getExe niriJump)
          "^(org\\.telegram\\.desktop|TelegramDesktop)$"
          "Telegram"
        ];

        "Mod+q".action = spawn "ghostty";
        "Mod+Return".action = spawn "ghostty";
        "Mod+e".action = spawn "strata";
        "Mod+r".action.spawn = [
          "folio-launcher"
          "toggle"
        ];
        "Mod+d".action.spawn = [
          "folio-launcher"
          "toggle"
          "dashboard"
        ];
        "Mod+Space".action.spawn = [
          "folio-launcher"
          "toggle"
        ];
        "Mod+Ctrl+v".action.spawn = [
          "folio-launcher"
          "toggle"
          ";"
        ];
        "Mod+Ctrl+period".action.spawn = [
          "folio-launcher"
          "toggle"
          ":"
        ];
        "Mod+Ctrl+t".action.spawn = [
          "folio-launcher"
          "toggle"
          "@theme "
        ];
        "Mod+Ctrl+o".action.spawn = [
          "folio-launcher"
          "toggle"
          "@tms "
        ];
        "Mod+Ctrl+s".action.spawn = [
          "folio-launcher"
          "toggle"
          "@ssh "
        ];
        "Mod+Ctrl+b".action.spawn = qs "bar" "toggle" [ ];
        "Mod+a".action.spawn = [
          "folio-launcher"
          "toggle"
          "@"
        ];
        "Mod+b".action.spawn = qs "panels" "toggle" [ "calendar" ];
        "Mod+p".action.spawn = [
          "folio-launcher"
          "toggle"
          "@"
        ];
        "Mod+n".action.spawn = [
          "folio-launcher"
          "toggle"
          "@notifications "
        ];
        "Mod+slash".action.spawn = qs "panels" "toggle" [ "keys" ];
        "Mod+Shift+n".action.spawn = qs "notifications" "toggleDnd" [ ];
        "Mod+Escape".action.spawn = qs "panels" "toggle" [ "powermenu" ];
        "Mod+Alt+l".action.spawn = [
          "sh"
          "-c"
          lockCommand
        ];

        "Mod+c".action = close-window;
        "Mod+Shift+m".action = quit;
        "Mod+Shift+slash".action.show-hotkey-overlay = [ ];

        # ── Screenshots ──
        "Print".action.screenshot = [ ];
        "Mod+Shift+s".action.screenshot = [ ];
        "Ctrl+Print".action.screenshot-screen = [ ];
        "Alt+Print".action.screenshot-window = [ ];

        # ── Hardware keys ──
        XF86MonBrightnessUp = {
          allow-when-locked = true;
          action.spawn = brightness "increment" "+5%";
        };

        XF86MonBrightnessDown = {
          allow-when-locked = true;
          action.spawn = brightness "decrement" "5%-";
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
