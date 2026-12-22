{
  pkgs,
  lib,
  config,
  ...
}:
let
  # Base Starship layout derived from home/core/shell.nix; `theme-switch` appends
  # `[palettes.active]` so shell prompts update live without duplicating the config.
  starshipTemplate = (pkgs.formats.toml { }).generate "starship-base.toml" (
    builtins.removeAttrs config.programs.starship.settings [
      "palette"
      "palettes"
    ]
    // {
      palette = "active";
    }
  );

  themeSwitch = pkgs.writeShellApplication {
    name = "theme-switch";
    runtimeInputs = [
      pkgs.python3
      pkgs.procps
      pkgs.fish
      pkgs.tmux
      config.programs.niri.package
    ]
    ++ lib.optional (config.ofavor.desktop.rice == "dasi") config.programs.quickshell.package
    ++ lib.optional (config.ofavor.desktop.rice == "noctalia") config.programs.noctalia.package;
    text = ''
      export THEMES_CATALOG="${config.ofavor.desktop.themes.catalog}"
      export STARSHIP_TEMPLATE="${starshipTemplate}"
      exec python3 ${./switcher}/cli.py "$@"
    '';
  };
in
{
  options.ofavor.desktop.themes = {
    catalog = lib.mkOption {
      type = lib.types.path;
      description = "Path to the active rice's themes.json catalog.";
    };

    package = lib.mkOption {
      type = lib.types.package;
      readOnly = true;
      default = themeSwitch;
      description = "Live on-the-fly theme switcher CLI (`theme-switch`).";
    };
  };

  config = lib.mkIf config.ofavor.desktop.enable {
    home.packages = [ themeSwitch ];

    # Ensure `~/.config/theme/*` exists on first activation and stays in sync
    # with the user's currently chosen theme across switches.
    home.activation.initTheme = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      run ${lib.getExe themeSwitch} init || true
    '';
  };
}
