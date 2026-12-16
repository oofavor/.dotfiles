default:
    @just --list

# Rebuild and switch the current or given host (shows a package diff first)
switch host=`hostname`:
    nh os switch . -H {{host}}

# Incrementally build Folio and restart only its user service
launcher:
    bash scripts/launcher-dev.sh

# Switch back to the currently installed Home Manager launcher
launcher-reset:
    systemctl --user restart folio-launcher.service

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

# Lint nix files for antipatterns and dead code
lint:
    nix run nixpkgs#statix -- check .
    nix run nixpkgs#deadnix -- --fail .

# Delete old generations and store paths (keeps the last 5 and anything from the past week)
gc:
    nh clean all --keep 5 --keep-since 7d

# Measure battery draw, wakeups and interrupts (run on battery, mostly idle)
power seconds="30":
    python3 scripts/powerstat.py {{seconds}}

# Summarize background battery & usage telemetry collected by powerlog.timer
power-report days="7":
    python3 scripts/powerlog.py report --days {{days}}
