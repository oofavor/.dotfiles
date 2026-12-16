#!/usr/bin/env python3
"""Low-overhead battery & usage telemetry logger + report generator.

Designed to run once per minute via a coalesced systemd user timer (`powerlog.timer`)
with near-zero overhead (<5 ms/min, intermediate state in tmpfs, exits immediately on AC).
Produces daily JSONL logs in ~/.local/share/powerlog/ and an agent-friendly report
highlighting what drains power and what config tweaks to make next.
"""

from __future__ import annotations

import argparse
import collections
import datetime as dt
import glob
import json
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

BAT_DIR = Path("/sys/class/power_supply/BAT0")
LOG_DIR = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share")) / "powerlog"
STATE_FILE = (
    Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / f"powerlog-prev-{os.getuid()}.json"
)
RETENTION_DAYS = 14
CLK_TCK = os.sysconf("SC_CLK_TCK")


def read_text(path: Path | str) -> str | None:
    try:
        return Path(path).read_text().strip()
    except OSError:
        return None


def read_int(path: Path | str) -> int | None:
    val = read_text(path)
    if val is None:
        return None
    try:
        return int(val)
    except ValueError:
        return None


def read_battery() -> dict:
    status = read_text(BAT_DIR / "status") or "Unknown"
    power_uw = read_int(BAT_DIR / "power_now")
    energy_uwh = read_int(BAT_DIR / "energy_now")
    full_uwh = read_int(BAT_DIR / "energy_full")
    pct = read_int(BAT_DIR / "capacity")
    return {
        "status": status,
        "w": round(power_uw / 1e6, 2) if power_uw is not None else None,
        "wh": round(energy_uwh / 1e6, 4) if energy_uwh is not None else None,
        "full_wh": round(full_uwh / 1e6, 2) if full_uwh is not None else None,
        "pct": pct,
    }


def read_brightness_pct() -> int | None:
    for p in sorted(glob.glob("/sys/class/backlight/*")):
        cur = read_int(f"{p}/brightness")
        peak = read_int(f"{p}/max_brightness")
        if cur is not None and peak:
            return round(100 * cur / peak)
    return None


def read_active_dpm_mhz(path: str) -> int | None:
    txt = read_text(path)
    if not txt:
        return None
    for line in txt.splitlines():
        if "*" in line:
            for tok in line.split():
                if tok.lower().endswith("mhz"):
                    try:
                        return int(tok[:-3])
                    except ValueError:
                        pass
    return None


def read_gpu() -> dict:
    for card in sorted(glob.glob("/sys/class/drm/card*/device/gpu_busy_percent")):
        dev = Path(card).parent
        return {
            "gpu_busy_pct": read_int(dev / "gpu_busy_percent"),
            "gpu_sclk_mhz": read_active_dpm_mhz(str(dev / "pp_dpm_sclk")),
            "gpu_mclk_mhz": read_active_dpm_mhz(str(dev / "pp_dpm_mclk")),
        }
    return {"gpu_busy_pct": None, "gpu_sclk_mhz": None, "gpu_mclk_mhz": None}


def read_cpu_state() -> dict:
    max_khz = read_int("/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq")
    boost = read_int("/sys/devices/system/cpu/cpufreq/boost")
    epp = read_text("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference")
    c3_us = read_int("/sys/devices/system/cpu/cpu0/cpuidle/state3/time")
    return {
        "cpu_max_mhz": round(max_khz / 1000) if max_khz is not None else None,
        "boost": boost,
        "epp": epp,
        "c3_us": c3_us,
    }


def read_bt_powered() -> bool | None:
    for p in sorted(glob.glob("/sys/class/rfkill/rfkill*")):
        if read_text(f"{p}/type") == "bluetooth":
            soft = read_int(f"{p}/soft")
            hard = read_int(f"{p}/hard")
            if soft is not None and hard is not None:
                return soft == 0 and hard == 0
    return None


def read_nvme_write_sectors() -> int | None:
    txt = read_text("/proc/diskstats")
    if not txt:
        return None
    total = 0
    found = False
    for line in txt.splitlines():
        parts = line.split()
        if len(parts) >= 10 and parts[2].startswith("nvme") and "p" not in parts[2]:
            total += int(parts[9])  # sectors written (512B each)
            found = True
    return total if found else None


def read_net_bytes() -> tuple[int, int]:
    txt = read_text("/proc/net/dev")
    if not txt:
        return (0, 0)
    rx = tx = 0
    for line in txt.splitlines()[2:]:
        if ":" not in line:
            continue
        iface, rest = line.split(":", 1)
        iface = iface.strip()
        if iface == "lo" or iface.startswith(("docker", "veth", "br-", "tun", "sing")):
            continue
        cols = rest.split()
        if len(cols) >= 9:
            rx += int(cols[0])
            tx += int(cols[8])
    return (rx, tx)


def classify_proc(comm: str, cmdline: str) -> str:
    low = cmdline.lower()
    if "bitwarden" in low:
        return "bitwarden"
    if "antigravity" in low:
        return "antigravity"
    if "zen-twilight" in low or "zen-bin" in low:
        return "zen-twilight"
    if "vesktop" in low:
        return "vesktop"
    if "obsidian" in low:
        return "obsidian"
    if "throne" in low:
        return "Throne"
    if "telegram" in low:
        return "telegram"
    if "claude" in low and ("claude-code" in low or comm == "claude"):
        return "claude-code"
    if "quickshell" in low:
        return "quickshell"
    if comm.startswith(".") and comm.endswith("-wrappe"):
        comm = comm[1:-7]
    return comm


def read_procs() -> dict[str, tuple[int, str]]:
    """Map pid -> (total_cpu_jiffies, app_label). Reads only /proc/<pid>/stat + cmdline."""
    out: dict[str, tuple[int, str]] = {}
    for entry in os.scandir("/proc"):
        if not entry.name.isdigit():
            continue
        try:
            stat = Path(entry.path, "stat").read_text()
            lpar = stat.index("(")
            rpar = stat.rindex(")")
            comm = stat[lpar + 1 : rpar]
            fields = stat[rpar + 2 :].split()
            jiffies = int(fields[11]) + int(fields[12])
            if jiffies == 0:
                continue
            raw_cmd = Path(entry.path, "cmdline").read_bytes()
            cmd = raw_cmd.replace(b"\0", b" ").decode(errors="replace")[:200]
            label = classify_proc(comm, cmd)
            out[entry.name] = (jiffies, label)
        except (OSError, ValueError, IndexError):
            continue
    return out


def read_irqs() -> dict[str, int]:
    """Map short IRQ label -> total count across all CPUs."""
    txt = read_text("/proc/interrupts")
    if not txt:
        return {}
    out: dict[str, int] = {}
    for line in txt.splitlines()[1:]:
        parts = line.split()
        if len(parts) < 3:
            continue
        key = parts[0].rstrip(":")
        total = 0
        i = 1
        while i < len(parts) and parts[i].isdigit():
            total += int(parts[i])
            i += 1
        if total == 0:
            continue
        desc = " ".join(parts[i:])
        if key.isdigit():
            # Use the device name at the end of the description
            label = desc.split()[-1] if desc else key
        else:
            label = key
        out[label] = out.get(label, 0) + total
    return out


def run_niri_json(subcmd: str) -> object | None:
    try:
        res = subprocess.run(
            ["niri", "msg", "--json", subcmd],
            capture_output=True,
            text=True,
            timeout=1.5,
            check=False,
        )
        if res.returncode == 0 and res.stdout.strip():
            return json.loads(res.stdout)
    except (OSError, subprocess.SubprocessError, json.JSONDecodeError):
        pass
    return None


def read_niri() -> dict:
    focused_app = None
    open_apps: list[str] = []
    refresh_hz = None

    fw = run_niri_json("focused-window")
    if isinstance(fw, dict):
        focused_app = fw.get("app_id")

    wins = run_niri_json("windows")
    if isinstance(wins, list):
        open_apps = sorted({w.get("app_id") for w in wins if isinstance(w, dict) and w.get("app_id")})

    outs = run_niri_json("outputs")
    if isinstance(outs, dict):
        edp = outs.get("eDP-1") or next(iter(outs.values()), None)
        if isinstance(edp, dict):
            cur_idx = edp.get("current_mode")
            modes = edp.get("modes") or []
            if isinstance(cur_idx, int) and 0 <= cur_idx < len(modes):
                rr = modes[cur_idx].get("refresh_rate")
                if isinstance(rr, (int, float)):
                    refresh_hz = round(rr / 1000)

    return {
        "focused": focused_app,
        "open_apps": open_apps,
        "refresh_hz": refresh_hz,
    }


def append_record(rec: dict) -> None:
    LOG_DIR.mkdir(parents=True, exist_ok=True)
    day = dt.datetime.now().strftime("%Y-%m-%d")
    log_path = LOG_DIR / f"{day}.jsonl"
    is_new_file = not log_path.exists()
    with log_path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(rec, separators=(",", ":")) + "\n")
    if is_new_file:
        prune_old_logs()


def prune_old_logs() -> None:
    cutoff = dt.date.today() - dt.timedelta(days=RETENTION_DAYS)
    for p in LOG_DIR.glob("*.jsonl"):
        try:
            d = dt.date.fromisoformat(p.stem)
            if d < cutoff:
                p.unlink()
        except (ValueError, OSError):
            pass


def load_prev() -> dict | None:
    try:
        return json.loads(STATE_FILE.read_text())
    except (OSError, json.JSONDecodeError):
        return None


def save_prev(state: dict) -> None:
    tmp = STATE_FILE.with_suffix(".tmp")
    tmp.write_text(json.dumps(state, separators=(",", ":")))
    tmp.replace(STATE_FILE)


def cmd_sample(_args: argparse.Namespace) -> None:
    now_wall = time.time()
    now_iso = dt.datetime.now().astimezone().isoformat(timespec="seconds")
    bat = read_battery()
    prev = load_prev()

    prev_status = prev.get("status") if prev else None
    dt_s = round(now_wall - prev["epoch"], 1) if prev and "epoch" in prev else None

    # Detect suspend/sleep spans (wall-clock gap > 3 min).
    if prev and dt_s is not None and dt_s > 180 and bat["wh"] is not None and prev.get("wh") is not None:
        d_wh = round(prev["wh"] - bat["wh"], 4)
        if d_wh >= 0 and prev_status == "Discharging":
            sleep_w = round(d_wh / (dt_s / 3600.0), 3)
            append_record(
                {
                    "ts": now_iso,
                    "event": "sleep",
                    "sleep_s": round(dt_s),
                    "sleep_wh": d_wh,
                    "sleep_w": sleep_w,
                    "pct_from": prev.get("pct"),
                    "pct_to": bat["pct"],
                }
            )
            prev = None  # Don't compute CPU/IRQ deltas across sleep
            dt_s = None

    discharging = bat["status"] == "Discharging"

    # On AC: log only transitions, then exit quickly without waking extra tools.
    if not discharging:
        if prev_status == "Discharging":
            append_record({"ts": now_iso, "event": "ac_plugged", "pct": bat["pct"], "wh": bat["wh"]})
        save_prev({"epoch": now_wall, "status": bat["status"], "wh": bat["wh"], "pct": bat["pct"]})
        return

    # Transition onto battery: log marker and prime delta counters.
    if prev_status is not None and prev_status != "Discharging":
        append_record({"ts": now_iso, "event": "ac_unplugged", "pct": bat["pct"], "wh": bat["wh"]})
        prev = None
        dt_s = None

    cpu = read_cpu_state()
    gpu = read_gpu()
    niri = read_niri()
    procs = read_procs()
    irqs = read_irqs()
    disk_wr = read_nvme_write_sectors()
    net_rx, net_tx = read_net_bytes()
    bright = read_brightness_pct()
    bt_on = read_bt_powered()

    # Compute interval deltas when we have a valid recent battery sample.
    avg_w = None
    c3_pct = None
    disk_wr_kb = None
    net_rx_kb = None
    net_tx_kb = None
    top_procs: list[dict] = []
    top_irqs: list[dict] = []

    if prev and dt_s and 5 <= dt_s <= 180 and prev.get("status") == "Discharging":
        if bat["wh"] is not None and prev.get("wh") is not None:
            d_wh = prev["wh"] - bat["wh"]
            if d_wh >= 0:
                avg_w = round(d_wh / (dt_s / 3600.0), 2)

        if cpu["c3_us"] is not None and prev.get("c3_us") is not None:
            d_c3 = cpu["c3_us"] - prev["c3_us"]
            if d_c3 >= 0:
                c3_pct = min(100.0, round(100.0 * d_c3 / (dt_s * 1e6), 1))

        if disk_wr is not None and prev.get("disk_wr") is not None:
            d_sec = disk_wr - prev["disk_wr"]
            if d_sec >= 0:
                disk_wr_kb = round(d_sec * 0.5, 1)

        if prev.get("net_rx") is not None and prev.get("net_tx") is not None:
            d_rx = net_rx - prev["net_rx"]
            d_tx = net_tx - prev["net_tx"]
            if d_rx >= 0 and d_tx >= 0:
                net_rx_kb = round(d_rx / 1024.0, 1)
                net_tx_kb = round(d_tx / 1024.0, 1)

        prev_procs = prev.get("procs") or {}
        by_app: dict[str, float] = collections.defaultdict(float)
        for pid, (jif, label) in procs.items():
            old = prev_procs.get(pid)
            if old is not None and jif >= old[0]:
                dj = jif - old[0]
                if dj > 0:
                    by_app[label] += 100.0 * (dj / CLK_TCK) / dt_s
        top_procs = [
            {"app": app, "cpu": round(pct, 2)}
            for app, pct in sorted(by_app.items(), key=lambda kv: kv[1], reverse=True)[:6]
            if pct >= 0.1
        ]

        prev_irqs = prev.get("irqs") or {}
        irq_rates = []
        for name, cnt in irqs.items():
            old = prev_irqs.get(name)
            if old is not None and cnt >= old:
                rate = (cnt - old) / dt_s
                if rate >= 1.0:
                    irq_rates.append((rate, name))
        irq_rates.sort(reverse=True)
        top_irqs = [{"name": n, "rate": round(r, 1)} for r, n in irq_rates[:5]]

    rec = {
        "ts": now_iso,
        "event": "sample",
        "dt_s": dt_s,
        "pct": bat["pct"],
        "wh": bat["wh"],
        "full_wh": bat["full_wh"],
        "w": bat["w"],
        "avg_w": avg_w,
        "bright_pct": bright,
        "refresh_hz": niri["refresh_hz"],
        "cpu_max_mhz": cpu["cpu_max_mhz"],
        "boost": cpu["boost"],
        "epp": cpu["epp"],
        "c3_pct": c3_pct,
        "gpu_busy_pct": gpu["gpu_busy_pct"],
        "gpu_sclk_mhz": gpu["gpu_sclk_mhz"],
        "gpu_mclk_mhz": gpu["gpu_mclk_mhz"],
        "bt_on": bt_on,
        "disk_wr_kb": disk_wr_kb,
        "net_rx_kb": net_rx_kb,
        "net_tx_kb": net_tx_kb,
        "focused": niri["focused"],
        "open_apps": niri["open_apps"],
        "procs": top_procs,
        "irqs": top_irqs,
    }
    append_record(rec)

    save_prev(
        {
            "epoch": now_wall,
            "status": bat["status"],
            "wh": bat["wh"],
            "pct": bat["pct"],
            "c3_us": cpu["c3_us"],
            "disk_wr": disk_wr,
            "net_rx": net_rx,
            "net_tx": net_tx,
            "procs": procs,
            "irqs": irqs,
        }
    )


def load_records(days: int) -> list[dict]:
    cutoff = dt.date.today() - dt.timedelta(days=max(0, days - 1))
    records: list[dict] = []
    if not LOG_DIR.exists():
        return records
    for p in sorted(LOG_DIR.glob("*.jsonl")):
        try:
            if dt.date.fromisoformat(p.stem) < cutoff:
                continue
        except ValueError:
            continue
        with p.open(encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line:
                    continue
                try:
                    records.append(json.loads(line))
                except json.JSONDecodeError:
                    continue
    return records


def percentile(vals: list[float], p: float) -> float:
    if not vals:
        return 0.0
    s = sorted(vals)
    idx = min(len(s) - 1, max(0, int(round((p / 100.0) * (len(s) - 1)))))
    return s[idx]


def norm_app(name: str | None) -> str:
    if not name:
        return "(none)"
    low = name.lower()
    if "ghostty" in low:
        return "ghostty"
    if "zen" in low:
        return "zen-twilight"
    if "antigravity" in low:
        return "antigravity"
    if "bitwarden" in low:
        return "bitwarden"
    if "throne" in low:
        return "Throne"
    return name


def cmd_report(args: argparse.Namespace) -> None:
    records = load_records(args.days)
    samples = [r for r in records if r.get("event") == "sample"]
    sleeps = [r for r in records if r.get("event") == "sleep"]

    if not samples and not sleeps:
        print(f"No battery telemetry recorded in the last {args.days} day(s) ({LOG_DIR}).")
        print("Unplug AC and use the laptop normally; powerlog.timer samples once per minute.")
        return

    watts = [
        r["avg_w"] if r.get("avg_w") is not None else r["w"]
        for r in samples
        if (r.get("avg_w") is not None or r.get("w") is not None)
    ]
    total_min = sum((r.get("dt_s") or 60) for r in samples) / 60.0
    full_whs = [r["full_wh"] for r in samples if r.get("full_wh")]
    full_wh = full_whs[-1] if full_whs else 45.5
    brights = [r["bright_pct"] for r in samples if r.get("bright_pct") is not None]
    c3s = [r["c3_pct"] for r in samples if r.get("c3_pct") is not None]
    disk_wrs = [
        r["disk_wr_kb"] * 60.0 / (r.get("dt_s") or 60)
        for r in samples
        if r.get("disk_wr_kb") is not None
    ]
    bt_samples = [r["bt_on"] for r in samples if r.get("bt_on") is not None]

    # Power grouped by focused app
    by_focused: dict[str, list[dict]] = collections.defaultdict(list)
    for r in samples:
        by_focused[norm_app(r.get("focused"))].append(r)

    focused_summary = []
    for app, rows in by_focused.items():
        ws = [r["avg_w"] if r.get("avg_w") is not None else r["w"] for r in rows if (r.get("avg_w") or r.get("w"))]
        mins = sum((r.get("dt_s") or 60) for r in rows) / 60.0
        bs = [r["bright_pct"] for r in rows if r.get("bright_pct") is not None]
        gbs = [r["gpu_busy_pct"] for r in rows if r.get("gpu_busy_pct") is not None]
        if ws:
            focused_summary.append(
                {
                    "app": app,
                    "minutes": round(mins, 1),
                    "avg_w": round(statistics.mean(ws), 2),
                    "p90_w": round(percentile(ws, 90), 2),
                    "avg_bright": round(statistics.mean(bs)) if bs else None,
                    "avg_gpu_busy": round(statistics.mean(gbs)) if gbs else None,
                }
            )
    focused_summary.sort(key=lambda x: x["minutes"], reverse=True)

    # Cumulative CPU by app (all vs while NOT focused)
    cpu_total: dict[str, float] = collections.defaultdict(float)
    cpu_bg: dict[str, float] = collections.defaultdict(float)
    cpu_seen: dict[str, int] = collections.defaultdict(int)
    for r in samples:
        foc = norm_app(r.get("focused"))
        dt_min = (r.get("dt_s") or 60) / 60.0
        for p in r.get("procs") or []:
            app = norm_app(p.get("app"))
            c = float(p.get("cpu", 0.0))
            cpu_total[app] += c * dt_min
            cpu_seen[app] += 1
            if app != foc:
                cpu_bg[app] += c * dt_min

    denom = max(total_min, 1.0)
    proc_summary = [
        {
            "app": app,
            "avg_cpu_pct": round(tot / denom, 2),
            "bg_cpu_pct": round(cpu_bg[app] / denom, 2),
            "samples": cpu_seen[app],
        }
        for app, tot in sorted(cpu_total.items(), key=lambda kv: kv[1], reverse=True)[:12]
    ]

    # Top spikes (> 10W)
    spikes = []
    for r in samples:
        w = r["avg_w"] if r.get("avg_w") is not None else r.get("w")
        if w is not None and w >= 10.0:
            spikes.append(
                {
                    "ts": r["ts"],
                    "w": round(w, 2),
                    "focused": norm_app(r.get("focused")),
                    "bright_pct": r.get("bright_pct"),
                    "gpu_sclk_mhz": r.get("gpu_sclk_mhz"),
                    "top_procs": [f"{p['app']}({p['cpu']}%)" for p in (r.get("procs") or [])[:3]],
                }
            )
    spikes.sort(key=lambda x: x["w"], reverse=True)
    spikes = spikes[:8]

    # Top IRQs
    irq_sum: dict[str, float] = collections.defaultdict(float)
    irq_cnt: dict[str, int] = collections.defaultdict(int)
    for r in samples:
        for iq in r.get("irqs") or []:
            irq_sum[iq["name"]] += iq["rate"]
            irq_cnt[iq["name"]] += 1
    irq_summary = [
        {"name": n, "avg_rate": round(irq_sum[n] / max(1, len(samples)), 1)}
        for n in sorted(irq_sum, key=lambda k: irq_sum[k], reverse=True)[:8]
    ]

    # Anomalies
    anomalies = {
        "refresh_gt_60": sum(1 for r in samples if (r.get("refresh_hz") or 0) > 65),
        "boost_on": sum(1 for r in samples if r.get("boost") == 1),
        "cpu_max_gt_2000": sum(1 for r in samples if (r.get("cpu_max_mhz") or 0) > 2050),
        "epp_not_power": sum(1 for r in samples if r.get("epp") and r.get("epp") != "power"),
        "low_c3_lt_60": sum(1 for r in samples if r.get("c3_pct") is not None and r["c3_pct"] < 60),
    }

    sleep_summary = None
    if sleeps:
        tot_sleep_h = sum(s["sleep_s"] for s in sleeps) / 3600.0
        tot_sleep_wh = sum(s["sleep_wh"] for s in sleeps)
        sleep_summary = {
            "spans": len(sleeps),
            "total_hours": round(tot_sleep_h, 2),
            "avg_w": round(tot_sleep_wh / tot_sleep_h, 3) if tot_sleep_h > 0 else 0.0,
            "max_w": round(max(s["sleep_w"] for s in sleeps), 3),
        }

    avg_w_all = round(statistics.mean(watts), 2) if watts else None
    report = {
        "days": args.days,
        "samples": len(samples),
        "battery_hours": round(total_min / 60.0, 2),
        "avg_w": avg_w_all,
        "median_w": round(statistics.median(watts), 2) if watts else None,
        "p90_w": round(percentile(watts, 90), 2) if watts else None,
        "min_w": round(min(watts), 2) if watts else None,
        "est_runtime_h": round(full_wh / avg_w_all, 1) if avg_w_all else None,
        "full_wh": full_wh,
        "avg_bright_pct": round(statistics.mean(brights)) if brights else None,
        "avg_c3_pct": round(statistics.mean(c3s), 1) if c3s else None,
        "avg_disk_wr_kb_min": round(statistics.mean(disk_wrs), 1) if disk_wrs else None,
        "median_disk_wr_kb_min": round(statistics.median(disk_wrs), 1) if disk_wrs else None,
        "bt_on_pct": round(100 * sum(1 for b in bt_samples if b) / len(bt_samples)) if bt_samples else None,
        "sleep": sleep_summary,
        "by_focused": focused_summary,
        "top_procs": proc_summary,
        "spikes": spikes,
        "top_irqs": irq_summary,
        "anomalies": {k: v for k, v in anomalies.items() if v > 0},
    }

    if args.json:
        print(json.dumps(report, indent=2))
        return

    print(f"# Powerlog Report (last {args.days}d, {len(samples)} battery samples = {report['battery_hours']}h)")
    print()
    print("## Overview")
    print(
        f"- Draw: **{report['avg_w']} W avg** | median {report['median_w']} W | p90 {report['p90_w']} W | min {report['min_w']} W"
    )
    print(f"- Est. full-charge runtime ({full_wh} Wh): **~{report['est_runtime_h']}h**")
    print(
        f"- Avg brightness: {report['avg_bright_pct']}% | Avg C3 deep idle: {report['avg_c3_pct']}% | NVMe writes: {report['median_disk_wr_kb_min']} KB/min median ({report['avg_disk_wr_kb_min']} avg) | BT on: {report['bt_on_pct']}% of time"
    )
    if sleep_summary:
        print(
            f"- Sleep drain ({sleep_summary['spans']} spans, {sleep_summary['total_hours']}h): **{sleep_summary['avg_w']} W avg** (max {sleep_summary['max_w']} W)"
        )
    if report["anomalies"]:
        print(f"- **Config anomalies on battery**: {report['anomalies']}")
    print()

    if focused_summary:
        print("## Draw by Focused App")
        print("| App | Time (min) | Avg W | p90 W | Bright% | GPU% |")
        print("|---|---:|---:|---:|---:|---:|")
        for row in focused_summary:
            print(
                f"| {row['app']} | {row['minutes']} | {row['avg_w']} | {row['p90_w']} | {row['avg_bright']} | {row['avg_gpu_busy']} |"
            )
        print()

    if proc_summary:
        print("## Top CPU Consumers on Battery (Total vs Unfocused Background)")
        print("| App | Avg CPU% | Background CPU% | Samples |")
        print("|---|---:|---:|---:|")
        for row in proc_summary:
            print(f"| {row['app']} | {row['avg_cpu_pct']} | {row['bg_cpu_pct']} | {row['samples']} |")
        print()

    if spikes:
        print("## Top Power Spikes (>= 10 W)")
        for s in spikes:
            procs_str = ", ".join(s["top_procs"])
            print(
                f"- `{s['ts']}` **{s['w']} W** | focused=`{s['focused']}` | bright={s['bright_pct']}% | gpu={s['gpu_sclk_mhz']}MHz | {procs_str}"
            )
        print()

    if irq_summary:
        print("## Top Interrupt Sources (avg/s on battery)")
        print(", ".join(f"`{i['name']}`: {i['avg_rate']}/s" for i in irq_summary))


def main() -> None:
    parser = argparse.ArgumentParser(description="Low-overhead battery & usage telemetry")
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser("sample", help="Collect one telemetry sample (called by systemd timer)")

    rep = sub.add_parser("report", help="Summarize recorded battery telemetry")
    rep.add_argument("--days", type=int, default=7, help="Number of recent days to include (default: 7)")
    rep.add_argument("--json", action="store_true", help="Output machine-readable JSON")

    args = parser.parse_args()
    if args.cmd == "sample":
        cmd_sample(args)
    else:
        cmd_report(args)


if __name__ == "__main__":
    main()
