{
  pkgs,
  lib,
  config,
  inputs,
  ...
}:
{
  config = lib.mkIf config.ofavor.desktop.enable {
    home.packages = with pkgs; [
      inputs.antigravity-nix.packages.x86_64-linux.default
      inputs.antigravity-nix.packages.x86_64-linux.google-antigravity-ide
      inputs.antigravity-nix.packages.x86_64-linux.google-antigravity-cli
      (
        (t3code.override {
          enableOpencode = true;
          t3code-unwrapped = t3code.unwrapped.overrideAttrs (old: {
            postPatch = old.postPatch + ''
              cp .env.example .env
            '';
          });
        }).overrideAttrs
          (old: {
            buildCommand = old.buildCommand + ''
              wrapProgram "$out/bin/t3code-desktop" \
                --set-default T3CODE_DESKTOP_LAUNCHER_PATH "$out/bin/t3code-desktop"
            '';
          })
      )
    ];
    programs.vscode = {
      enable = true;
      package = pkgs.vscode.fhs;
    };
  };
}
