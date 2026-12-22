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
      inputs.antigravity-nix.packages.${pkgs.stdenv.hostPlatform.system}.default
      inputs.antigravity-nix.packages.${pkgs.stdenv.hostPlatform.system}.google-antigravity-ide
      inputs.antigravity-nix.packages.${pkgs.stdenv.hostPlatform.system}.google-antigravity-cli
      (
        (t3code.override {
          enableOpencode = true;
          t3code-unwrapped = t3code.unwrapped.overrideAttrs (old: {
            patches = (old.patches or [ ]) ++ [ ./t3-stream.patch ];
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
