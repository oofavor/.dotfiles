{
  pkgs,
  lib,
  config,
  ...
}:
{
  options.ofavor.games.osu.enable = lib.mkEnableOption "osu!lazer";

  config = lib.mkIf (config.ofavor.games.enable || config.ofavor.games.osu.enable) {
    home.packages = with pkgs; [ osu-lazer-bin ];
  };
}
