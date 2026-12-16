{
  pkgs,
  config,
  lib,
  ...
}:
{
  config = lib.mkIf (config.ofavor.games.enable || config.ofavor.games.prism.enable) {
    home.packages = with pkgs; [
      (prismlauncher.override {
        # Add binary required by some mod
        additionalPrograms = [
          ffmpeg
          glfw3-minecraft
        ];

        # Change Java runtimes available to Prism Launcher
        jdks = [
          jdk25
          jdk21
          jdk17
          jdk8
        ];
      })
    ];
  };
}
