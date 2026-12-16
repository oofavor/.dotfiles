{ ... }:
{
  imports = [
    ./git.nix
    ./tmux.nix
    ./utils.nix
    ./shell.nix
    ./nix.nix
    ./secrets.nix
    ./ssh.nix
    ./sysstats.nix
    ./vpn-backup.nix
  ];

  home.stateVersion = "24.11"; # Did you read the comment?
}
