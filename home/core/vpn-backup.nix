{
  pkgs,
  lib,
  config,
  ...
}:
let
  backupVpn = pkgs.writeShellApplication {
    name = "backup-vpn";
    runtimeInputs = [
      pkgs.openssh
      pkgs.coreutils
      pkgs.findutils
      pkgs.gnutar
      pkgs.gzip
      pkgs.sqlite
      pkgs.util-linux
      pkgs.gnugrep
      pkgs.rclone
    ];
    text = builtins.readFile ./backup-vpn.sh;
  };
in
{
  options.ofavor.vpnBackup.enable = lib.mkEnableOption "daily backup of RU and Aeza VPN VPSes";

  config = lib.mkIf config.ofavor.vpnBackup.enable {
    systemd.user.services.vpn-backup = {
      Unit = {
        Description = "Daily backup of RU and Aeza VPN VPSes";
        After = [ "network-online.target" ];
        StartLimitIntervalSec = 600;
        StartLimitBurst = 3;
      };
      Service = {
        Type = "oneshot";
        ExecStart = "${lib.getExe backupVpn}";
        Restart = "on-failure";
        RestartSec = "60s";
      };
    };

    systemd.user.timers.vpn-backup = {
      Unit = {
        Description = "Run daily VPN VPS backup";
      };
      Timer = {
        OnCalendar = "daily";
        RandomizedDelaySec = "15m";
        Persistent = true;
      };
      Install = {
        WantedBy = [ "timers.target" ];
      };
    };
  };
}
