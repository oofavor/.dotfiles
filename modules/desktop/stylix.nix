{ pkgs, ... }:
{
  stylix.enable = true;
  # nixos-unstable and home-manager master bump release versions before stylix does.
  stylix.enableReleaseChecks = false;
  stylix.polarity = "dark";

  # Default fallback scheme ("Soft Graphite") — eye-friendly matte dark base.
  # Live theme switching is handled on the fly by `theme-switch` (`Mod+Ctrl+T`).
  stylix.base16Scheme = {
    scheme = "Soft Graphite";
    author = "ofavor";
    base00 = "121214"; # background
    base01 = "19191c"; # panels, status bars
    base02 = "232327"; # selection, cards
    base03 = "3b3b42"; # borders, dim, gutter
    base04 = "7f7f88"; # muted foreground
    base05 = "c0c0c6"; # foreground
    base06 = "d2d2da"; # primary UI accent (soft silver)
    base07 = "e2e2e8"; # strong foreground
    base08 = "cf6d72"; # muted crimson — errors, urgent, destructive
    base09 = "b0b0b8"; # silver — constants, numbers
    base0A = "bdb7a8"; # pale ash — subtle warnings
    base0B = "9ea6a2"; # mineral silver — monochrome green slot
    base0C = "9aa5ad"; # mist silver — cyan slot
    base0D = "b6bec8"; # platinum silver — links, functions
    base0E = "aba6b8"; # pewter silver — keywords
    base0F = "74747c"; # neutral graphite — misc
  };

  stylix.cursor = {
    name = "Bibata-Modern-Classic";
    package = pkgs.bibata-cursors;
    size = 22;
  };

  stylix.fonts = {
    serif = {
      package = pkgs.noto-fonts;
      name = "Noto Serif";
    };

    sansSerif = {
      package = pkgs.geist-font;
      name = "Geist";
    };

    monospace = {
      package = pkgs.cascadia-code;
      name = "Cascadia Code NF";
    };

    emoji = {
      package = pkgs.noto-fonts-color-emoji;
      name = "Noto Color Emoji";
    };

    sizes = {
      terminal = 12;
      applications = 11;
      desktop = 11;
      popups = 11;
    };
  };

  stylix.opacity = {
    terminal = 1.0;
    popups = 0.97;
  };

  # Icon font used by the Quickshell desktop shell.
  fonts.packages = [ pkgs.material-symbols ];
}
