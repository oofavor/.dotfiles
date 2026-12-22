{ pkgs }:
pkgs.writeShellApplication {
  name = "project-index";
  runtimeInputs = [
    pkgs.fd
    pkgs.git
  ];
  text = ''
    exec ${pkgs.lib.getExe pkgs.python3} ${./project-index.py} "$@"
  '';
}
