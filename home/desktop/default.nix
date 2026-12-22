{ lib, ... }:
{
  imports = [
    ./launcher.nix
    ./niri
    ./notifications.nix
    ./powerlog.nix
    ./rices/dasi
    ./rices/noctalia
    ./services.nix
    ./screen-tools.nix
    ./lock.nix
    ./themes
  ];

  options.ofavor.desktop = {
    enable = lib.mkEnableOption "desktop environment";
    rice = lib.mkOption {
      type = lib.types.enum [
        "dasi"
        "noctalia"
      ];
      default = "dasi";
      description = "Active desktop shell rice.";
    };
    outputs.internal = lib.mkOption {
      type = lib.types.str;
      description = "Niri connector for the built-in panel.";
    };
  };

  # rofi isn't installed, but stylix's target still sets the renamed programs.rofi.font option.
  config.stylix.targets.rofi.enable = false;
}
