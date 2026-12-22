{ config, lib, ... }:
{
  config = lib.mkIf config.ofavor.desktop.enable {
    programs.niri.settings = {
      cursor.hide-when-typing = true;
      input = {
        keyboard = {
          xkb = {
            layout = "us,ru";
            options = "grp:alt_shift_toggle";
          };
        };
        touchpad = {
          tap = true;
          natural-scroll = true;
          accel-speed = -0.2;
          scroll-factor = 0.6;
        };
      };
    };
  };
}
