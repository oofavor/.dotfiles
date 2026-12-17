{ ... }:
{
  imports = [
    ../../home
    # Disabled for now to save battery; uncomment to re-enable harpo.
    # ../../private/harpo.nix
    ../../private/claude.nix
  ];

  ofavor.desktop.enable = true;
  ofavor.desktop.notifications.rustOverlay.enable = true;
  ofavor.games.osu.enable = true;
  ofavor.games.prism.enable = true;
  ofavor.dev.android.enable = true;
  ofavor.dev.langs = [
    "rust"
    "node"
    "go"
    "python"
  ];
}
