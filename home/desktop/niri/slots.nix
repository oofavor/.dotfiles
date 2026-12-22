# Order determines the numbered shortcut and host output slot. Matches are optional.
[
  {
    name = "code";
    # Ad-hoc Ghostty windows (Mod+q) still open on the active workspace.
    matches = [
      {
        app-id = "^com\\.mitchellh\\.ghostty$";
        at-startup = true;
      }
      { app-id = "^dev\\.shuv\\.rex-rune$"; }
      { app-id = "^com\\.t3tools\\.T3Code$"; }
      { app-id = "^(code|Code)$"; }
      { app-id = "^[Aa]ntigravity"; }
    ];
  }
  {
    name = "web";
    matches = [
      { app-id = "^zen-twilight$"; }
      { app-id = "^(chromium|chromium-browser)$"; }
    ];
  }
  {
    name = "chat";
    matches = [
      { app-id = "^(org\\.telegram\\.desktop|TelegramDesktop)$"; }
      { app-id = "^[Vv]esktop$"; }
    ];
  }
  {
    name = "notes";
    matches = [
      { app-id = "^(obsidian|md\\.obsidian\\.Obsidian)$"; }
      { app-id = "^org\\.pwmt\\.zathura$"; }
    ];
  }
  {
    name = "misc";
    matches = [
      { app-id = "^Throne$"; }
      { app-id = "^(org\\.qbittorrent\\.qBittorrent|qbittorrent)$"; }
    ];
  }
]
