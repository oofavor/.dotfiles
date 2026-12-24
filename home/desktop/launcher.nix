{
  pkgs,
  inputs,
  lib,
  config,
  ...
}:
let
  # Zen routes external URLs (even --new-tab) to Little Window. Its --data
  # handler uses the existing browser or starts it, without profile changes.
  zenSearch = pkgs.writeText "dasi-zen-search.py" ''
    import base64
    import html
    import os
    import sys

    url = sys.argv[1]
    if not url.startswith("https://"):
        sys.exit("Expected an HTTPS search URL")
    page = f'<meta http-equiv="refresh" content="0;url={html.escape(url)}">'
    data = "data:text/html;base64," + base64.b64encode(page.encode()).decode()
    os.execlp("zen-twilight", "zen-twilight", "--data", data)
  '';

  # Authentication stays in rbw's pinentry. No vault values or diagnostics
  # travel through Dasi, the desktop notification service or the journal.
  vaultCommand =
    operation: success:
    (toString (
      pkgs.writeShellScript "dasi-vault-${operation}" ''
        if ${lib.getExe' config.programs.rbw.package "rbw"} ${operation} </dev/null >/dev/null 2>&1; then
          message='${success}'
        else
          message='Could not ${operation} the vault. Check rbw in a terminal.'
        fi
        exec ${lib.getExe' pkgs.libnotify "notify-send"} -a Dasi Vaultwarden "$message"
      ''
    ));
in
{
  imports = [ inputs.dasi-launcher.homeManagerModules.default ];

  config = lib.mkIf config.ofavor.desktop.enable {
    programs.dasi-launcher = {
      enable = true;
      globalFiles = true;
      snippets = {
        "ISO date" = "{date}";
        "Meeting notes" = "## {date} {time}\n\n- Decisions: \n- Next steps: ";
      };
      compositorKeys = let keys = lib.importJSON ./niri/keys.json; in {
        ${keys.search} = "Search";
        ${keys.searchAlt} = "Search";
        ${keys.dashboard} = "Dashboard";
        ${keys.connectors} = "Controls";
        ${keys.clipboard} = "Clipboard history";
        ${keys.emoji} = "Symbols & emoji";
        ${keys.themes} = "Themes";
        ${keys.projects} = "Tmux projects";
        ${keys.ssh} = "SSH";
        ${keys.notifications} = "Notifications";
      };
      commands.dotfiles = {
        id = "open-dotfiles";
        name = "Open Dotfiles";
        icon = "folder";
        keywords = [ "nix" "configuration" ];
        argv = [ "${lib.getExe' pkgs.xdg-utils "xdg-open"}" "${config.home.homeDirectory}/.dotfiles" ];
      };
      quicklinks = {
        gh = {
          name = "GitHub search";
          destination = "https://github.com/search?q={query}";
        };
        downloads = {
          name = "Downloads folder";
          destination = config.xdg.userDirs.download or "${config.home.homeDirectory}/Downloads";
        };
      };
      webOpenCommand = [
        "${pkgs.python3}/bin/python3"
        (toString zenSearch)
      ];
      webEngines = [
        { name = "Google"; url = "https://www.google.com/search?q={query}"; }
        { name = "DuckDuckGo"; url = "https://duckduckgo.com/?q={query}"; }
        { name = "YouTube"; url = "https://www.youtube.com/results?search_query={query}"; }
        { name = "GitHub"; url = "https://github.com/search?q={query}"; }
        { name = "Wikipedia"; url = "https://en.wikipedia.org/wiki/Special:Search?search={query}"; }
        { name = "Nix Packages"; url = "https://search.nixos.org/packages?query={query}"; }
        { name = "Reddit"; url = "https://www.reddit.com/search/?q={query}"; }
      ];
      themeCatalog = config.ofavor.desktop.themes.catalog;
      cliphistPackage = config.services.cliphist.package;
      themeSwitchPackage = config.ofavor.desktop.themes.package;
      inherit (config.ofavor.desktop) lockCommand;
      notesFile = "${config.home.homeDirectory}/obsidian/Base/DUMP.md";
      rexRunePackage = inputs.rex-rune.packages.${pkgs.stdenv.hostPlatform.system}.default;
      vault = lib.optionalAttrs config.programs.rbw.enable {
        lock = vaultCommand "lock" "Vault locked.";
        unlock = vaultCommand "unlock" "Vault unlocked.";
        sync = vaultCommand "sync" "Vault synced.";
      };
    };
  };
}
