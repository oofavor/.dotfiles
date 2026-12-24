default:
    nh os switch . -H wawa

# Rebuild and switch the current or given host (shows a package diff first)
switch host=`hostname`:
    nh os switch . -H {{host}}

# Incrementally build Dasi and restart only its user service
launcher:
    bash scripts/launcher-dev.sh

# Run the GPUI frontend without replacing the installed launcher
[positional-arguments]
launcher-gpui *args:
    nix develop ./flakes/dasi-launcher#gpui --command cargo run --locked -j2 --manifest-path flakes/dasi-launcher/gpui/Cargo.toml -- "$@"

# Switch back to the currently installed Home Manager launcher
launcher-reset:
    systemctl --user restart dasi-launcher.service

# Build and set as next boot without switching
boot host=`hostname`:
    nh os boot . -H {{host}}

# Show what switching would do without doing it
dry host=`hostname`:
    nh os switch . -H {{host}} --dry

# Update all flake inputs and packages pinned outside the lock (scripts/update-*.sh)
update:
    #!/usr/bin/env bash
    set -euo pipefail
    token="${GITHUB_TOKEN:-}"
    if [ -z "$token" ] && command -v gh >/dev/null 2>&1; then
      token=$(gh auth token 2>/dev/null || true)
    fi
    if [ -n "$token" ]; then
      export GITHUB_TOKEN="$token"
      if [ -n "${NIX_CONFIG:-}" ]; then
        NIX_CONFIG+=$'\n'
      fi
      export NIX_CONFIG="${NIX_CONFIG:-}extra-access-tokens = github.com=$token"
    fi
    nix flake update
    scripts/update-learnharness.sh

# Evaluate the config to catch nix errors without building
check:
    nix eval .#nixosConfigurations.wawa.config.system.build.toplevel.outPath

# Format all nix files
fmt:
    nix fmt

# Same entry point as GitHub Actions: nix develop --command just ci
ci: fmt-check lint test check

fmt-check:
    nix fmt -- --ci

# Lint nix and python files for antipatterns and dead code
lint:
    statix check .
    deadnix --fail .
    ruff check .

# Run all test suites
test: test-python test-panels test-launcher

test-python:
    python3 -m unittest discover -s home/desktop/niri -p "test_*.py"
    python3 -m unittest discover -s home/desktop/themes/switcher -p "test_*.py"
    python3 -m unittest discover -s home/apps -p "test_*.py"

test-panels:
    node --test home/desktop/rices/dasi/quickshell/test-panels.mjs

test-launcher:
    nix develop ./flakes/dasi-launcher --command cargo test --profile fast --manifest-path flakes/dasi-launcher/Cargo.toml --locked

# Delete old generations and store paths (keeps the last 5 and anything from the past week)
gc:
    nh clean all --keep 5 --keep-since 7d

# Measure battery draw, wakeups and interrupts (run on battery, mostly idle)
power seconds="30":
    python3 scripts/powerstat.py {{seconds}}

# Summarize background battery & usage telemetry collected by powerlog.timer
power-report days="7":
    python3 scripts/powerlog.py report --days {{days}}
