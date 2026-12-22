{ lib, ... }:
{
  boot.kernelParams = [
    "amd_pstate=active" # AMD P-State EPP driver (best frequency scaling)
    "amdgpu.abmlevel=0" # Adaptive backlight off for good: it visibly distorts colors
    "nmi_watchdog=0" # Disable NMI watchdog — reduces CPU wakeups
    "nowatchdog" # Disable softlockup/hardware watchdogs too
    "workqueue.power_efficient=Y" # Use power-efficient workqueues
  ];

  # AMD hardware watchdog timer; unused with nowatchdog and causes periodic wakeups.
  # bitland_mifs_wmi lacks the TM2107 profile quirk on Linux 7.3.x (mis-maps 0=performance
  # as balanced and mis-parses return codes); redmi_wmi still handles Fn keys separately.
  boot.blacklistedKernelModules = [
    "sp5100_tco"
    "bitland_mifs_wmi"
  ];

  # Reduce how often dirty pages are flushed to disk (default 500 = 5s, 1500 = 15s)
  boot.kernel.sysctl."vm.dirty_writeback_centisecs" = 1500;

  hardware.graphics.enable = true;

  # No powertop auto-tune: it would override TLP's per-device runtime PM choices.
  powerManagement.enable = true;

  # TLP and power-profiles-daemon cannot run together — use tlp-pd instead
  services.power-profiles-daemon.enable = false;

  # Weekly SSD TRIM for performance and longevity
  services.fstrim.enable = true;

  services.upower.enable = true;

  # sched_ext scheduler that packs light work onto fewer cores. --autopower reads
  # the EPP TLP sets: powersave in Silent, balanced in Balanced, performance in Performance.
  services.scx-loader = {
    enable = true;
    config = {
      default_sched = "scx_lavd";
      default_mode = "Auto";
      scheds.scx_lavd.auto_mode = [ "--autopower" ];
    };
  };

  services.tlp = {
    enable = true;
    # Expose org.freedesktop.UPower.PowerProfiles over D-Bus (Silent / Balanced / Performance)
    pd.enable = true;
    settings = {
      # ── Auto-switching defaults ────────────────────────────────────
      # Plugged in defaults to Balanced; battery defaults to Silent (low-power).
      # Performance is selected manually from GUI/CLI when needed.
      # TLP_AUTO_SWITCH=1 (strict): unplugging AC always drops to SAV so a manual
      # Performance override never stays stuck burning 40+ W on battery.
      TLP_PROFILE_AC = "BAL";
      TLP_PROFILE_BAT = "SAV";
      TLP_AUTO_SWITCH = 1;

      # ── Native ACPI platform profile ───────────────────────────────
      # Disabled while bitland_mifs_wmi is blacklisted (see blacklistedKernelModules):
      # re-enable AC=performance / BAT=balanced / SAV=low-power once the upstream
      # TM2107 quirk lands in linuxPackages_latest.

      # ── CPU ────────────────────────────────────────────────────────
      # _ON_AC = Performance, _ON_BAT = Balanced, _ON_SAV = Silent (power-saver)
      CPU_ENERGY_PERF_POLICY_ON_AC = "performance";
      CPU_ENERGY_PERF_POLICY_ON_BAT = "balance_performance";
      CPU_ENERGY_PERF_POLICY_ON_SAV = "power";

      # In amd_pstate=active mode, the only valid governors are powersave and performance.
      # The powersave governor uses EPP (Energy Performance Preference) to manage frequency.
      CPU_SCALING_GOVERNOR_ON_AC = "powersave";
      CPU_SCALING_GOVERNOR_ON_BAT = "powersave";
      CPU_SCALING_GOVERNOR_ON_SAV = "powersave";

      CPU_BOOST_ON_AC = 1;
      CPU_BOOST_ON_BAT = 1;
      CPU_BOOST_ON_SAV = 0;

      # Base clock of the 6600H is 3.3 GHz even without boost; cap to 2.0 GHz in Silent
      # and explicitly restore full boost ceiling in Balanced/Performance.
      CPU_SCALING_MAX_FREQ_ON_AC = 4566384;
      CPU_SCALING_MAX_FREQ_ON_BAT = 4566384;
      CPU_SCALING_MAX_FREQ_ON_SAV = 2000000;

      # ── GPU ────────────────────────────────────────────────────────
      # The RADEON_ keys drive amdgpu's power_dpm_force_performance_level too.
      # Not "low" in Silent: lowest clocks made scrolling stutter at 2560x1600.
      RADEON_DPM_PERF_LEVEL_ON_AC = "auto";
      RADEON_DPM_PERF_LEVEL_ON_BAT = "auto";
      RADEON_DPM_PERF_LEVEL_ON_SAV = "auto";

      # Override TLP's BAT=1 / SAV=3 defaults: ABM visibly distorts colors.
      AMDGPU_ABM_LEVEL_ON_AC = 0;
      AMDGPU_ABM_LEVEL_ON_BAT = 0;
      AMDGPU_ABM_LEVEL_ON_SAV = 0;

      # ── PCIe ASPM ──────────────────────────────────────────────────
      # AMD recommends "default" on Rembrandt to preserve BIOS-programmed L1SS latencies.
      PCIE_ASPM_ON_AC = "default";
      PCIE_ASPM_ON_BAT = "default";
      PCIE_ASPM_ON_SAV = "default";

      # ── Disk ───────────────────────────────────────────────────────
      SATA_ALPM_ENABLE_ON_AC = "max_performance";
      SATA_ALPM_ENABLE_ON_BAT = "med_power_with_dipm";

      # ── Runtime Power Management ───────────────────────────────────
      RUNTIME_PM_ON_AC = "on"; # No surprises in Performance
      RUNTIME_PM_ON_BAT = "auto"; # Let the kernel suspend idle devices

      # ── Audio ──────────────────────────────────────────────────────
      SOUND_POWER_SAVE_ON_AC = 0;
      SOUND_POWER_SAVE_ON_BAT = 1; # Suspend audio chip when idle
      SOUND_POWER_SAVE_CONTROLLER = "Y";

      # ── USB Autosuspend ────────────────────────────────────────────
      USB_AUTOSUSPEND = 1;
      USB_EXCLUDE_BTUSB = 1; # Don't suspend BT USB — avoids reconnect delays

      # ── WiFi (power save on battery, see rtw89.nix) ────────────────
      WIFI_PWR_ON_AC = "off";
      WIFI_PWR_ON_BAT = lib.mkDefault "on";

      # ── Radios ─────────────────────────────────────────────────────
      DEVICES_TO_DISABLE_ON_BAT_NOT_IN_USE = "bluetooth";

      # ── Misc ───────────────────────────────────────────────────────
      WOL_DISABLE = "Y";
    };
  };
}
