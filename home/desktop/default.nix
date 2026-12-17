{ ... }:
{
  imports = [
    ./launcher
    ./niri
    ./notifications.nix
    ../../folio-notify
    ./powerlog.nix
    ./rices/folio
    ./services.nix
    ./screen-tools.nix
    ./lock.nix
    ./themes
  ];

  # rofi isn't installed, but stylix's target still sets the renamed programs.rofi.font option.
  stylix.targets.rofi.enable = false;
}
