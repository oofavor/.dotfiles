{ lib, config, pkgs, ... }:
let
  batteryAlerts = pkgs.writeShellScript "battery-alerts" ''
    battery=/sys/class/power_supply/BAT0
    previous=0
    while [[ -r $battery/capacity ]]; do
      current=$(<"$battery/capacity")
      if [[ $(<"$battery/status") == Discharging ]] &&
         (( (previous > 35 && current <= 35) || (previous > 20 && current <= 20) )); then
        ${pkgs.libnotify}/bin/notify-send -a Battery "Battery at $current%"
      fi
      previous=$current
      ${pkgs.coreutils}/bin/sleep 30
    done
  '';
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    systemd.user.services.battery-alerts = {
      Unit.PartOf = [ "graphical-session.target" ];
      Service.ExecStart = "${batteryAlerts}";
      Install.WantedBy = [ "graphical-session.target" ];
    };
  };
}
