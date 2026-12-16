#!/usr/bin/env python3
"""Always-on SysStats Hub Server (pure Python 3 stdlib + SQLite).

Receives pushed telemetry from agents over Tailscale, collects local VPS
metrics in-process, persists compact time-series history in SQLite, and
serves a real-time SSE + REST API + single-page dashboard.
"""

from __future__ import annotations

import argparse
import hmac
import json
import os
import queue
import signal
import sqlite3
import sys
import threading
import time
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import parse_qs, urlparse

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collector import TelemetryCollector  # noqa: E402

RANGE_SPECS: dict[str, tuple[int, int]] = {
    # range_key -> (window_seconds, bucket_seconds)
    "15m": (15 * 60, 5),
    "1h": (60 * 60, 15),
    "6h": (6 * 3600, 90),
    "24h": (24 * 3600, 360),
    "7d": (7 * 86400, 1800),
}

MAX_INGEST_BYTES = 256 * 1024
ONLINE_THRESHOLD_S = 35.0
STALE_THRESHOLD_S = 120.0


class MetricsStore:
    def __init__(self, db_path: Path) -> None:
        self.db_path = db_path
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._lock = threading.Lock()
        self._conn = sqlite3.connect(str(db_path), check_same_thread=False)
        self._conn.row_factory = sqlite3.Row
        self._init_schema()

    def _init_schema(self) -> None:
        with self._lock:
            self._conn.executescript(
                """
                PRAGMA journal_mode=WAL;
                PRAGMA synchronous=NORMAL;
                PRAGMA temp_store=MEMORY;

                CREATE TABLE IF NOT EXISTS hosts (
                    host_id TEXT PRIMARY KEY,
                    meta_json TEXT NOT NULL,
                    latest_json TEXT NOT NULL,
                    last_seen REAL NOT NULL
                );

                CREATE TABLE IF NOT EXISTS samples (
                    host_id TEXT NOT NULL,
                    ts REAL NOT NULL,
                    cpu_pct REAL,
                    cpu_temp REAL,
                    gpu_temp REAL,
                    nvme_temp REAL,
                    gpu_pct REAL,
                    mem_pct REAL,
                    power_w REAL,
                    bat_pct REAL,
                    net_rx REAL,
                    net_tx REAL,
                    disk_r REAL,
                    disk_w REAL,
                    load1 REAL,
                    PRIMARY KEY (host_id, ts)
                ) WITHOUT ROWID;
                """
            )
            self._conn.commit()

    def ingest(self, payload: dict[str, Any]) -> dict[str, Any]:
        host_id = str(payload.get("host_id") or "").strip()[:64]
        if not host_id:
            raise ValueError("missing host_id")

        ts = float(payload.get("ts") or time.time())
        now = time.time()
        # Guard against wildly skewed clocks (>5m in the future)
        if ts > now + 300:
            ts = now

        meta = payload.get("meta") or {}
        cpu = payload.get("cpu") or {}
        mem = payload.get("mem") or {}
        key_temps = payload.get("key_temps") or {}
        gpu = payload.get("gpu") or {}
        bat = payload.get("battery") or {}
        net = payload.get("net") or {}
        disk_io = payload.get("disk_io") or {}
        load = payload.get("load") or []

        # Prefer battery power_w when discharging, otherwise GPU/APU package power if present
        power_w = None
        if bat and bat.get("power_w") is not None:
            power_w = bat.get("power_w")
        elif gpu and gpu.get("power_w") is not None:
            power_w = gpu.get("power_w")

        enriched = dict(payload)
        enriched["host_id"] = host_id
        enriched["ts"] = ts
        enriched["received_at"] = round(now, 2)

        meta_json = json.dumps(meta, separators=(",", ":"))
        latest_json = json.dumps(enriched, separators=(",", ":"))

        with self._lock:
            self._conn.execute(
                """
                INSERT INTO hosts (host_id, meta_json, latest_json, last_seen)
                VALUES (?, ?, ?, ?)
                ON CONFLICT(host_id) DO UPDATE SET
                    meta_json = excluded.meta_json,
                    latest_json = excluded.latest_json,
                    last_seen = excluded.last_seen
                """,
                (host_id, meta_json, latest_json, now),
            )
            self._conn.execute(
                """
                INSERT OR REPLACE INTO samples (
                    host_id, ts, cpu_pct, cpu_temp, gpu_temp, nvme_temp,
                    gpu_pct, mem_pct, power_w, bat_pct,
                    net_rx, net_tx, disk_r, disk_w, load1
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    host_id,
                    ts,
                    cpu.get("pct"),
                    key_temps.get("cpu_c"),
                    key_temps.get("gpu_c"),
                    key_temps.get("nvme_c"),
                    gpu.get("busy_pct") if gpu else None,
                    mem.get("pct"),
                    power_w,
                    bat.get("pct") if bat else None,
                    net.get("rx_bps"),
                    net.get("tx_bps"),
                    disk_io.get("read_bps"),
                    disk_io.get("write_bps"),
                    load[0] if load else None,
                ),
            )
            self._conn.commit()
        return enriched

    def get_state(self) -> dict[str, Any]:
        now = time.time()
        with self._lock:
            rows = self._conn.execute(
                "SELECT host_id, latest_json, last_seen FROM hosts ORDER BY host_id ASC"
            ).fetchall()

        hosts: list[dict[str, Any]] = []
        for r in rows:
            age = max(0.0, now - float(r["last_seen"]))
            if age <= ONLINE_THRESHOLD_S:
                status = "online"
            elif age <= STALE_THRESHOLD_S:
                status = "stale"
            else:
                status = "offline"
            try:
                latest = json.loads(r["latest_json"])
            except json.JSONDecodeError:
                latest = {}
            hosts.append(
                {
                    "host_id": r["host_id"],
                    "status": status,
                    "last_seen": round(float(r["last_seen"]), 2),
                    "age_s": round(age, 1),
                    "latest": latest,
                }
            )
        return {"server_ts": round(now, 2), "hosts": hosts}

    def get_history(self, host_id: str, range_key: str) -> dict[str, Any]:
        window_s, bucket_s = RANGE_SPECS.get(range_key, RANGE_SPECS["1h"])
        now = time.time()
        since = now - window_s

        with self._lock:
            rows = self._conn.execute(
                """
                SELECT
                    CAST(ts / ? AS INTEGER) * ? AS bucket_ts,
                    ROUND(AVG(cpu_pct), 1) AS cpu_pct,
                    ROUND(MAX(cpu_pct), 1) AS cpu_peak,
                    ROUND(AVG(cpu_temp), 1) AS cpu_temp,
                    ROUND(MAX(cpu_temp), 1) AS cpu_temp_peak,
                    ROUND(AVG(gpu_temp), 1) AS gpu_temp,
                    ROUND(AVG(nvme_temp), 1) AS nvme_temp,
                    ROUND(AVG(gpu_pct), 1) AS gpu_pct,
                    ROUND(AVG(mem_pct), 1) AS mem_pct,
                    ROUND(AVG(power_w), 2) AS power_w,
                    ROUND(AVG(bat_pct), 1) AS bat_pct,
                    ROUND(AVG(net_rx), 1) AS net_rx,
                    ROUND(AVG(net_tx), 1) AS net_tx,
                    ROUND(AVG(disk_r), 1) AS disk_r,
                    ROUND(AVG(disk_w), 1) AS disk_w,
                    ROUND(AVG(load1), 2) AS load1
                FROM samples
                WHERE host_id = ? AND ts >= ?
                GROUP BY CAST(ts / ? AS INTEGER)
                ORDER BY bucket_ts ASC
                """,
                (bucket_s, bucket_s, host_id, since, bucket_s),
            ).fetchall()

        points = [dict(r) for r in rows]
        return {
            "host_id": host_id,
            "range": range_key if range_key in RANGE_SPECS else "1h",
            "window_s": window_s,
            "bucket_s": bucket_s,
            "since": round(since, 2),
            "now": round(now, 2),
            "points": points,
        }

    def prune(self) -> None:
        """Keep full-res for 24h, 60s-thinned for 7d, drop >7d."""
        now = time.time()
        cutoff_7d = now - 7 * 86400
        cutoff_24h = now - 24 * 3600
        with self._lock:
            self._conn.execute("DELETE FROM samples WHERE ts < ?", (cutoff_7d,))
            # Thin samples between 24h and 7d to one sample per minute per host
            self._conn.execute(
                """
                DELETE FROM samples
                WHERE ts < ? AND ts >= ?
                  AND (host_id, ts) NOT IN (
                      SELECT host_id, MIN(ts)
                      FROM samples
                      WHERE ts < ? AND ts >= ?
                      GROUP BY host_id, CAST(ts / 60 AS INTEGER)
                  )
                """,
                (cutoff_24h, cutoff_7d, cutoff_24h, cutoff_7d),
            )
            self._conn.commit()
            try:
                self._conn.execute("PRAGMA wal_checkpoint(TRUNCATE)")
            except sqlite3.Error:
                pass


class EventBroker:
    """Fan-out pub/sub for SSE clients."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._clients: set[queue.Queue[str]] = set()

    def subscribe(self) -> queue.Queue[str]:
        q: queue.Queue[str] = queue.Queue(maxsize=32)
        with self._lock:
            self._clients.add(q)
        return q

    def unsubscribe(self, q: queue.Queue[str]) -> None:
        with self._lock:
            self._clients.discard(q)

    def publish(self, event: str, data: dict[str, Any]) -> None:
        msg = f"event: {event}\ndata: {json.dumps(data, separators=(',', ':'))}\n\n"
        with self._lock:
            dead: list[queue.Queue[str]] = []
            for q in self._clients:
                try:
                    q.put_nowait(msg)
                except queue.Full:
                    try:
                        q.get_nowait()
                        q.put_nowait(msg)
                    except queue.Empty:
                        dead.append(q)
            for q in dead:
                self._clients.discard(q)


class SysStatsHTTPServer(ThreadingHTTPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(
        self,
        addr: tuple[str, int],
        store: MetricsStore,
        broker: EventBroker,
        token: str,
        static_dir: Path,
    ) -> None:
        self.store = store
        self.broker = broker
        self.token = token
        self.static_dir = static_dir
        super().__init__(addr, SysStatsHandler)


class SysStatsHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server: SysStatsHTTPServer

    def log_message(self, format: str, *args: Any) -> None:
        # Suppress noisy per-request logs; errors still print via log_error
        return

    def _send_json(self, code: int, obj: Any) -> None:
        body = json.dumps(obj, separators=(",", ":")).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _send_file(self, path: Path, content_type: str) -> None:
        try:
            body = path.read_bytes()
        except OSError:
            self._send_json(HTTPStatus.NOT_FOUND, {"error": "not found"})
            return
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()
        self.wfile.write(body)

    def do_HEAD(self) -> None:
        parsed = urlparse(self.path)
        if parsed.path in ("/", "/index.html", "/api/health", "/api/state"):
            self.send_response(HTTPStatus.OK)
            ctype = (
                "text/html; charset=utf-8"
                if parsed.path in ("/", "/index.html")
                else "application/json; charset=utf-8"
            )
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        self.send_response(HTTPStatus.NOT_FOUND)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self) -> None:
        parsed = urlparse(self.path)
        path = parsed.path

        if path in ("/", "/index.html"):
            self._send_file(self.server.static_dir / "index.html", "text/html; charset=utf-8")
            return

        if path == "/api/health":
            self._send_json(HTTPStatus.OK, {"ok": True, "ts": round(time.time(), 2)})
            return

        if path == "/api/state":
            self._send_json(HTTPStatus.OK, self.server.store.get_state())
            return

        if path == "/api/history":
            qs = parse_qs(parsed.query)
            host_id = (qs.get("host") or [""])[0].strip()
            range_key = (qs.get("range") or ["1h"])[0].strip()
            if not host_id:
                self._send_json(HTTPStatus.BAD_REQUEST, {"error": "missing host query param"})
                return
            self._send_json(HTTPStatus.OK, self.server.store.get_history(host_id, range_key))
            return

        if path == "/api/stream":
            self._handle_sse()
            return

        if path == "/downloads/sysstats-agent.exe":
            self._send_file(
                self.server.static_dir / "downloads" / "sysstats-agent.exe",
                "application/octet-stream",
            )
            return

        if path == "/install-windows.ps1":
            self._send_windows_installer()
            return

        if path == "/install-windows-sensors.ps1":
            self._send_windows_sensors_installer()
            return

        self._send_json(HTTPStatus.NOT_FOUND, {"error": "not found"})

    def _send_windows_installer(self) -> None:
        host_hdr = self.headers.get("Host") or "aeza.taila93728.ts.net:8787"
        hub_url = f"https://{host_hdr}"
        script = f"""$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$HubUrl = "{hub_url}"
$InstallDir = Join-Path $env:LOCALAPPDATA "sysstats"
$ExePath = Join-Path $InstallDir "sysstats-agent.exe"
$TokenPath = Join-Path $InstallDir "token"
$TaskName = "SysStatsAgent"
$IsAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

Write-Host "[sysstats] Installing to $InstallDir ..."
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

if (!(Test-Path -LiteralPath $TokenPath -PathType Leaf) -or
    [string]::IsNullOrWhiteSpace([System.IO.File]::ReadAllText($TokenPath))) {{
    $SecureToken = Read-Host "SysStats ingest token" -AsSecureString
    $IngestToken = [System.Net.NetworkCredential]::new('', $SecureToken).Password.Trim()
    if (!$IngestToken) {{ throw "A SysStats ingest token is required." }}
    [System.IO.File]::WriteAllText($TokenPath, "$IngestToken`n", [System.Text.UTF8Encoding]::new($false))
    Remove-Variable SecureToken, IngestToken
}}

# Stop any running instance before replacing binary
Get-Process -Name "sysstats-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

Write-Host "[sysstats] Downloading sysstats-agent.exe from $HubUrl ..."
Invoke-WebRequest -UseBasicParsing -Uri "$HubUrl/downloads/sysstats-agent.exe" -OutFile $ExePath

Write-Host "[sysstats] Registering auto-start ($TaskName) ..."
$ArgsStr = "--hub $HubUrl --interval-ac 3 --interval-bat 10"
$FullUser = "$env:USERDOMAIN\\$env:USERNAME"
$TaskOk = $false
try {{
    $Action = New-ScheduledTaskAction -Execute $ExePath -Argument $ArgsStr
    $Trigger = New-ScheduledTaskTrigger -AtLogOn -User $FullUser
    $Principal = New-ScheduledTaskPrincipal -UserId $FullUser -LogonType Interactive -RunLevel Limited
    $Settings = New-ScheduledTaskSettingsSet `
        -AllowStartIfOnBatteries `
        -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit (New-TimeSpan -Seconds 0) `
        -RestartCount 999 `
        -RestartInterval (New-TimeSpan -Minutes 1) `
        -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Principal $Principal -Settings $Settings -Force -ErrorAction Stop | Out-Null
    Start-ScheduledTask -TaskName $TaskName -ErrorAction Stop
    $TaskOk = $true
}} catch {{
    Write-Host "[sysstats] Task Scheduler needs elevation; using per-user Startup registry key instead..."
    $RunKey = "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
    Set-ItemProperty -Path $RunKey -Name $TaskName -Value "`"$ExePath`" $ArgsStr"
    Start-Process -FilePath $ExePath -ArgumentList $ArgsStr -WindowStyle Hidden
}}

# Set up PawnIO + LibreHardwareMonitor (localhost-only) for CPU/NVMe/motherboard/fan temps
$SensorsUp = $false
try {{
    $r = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:8085/data.json" -TimeoutSec 2 -ErrorAction Stop
    if ($r.StatusCode -eq 200) {{ $SensorsUp = $true }}
}} catch {{}}

if (-not $SensorsUp) {{
    Write-Host "[sysstats] Setting up CPU / NVMe / motherboard / fan sensors (PawnIO + LibreHardwareMonitor) ..."
    $SensorUrl = "$HubUrl/install-windows-sensors.ps1"
    if ($IsAdmin) {{
        Invoke-RestMethod -Uri $SensorUrl | Invoke-Expression
    }} else {{
        Write-Host "[sysstats] Requesting Administrator permission (one-time UAC prompt) for hardware sensor driver ..."
        try {{
            $Cmd = "`$ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; Invoke-RestMethod -Uri '$SensorUrl' | Invoke-Expression"
            $Enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($Cmd))
            Start-Process -FilePath "powershell.exe" -Verb RunAs -Wait -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-EncodedCommand", $Enc)
        }} catch {{
            Write-Warning "[sysstats] Sensor setup skipped/cancelled. Re-run in an Administrator PowerShell anytime to enable CPU/NVMe/fan temps."
        }}
    }}
    try {{
        $r = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:8085/data.json" -TimeoutSec 3 -ErrorAction Stop
        if ($r.StatusCode -eq 200) {{ $SensorsUp = $true }}
    }} catch {{}}
}}

# Restart agent so it picks up newly-started sensors immediately (no 15s backoff wait)
if ($SensorsUp) {{
    Get-Process -Name "sysstats-agent" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300
    if ($TaskOk) {{
        Start-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    }} else {{
        Start-Process -FilePath $ExePath -ArgumentList $ArgsStr -WindowStyle Hidden
    }}
}}

Start-Sleep -Seconds 2
$Running = Get-Process -Name "sysstats-agent" -ErrorAction SilentlyContinue
if (-not $Running) {{
    Start-Process -FilePath $ExePath -ArgumentList $ArgsStr -WindowStyle Hidden
    Start-Sleep -Seconds 2
    $Running = Get-Process -Name "sysstats-agent" -ErrorAction SilentlyContinue
}}
if ($Running) {{
    $Mode = if ($TaskOk) {{ "Scheduled Task" }} else {{ "Startup Registry" }}
    $SensorMsg = if ($SensorsUp) {{ "CPU/NVMe/mobo/fan sensors ACTIVE" }} else {{ "GPU-only sensors (re-run as Admin for CPU/fan temps)" }}
    Write-Host "[sysstats] Running (PID $($Running.Id), auto-start via $Mode, $SensorMsg)!" -ForegroundColor Green
    Write-Host "[sysstats] View dashboard at: $HubUrl" -ForegroundColor Green
}} else {{
    Write-Warning "[sysstats] Agent exited early; test manually with: `"$ExePath`" --once"
}}
"""
        body = script.encode("utf-8")
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _send_windows_sensors_installer(self) -> None:
        script = r"""$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$IsAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $IsAdmin) {
    Write-Error "[sysstats-sensors] Please run this script in an Administrator PowerShell."
    exit 1
}

$LhmDir = "C:\ProgramData\sysstats\lhm"
$LhmExe = Join-Path $LhmDir "LibreHardwareMonitor.exe"
$LhmCfg = Join-Path $LhmDir "LibreHardwareMonitor.config"
$TaskName = "SysStatsSensors"
$FullUser = "$env:USERDOMAIN\$env:USERNAME"

# 1. Install signed PawnIO kernel driver (required by LibreHardwareMonitor for AMD/Intel CPU & mobo sensors)
$PawnInstalled = (Test-Path "C:\Program Files\PawnIO\PawnIO.sys") -or [bool](Get-Service -Name "PawnIO" -ErrorAction SilentlyContinue)
if (-not $PawnInstalled) {
    Write-Host "[sysstats-sensors] Downloading & installing signed PawnIO driver ..."
    $PawnSetup = Join-Path $env:TEMP "PawnIO_setup.exe"
    Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/namazso/PawnIO.Setup/releases/latest/download/PawnIO_setup.exe" -OutFile $PawnSetup
    $p = Start-Process -FilePath $PawnSetup -ArgumentList @("-install", "-silent") -Wait -PassThru
    Remove-Item -Force -ErrorAction SilentlyContinue $PawnSetup
    if ($p.ExitCode -notin @(0, 183, 3010)) {
        Write-Warning "[sysstats-sensors] PawnIO installer exited with code $($p.ExitCode); continuing..."
    } else {
        Write-Host "[sysstats-sensors] PawnIO driver ready (exit $($p.ExitCode))."
    }
} else {
    Write-Host "[sysstats-sensors] PawnIO driver already installed."
}

# 2. Download & unpack LibreHardwareMonitor
Write-Host "[sysstats-sensors] Installing LibreHardwareMonitor to $LhmDir ..."
Get-Process -Name "LibreHardwareMonitor" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 800
New-Item -ItemType Directory -Force -Path $LhmDir | Out-Null

$LhmZip = Join-Path $env:TEMP "LibreHardwareMonitor.zip"
Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases/latest/download/LibreHardwareMonitor.zip" -OutFile $LhmZip
Expand-Archive -Path $LhmZip -DestinationPath $LhmDir -Force
Remove-Item -Force -ErrorAction SilentlyContinue $LhmZip

# 3. Pre-configure loopback-only HTTP JSON server on 127.0.0.1:8085, minimized to tray
$CfgXml = @"
<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <appSettings>
    <add key="startMinMenuItem" value="true" />
    <add key="minTrayMenuItem" value="true" />
    <add key="minCloseMenuItem" value="true" />
    <add key="runWebServerMenuItem" value="true" />
    <add key="listenerIp" value="127.0.0.1" />
    <add key="listenerPort" value="8085" />
    <add key="authenticationEnabled" value="false" />
    <add key="authenticationUserName" value="" />
    <add key="authenticationPassword" value="" />
  </appSettings>
</configuration>
"@
[System.IO.File]::WriteAllText($LhmCfg, $CfgXml, [System.Text.UTF8Encoding]::new($false))

# 4. Register elevated logon Scheduled Task (zero UAC prompt on reboot)
Write-Host "[sysstats-sensors] Registering elevated auto-start task ($TaskName) ..."
$Action = New-ScheduledTaskAction -Execute $LhmExe -WorkingDirectory $LhmDir
$Trigger = New-ScheduledTaskTrigger -AtLogOn -User $FullUser
$Principal = New-ScheduledTaskPrincipal -UserId $FullUser -LogonType Interactive -RunLevel Highest
$Settings = New-ScheduledTaskSettingsSet `
    -AllowStartIfOnBatteries `
    -DontStopIfGoingOnBatteries `
    -ExecutionTimeLimit (New-TimeSpan -Seconds 0) `
    -RestartCount 999 `
    -RestartInterval (New-TimeSpan -Minutes 1) `
    -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Principal $Principal -Settings $Settings -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName

# 5. Wait for local sensor endpoint
Write-Host "[sysstats-sensors] Waiting for http://127.0.0.1:8085/data.json ..."
$Ready = $false
for ($i = 0; $i -lt 15; $i++) {
    Start-Sleep -Seconds 1
    try {
        $resp = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:8085/data.json" -TimeoutSec 2 -ErrorAction Stop
        if ($resp.StatusCode -eq 200) { $Ready = $true; break }
    } catch {}
}
if ($Ready) {
    Write-Host "[sysstats-sensors] LibreHardwareMonitor sensor endpoint is LIVE!" -ForegroundColor Green
} else {
    Write-Warning "[sysstats-sensors] Started LibreHardwareMonitor, but 127.0.0.1:8085 did not respond within 15s."
}
"""
        body = script.encode("utf-8")
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _handle_sse(self) -> None:
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-cache, no-transform")
        self.send_header("Connection", "keep-alive")
        self.send_header("X-Accel-Buffering", "no")
        self.end_headers()

        q = self.server.broker.subscribe()
        try:
            # Send full initial state immediately
            init_msg = (
                "event: state\ndata: "
                + json.dumps(self.server.store.get_state(), separators=(",", ":"))
                + "\n\n"
            )
            self.wfile.write(init_msg.encode("utf-8"))
            self.wfile.flush()

            while True:
                try:
                    msg = q.get(timeout=20.0)
                    self.wfile.write(msg.encode("utf-8"))
                    self.wfile.flush()
                except queue.Empty:
                    self.wfile.write(b": keepalive\n\n")
                    self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError, OSError):
            pass
        finally:
            self.server.broker.unsubscribe(q)

    def do_POST(self) -> None:
        parsed = urlparse(self.path)
        if parsed.path != "/api/ingest":
            self._send_json(HTTPStatus.NOT_FOUND, {"error": "not found"})
            return

        if self.server.token:
            auth = self.headers.get("Authorization", "")
            expected = f"Bearer {self.server.token}"
            if not hmac.compare_digest(auth.encode("utf-8"), expected.encode("utf-8")):
                self._send_json(HTTPStatus.UNAUTHORIZED, {"error": "unauthorized"})
                return

        try:
            length = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            self._send_json(HTTPStatus.BAD_REQUEST, {"error": "invalid content-length"})
            return

        if length <= 0 or length > MAX_INGEST_BYTES:
            self._send_json(HTTPStatus.REQUEST_ENTITY_TOO_LARGE, {"error": "payload too large"})
            return

        raw = self.rfile.read(length)
        try:
            payload = json.loads(raw.decode("utf-8"))
            if not isinstance(payload, dict):
                raise ValueError("expected JSON object")
            meta = payload.get("meta")
            if isinstance(meta, dict) and not meta.get("tailscale_ip"):
                xff = (self.headers.get("X-Forwarded-For") or "").split(",")[0].strip()
                if xff.startswith("100."):
                    meta["tailscale_ip"] = xff
            enriched = self.server.store.ingest(payload)
        except (UnicodeDecodeError, json.JSONDecodeError, ValueError) as exc:
            self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc)})
            return

        self.server.broker.publish("sample", enriched)
        self._send_json(HTTPStatus.OK, {"ok": True})


def _local_collector_loop(
    store: MetricsStore,
    broker: EventBroker,
    host_id: str | None,
    interval_s: float,
    stop_event: threading.Event,
) -> None:
    collector = TelemetryCollector(host_id=host_id)
    if stop_event.wait(1.0):
        return
    while not stop_event.is_set():
        t0 = time.monotonic()
        try:
            sample = collector.collect()
            enriched = store.ingest(sample)
            broker.publish("sample", enriched)
        except Exception as exc:
            print(f"[sysstats-hub] local collect error: {exc}", file=sys.stderr, flush=True)
        elapsed = time.monotonic() - t0
        if stop_event.wait(max(0.5, interval_s - elapsed)):
            break


def _prune_loop(store: MetricsStore, stop_event: threading.Event) -> None:
    while not stop_event.wait(900.0):
        try:
            store.prune()
        except Exception as exc:
            print(f"[sysstats-hub] prune error: {exc}", file=sys.stderr, flush=True)


def load_token(token_file: str | None) -> str:
    env_tok = os.environ.get("SYSSTATS_TOKEN", "").strip()
    if env_tok:
        return env_tok
    if token_file:
        p = Path(token_file).expanduser()
        if p.is_file():
            return p.read_text(encoding="utf-8").strip()
    return ""


def main() -> None:
    parser = argparse.ArgumentParser(description="SysStats always-on hub server")
    parser.add_argument("--bind", default="127.0.0.1", help="Bind address (default: 127.0.0.1)")
    parser.add_argument("--port", type=int, default=8787, help="Bind port (default: 8787)")
    parser.add_argument("--db", default="/opt/sysstats/data.db", help="SQLite database path")
    parser.add_argument("--token-file", default="/opt/sysstats/token", help="Ingest token file")
    parser.add_argument("--local-host", default=None, help="Override local host ID")
    parser.add_argument(
        "--local-interval",
        type=float,
        default=5.0,
        help="Local collector interval in seconds (0 to disable)",
    )
    args = parser.parse_args()

    static_dir = Path(__file__).resolve().parent
    token = load_token(args.token_file)
    store = MetricsStore(Path(args.db))
    broker = EventBroker()
    stop_event = threading.Event()

    server = SysStatsHTTPServer((args.bind, args.port), store, broker, token, static_dir)

    def _shutdown(_signum: int, _frame: object) -> None:
        stop_event.set()
        threading.Thread(target=server.shutdown, daemon=True).start()

    signal.signal(signal.SIGTERM, _shutdown)
    signal.signal(signal.SIGINT, _shutdown)

    if args.local_interval > 0:
        threading.Thread(
            target=_local_collector_loop,
            args=(store, broker, args.local_host, args.local_interval, stop_event),
            daemon=True,
        ).start()

    threading.Thread(target=_prune_loop, args=(store, stop_event), daemon=True).start()

    print(
        f"[sysstats-hub] listening on http://{args.bind}:{args.port} "
        f"db={args.db} auth={'enabled' if token else 'disabled'}",
        flush=True,
    )
    try:
        server.serve_forever()
    finally:
        stop_event.set()
        server.server_close()
        print("[sysstats-hub] stopped cleanly", flush=True)


if __name__ == "__main__":
    main()
