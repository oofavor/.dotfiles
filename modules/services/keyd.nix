{ ... }:
{
  services.keyd = {
    enable = true;
    keyboards = {
      default = {
        ids = [ "*" ];
        settings = {
          main = {
            # Tap CapsLock for Esc, hold for Ctrl.
            capslock = "overload(control, esc)";
            # Hold RightAlt for universal home-row navigation everywhere.
            rightalt = "layer(nav)";
          };
          nav = {
            h = "left";
            j = "down";
            k = "up";
            l = "right";
            u = "pageup";
            d = "pagedown";
            i = "home";
            o = "end";
            backspace = "delete";
          };
        };
      };
    };
  };
}
