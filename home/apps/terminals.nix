{
  pkgs,
  lib,
  config,
  ...
}:
{
  config = lib.mkIf config.ofavor.desktop.enable {
    home.sessionVariables = {
      TERMINAL = "ghostty";
    };

    # Reload single-instance Ghostty when config/Stylix theme changes on switch.
    # On NixOS the wrapped binary's comm is truncated to `.ghostty-wrappe`.
    home.activation.reloadGhostty = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      run ${pkgs.procps}/bin/pkill -USR2 -x .ghostty-wrappe 2>/dev/null || true
      run ${pkgs.procps}/bin/pkill -USR2 -x ghostty 2>/dev/null || true
    '';

    programs.ghostty = {
      enable = true;
      # Font and opacity come from Stylix; live colors come from `theme-switch`.
      settings = {
        theme = lib.mkForce "${config.xdg.configHome}/theme/ghostty.conf";
        # no ligatures!!!
        font-feature = "-calt, -liga, -dlig";
        gtk-single-instance = true;
        linux-cgroup = "never";

        # Fill the whole window: no padding; leftover pixels use the plain background.
        window-padding-y = 0;
        window-padding-color = "background";
        # Avoid compositor blur passes on every streamed line to save GPU power.
        background-blur = false;

        # Solid block everywhere; stop shell integration switching it to a bar at the prompt.
        cursor-style = "block";
        cursor-style-blink = false;
        shell-integration-features = "no-cursor";
        mouse-hide-while-typing = true;
      };
    };
  };
}
