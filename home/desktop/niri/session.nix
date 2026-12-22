{
  pkgs,
  config,
  lib,
  ...
}:
let
  inherit (config.ofavor.desktop) lockCommand;
  niriMsg = "${lib.getExe config.programs.niri.package} msg";
  brightnessctlExe = lib.getExe pkgs.brightnessctl;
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

  session = pkgs.writeShellApplication {
    name = "dasi-session";
    runtimeInputs = [
      config.programs.niri.package
      pkgs.libnotify
    ];
    text = ''
      exec ${lib.getExe pkgs.python3} ${./session.py} "$@"
    '';
  };
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    home.packages = with pkgs; [
      session
      brightnessctl
      xwayland-satellite # niri starts it on demand for X11 apps
    ];

    services.swayidle = {
      enable = true;
      timeouts = [
        {
          timeout = 150;
          command = "${brightnessctlExe} -s set 10%";
          resumeCommand = "${brightnessctlExe} -r";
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
        lock = lockCommand;
      }
      // lib.optionalAttrs (config.ofavor.desktop.rice == "dasi") {
        # Rearm the fingerprint reader for the Quickshell lock screen.
        after-resume = "${lib.getExe config.programs.quickshell.package} ipc call lock resume";
      };
    };

    programs.swaylock = {
      enable = true;
      settings = {
        image = "${
          if config.ofavor.desktop.rice == "noctalia" then
            ../../../assets/wallpapers/m3m57k.jpg
          else
            ../../../assets/background.jpg
        }";
        scaling = "fill";
        show-failed-attempts = true;
        # Override Stylix's base0B green highlights with crisp monochrome off-white.
        key-hl-color = lib.mkForce config.lib.stylix.colors.base06;
        ring-ver-color = lib.mkForce config.lib.stylix.colors.base06;
      };
    };

    programs.niri.settings = {
      spawn-at-startup = [
        {
          argv = [
            (lib.getExe session)
            "login"
          ];
        }
      ];

      environment = {
        QT_QPA_PLATFORM = "wayland";
      };
    };
  };
}
