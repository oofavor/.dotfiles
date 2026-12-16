{
  pkgs,
  lib,
  config,
  ...
}:
{
  # Packages that should be installed to the user profile.
  home.packages = with pkgs; [
    just # like make
    zip
    unzip
    ripgrep
    gnused # sed
    gnutar # tar
    pciutils # lspci
    usbutils # lsusb
    jq # JSON processing
    killall
    glow # render markdown in terminal
    pinentry-gnome3 # graphical/curses passphrase prompt for rbw
  ];

  # Lightweight Rust Bitwarden CLI (works against self-hosted Vaultwarden on aeza).
  programs.rbw.enable = true;

  # Seed writable config once so `rbw config set email ...` and future edits work
  # without storing the account email in the dotfiles repo.
  home.activation.rbwInit = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    cfg="${config.xdg.configHome}/rbw/config.json"
    if [ ! -f "$cfg" ]; then
      run mkdir -p "$(dirname "$cfg")"
      run tee "$cfg" > /dev/null <<'EOF'
    {
      "base_url": "https://aeza.taila93728.ts.net:8222",
      "lock_timeout": 28800,
      "pinentry": "pinentry-gnome3"
    }
    EOF
    fi
  '';
}
