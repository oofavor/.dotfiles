#!/usr/bin/env bash
# Build before touching the running service. Only this restart uses the dev binary.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
crate="$root/flakes/dasi-launcher"
target="$crate/target"
jobs=${CARGO_BUILD_JOBS:-4}
if [[ ! $jobs =~ ^[1-9][0-9]*$ ]]; then
    echo "CARGO_BUILD_JOBS must be a positive integer" >&2
    exit 2
fi
nice -n 10 nix develop --cores "$jobs" "$crate" --command \
    cargo build --manifest-path "$crate/Cargo.toml" --target-dir "$target" \
        --locked --profile fast --jobs "$jobs"

binary="$target/fast/dasi-launcher"
test -x "$binary"
unit=dasi-launcher.service
dir="${XDG_RUNTIME_DIR:?}/systemd/user/$unit.d"
mkdir -p "$dir"
override=$(mktemp "$dir/90-local-XXXXXX.conf")
started=false
trap '
    unlink "$override"
    systemctl --user daemon-reload
    if ! $started; then
        echo "Restoring the packaged launcher" >&2
        systemctl --user restart "$unit"
    fi
' EXIT
printf '[Service]\nExecStart=\nExecStart="%s" daemon\n' "$binary" > "$override"
systemctl --user daemon-reload
systemctl --user restart "$unit"
for ((i=0; i<40; i++)); do
    sleep 0.1
    pid=$(systemctl --user show "$unit" -p MainPID --value)
    if [[ /proc/$pid/exe -ef $binary && -S $XDG_RUNTIME_DIR/dasi-launcher.sock ]]; then
        sleep 0.25
        if [[ /proc/$pid/exe -ef $binary ]]; then
            started=true
            echo "Dasi development build active. Use just launcher-reset to restore the packaged version."
            exit 0
        fi
    fi
done
echo "Dasi failed to start. See journalctl --user -u $unit." >&2
exit 1
