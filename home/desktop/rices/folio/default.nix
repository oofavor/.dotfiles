{ lib, config, ... }:
{
  imports = [
    ./quickshell
  ];

  config = lib.mkIf config.ofavor.desktop.enable {
    # Folio's editorial Mono + Paper palette catalog and bundled fonts.
    ofavor.desktop.themes.catalog = ./themes.json;
    ofavor.desktop.launcher.fontsDir = ./quickshell/config/fonts;

    # Keep screenshot annotations square.
    programs.satty.settings.general.corner-roundness = lib.mkForce 0;
  };
}
