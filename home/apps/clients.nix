{
  pkgs,
  lib,
  config,
  inputs,
  ...
}:
{
  imports = [ inputs.zen-browser.homeModules.twilight ];

  config = lib.mkIf config.ofavor.desktop.enable {
    stylix.targets.zen-browser.enable = false;

    programs.zen-browser = {
      enable = true;
      setAsDefaultBrowser = true;

      # The profile had fallen back to software WebRender (CPU painting, no VA-API).
      # Force GPU compositing and hardware video decode; the iGPU does AV1/VP9/HEVC/H.264.
      # Status = "locked" prevents prefs.js defaults/migrations from overriding timeouts.
      policies.Preferences =
        lib.mapAttrs
          (_: value: {
            Value = value;
            Status = "locked";
          })
          {
            "gfx.webrender.all" = true;
            "gfx.webrender.software" = false;
            "gfx.webrender.software.opengl" = false;
            "media.ffmpeg.vaapi.enabled" = true;
            "media.hardware-video-decoding.force-enabled" = true;

            "network.http.http3.enable" = false;
            # Session snapshot every 60s instead of 15s: fewer SSD wakeups.
            "browser.sessionstore.interval" = 60000;
            # Stop Gecko from building accessibility trees on DOM updates.
            "accessibility.force_disabled" = 1;
            # Keep HTTP cache in RAM to avoid waking the DRAM-less NVMe.
            "browser.cache.disk.enable" = false;
            # Block audio/video autoplay so background pages don't wake decoders.
            "media.autoplay.default" = 5;
            "media.autoplay.blocking_policy" = 2;
            # Unload idle tabs after 3m and throttle background JS timers to 10s.
            "zen.tab-unloader.enabled" = true;
            "zen.tab-unloader.timeout-minutes" = 3;
            "browser.tabs.unloadOnLowMemory" = true;
            "dom.timeout.enable_budget_timer_throttling" = true;
            "dom.min_background_timeout_value" = 10000;
            "dom.min_background_timeout_value_without_budget_throttling" = 10000;
          };
    };

    home.packages = with pkgs; [
      inputs.ardia.packages.${pkgs.stdenv.hostPlatform.system}.default
      discord
      obsidian
      qbittorrent
      telegram-desktop
      freerdp
    ];

    programs.chromium.enable = true;
  };
}
