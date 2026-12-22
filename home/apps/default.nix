{
  pkgs,
  lib,
  config,
  ...
}:
{
  imports = [
    ./clients.nix
    ./games
    ./editors.nix
    ./terminals.nix
    ./media.nix
    ./libreoffice.nix
    ./mime.nix
    ./learnharness.nix
  ];

  config = lib.mkIf config.ofavor.desktop.enable {
    stylix.icons = {
      enable = true;
      # Monochrome folder tint to match the Noir palette.
      # Skip patchShebangs (an icon theme has no scripts; scanning 100k+ SVGs takes minutes).
      package = (pkgs.papirus-icon-theme.override { color = "grey"; }).overrideAttrs {
        dontPatchShebangs = true;
      };
      dark = "Papirus-Dark";
      light = "Papirus-Light";
    };

    # adw-gtk3 defaults to its light stylesheet in GTK3 apps unless
    # prefer-dark is set. Let Stylix handle GTK fonts/cursor/adw-gtk3 while
    # importing `~/.config/theme/gtk.css` on line 1 so live themes apply cleanly.
    stylix.targets.gtk.colors.enable = false;
    gtk = {
      gtk3.extraConfig.gtk-application-prefer-dark-theme = 1;
      gtk4.extraConfig.gtk-application-prefer-dark-theme = 1;
    };
    xdg.configFile."gtk-3.0/gtk.css".text = ''
      @import url("file://${config.xdg.configHome}/theme/gtk.css");
    '';
    xdg.configFile."gtk-4.0/gtk.css".text = ''
      @import url("file://${config.xdg.configHome}/theme/gtk.css");
    '';

    home.packages = with pkgs; [
      nomacs
      file-roller # standalone archive GUI
    ];
  };
}
