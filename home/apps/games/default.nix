{ lib, ... }:
{
  options.ofavor.games.enable = lib.mkEnableOption "gaming packages";

  imports = [
    ./osu.nix
    ./prism.nix
  ];
}
