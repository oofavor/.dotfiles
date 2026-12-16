{
  inputs,
  pkgs,
  ...
}:
{
  imports = [
    ./niri.nix
    ./stylix.nix
  ];

  nixpkgs.overlays = [
    (final: _prev: {
      strata =
        (final.callPackage "${inputs.strata}/package.nix" {
          rarSupport = true;
          buildCommit = inputs.strata.shortRev or null;
        }).overrideAttrs
          {
            # Upstream release profile sets fat LTO + codegen-units=1 (~10+ min locally);
            # mirror its [profile.perf] settings so rebuilds finish in a few minutes.
            CARGO_PROFILE_RELEASE_LTO = "false";
            CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16";
          };
    })
  ];

  environment.systemPackages = with pkgs; [
    grim # screenshot functionality
    slurp # screenshot functionality
    wl-clipboard # wl-copy and wl-paste for copy/paste from stdin / stdout
    strata # modern GPU-accelerated file manager
  ];

  # Answer org.freedesktop.FileManager1 ("Show in folder" / "Open file location") via Strata.
  services.dbus.packages = [ pkgs.strata.fileManagerService ];

  # Trash, removable drives and network locations (SMB/SFTP) in Strata.
  services.gvfs.enable = true;
  services.udisks2.enable = true;

  # Setcap wrapper so recording a monitor (KMS capture) needs no password prompt.
  programs.gpu-screen-recorder.enable = true;
}
