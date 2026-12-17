{
  inputs,
  pkgs,
  lib,
  config,
  ...
}:
{
  imports = [ inputs.rex.homeManagerModules.default ];

  # Installs rex and its xterm-rex terminfo, adds the SSH fallback to
  # ~/.ssh/config (programs.ssh is enabled in core/ssh.nix), and runs a
  # personal server as a systemd user service named `rex`.
  # Lingering is enabled in private/vpn.nix so the service stays up at boot.
  services.rex = {
    enable = true;
    # Exposed over the host's Tailscale Serve on HTTPS port 7297
    # (hosts/wawa/configuration.nix). Tailscale forwards the caller's identity,
    # and Rex only admits the host node's Tailscale owner.
    extraListen = [ "tailnet-serve:///run/user/1000/rex/serve.sock" ];
  };

  # Native Linux client for Rex (attaches to the server above).
  home.packages = lib.optionals config.ofavor.desktop.enable [
    inputs.rex-rune.packages.${pkgs.stdenv.hostPlatform.system}.default
  ];
}
