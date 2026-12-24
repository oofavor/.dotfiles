self:
{
  pkgs,
  lib,
  config,
  ...
}:
let
  cfg = config.programs.dasi-launcher;
  searchConfig = builtins.toJSON {
    favorites = lib.unique cfg.favorites;
    inherit (cfg)
      globalFiles
      snippets
      fileRoots
      fileExcludes
      aliases
      commands
      compositorKeys
      quicklinks
      webSearches
      webEngines
      webOpenCommand
      vault
      ;
  };
in
{
  options.programs.dasi-launcher = {
    enable = lib.mkEnableOption "dasi-launcher Wayland daemon";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      description = "The dasi-launcher package to install.";
    };

    globalFiles = lib.mkEnableOption "up to three file matches in Search after three characters";

    snippets = lib.mkOption {
      type = lib.types.attrsOf lib.types.nonEmptyStr;
      default = { };
      description = "Named text to copy. Supports {date} and {time}. Never put secrets in the Nix store.";
    };

    fileRoots = lib.mkOption {
      type = lib.types.listOf (lib.types.addCheck lib.types.str (lib.hasPrefix "/"));
      default = [ ];
      description = "Absolute file search roots. Empty uses home and ~/.dotfiles if present.";
    };

    fileExcludes = lib.mkOption {
      type = lib.types.listOf lib.types.nonEmptyStr;
      default = [ ];
      description = "Additional gitignore-style exclusion globs relative to each file root.";
    };

    favorites = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Ordered Dasi result IDs to pin on the home screen.";
    };

    aliases = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      description = "Search shortcuts mapped to Dasi result IDs.";
    };

    commands = lib.mkOption {
      type = lib.types.attrsOf (lib.types.either (lib.types.listOf lib.types.str) (lib.types.submodule {
        options = {
          id = lib.mkOption { type = lib.types.nonEmptyStr; };
          name = lib.mkOption { type = lib.types.nonEmptyStr; };
          icon = lib.mkOption { type = lib.types.nonEmptyStr; default = "terminal"; };
          keywords = lib.mkOption { type = lib.types.listOf lib.types.str; default = [ ]; };
          confirm = lib.mkOption { type = lib.types.bool; default = false; };
          argv = lib.mkOption { type = lib.types.nonEmptyListOf lib.types.str; };
        };
      }));
      default = { };
      description = "Named launcher commands as executable and argument lists.";
    };

    compositorKeys = lib.mkOption {
      type = lib.types.attrsOf lib.types.nonEmptyStr;
      default = { };
      description = "Compositor chords mapped to help labels. Does not bind keys.";
    };

    quicklinks = lib.mkOption {
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          name = lib.mkOption { type = lib.types.nonEmptyStr; };
          destination = lib.mkOption {
            type = lib.types.addCheck lib.types.str (v:
              lib.hasPrefix "https://" v || (lib.hasPrefix "/" v && !(lib.hasInfix "{query}" v)));
          };
        };
      });
      default = { };
      description = "Keyword to named HTTPS template or fixed absolute path.";
    };

    webOpenCommand = lib.mkOption {
      type = lib.types.nonEmptyListOf lib.types.nonEmptyStr;
      default = [ "xdg-open" ];
      description = "Command and arguments for web searches. Dasi appends the URL as the last argument.";
    };

    webEngines = lib.mkOption {
      type = lib.types.listOf (lib.types.submodule {
        options = {
          name = lib.mkOption { type = lib.types.nonEmptyStr; };
          url = lib.mkOption {
            type = lib.types.addCheck lib.types.str (
              url: lib.hasPrefix "https://" url && lib.hasInfix "{query}" url
            );
          };
        };
      });
      default = [ ];
      description = "Web search engines in Ctrl+O order. Enter uses the first; an empty list disables web fallback.";
    };

    webSearches = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      description = "Shortcut names mapped to HTTPS URLs with an optional {query} placeholder.";
    };

    vault = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      description = "Optional vault action scripts (lock, unlock, sync) written to search.json.";
    };

    fontsDir = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Optional directory of bundled fonts for the launcher.";
    };

    cliphistPackage = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = pkgs.cliphist;
      description = "Package providing cliphist for clipboard mode.";
    };

    themeSwitchPackage = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = null;
      description = "Optional package providing the theme-switch executable.";
    };

    lockCommand = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Optional command invoked to lock the screen.";
    };

    notesFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Optional path to the quick-notes markdown file.";
    };

    themeFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = "${config.xdg.configHome}/theme/current.json";
      description = "Optional path to the live theme JSON file.";
    };

    themeCatalog = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Optional JSON theme catalog defining @theme swatches.";
    };

    rexPackage = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = null;
      description = "Optional package providing the rex CLI executable.";
    };

    rexRunePackage = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = null;
      description = "Optional package providing the rex-rune GUI executable.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [ {
      assertion = let ids = lib.mapAttrsToList (key: v: if builtins.isList v then key else v.id) cfg.commands;
        in builtins.length ids == builtins.length (lib.unique ids);
      message = "Dasi command IDs must be unique, including legacy names.";
    } ];
    home.packages = [ cfg.package ];

    xdg.configFile."dasi-launcher/search.json".text = searchConfig;

    systemd.user.services.dasi-launcher = {
      Unit = {
        Description = "Instant Wayland launcher daemon";
        PartOf = [ "graphical-session.target" ];
        After = [ "graphical-session.target" ];
        X-Restart-Triggers = [
          "${cfg.package}"
          (builtins.hashString "sha256" searchConfig)
        ];
      };
      Service = {
        ExecStart = "${lib.getExe cfg.package} daemon";
        Restart = "on-failure";
        RestartSec = 1;
        Environment = [
          "DASI_MAGICK=${lib.getExe' pkgs.imagemagick "magick"}"
          "DASI_PDFTOCAIRO=${lib.getExe' pkgs.poppler-utils "pdftocairo"}"
        ]
        ++ lib.optional (cfg.cliphistPackage != null) "DASI_CLIPHIST=${lib.getExe cfg.cliphistPackage}"
        ++ lib.optional (
          cfg.themeSwitchPackage != null
        ) "DASI_THEME_SWITCH=${lib.getExe cfg.themeSwitchPackage}"
        ++ lib.optional (cfg.lockCommand != null) "DASI_LOCK_CMD=${cfg.lockCommand}"
        ++ lib.optional (cfg.notesFile != null) "DASI_NOTES_FILE=${cfg.notesFile}"
        ++ lib.optional (cfg.themeFile != null) "DASI_THEME_FILE=${cfg.themeFile}"
        ++ lib.optional (cfg.themeCatalog != null) "DASI_THEME_CATALOG=${cfg.themeCatalog}"
        ++ lib.optional (cfg.fontsDir != null) "DASI_FONTS_DIR=${cfg.fontsDir}"
        ++ lib.optional (cfg.rexPackage != null) "DASI_REX=${lib.getExe cfg.rexPackage}"
        ++ lib.optional (
          cfg.rexRunePackage != null
        ) "DASI_REX_RUNE=${lib.getExe cfg.rexRunePackage}";
      };
      Install.WantedBy = [ "graphical-session.target" ];
    };
  };
}
