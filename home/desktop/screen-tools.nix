{
  pkgs,
  lib,
  config,
  ...
}:
let
  keys = lib.importJSON ./niri/keys.json;
  niri = config.programs.niri.package;

  # Region screenshot opened in satty for arrows, blur and crop; Enter copies it.
  annotate = pkgs.writeShellApplication {
    name = "screenshot-annotate";
    runtimeInputs = with pkgs; [
      grim
      slurp
      satty
    ];
    text = builtins.readFile ./capture/screenshot-annotate.sh;
  };

  # Fast agent-ready region snap: saves to /tmp/snap-*.png and copies the PNG straight
  # to clipboard (pass --path to copy the file path instead for CLI agents).
  quickSnap = pkgs.writeShellApplication {
    name = "screenshot-quick";
    runtimeInputs = with pkgs; [
      coreutils
      grim
      slurp
      wl-clipboard
      libnotify
    ];
    text = builtins.readFile ./capture/screenshot-quick.sh;
  };

  # Toggles a recording of the focused monitor (with desktop audio) into ~/Videos/Recordings.
  # gpu-screen-recorder comes from the NixOS module, which adds its setcap helper.
  # Start/stop is reported to quickshell, which shows a timer in the bar.
  record = pkgs.writeShellApplication {
    name = "screen-record";
    runtimeInputs = [
      niri
      pkgs.coreutils
      pkgs.jq
      pkgs.libnotify
      config.programs.quickshell.package
    ];
    runtimeEnv = {
      RECORDINGS = config.xdg.userDirs.extraConfig.RECORDINGS;
    };
    text = builtins.readFile ./capture/screen-record.sh;
  };

  replaySaved = pkgs.writeShellApplication {
    name = "replay-saved";
    runtimeInputs = [
      pkgs.libnotify
      pkgs.wl-clipboard
    ];
    text = builtins.readFile ./capture/replay-saved.sh;
  };

  # Toggles an optional 60-second GPU RAM replay buffer (off by default, zero idle battery cost).
  replayToggle = pkgs.writeShellApplication {
    name = "replay-toggle";
    runtimeInputs = [
      niri
      pkgs.coreutils
      pkgs.jq
      pkgs.libnotify
      config.programs.quickshell.package
    ];
    runtimeEnv = {
      RECORDINGS = config.xdg.userDirs.extraConfig.RECORDINGS;
      REPLAY_SAVED = lib.getExe replaySaved;
    };
    text = builtins.readFile ./capture/replay-toggle.sh;
  };

  replaySave = pkgs.writeShellApplication {
    name = "replay-save";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.libnotify
    ];
    text = builtins.readFile ./capture/replay-save.sh;
  };

  pickColor = pkgs.writeShellApplication {
    name = "pick-color";
    runtimeInputs = [
      niri
      pkgs.gawk
      pkgs.wl-clipboard
      pkgs.libnotify
    ];
    text = builtins.readFile ./capture/pick-color.sh;
  };

  # Text from a screen region (English + Russian) straight to the clipboard.
  ocr = pkgs.writeShellApplication {
    name = "ocr-region";
    runtimeInputs = with pkgs; [
      grim
      slurp
      (tesseract.override {
        enableLanguages = [
          "eng"
          "rus"
        ];
      })
      wl-clipboard
      libnotify
    ];
    text = builtins.readFile ./capture/ocr-region.sh;
  };
in
{
  config = lib.mkIf config.ofavor.desktop.enable {
    home.packages = [
      annotate
      quickSnap
      record
      replayToggle
      replaySave
      pickColor
      ocr
    ];

    programs.satty = {
      enable = true;
      settings.general = {
        early-exit = [ "all" ];
        initial-tool = "arrow";
        corner-roundness = 0;
        copy-command = "wl-copy";
        output-filename = "~/Pictures/Screenshots/%Y-%m-%d_%H-%M-%S-annotated.png";
        actions-on-enter = [ "save-to-clipboard" ];
        actions-on-escape = [ "exit" ];
      };
    };

    programs.niri.settings = {
      binds = {
        ${keys.annotate}.action.spawn = [ (lib.getExe annotate) ];
        ${keys.copyRegion}.action.spawn = [ (lib.getExe quickSnap) ];
        ${keys.copyPath}.action.spawn = [
          (lib.getExe quickSnap)
          "--path"
        ];
        ${keys.record}.action.spawn = [ (lib.getExe record) ];
        ${keys.replay}.action.spawn = [ (lib.getExe replayToggle) ];
        ${keys.saveReplay}.action.spawn = [ (lib.getExe replaySave) ];
        ${keys.color}.action.spawn = [ (lib.getExe pickColor) ];
        ${keys.ocr}.action.spawn = [ (lib.getExe ocr) ];
      };
      window-rules = lib.mkAfter [
        {
          matches = [ { app-id = "^com\.gabm\.satty$"; } ];
          open-floating = true;
        }
      ];
    };
  };
}
