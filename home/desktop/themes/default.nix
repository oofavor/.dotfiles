{
  pkgs,
  lib,
  config,
  ...
}:
let
  themesJson = ./themes.json;

  # Base Starship layout; `theme-switch` appends `[palettes.active]` to generate
  # `~/.config/theme/starship.toml` so shell prompts update live without rebuilds.
  starshipTemplate = (pkgs.formats.toml { }).generate "starship-base.toml" {
    add_newline = false;
    aws.disabled = true;
    gcloud.disabled = true;
    line_break.disabled = true;

    format = "$directory$git_branch$git_state$git_status$nix_shell$python$nodejs$rust$golang$zig$cmd_duration$character";
    palette = "active";

    directory = {
      style = "bold accent";
      read_only = " 󰌾";
      read_only_style = "red";
      truncation_length = 3;
      truncation_symbol = "…/";
      format = "[$path]($style)[$read_only]($read_only_style) ";
    };

    git_branch = {
      symbol = " ";
      style = "secondary";
      format = "[$symbol$branch(:$remote_branch)]($style) ";
    };
    git_state.style = "yellow";
    git_status = {
      style = "red";
      format = "([$all_status$ahead_behind]($style) )";
    };

    nix_shell = {
      symbol = " ";
      style = "blue";
      format = "[$symbol$state]($style) ";
      impure_msg = "";
      pure_msg = "pure";
    };

    python = {
      symbol = " ";
      style = "muted";
      format = "[$symbol$pyenv_prefix($version)( $virtualenv)]($style) ";
    };
    nodejs = {
      symbol = " ";
      style = "muted";
      format = "[$symbol($version)]($style) ";
    };
    rust = {
      symbol = " ";
      style = "muted";
      format = "[$symbol($version)]($style) ";
    };
    golang = {
      symbol = " ";
      style = "muted";
      format = "[$symbol($version)]($style) ";
    };
    zig = {
      symbol = " ";
      style = "muted";
      format = "[$symbol($version)]($style) ";
    };

    cmd_duration = {
      min_time = 2000;
      style = "yellow";
      format = "[󱎫 $duration]($style) ";
    };

    character = {
      success_symbol = "[❯](bold accent)";
      error_symbol = "[❯](bold red)";
      vimcmd_symbol = "[❮](bold muted)";
    };
  };

  themeSwitch = pkgs.writeShellApplication {
    name = "theme-switch";
    runtimeInputs = [
      pkgs.python3
      pkgs.procps
      pkgs.fish
      pkgs.tmux
      config.programs.niri.package
      config.programs.quickshell.package
    ];
    text = ''
      export THEMES_CATALOG="${config.ofavor.desktop.themes.catalog}"
      export STARSHIP_TEMPLATE="${starshipTemplate}"
      exec python3 ${./theme-switch.py} "$@"
    '';
  };
in
{
  options.ofavor.desktop.themes = {
    catalog = lib.mkOption {
      type = lib.types.path;
      default = themesJson;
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
      ${lib.getExe themeSwitch} init || true
    '';
  };
}
