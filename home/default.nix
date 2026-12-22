{
  username,
  ...
}:
{
  imports = [
    ./core
    ./dev
    ./desktop
    ./apps
  ];

  home = {
    inherit username;
    homeDirectory = "/home/${username}";
  };
  programs.home-manager.enable = true;
}
