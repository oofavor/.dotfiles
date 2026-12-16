#!/usr/bin/env python3
"""Lightweight telemetry push agent for SysStats.

Runs continuously with minimal overhead, pushing host metrics to the
always-on SysStats hub over Tailscale HTTPS. Adapts polling cadence
automatically on battery power to minimize CPU wakeups.
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collector import TelemetryCollector  # noqa: E402


class _Stopper:
    stop = False


def load_token(token_file: str | None) -> str:
    env_tok = os.environ.get("SYSSTATS_TOKEN", "").strip()
    if env_tok:
        return env_tok
    if token_file:
        p = Path(token_file).expanduser()
        if p.is_file():
            return p.read_text(encoding="utf-8").strip()
    return ""


def push_sample(url: str, token: str, payload: dict) -> None:
    body = json.dumps(payload, separators=(",", ":")).encode("utf-8")
    headers = {
        "Content-Type": "application/json",
        "User-Agent": "sysstats-agent/1.0",
    }
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, data=body, headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=5) as resp:
        resp.read()
        if resp.status >= 300:
            raise RuntimeError(f"HTTP {resp.status}")


def main() -> None:
    parser = argparse.ArgumentParser(description="SysStats telemetry push agent")
    parser.add_argument(
        "--hub",
        default=os.environ.get("SYSSTATS_HUB", "https://aeza.taila93728.ts.net:8787"),
        help="Base URL of SysStats hub",
    )
    parser.add_argument("--host", default=os.environ.get("SYSSTATS_HOST"), help="Override host ID")
    parser.add_argument(
        "--token-file",
        default=os.environ.get("SYSSTATS_TOKEN_FILE", "~/.config/sysstats/token"),
        help="Path to bearer token file",
    )
    parser.add_argument(
        "--interval-ac",
        type=float,
        default=float(os.environ.get("SYSSTATS_INTERVAL_AC", "3")),
        help="Sample interval in seconds on AC power (default: 3)",
    )
    parser.add_argument(
        "--interval-bat",
        type=float,
        default=float(os.environ.get("SYSSTATS_INTERVAL_BAT", "10")),
        help="Sample interval in seconds on battery power (default: 10)",
    )
    args = parser.parse_args()

    ingest_url = args.hub.rstrip("/") + "/api/ingest"
    token = load_token(args.token_file)
    collector = TelemetryCollector(host_id=args.host)

    stopper = _Stopper()

    def _on_signal(_signum: int, _frame: object) -> None:
        stopper.stop = True

    signal.signal(signal.SIGTERM, _on_signal)
    signal.signal(signal.SIGINT, _on_signal)

    print(
        f"[sysstats-agent] started host={collector.host_id} hub={ingest_url} "
        f"interval={args.interval_ac}s(AC)/{args.interval_bat}s(BAT)",
        flush=True,
    )

    # Brief wait so initial baseline deltas are meaningful
    time.sleep(1.0)

    consecutive_failures = 0
    while not stopper.stop:
        t0 = time.monotonic()
        sample = collector.collect()
        bat = sample.get("battery")
        on_battery = bool(bat and not bat.get("ac_online", True))
        base_interval = args.interval_bat if on_battery else args.interval_ac

        try:
            # Reload token lazily if it wasn't present at start
            if not token:
                token = load_token(args.token_file)
            push_sample(ingest_url, token, sample)
            if consecutive_failures > 0:
                print(
                    f"[sysstats-agent] reconnected after {consecutive_failures} failed push(es)",
                    flush=True,
                )
            consecutive_failures = 0
            wait_s = base_interval
        except (urllib.error.URLError, OSError, RuntimeError) as exc:
            consecutive_failures += 1
            if consecutive_failures == 1 or consecutive_failures % 20 == 0:
                print(
                    f"[sysstats-agent] push failed ({consecutive_failures}): {exc}",
                    file=sys.stderr,
                    flush=True,
                )
            wait_s = min(30.0, max(base_interval, 2.0 * min(consecutive_failures, 15)))

        elapsed = time.monotonic() - t0
        sleep_s = max(0.2, wait_s - elapsed)
        # Sleep in short increments so SIGTERM exits promptly
        deadline = time.monotonic() + sleep_s
        while not stopper.stop and time.monotonic() < deadline:
            time.sleep(min(0.5, max(0.05, deadline - time.monotonic())))

    print("[sysstats-agent] stopped cleanly", flush=True)


if __name__ == "__main__":
    main()
