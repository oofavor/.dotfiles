{
  pkgs,
  lib,
  config,
  ...
}:
{
  config = lib.mkIf (config.ofavor.games.enable || config.ofavor.games.osu.enable) {
    home.packages = with pkgs; [ osu-lazer-bin ];
  };
}
