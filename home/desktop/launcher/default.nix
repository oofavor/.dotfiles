{
  pkgs,
  inputs,
  lib,
  config,
  ...
}:
let
  # "😀<TAB>grinning face" per line for emoji mode (skin tone variants left out).
  emojiList = pkgs.runCommand "launcher-emoji.tsv" { } ''
    ${lib.getExe pkgs.gawk} -F'# ' '/; fully-qualified/ && !/skin tone/ {
      split($2, a, " "); name = $2; sub(/^[^ ]+ E[0-9.]+ /, "", name); print a[1] "\t" name
    }' ${pkgs.unicode-emoji}/share/unicode/emoji/emoji-test.txt > $out
  '';

  craneLib = inputs.crane.mkLib pkgs;
  common = {
    pname = "folio-launcher";
    version = "0.1.0";

    src = lib.fileset.toSource {
      root = ./.;
      fileset = lib.fileset.unions [
        ./Cargo.toml
        ./Cargo.lock
        ./src
      ];
    };

    env = {
      CARGO_BUILD_JOBS = "4";
      RUST_TEST_THREADS = "4";
    };

    nativeBuildInputs = [ pkgs.pkg-config ];
    buildInputs = [ pkgs.libxkbcommon ];
  };

  # Source edits reuse the dependency derivation and keep release optimizations.
  pkg = craneLib.buildPackage (
    common
    // {
      cargoArtifacts = craneLib.buildDepsOnly common;
      meta.mainProgram = "folio-launcher";
    }
  );
  cfg = config.ofavor.desktop.launcher;
in
{
  options.ofavor.desktop.launcher = {
    favorites = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Ordered Folio result IDs to pin on the home screen.";
    };
    aliases = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      description = "Search shortcuts mapped to Folio result IDs.";
    };
    fontsDir = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Optional directory of bundled fonts for the launcher.";
    };
  };

  config = lib.mkIf config.ofavor.desktop.enable {
    home.packages = [ pkg ];
    xdg.configFile."folio-launcher/search.json".text = builtins.toJSON {
      favorites = lib.unique cfg.favorites;
      inherit (cfg) aliases;
    };

    systemd.user.services.folio-launcher = {
      Unit = {
        Description = "Instant Wayland launcher daemon";
        PartOf = [ "graphical-session.target" ];
        After = [ "graphical-session.target" ];
        X-Restart-Triggers = [
          "${pkg}"
          (builtins.hashString "sha256" config.xdg.configFile."folio-launcher/search.json".text)
        ];
      };
      Service = {
        ExecStart = "${lib.getExe pkg} daemon";
        Restart = "on-failure";
        RestartSec = 1;
        Environment = [
          "FOLIO_SANS_FONT=${pkgs.inter}/share/fonts/truetype/Inter.ttc"
          "FOLIO_ICON_FONT=${pkgs.material-symbols}/share/fonts/truetype/MaterialSymbolsRounded[FILL,GRAD,opsz,wght].ttf"
          "FOLIO_EMOJI_FONT=${pkgs.noto-fonts-color-emoji}/share/fonts/noto/NotoColorEmoji.ttf"
          "FOLIO_MONO_FONT=${pkgs.cascadia-code}/share/fonts/opentype/CascadiaCodeNF-Regular.otf"
          "FOLIO_EMOJI_FILE=${emojiList}"
          "FOLIO_QALC=${lib.getExe' pkgs.libqalculate "qalc"}"
          "FOLIO_WL_COPY=${lib.getExe' pkgs.wl-clipboard "wl-copy"}"
          "FOLIO_CLIPHIST=${lib.getExe config.services.cliphist.package}"
          "FOLIO_MAGICK=${lib.getExe' pkgs.imagemagick "magick"}"
          "FOLIO_THEME_SWITCH=${lib.getExe config.ofavor.desktop.themes.package}"
          "FOLIO_LOCK_CMD=${config.ofavor.desktop.lockCommand}"
          "FOLIO_NOTES_FILE=${config.home.homeDirectory}/obsidian/Base/DUMP.md"
          "FOLIO_THEME_FILE=${config.xdg.configHome}/theme/current.json"
        ]
        ++ lib.optional (cfg.fontsDir != null) "FOLIO_FONTS_DIR=${cfg.fontsDir}";
      };
      Install.WantedBy = [ "graphical-session.target" ];
    };
  };
}
