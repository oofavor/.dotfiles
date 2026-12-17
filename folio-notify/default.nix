{
  pkgs,
  inputs,
  lib,
  config,
  ...
}:
let
  craneLib = inputs.crane.mkLib pkgs;
  common = {
    pname = "folio-notify";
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

    nativeBuildInputs = [
      pkgs.pkg-config
      pkgs.makeWrapper
    ];
    buildInputs = [
      pkgs.wayland
      pkgs.vulkan-loader
    ];
  };

  runtimeLibs = "${lib.makeLibraryPath [
    pkgs.vulkan-loader
    pkgs.wayland
  ]}:/run/opengl-driver/lib";

  pkg = craneLib.buildPackage (
    common
    // {
      cargoArtifacts = craneLib.buildDepsOnly common;
      postInstall = ''
        wrapProgram "$out/bin/folio-notify" \
          --suffix LD_LIBRARY_PATH : "${runtimeLibs}"
      '';
      meta.mainProgram = "folio-notify";
    }
  );

  cfg = config.ofavor.desktop.notifications.rustOverlay;
in
{
  options.ofavor.desktop.notifications.rustOverlay = {
    enable = lib.mkEnableOption "Rust Obsidian glass notification preview overlay (folio-notify)";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkg;
      description = "Package providing the folio-notify overlay daemon.";
    };
  };

  config = lib.mkIf (config.ofavor.desktop.enable && cfg.enable) {
    home.packages = [ cfg.package ];

    systemd.user.services.folio-notify = {
      Unit = {
        Description = "Folio Obsidian glass notification overlay daemon";
        PartOf = [ "graphical-session.target" ];
        After = [
          "graphical-session.target"
          "quickshell.service"
        ];
        X-Restart-Triggers = [ "${cfg.package}" ];
      };
      Service = {
        ExecStart = "${lib.getExe cfg.package} daemon";
        Restart = "on-failure";
        RestartSec = 1;
        Environment = [
          "FOLIO_SANS_FONT=${pkgs.geist-font}/share/fonts/truetype/Geist-Regular.ttf:${pkgs.geist-font}/share/fonts/truetype/Geist-Medium.ttf:${pkgs.geist-font}/share/fonts/truetype/Geist-SemiBold.ttf:${pkgs.geist-font}/share/fonts/truetype/Geist-Bold.ttf"
          "FOLIO_MONO_FONT=${pkgs.geist-font}/share/fonts/truetype/GeistMono-Regular.ttf:${pkgs.geist-font}/share/fonts/truetype/GeistMono-Medium.ttf:${pkgs.geist-font}/share/fonts/truetype/GeistMono-SemiBold.ttf"
          "FOLIO_EMOJI_FONT=${pkgs.noto-fonts-color-emoji}/share/fonts/noto/NotoColorEmoji.ttf"
        ];
      };
      Install.WantedBy = [ "graphical-session.target" ];
    };
  };
}
