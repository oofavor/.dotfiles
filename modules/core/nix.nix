{ inputs, username, ... }:
{
  nix.settings = {
    trusted-users = [ username ];
    experimental-features = [
      "nix-command"
      "flakes"
    ];
    auto-optimise-store = true;
    # GC keeps the build inputs of live direnv shells, so they don't rebuild after `nh clean`.
    keep-outputs = true;
    keep-derivations = true;
    extra-substituters = [
      "https://nix-community.cachix.org"
      "https://rex-rune.cachix.org"
    ];
    extra-trusted-public-keys = [
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
      "rex-rune.cachix.org-1:a4YAUumUdnqntmKL5x1x7tg5v6JQ7Th2S8oBIZlO71E="
    ];
  };

  # nh wraps nixos-rebuild with a package diff and replaces nix.gc for cleanup.
  programs.nh = {
    enable = true;
    flake = "/home/${username}/.dotfiles";
    clean = {
      enable = true;
      dates = "weekly";
      extraArgs = "--keep 5 --keep-since 7d";
    };
  };

  # Fresher claude-code and codex than nixpkgs.
  nixpkgs.overlays = [
    inputs.claude-code.overlays.default
    inputs.codex.overlays.default
  ];

  # Allow unfree packages
  nixpkgs.config.allowUnfree = true;
  # androidenv refuses to build the SDK (home/dev/android.nix) without this.
  nixpkgs.config.android_sdk.accept_license = true;
}
