{
  pkgs,
  lib,
  config,
  ...
}:
{
  config = lib.mkIf config.ofavor.desktop.enable {
    # LibreOffice owns the XML file; preserve unrelated properties on activation.
    home.activation.libreofficeRussian = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      run ${lib.getExe pkgs.python3} ${./libreoffice-locale.py} "${config.xdg.configHome}/libreoffice/4/user/registrymodifications.xcu"
    '';
  };
}
