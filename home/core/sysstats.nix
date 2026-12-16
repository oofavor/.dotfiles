{
  pkgs,
  lib,
  ...
}:
let
  agentSrc = lib.fileset.toSource {
    root = ../../scripts/sysstats-agent;
    fileset = lib.fileset.unions [
      ../../scripts/sysstats-agent/Cargo.toml
      ../../scripts/sysstats-agent/Cargo.lock
      ../../scripts/sysstats-agent/src
    ];
  };

  sysstatsAgent = pkgs.rustPlatform.buildRustPackage {
    pname = "sysstats-agent";
    version = "0.1.0";
    src = agentSrc;
    cargoLock.lockFile = ../../scripts/sysstats-agent/Cargo.lock;
    doCheck = false;
    meta.mainProgram = "sysstats-agent";
  };
in
{
  home.packages = [ sysstatsAgent ];

  systemd.user.services.sysstats-agent = {
    Unit = {
      Description = "Push system temperatures and CPU/GPU/memory stats to SysStats hub";
      After = [ "network-online.target" ];
      Wants = [ "network-online.target" ];
    };
    Service = {
      Type = "simple";
      ExecStart = "${lib.getExe sysstatsAgent} --hub https://aeza.taila93728.ts.net:8787 --interval-ac 3 --interval-bat 120";
      Restart = "always";
      RestartSec = 5;
      Nice = 15;
      IOSchedulingClass = "idle";
    };
    Install = {
      WantedBy = [ "default.target" ];
    };
  };
}
