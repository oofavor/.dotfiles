{ ... }:
{
  # Compressed RAM swap cache in front of the disk swap partition. Unlike zram,
  # the kernel handles zswap natively during hibernation without OOMing (-ENOMEM)
  # during suspend-then-hibernate.
  boot.kernelParams = [
    "zswap.enabled=1"
    "zswap.compressor=zstd"
    "zswap.max_pool_percent=30"
    "zswap.shrinker_enabled=1"
  ];
  boot.kernel.sysctl."vm.page-cluster" = 0;

  # Cap journald disk usage and drop stale /tmp artifacts on reboot.
  services.journald.settings.Journal.SystemMaxUse = "200M";
  boot.tmp.cleanOnBoot = true;

  # Kill the biggest memory hog in the user session before the desktop freezes.
  systemd.oomd.enableUserSlices = true;

  services.fwupd.enable = true;

  # T3 Code downloads the Antigravity ACP runtime as a generic Linux executable.
  programs.nix-ld.enable = true;
}
