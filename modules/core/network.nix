{ pkgs, ... }:
{
  networking.networkmanager = {
    enable = true;
    # iwd requires a P2P-device interface type that wawa's rtw89 driver does not advertise.
    wifi.backend = "wpa_supplicant";
  };
  networking.firewall = {
    enable = true;
    # Allow DHCP and RTSP on temporary Wi-Fi Direct (Miracast) p2p-* interfaces.
    trustedInterfaces = [ "p2p-+" ];
  };

  # NixOS runs wpa_supplicant as an unprivileged user, while NetworkManager's default D-Bus
  # policy denies send_destination="org.freedesktop.NetworkManager" for non-root senders on
  # non-Properties interfaces. Under dbus-broker that silently drops broadcast signals like
  # DeviceFound, DeviceLost, GroupStarted, GroupFinished, and BSSAdded.
  services.dbus.packages = [
    (pkgs.writeTextDir "share/dbus-1/system.d/wpa-supplicant-networkmanager-signals.conf" ''
      <!DOCTYPE busconfig PUBLIC
       "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
       "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
      <busconfig>
        <policy user="wpa_supplicant">
          <allow send_destination="org.freedesktop.NetworkManager" send_type="signal"/>
        </policy>
      </busconfig>
    '')
  ];

  hardware.enableRedistributableFirmware = true;
}
