{
  pkgs,
  lib,
  config,
  ...
}:
let
  fonts = config.stylix.fonts;

  qmlList = xs: "[" + lib.concatMapStringsSep ", " (x: ''"${x}"'') xs + "]";

  # Everything the QML reads from the system lives in this one generated singleton.
  generated = ''
    pragma Singleton

    import QtQuick
    import Quickshell

    Singleton {
        readonly property string fontSans: "${fonts.sansSerif.name}"
        readonly property string fontMono: "Geist Mono"

        readonly property var lockCommand: ${qmlList [ config.ofavor.desktop.lockCommand ]}
        readonly property string themeFile: "${config.xdg.configHome}/theme/current.json"
        readonly property string themeSwitch: "${lib.getExe config.ofavor.desktop.themes.package}"

        // Built-in panel whose refresh rate services/Display.qml manages.
        readonly property string internalOutput: "eDP-1"
        // Brightness ceiling on unplug (modules/power/BatteryBrightness.qml); ~0.04 W per percent.
        readonly property real batteryBrightnessCap: 0.35
        // Optional Rust Obsidian glass notification overlay (services/NotifyBridge.qml).
        readonly property bool rustNotifyOverlay: ${lib.boolToString config.ofavor.desktop.notifications.rustOverlay.enable}
    }
  '';
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    # Runs as a user service so it restarts if it crashes.
    programs.quickshell = {
      enable = true;
      systemd.enable = true;
    };
    systemd.user.services.quickshell.Unit = {
      PartOf = [ "graphical-session.target" ];
      X-Restart-Triggers = [
        "${config.xdg.configFile."quickshell".source}"
        "${config.xdg.configFile."quickshell/common/Generated.qml".source}"
      ];
    };

    home.packages = with pkgs; [
      wlsunset # night light
      libnotify
      playerctl
      networkmanagerapplet # nm-connection-editor
      pwvucontrol
    ];

    home.file.".local/share/fonts/folio" = {
      source = ./config/fonts;
      recursive = true;
    };

    xdg.configFile."quickshell" = {
      source = ./config;
      recursive = true;
    };
    xdg.configFile."quickshell/common/Generated.qml".text = generated;
  };
}
