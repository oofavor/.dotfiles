{ config, lib, ... }:
let
  names = map (slot: slot.name) (import ./slots.nix);
  workspaces = lib.imap1 (i: name: {
    inherit name;
    key = toString i;
    id = lib.fixedWidthNumber 2 i;
  }) names;
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    programs.niri.settings = {
      # Hosts assign monitors independently using the stable two-digit ids.
      workspaces = builtins.listToAttrs (
        map (ws: lib.nameValuePair ws.id { inherit (ws) name; }) workspaces
      );
      binds =
        with config.lib.niri.actions;
        lib.mergeAttrsList (
          map (ws: {
            "Mod+${ws.key}".action = focus-workspace ws.name;
            # niri-flake does not expose move-column-to-workspace.
            "Mod+Shift+${ws.key}".action =
              spawn (lib.getExe config.programs.niri.package) "msg" "action" "move-column-to-workspace"
                ws.name;
          }) workspaces
        );
    };
  };
}
