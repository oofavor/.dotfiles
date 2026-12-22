{ config, lib, ... }:
let
  slots = import ./slots.nix;
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    programs.niri.settings = {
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
          matches = [ { app-id = "^dev[.]dasi[.]Scratchpad$"; } ];
          open-floating = true;
          default-column-width.proportion = 0.7;
          default-window-height.proportion = 0.6;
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
      ]
      ++ map (slot: {
        inherit (slot) matches;
        open-on-workspace = slot.name;
      }) (builtins.filter (slot: slot ? matches) slots);

      layer-rules = [
        {
          # Blurred wallpaper copy drawn by Quickshell sits behind the overview.
          matches = [ { namespace = "^qs-backdrop$"; } ];
          place-within-backdrop = true;
        }
      ];
    };
  };
}
