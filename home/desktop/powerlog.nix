{
  pkgs,
  lib,
  config,
  ...
}:
let
  powerlog = pkgs.writeShellApplication {
    name = "powerlog";
    runtimeInputs = [
      pkgs.python3
      config.programs.niri.package
    ];
    runtimeEnv.POWERLOG_INTERNAL_OUTPUT = config.ofavor.desktop.outputs.internal;
    text = ''
      exec python3 ${../../scripts/powerlog.py} "$@"
    '';
  };
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    home.packages = [ powerlog ];

    systemd.user.services.powerlog = {
      Unit = {
        Description = "Sample battery draw and active app usage";
        After = [ "graphical-session.target" ];
      };
      Service = {
        Type = "oneshot";
        ExecStart = "${lib.getExe powerlog} sample";
        Nice = 19;
        IOSchedulingClass = "idle";
      };
    };

    systemd.user.timers.powerlog = {
      Unit = {
        Description = "Periodic low-overhead battery telemetry sampler";
        PartOf = [ "graphical-session.target" ];
      };
      Timer = {
        OnBootSec = "60s";
        OnUnitActiveSec = "60s";
        # Coalesce with other system timers so we don't cause extra CPU wakeups.
        AccuracySec = "15s";
      };
      Install = {
        WantedBy = [ "graphical-session.target" ];
      };
    };
  };
}
