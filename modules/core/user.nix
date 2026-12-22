{ username, ... }:
{
  users.users.${username} = {
    isNormalUser = true;
    uid = 1000;
    description = username;
    # Keep user services (Rex server, timers) running outside interactive logins.
    linger = true;
    extraGroups = [
      "networkmanager"
      "wheel"
      "docker"
    ];
  };
}
