{
  inputs,
  pkgs,
  lib,
  config,
  username,
  osConfig ? { },
  ...
}:
let
  uid = toString (osConfig.users.users.${username}.uid or 1000);
in
{
  imports = [ inputs.rex.homeManagerModules.default ];

  # Installs rex and its xterm-rex terminfo, adds the SSH fallback to
  # ~/.ssh/config (programs.ssh is enabled in core/ssh.nix), and runs a
  # personal server as a systemd user service named `rex`.
  # Lingering is enabled in modules/core/user.nix so the service stays up at boot.
  services.rex = {
    enable = true;
    # Exposed over the host's Tailscale Serve on HTTPS port 7297
    # (hosts/wawa/configuration.nix). Tailscale forwards the caller's identity,
    # and Rex only admits the host node's Tailscale owner.
    extraListen = [ "tailnet-serve:///run/user/${uid}/rex/serve.sock" ];
  };

  # Native Linux client for Rex (attaches to the server above).
  home.packages = lib.optionals config.ofavor.desktop.enable [
    inputs.rex-rune.packages.${pkgs.stdenv.hostPlatform.system}.default
  ];

  # Merge font and visual defaults into rex-rune's writable workspace.json so the
  # GUI keeps its own theme and can still persist window size, hosts, and shortcuts.
  home.activation.configureRexRune = lib.mkIf config.ofavor.desktop.enable (
    let
      configureRexRune = pkgs.writeShellScript "configure-rex-rune" ''
        set -euo pipefail
        cfg="$1"
        mkdir -p "$(dirname "$cfg")"
        if [ ! -s "$cfg" ] || ! ${lib.getExe pkgs.jq} -e 'type == "object"' "$cfg" >/dev/null 2>&1; then
          printf '{}\n' > "$cfg"
        fi
        tmp="$cfg.tmp.$$"
        trap 'rm -f "$tmp"' EXIT
        ${lib.getExe pkgs.jq} \
          --arg font "${config.stylix.fonts.monospace.name}" \
          --arg emoji "${config.stylix.fonts.emoji.name}" \
          --argjson size ${toString config.stylix.fonts.sizes.terminal} \
          --argjson opacity ${toString config.stylix.opacity.terminal} \
          '.font_family = $font
           | .font_fallbacks = [$emoji]
           | .font_size = $size
           | .font_size_unit = "pt"
           | .pane_padding = 0
           | .interface = ((.interface // {}) + {
               background_opacity: $opacity,
               pane_padding_vertical: 0,
               tab_numbers: true,
               rounded_window_corners: false,
               animation: "snappy"
             })' \
          "$cfg" > "$tmp" && mv "$tmp" "$cfg"
      '';
    in
    lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      run ${configureRexRune} "${config.xdg.configHome}/rex-rune/workspace.json"
    ''
  );

  xdg.configFile."rex/init.lua".text = ''
    -- Direct tab jumps (matches Niri-free Alt+1..9; 0 jumps to the last tab).
    for i = 1, 9 do
      rex.bind("alt+" .. i, "client.tab.goto", { index = i })
    end
    rex.bind("alt+0", "client.tab.goto", { index = -1 })

    -- Keep tmux prefix muscle memory (Ctrl+; from home/core/tmux.nix).
    rex.bind("ctrl+;>c", "client.tab.new")
    rex.bind("ctrl+;>n", "client.tab.next")
    rex.bind("ctrl+;>p", "client.tab.previous")
    rex.bind("ctrl+;>s", "session.switch")
  '';
}
