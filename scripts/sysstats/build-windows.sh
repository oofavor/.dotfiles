#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
AGENT_DIR="${SCRIPT_DIR}/../sysstats-agent"

NIX_EXPR=$(cat <<'NIX'
let
  f = builtins.getFlake "/home/ofavor/.dotfiles";
  pkgs = f.inputs.nixpkgs.legacyPackages.x86_64-linux;
  rust = (f.inputs.rust-overlay.lib.mkRustBin { } pkgs).stable.latest.default.override {
    targets = [ "x86_64-pc-windows-gnu" ];
  };
  pthreads = pkgs.pkgsCross.mingw-msvcrt-x86_64.windows.pthreads;
  winCargo = pkgs.writeShellScriptBin "win-cargo" ''
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
    export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
    export RUSTFLAGS="-L ${pthreads}/lib"
    exec cargo "$@"
  '';
in [ rust pkgs.pkgsCross.mingw-msvcrt-x86_64.stdenv.cc winCargo ]
NIX
)

echo "[build-windows] cross-compiling sysstats-agent.exe (x86_64-pc-windows-gnu)..."
nix shell --impure --expr "${NIX_EXPR}" --command \
  win-cargo build --release --target x86_64-pc-windows-gnu --manifest-path "${AGENT_DIR}/Cargo.toml"

EXE="${AGENT_DIR}/target/x86_64-pc-windows-gnu/release/sysstats-agent.exe"
ls -lh "${EXE}"
