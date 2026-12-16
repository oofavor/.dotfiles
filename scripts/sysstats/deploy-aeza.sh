#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
SSH_HOST="${SYSSTATS_VPS_HOST:-aeza}"
REMOTE_DIR="/opt/sysstats"
LOCAL_TOKEN_FILE="${HOME}/.config/sysstats/token"

WIN_EXE="${SCRIPT_DIR}/../sysstats-agent/target/x86_64-pc-windows-gnu/release/sysstats-agent.exe"

echo "[deploy] syncing SysStats hub files to ${SSH_HOST}:${REMOTE_DIR}..."
ssh "${SSH_HOST}" "mkdir -p ${REMOTE_DIR}/downloads"
scp -q \
  "${SCRIPT_DIR}/collector.py" \
  "${SCRIPT_DIR}/hub.py" \
  "${SCRIPT_DIR}/index.html" \
  "${SSH_HOST}:${REMOTE_DIR}/"

if [ -f "${WIN_EXE}" ]; then
  echo "[deploy] uploading Windows agent binary (${WIN_EXE})..."
  scp -q "${WIN_EXE}" "${SSH_HOST}:${REMOTE_DIR}/downloads/sysstats-agent.exe"
fi

echo "[deploy] configuring user, token, systemd unit, and tailscale serve on ${SSH_HOST}..."
TOKEN="$(ssh "${SSH_HOST}" bash -s <<'EOF'
set -euo pipefail

if ! id -u sysstats >/dev/null 2>&1; then
  useradd --system --no-create-home --shell /usr/sbin/nologin sysstats
fi

if [ ! -s /opt/sysstats/token ]; then
  python3 -c 'import secrets; print(secrets.token_hex(32))' > /opt/sysstats/token
fi

chown -R sysstats:sysstats /opt/sysstats
chmod 750 /opt/sysstats /opt/sysstats/downloads
chmod 640 /opt/sysstats/collector.py /opt/sysstats/hub.py /opt/sysstats/index.html
if [ -f /opt/sysstats/downloads/sysstats-agent.exe ]; then
  chmod 640 /opt/sysstats/downloads/sysstats-agent.exe
fi
chmod 600 /opt/sysstats/token

cat > /etc/systemd/system/sysstats-hub.service <<'UNIT'
[Unit]
Description=SysStats Always-On Telemetry Hub
After=network-online.target tailscaled.service
Wants=network-online.target

[Service]
Type=simple
User=sysstats
Group=sysstats
WorkingDirectory=/opt/sysstats
ExecStart=/usr/bin/python3 /opt/sysstats/hub.py --bind 127.0.0.1 --port 8787 --db /opt/sysstats/data.db --token-file /opt/sysstats/token --local-host aeza --local-interval 5
Restart=always
RestartSec=3
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/opt/sysstats
PrivateTmp=true

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable --now sysstats-hub.service
systemctl restart sysstats-hub.service

# Expose privately on Tailscale HTTPS (port 8787 avoids xray on *:443)
tailscale set --shields-up=false
ufw allow in on tailscale0 to any port 8787 proto tcp comment "SysStats via Tailscale" >/dev/null
tailscale serve --bg --https=8787 http://127.0.0.1:8787 >/dev/null

cat /opt/sysstats/token
EOF
)"

mkdir -p "$(dirname "${LOCAL_TOKEN_FILE}")"
chmod 700 "$(dirname "${LOCAL_TOKEN_FILE}")"
printf '%s\n' "${TOKEN}" > "${LOCAL_TOKEN_FILE}"
chmod 600 "${LOCAL_TOKEN_FILE}"

echo "[deploy] synced shared ingest token to ${LOCAL_TOKEN_FILE}"
echo "[deploy] verifying hub health over Tailscale..."
sleep 1
curl -fsS --max-time 15 "https://aeza.taila93728.ts.net:8787/api/health" && echo ""
echo "[deploy] done! Dashboard URL: https://aeza.taila93728.ts.net:8787"
