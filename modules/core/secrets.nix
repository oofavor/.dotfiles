{ username, ... }:
{
  # System secrets (sops.secrets.<name>) decrypt with the same age key as
  # home-manager's, so one key backed up in Bitwarden opens everything.
  sops.age.keyFile = "/home/${username}/.config/sops/age/keys.txt";
}
