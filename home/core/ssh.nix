{ config, ... }:
{
  # Public halves of the keys, so ssh can pick the right key from an agent
  # (gcr now, Bitwarden's later) even when no private key file is on disk.
  home.file = {
    ".ssh/id_ed25519.pub".source = ./ssh/id_ed25519.pub;
    ".ssh/aeza_vps.pub".source = ./ssh/aeza_vps.pub;
    ".ssh/ru_vps.pub".source = ./ssh/ru_vps.pub;
  };

  # This repo is public, so the alias -> address map lives encrypted in
  # secrets/ssh.yaml. sops-nix decrypts it at login and ssh Includes it above
  # the blocks below, which add everything except HostName.
  sops.secrets.ssh-hosts = {
    sopsFile = ../../secrets/ssh.yaml;
    key = "hosts";
    path = "${config.home.homeDirectory}/.ssh/hosts";
  };

  programs.ssh = {
    enable = true;
    enableDefaultConfig = false;
    includes = [
      config.sops.secrets.ssh-hosts.path
      "config.local"
    ];
    settings =
      let
        vps = key: {
          User = "root";
          IdentityFile = "~/.ssh/${key}";
          IdentitiesOnly = "yes";
          ServerAliveInterval = 60;
          ServerAliveCountMax = 5;
        };
      in
      {
        aeza = vps "aeza_vps";
        ru = vps "ru_vps";
      };
  };
}
