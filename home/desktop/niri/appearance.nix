{
  pkgs,
  config,
  lib,
  ...
}:
let
  colors = config.lib.stylix.colors.withHashtag;
  isDasi = config.ofavor.desktop.rice == "dasi";
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    # Append optional live theme include to niri's generated config so `theme-switch`
    # updates border and tab-indicator colors on the fly without a rebuild.
    xdg.configFile.niri-config.source = lib.mkForce (
      pkgs.runCommand "niri-config.kdl" { } ''
        cat ${pkgs.writeText "niri-base.kdl" config.programs.niri.finalConfig} > $out
        # Blur the windows under Dasi. The client supplies the rounded region.
        cat >> "$out" <<'KDL'

        layer-rule {
            match namespace="^dasi-launcher$"
            background-effect {
                xray false
            }
        }
        KDL
        ${lib.optionalString isDasi ''
          cat >> "$out" <<'KDL'

          layer-rule {
              match namespace="^qs-notification$"
              block-out-from "screencast"
              background-effect {
                  xray false
              }
          }
          KDL
        ''}
        ${lib.optionalString (!isDasi) ''
          cat >> "$out" <<'KDL'

          // Recommended by Noctalia for notification actions and window activation.
          debug {
              honor-xdg-activation-with-invalid-serial
          }
          KDL
        ''}
        printf '\ninclude optional=true "%s/theme/niri.kdl"\n' "${config.xdg.configHome}" >> $out
        ${lib.getExe config.programs.niri.package} validate -c $out
      ''
    );

    programs.niri.settings = {
      prefer-no-csd = true;
      hotkey-overlay.skip-at-startup = true;
      screenshot-path = "~/Pictures/Screenshots/%Y-%m-%d_%H-%M-%S.png";

      layout = {
        gaps = if isDasi then 8 else 10;
        center-focused-column = "on-overflow";
        always-center-single-column = true;
        background-color = "transparent";

        default-column-width.proportion = 0.5;
        preset-column-widths = [
          { proportion = 1.0 / 3.0; }
          { proportion = 0.5; }
          { proportion = 2.0 / 3.0; }
          { proportion = 0.85; }
          { proportion = 1.0; }
        ];

        # Match active rice before the live palette is generated.
        focus-ring.enable = false;
        border = {
          enable = true;
          width = if isDasi then 1 else 2;
          active.color = if isDasi then colors.base02 else "#f0a442";
          inactive.color = if isDasi then colors.base01 else "#28314b";
          urgent.color = if isDasi then colors.base08 else "#f27480";
        };

        shadow.enable = false;

        tab-indicator = {
          hide-when-single-tab = true;
          place-within-column = true;
          width = 4;
          gap = 4;
          corner-radius = 2;
          active.color = if isDasi then colors.base06 else "#f0a442";
          inactive.color = if isDasi then colors.base03 else "#76809c";
        };
      };

      overview = {
        zoom = 0.45;
        workspace-shadow.enable = true;
      };
    };
  };
}
