{ pkgs, config, ... }:
{
  # sops-nix for home-manager. The age key is generated once per machine and
  # backed up in Bitwarden; .sops.yaml at the repo root lists who can decrypt.
  # Edit a secret with `sops secrets/<file>.yaml`.
  sops.age.keyFile = "${config.xdg.configHome}/sops/age/keys.txt";

  home.packages = with pkgs; [
    sops
    age
  ];
}
