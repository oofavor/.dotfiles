{ pkgs, lib, ... }:
let
  backupVpn = pkgs.writeShellApplication {
    name = "backup-vpn";
    runtimeInputs = [
      pkgs.openssh
      pkgs.coreutils
      pkgs.findutils
      pkgs.gnutar
      pkgs.gzip
      pkgs.sqlite
      pkgs.util-linux
      pkgs.gnugrep
      pkgs.rclone
    ];
    text = ''
      umask 077
      ROOT="$HOME/backups/vpn"
      DIR="$ROOT/$(date +%F)"
      mkdir -p "$ROOT"
      exec 9>"$ROOT/.lock"
      flock 9
      STAGE=$(mktemp -d "$ROOT/.incomplete.XXXXXX")
      trap 'rm -rf -- "$STAGE"' EXIT

      SSH_OPTS=(-o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=10 -o ServerAliveCountMax=3)

      backup_host() {
        local host="$1"
        local dest="$STAGE/$host"
        local attempt
        # After resume from hibernation, Wi-Fi/VPN tunnels may still be reconnecting.
        for attempt in 1 2 3; do
          if ssh "''${SSH_OPTS[@]}" "$host" true 2>/dev/null; then
            break
          fi
          if [ "$attempt" -eq 3 ]; then
            echo "ERROR: $host unreachable after 3 attempts" >&2
            return 1
          fi
          echo "WARN: $host connection failed (attempt $attempt/3), retrying in 15s..." >&2
          sleep 15
        done

        mkdir "$dest" || return 1
        ssh "''${SSH_OPTS[@]}" "$host" python3 - > "$dest/x-ui.db" <<'PY' || return 1
      import pathlib
      import shutil
      import sqlite3
      import sys
      import tempfile
      from contextlib import closing

      with tempfile.TemporaryDirectory() as work:
          snapshot = pathlib.Path(work) / "x-ui.db"
          with closing(sqlite3.connect("file:/etc/x-ui/x-ui.db?mode=ro", uri=True)) as source:
              with closing(sqlite3.connect(snapshot)) as target:
                  source.backup(target)
          with snapshot.open("rb") as data:
              shutil.copyfileobj(data, sys.stdout.buffer)
      PY
        test -s "$dest/x-ui.db" || return 1
        test "$(sqlite3 -readonly "$dest/x-ui.db" 'PRAGMA quick_check;')" = ok || return 1

        ssh "''${SSH_OPTS[@]}" "$host" sh -s > "$dest/configs.tar.gz" <<'SH' || return 1
      set -eu
      cd /
      set -- root/cert root/.acme.sh
      for path in etc/sysctl.conf usr/local/bin/update-xray-geo.sh usr/local/bin/vpn-healthcheck.sh etc/cron.d/xray-geo-update etc/cron.d/vpn-healthcheck etc/systemd/journald.conf.d; do
        if [ -e "$path" ] || [ -L "$path" ]; then
          set -- "$@" "$path"
        fi
      done
      tar -czf - -- "$@"
      SH
        gzip -t -- "$dest/configs.tar.gz" || return 1
        tar -tzf "$dest/configs.tar.gz" > /dev/null || return 1
        ssh "''${SSH_OPTS[@]}" "$host" 'ufw status numbered' > "$dest/ufw-status.txt" || return 1
        test -s "$dest/ufw-status.txt"

        if [ "$host" = "aeza" ] && ssh "''${SSH_OPTS[@]}" "$host" 'test -s /var/lib/vaultwarden/db.sqlite3'; then
          ssh "''${SSH_OPTS[@]}" "$host" python3 - > "$dest/vaultwarden.db" <<'PY' || return 1
      import pathlib
      import shutil
      import sqlite3
      import sys
      import tempfile
      from contextlib import closing

      with tempfile.TemporaryDirectory() as work:
          snapshot = pathlib.Path(work) / "db.sqlite3"
          with closing(sqlite3.connect("file:/var/lib/vaultwarden/db.sqlite3?mode=ro", uri=True)) as source:
              with closing(sqlite3.connect(snapshot)) as target:
                  source.backup(target)
          with snapshot.open("rb") as data:
              shutil.copyfileobj(data, sys.stdout.buffer)
      PY
          test -s "$dest/vaultwarden.db" || return 1
          test "$(sqlite3 -readonly "$dest/vaultwarden.db" 'PRAGMA quick_check;')" = ok || return 1

          ssh "''${SSH_OPTS[@]}" "$host" sh -s > "$dest/vaultwarden-files.tar.gz" <<'SH' || return 1
      set -eu
      cd /
      set -- etc/vaultwarden.env
      for path in var/lib/vaultwarden/rsa_key.pem var/lib/vaultwarden/rsa_key.pub.pem var/lib/vaultwarden/rsa_key.der var/lib/vaultwarden/config.json var/lib/vaultwarden/attachments var/lib/vaultwarden/sends; do
        if [ -e "$path" ] || [ -L "$path" ]; then
          set -- "$@" "$path"
        fi
      done
      tar -czf - -- "$@"
      SH
          gzip -t -- "$dest/vaultwarden-files.tar.gz" || return 1
          tar -tzf "$dest/vaultwarden-files.tar.gz" > /dev/null || return 1
        fi
      }

      rc=0
      for host in ru aeza; do
        if ! backup_host "$host"; then
          echo "ERROR: backup failed for $host" >&2
          rc=1
        fi
      done

      if [ "$rc" -ne 0 ]; then
        exit "$rc"
      fi

      # Publish both hosts together and replace an existing same-day backup atomically.
      if [ -e "$DIR" ]; then
        mv -T --exchange --no-copy -- "$STAGE" "$DIR"
      else
        mv -T -- "$STAGE" "$DIR"
      fi
      find "$ROOT" -mindepth 1 -maxdepth 1 -type d -name '????-??-??' -mtime +14 -exec rm -rf -- {} +

      # Best-effort off-laptop mirror of the encrypted Vaultwarden DB to Google Drive.
      if [ -s "$DIR/aeza/vaultwarden.db" ] && rclone listremotes 2>/dev/null | grep -qx 'gdrive:'; then
        rclone copy "$DIR/aeza/vaultwarden.db" "gdrive:Backups/vaultwarden/$(date +%F)/" || true
        rclone copy "$DIR/aeza/vaultwarden-files.tar.gz" "gdrive:Backups/vaultwarden/$(date +%F)/" || true
      fi
      echo "Backup complete: $DIR"
    '';
  };
in
{
  systemd.user.services.vpn-backup = {
    Unit = {
      Description = "Daily backup of RU and Aeza VPN VPSes";
      After = [ "network-online.target" ];
      StartLimitIntervalSec = 600;
      StartLimitBurst = 3;
    };
    Service = {
      Type = "oneshot";
      ExecStart = "${lib.getExe backupVpn}";
      Restart = "on-failure";
      RestartSec = "60s";
    };
  };

  systemd.user.timers.vpn-backup = {
    Unit = {
      Description = "Run daily VPN VPS backup";
    };
    Timer = {
      OnCalendar = "daily";
      RandomizedDelaySec = "15m";
      Persistent = true;
    };
    Install = {
      WantedBy = [ "timers.target" ];
    };
  };
}
