{ lib, config, ... }:
{
  imports = [
    ./quickshell
  ];

  config = lib.mkIf (config.ofavor.desktop.enable && config.ofavor.desktop.rice == "dasi") {
    # Dasi's editorial Mono + Paper palette catalog and bundled fonts.
    ofavor.desktop.themes.catalog = ./themes.json;
    programs.dasi-launcher.fontsDir = ./quickshell/config/fonts;

    # Keep screenshot annotations square.
    programs.satty.settings.general.corner-roundness = lib.mkForce 0;
  };
}
