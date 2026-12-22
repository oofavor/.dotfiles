{ ... }:
let
  internal = "eDP-1";
  external = "HDMI-A-1";
in
{
  imports = [
    ../../home
    # Disabled for now to save battery; uncomment to re-enable harpo.
    # ../../private/harpo.nix
    ../../private/claude.nix
  ];

  ofavor.desktop.outputs.internal = internal;
  ofavor.desktop.enable = true;
  ofavor.desktop.rice = "dasi";
  ofavor.vpnBackup.enable = true;
  ofavor.games.osu.enable = true;
  ofavor.games.prism.enable = true;
  ofavor.dev.android.enable = true;
  ofavor.dev.langs = [
    "rust"
    "node"
    "go"
    "python"
  ];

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
      "01".open-on-output = external;
      "02".open-on-output = external;
      "03".open-on-output = internal;
      "04".open-on-output = internal;
      "05".open-on-output = internal;
    };
  };
}
