{
  pkgs,
  lib,
  config,
  ...
}:
let
  isNoctalia = config.ofavor.desktop.enable && config.ofavor.desktop.rice == "noctalia";
  wallDir = ../../../../assets/wallpapers;
  defaultWall = "${wallDir}/m3m57k.jpg";

  # Convert a base16 entry from ./themes.json into a Noctalia v5 Format 2 palette.
  mkNoctaliaPalette = t: {
    version = 2;
    base = "Golden Hour";
    dark = {
      primary = t.${t.accent};
      on_primary = t.base00;
      secondary = t.${t.secondary};
      on_secondary = t.base00;
      tertiary = t.base0C;
      on_tertiary = t.base00;
      error = t.base08;
      on_error = t.base00;
      surface = t.base00;
      on_surface = t.base05;
      surface_container = t.base01;
      on_surface_variant = t.base04;
      outline_variant = t.base02;
      shadow = t.canvas;
      hover = t.${t.accent};
      on_hover = t.base00;
      terminal = {
        normal = {
          black = t.base00;
          red = t.base08;
          green = t.base0B;
          yellow = t.base0A;
          blue = t.base0D;
          magenta = t.base0E;
          cyan = t.base0C;
          white = t.base05;
        };
        bright = {
          black = t.base03;
          red = t.base08;
          green = t.base0B;
          yellow = t.base0A;
          blue = t.base0D;
          magenta = t.base0E;
          cyan = t.base0C;
          white = t.base07;
        };
        foreground = t.base05;
        background = t.base00;
        selection_fg = t.base06;
        selection_bg = t.base02;
        cursor_text = t.base00;
        cursor = t.${t.accent};
      };
    };
  };

  catalog = lib.importJSON ./themes.json;
  palettes = builtins.listToAttrs (
    map (t: {
      name = t.name;
      value = mkNoctaliaPalette t;
    }) catalog
  );
in
{
  config = lib.mkIf isNoctalia {
    ofavor.desktop.themes.catalog = ./themes.json;
    programs.dasi-launcher.fontsDir = ../dasi/quickshell/config/fonts;
    # Use Golden Hour palettes instead of Stylix's Soft Graphite default.
    stylix.targets.noctalia.enable = false;

    programs.noctalia = {
      enable = true;
      systemd.enable = true;
      checkConfig = true;
      customPalettes = palettes;
      settings = {
        shell = {
          font_family = config.stylix.fonts.sansSerif.name;
          niri_overview_type_to_launch_enabled = true;
          niri_overview_close_on_launch_enabled = true;
        };
        theme = {
          mode = "dark";
          source = "custom";
          custom_palette = "Amber Storm";
          terminal_colors = "palette";
        };
        wallpaper = {
          enabled = true;
          directory = "${wallDir}";
          default.path = "${defaultWall}";
        };
        backdrop = {
          enabled = true;
        };
        bar.default = {
          enabled = true;
          position = "top";
        };
        notification = {
          colorize_icons = true;
          show_progress_bar = true;
        };
        lockscreen = {
          enabled = true;
          lock_before_suspend = true;
          fingerprint = true;
          transition = [ "golden" ];
          wallpaper = "${defaultWall}";
        };
      };
    };

    home.packages = with pkgs; [
      libnotify
      playerctl
      brightnessctl
      networkmanagerapplet
      pwvucontrol
    ];
  };
}
