{
  config,
  lib,
  pkgs,
  username,
  ...
}:
{
  imports = [
    ./hardware-configuration.nix
    ./../../modules/core
    ./../../modules/services/docker.nix
    ./../../modules/services/gnome.nix
    ./../../modules/services/keyd.nix
    ./../../modules/services/printing.nix
    ./../../modules/services/sound.nix
    ./../../modules/hardware/bluetooth.nix
    ./../../modules/programs/shell.nix
    ./../../modules/desktop
    ./../../modules/hardware/amdpower.nix
    ./../../modules/hardware/rtw89.nix
    ./../../modules/hardware/fingerprint.nix
    ./../../modules/programs/greeter.nix
    ./../../modules/programs/office.nix
    ./../../modules/programs/steam.nix
    ./../../private/vpn.nix
  ];

  networking.hostName = "wawa"; # Define your hostname.
  services.tailscale = {
    enable = true;
    openFirewall = true;
  };
  networking.hosts."100.111.137.65" = [ "wawa.taila93728.ts.net" ];

  # Forward tailnet HTTPS port 7297 to ofavor's personal Rex server (home/dev/rex.nix).
  # Port 443 is already used by another Tailscale Serve mapping; Rex clients support 7297.
  systemd.services.rex-tailscale-serve = {
    description = "Rex Tailscale Serve";
    after = [ "tailscaled.service" ];
    requires = [ "tailscaled.service" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      Type = "oneshot";
      RemainAfterExit = true;
      ExecStartPre = "${lib.getExe config.services.tailscale.package} wait";
      ExecStart = "${lib.getExe config.services.tailscale.package} serve --bg --https=7297 unix:/run/user/${
        toString config.users.users.${username}.uid
      }/rex/serve.sock";
      ExecStop = "${lib.getExe config.services.tailscale.package} serve --https=7297 off";
      Restart = "on-failure";
      RestartSec = 5;
    };
  };

  # shortcut: Keep Wi-Fi Direct group creation from restarting the supplicant, remove when NixOS limits the restart rule to standalone use.
  services.udev.extraRules = lib.mkMerge [
    (lib.mkOrder 999 ''
      ACTION=="add|remove", SUBSYSTEM=="net", KERNEL=="p2p-*", ENV{DEVTYPE}=="wlan", GOTO="wawa-wpa-restart-end"
    '')
    (lib.mkOrder 1001 ''
      LABEL="wawa-wpa-restart-end"
    '')
  ];
  system.stateVersion = "24.11"; # Did you read the comment?

  # Bootloader & kernel.
  boot.kernelPackages = pkgs.linuxPackages_latest;
  boot.loader.grub.enable = true;
  boot.loader.grub.device = "nodev";
  boot.loader.efi.canTouchEfiVariables = true;
  boot.loader.grub.efiSupport = true;
  boot.loader.grub.configurationLimit = 5;

  # Reduce NVMe writes/wakeups (DRAM-less Phison E19 stays in deeper APST states).
  fileSystems."/".options = [
    "noatime"
    "commit=60"
  ];

  # Closing the lid suspends, then hibernates to the disk swap after 30 minutes.
  boot.resumeDevice = "/dev/disk/by-uuid/0c10a0bf-8f14-4150-a889-e033ff0a0b6c";
  services.logind.settings.Login.HandleLidSwitch = "suspend-then-hibernate";
  systemd.sleep.settings.Sleep = {
    HibernateDelaySec = "30m";
  };
}
