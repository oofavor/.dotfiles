{
  description = "Sub-millisecond Wayland launcher daemon and fast Quickshell IPC";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    crane.url = "github:ipetkov/crane";
  };

  outputs =
    {
      self,
      nixpkgs,
      crane,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      mkBuild =
        pkgs:
        let
          inherit (pkgs) lib;
          craneLib = crane.mkLib pkgs;

          # "😀<TAB>grinning face" per line for emoji mode (skin tone variants left out).
          emojiList = pkgs.runCommand "launcher-emoji.tsv" { } ''
            ${lib.getExe pkgs.gawk} -F'# ' '/; fully-qualified/ && !/skin tone/ {
              split($2, a, " "); name = $2; sub(/^[^ ]+ E[0-9.]+ /, "", name); print a[1] "\t" name
            }' ${pkgs.unicode-emoji}/share/unicode/emoji/emoji-test.txt > $out
          '';

          common = {
            pname = "dasi-launcher";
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
              # Share the same release profile across Crane dependencies, the
              # executable and tests. Avoid reoptimizing the entire dependency
              # graph at each link on a system switch.
              CARGO_PROFILE_RELEASE_LTO = "off";
              CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16";
              CARGO_BUILD_JOBS = "4";
              RUST_TEST_THREADS = "4";
            };

            nativeBuildInputs = [ pkgs.pkg-config ];
            buildInputs = [ pkgs.libxkbcommon ];
          };

          # Tests paint real text before the runtime wrapper supplies fonts. Keep
          # these inputs out of buildDepsOnly so its cache stays reusable.
          testEnv = common.env // {
            DASI_SANS_FONT = "${pkgs.geist-font}/share/fonts/truetype/Geist-Regular.ttf";
            DASI_MONO_FONT = "${pkgs.geist-font}/share/fonts/truetype/GeistMono-Regular.ttf";
          };
          cargoArtifacts = craneLib.buildDepsOnly common;
        in
        {
          inherit
            craneLib
            common
            cargoArtifacts
            testEnv
            emojiList
            ;
        };
    in
    {
      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);

      packages = forAllSystems (
        pkgs:
        let
          inherit (pkgs) lib;
          b = mkBuild pkgs;

          # Source edits reuse the dependency derivation and keep release optimizations.
          # Defaults let `nix run` work standalone while Home Manager overrides still win.
          dasi-launcher = b.craneLib.buildPackage (
            b.common
            // {
              inherit (b) cargoArtifacts;
              env = b.testEnv;
              nativeBuildInputs = b.common.nativeBuildInputs ++ [ pkgs.makeBinaryWrapper ];
              postInstall = ''
                wrapProgram $out/bin/dasi-launcher \
                  --set-default DASI_SANS_FONT "${pkgs.geist-font}/share/fonts/truetype/Geist-Regular.ttf:${pkgs.geist-font}/share/fonts/truetype/Geist-Medium.ttf:${pkgs.geist-font}/share/fonts/truetype/Geist-SemiBold.ttf:${pkgs.geist-font}/share/fonts/truetype/Geist-Bold.ttf" \
                  --set-default DASI_ICON_FONT "${pkgs.material-symbols}/share/fonts/truetype/MaterialSymbolsRounded[FILL,GRAD,opsz,wght].ttf" \
                  --set-default DASI_EMOJI_FONT "${pkgs.noto-fonts-color-emoji}/share/fonts/noto/NotoColorEmoji.ttf" \
                  --set-default DASI_MONO_FONT "${pkgs.geist-font}/share/fonts/truetype/GeistMono-Regular.ttf:${pkgs.geist-font}/share/fonts/truetype/GeistMono-Medium.ttf:${pkgs.geist-font}/share/fonts/truetype/GeistMono-SemiBold.ttf" \
                  --set-default DASI_EMOJI_FILE "${b.emojiList}" \
                  --prefix PATH : "${lib.makeBinPath [ pkgs.coreutils ]}" \
                  --set-default DASI_QALC "${lib.getExe' pkgs.libqalculate "qalc"}" \
                  --set-default DASI_WL_COPY "${lib.getExe' pkgs.wl-clipboard "wl-copy"}" \
                  --set-default DASI_CLIPHIST "${lib.getExe pkgs.cliphist}" \
                  --set-default DASI_MAGICK "${lib.getExe' pkgs.imagemagick "magick"}" \
                  --set-default DASI_PDFTOCAIRO "${lib.getExe' pkgs.poppler-utils "pdftocairo"}" \
                  --set-default DASI_BRIGHTNESSCTL "${lib.getExe pkgs.brightnessctl}" \
                  --set-default DASI_WPCTL "${lib.getExe' pkgs.wireplumber "wpctl"}"
              '';
              passthru = {
                inherit (b) emojiList;
              };
              meta.mainProgram = "dasi-launcher";
            }
          );
        in
        {
          inherit dasi-launcher;
          default = dasi-launcher;
        }
      );

      checks = forAllSystems (
        pkgs:
        let
          b = mkBuild pkgs;
        in
        {
          dasi-launcher-test = b.craneLib.cargoTest (
            b.common
            // {
              inherit (b) cargoArtifacts;
              env = b.testEnv;
            }
          );
          dasi-launcher-clippy = b.craneLib.cargoClippy (
            b.common
            // {
              inherit (b) cargoArtifacts;
              cargoClippyExtraArgs = "--all-targets -- --deny warnings";
            }
          );
        }
      );

      devShells = forAllSystems (pkgs: {
        gpui = pkgs.mkShell {
          # GPUI needs Rust 1.100+; use the host toolchain, not this flake’s 1.99.
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = with pkgs; [ libxkbcommon fontconfig wayland ];
          packages = with pkgs; [
            libqalculate wl-clipboard cliphist imagemagick poppler-utils brightnessctl wireplumber
          ];
          DASI_EMOJI_FILE = (mkBuild pkgs).emojiList;
          DASI_EMOJI_FONT = "${pkgs.noto-fonts-color-emoji}/share/fonts/noto/NotoColorEmoji.ttf";
          DASI_ICON_FONT = "${pkgs.material-symbols}/share/fonts/truetype/MaterialSymbolsRounded[FILL,GRAD,opsz,wght].ttf";
          DASI_SANS_FONT = "${pkgs.geist-font}/share/fonts/truetype/Geist-Regular.ttf";
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
            libxkbcommon
            vulkan-loader
            wayland
          ]);
        };

        default = pkgs.mkShell {
          nativeBuildInputs = with pkgs; [
            cargo
            rustc
            pkg-config
          ];
          buildInputs = [ pkgs.libxkbcommon ];
        };
      });

      homeManagerModules.default = import ./module.nix self;
    };
}
