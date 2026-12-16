{ ... }:
{
  # Enable sound with pipewire.
  # rtkit is optional but recommended
  security.rtkit.enable = true;
  services.pipewire = {
    enable = true; # if not already enabled
    alsa.enable = true;
    alsa.support32Bit = true;
    pulse.enable = true;
    # If you want to use JACK applications, uncomment this
    #jack.enable = true;

    # Larger default quantum reduces audio/BT wakeups without raising min-quantum,
    # so latency-sensitive apps (e.g. osu!) can still negotiate smaller buffers.
    extraConfig.pipewire."99-power-saving" = {
      "context.properties" = {
        "default.clock.quantum" = 1024;
      };
    };
  };
}
