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

    # LibreOffice owns registrymodifications.xcu, so patch the UI locale in place
    home.activation.libreofficeRussian = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      xcu="${config.xdg.configHome}/libreoffice/4/user/registrymodifications.xcu"
      if [ ! -f "$xcu" ]; then
        run mkdir -p "$(dirname "$xcu")"
        run tee "$xcu" > /dev/null <<'EOF'
      <?xml version="1.0" encoding="UTF-8"?>
      <oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
      </oor:items>
      EOF
      fi
      run ${pkgs.gnused}/bin/sed -i '/oor:path="\/org.openoffice.Office.Linguistic\/General"><prop oor:name="UILocale"/d' "$xcu"
      run ${pkgs.gnused}/bin/sed -i 's|</oor:items>|<item oor:path="/org.openoffice.Office.Linguistic/General"><prop oor:name="UILocale" oor:op="fuse"><value>ru</value></prop></item>\n</oor:items>|' "$xcu"
    '';
  };
}
