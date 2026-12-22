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
    gov = read_text("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    platform_profile = read_text("/sys/firmware/acpi/platform_profile")
    c3_us = read_int("/sys/devices/system/cpu/cpu0/cpuidle/state3/time")
    return {
        "cpu_max_mhz": round(max_khz / 1000) if max_khz is not None else None,
        "boost": boost,
        "epp": epp,
        "gov": gov,
        "platform_profile": platform_profile,
        "c3_us": c3_us,
    }


def read_load1() -> float | None:
    txt = read_text("/proc/loadavg")
    if not txt:
        return None
    try:
        return round(float(txt.split()[0]), 2)
    except (ValueError, IndexError):
        return None


def read_mem_avail_pct() -> int | None:
    txt = read_text("/proc/meminfo")
    if not txt:
        return None
    total = avail = None
    for line in txt.splitlines():
        if line.startswith("MemTotal:"):
            parts = line.split()
            if len(parts) >= 2:
                total = int(parts[1])
        elif line.startswith("MemAvailable:"):
            parts = line.split()
            if len(parts) >= 2:
                avail = int(parts[1])
        if total is not None and avail is not None:
            break
    if total and avail is not None:
        return round(100 * avail / total)
    return None


def read_swap_io() -> tuple[int | None, int | None]:
    txt = read_text("/proc/vmstat")
    if not txt:
        return (None, None)
    pswpin = pswpout = None
    for line in txt.splitlines():
        if line.startswith("pswpin "):
            pswpin = int(line.split()[1])
        elif line.startswith("pswpout "):
            pswpout = int(line.split()[1])
        if pswpin is not None and pswpout is not None:
            break
    return (pswpin, pswpout)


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


GENERIC_COMMS = {
    "python",
    "python3",
    "node",
    "bun",
    "deno",
    "bash",
    "sh",
    "fish",
    "zsh",
    "ruby",
    "perl",
    "java",
    "electron",
}


def is_generic_app(label: str) -> bool:
    low = label.lower()
    return low in GENERIC_COMMS or low.startswith("python3.")


def strip_nix_hash(name: str) -> str:
    # Strip leading 32-char nix store hash prefix when present
    if len(name) > 34 and name[32] == "-" and all(c in "0123456789abcdfghijklmnpqrsvwxyz" for c in name[:32]):
        return name[33:]
    return name


def safe_cmd_hint(pid: str) -> str | None:
    """Return a short, secret-safe summary of argv for generic interpreters/wrappers."""
    try:
        raw = Path("/proc", pid, "cmdline").read_bytes()[:512]
    except OSError:
        return None
    parts = [p.decode(errors="replace") for p in raw.split(b"\0") if p]
    if not parts:
        return None
    # Electron/Chromium sometimes overwrites cmdline with spaces inside argv[0].
    if len(parts) == 1 and " " in parts[0]:
        parts = parts[0].split()
    args = parts[1:]
    if not args:
        return os.path.basename(parts[0])[:40]
    i = 0
    while i < len(args):
        tok = args[i]
        if tok == "-m" and i + 1 < len(args):
            return f"-m {args[i + 1]}"[:40]
        if tok == "-c":
            return "-c <inline>"
        if tok.startswith("--type="):
            return tok[7:][:40]
        if tok == "--" and i + 1 < len(args):
            return strip_nix_hash(os.path.basename(args[i + 1]))[:40]
        if not tok.startswith("-") and tok != "-":
            base = strip_nix_hash(os.path.basename(tok))
            return base[:40] if base else None
        if tok == "-":
            return "<stdin>"
        i += 1
    return None


def classify_proc(comm: str, cmdline: str) -> str:
    low = cmdline.lower()
    if "t3code" in low or "t3-resource-monitor" in low:
        return "t3code"
    if "rex-rune" in low:
        return "rex-rune"
    if "bitwarden" in low:
        return "bitwarden"
    if "antigravity" in low or "agy_acp_server" in low:
        return "antigravity"
    if "zen-twilight" in low or "zen-bin" in low:
        return "zen-twilight"
    if "vesktop" in low:
        return "vesktop"
    if "sunbird" in low:
        return "sunbird"
    if "discord" in low:
        return "discord"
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
    if "tailscaled" in low:
        return "tailscaled"
    if "udiskie" in low:
        return "udiskie"
    if "tlp-pd" in low:
        return "tlp-pd"
    if "dasi-launcher" in low:
        return "dasi-launcher"
    if "folio-launcher" in low:
        return "folio-launcher"
    if comm.startswith("."):
        for suffix in ("-wrapped", "-wrappe", "-wrapp", "-wrap", "-wra"):
            if comm.endswith(suffix):
                return comm[1 : -len(suffix)]
    return comm


def read_procs() -> dict[str, list]:
    """Map pid -> [total_cpu_jiffies, app_label, start_ticks]. Reads only /proc/<pid>/stat + cmdline."""
    out: dict[str, list] = {}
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
            start_ticks = int(fields[19])
            raw_cmd = Path(entry.path, "cmdline").read_bytes()[:512]
            cmd = raw_cmd.replace(b"\0", b" ").decode(errors="replace")
            label = classify_proc(comm, cmd)
            out[entry.name] = [jiffies, label, start_ticks]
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
        edp = outs.get(os.environ.get("POWERLOG_INTERNAL_OUTPUT", "eDP-1")) or next(iter(outs.values()), None)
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
    # Always reset prev/dt_s across large gaps so wake-from-AC-sleep never leaves a bogus dt_s.
    if prev and dt_s is not None and dt_s > 180:
        if bat["wh"] is not None and prev.get("wh") is not None:
            d_wh = round(prev["wh"] - bat["wh"], 4)
            if 0 <= d_wh <= 60 and prev_status == "Discharging":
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
        prev = None  # Don't compute CPU/IRQ deltas across sleep or long gaps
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
    load1 = read_load1()
    mem_avail_pct = read_mem_avail_pct()
    pswpin, pswpout = read_swap_io()

    # Compute interval deltas when we have a valid recent battery sample.
    avg_w = None
    c3_pct = None
    disk_wr_kb = None
    net_rx_kb = None
    net_tx_kb = None
    swap_in_pg = None
    swap_out_pg = None
    top_procs: list[dict] = []
    top_irqs: list[dict] = []

    if prev and dt_s and 5 <= dt_s <= 180 and prev.get("status") == "Discharging":
        if bat["wh"] is not None and prev.get("wh") is not None:
            d_wh = prev["wh"] - bat["wh"]
            if 0 <= d_wh <= 10:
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

        if pswpin is not None and prev.get("pswpin") is not None and pswpin >= prev["pswpin"]:
            swap_in_pg = pswpin - prev["pswpin"]
        if pswpout is not None and prev.get("pswpout") is not None and pswpout >= prev["pswpout"]:
            swap_out_pg = pswpout - prev["pswpout"]

        prev_procs = prev.get("procs") or {}
        by_app: dict[str, float] = collections.defaultdict(float)
        hottest_pid: dict[str, tuple[int, str]] = {}
        for pid, cur in procs.items():
            jif, label = cur[0], cur[1]
            cur_start = cur[2] if len(cur) >= 3 else None
            old = prev_procs.get(pid)
            if old is None:
                continue
            old_start = old[2] if len(old) >= 3 else None
            if old_start is not None and cur_start is not None and old_start != cur_start:
                continue
            if jif >= old[0]:
                dj = jif - old[0]
                if dj > 0:
                    by_app[label] += 100.0 * (dj / CLK_TCK) / dt_s
                    hot = hottest_pid.get(label)
                    if hot is None or dj > hot[0]:
                        hottest_pid[label] = (dj, pid)

        for app, pct in sorted(by_app.items(), key=lambda kv: kv[1], reverse=True)[:8]:
            if pct < 0.1:
                continue
            entry: dict = {"app": app, "cpu": round(pct, 2)}
            if is_generic_app(app) and app in hottest_pid:
                hint = safe_cmd_hint(hottest_pid[app][1])
                if hint:
                    entry["cmd"] = hint
            top_procs.append(entry)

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
        "gov": cpu["gov"],
        "platform_profile": cpu["platform_profile"],
        "c3_pct": c3_pct,
        "load1": load1,
        "mem_avail_pct": mem_avail_pct,
        "swap_in_pg": swap_in_pg,
        "swap_out_pg": swap_out_pg,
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
            "pswpin": pswpin,
            "pswpout": pswpout,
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
    idx = min(len(s) - 1, max(0, round((p / 100.0) * (len(s) - 1))))
    return s[idx]


def norm_app(name: str | None) -> str:
    if not name:
        return "(none)"
    low = name.lower()
    if "t3code" in low or "t3tools" in low:
        return "t3code"
    if "rex-rune" in low:
        return "rex-rune"
    if "tailscaled" in low:
        return "tailscaled"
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
    if "telegram" in low:
        return "telegram"
    if "discord" in low:
        return "discord"
    if "quickshell" in low:
        return "quickshell"
    if name.startswith("."):
        for suffix in ("-wrapped", "-wrappe", "-wrapp", "-wrap", "-wra"):
            if name.endswith(suffix):
                return name[1 : -len(suffix)]
    return name


def sample_watts(r: dict) -> float | None:
    v = r.get("avg_w")
    if v is None:
        v = r.get("w")
    return float(v) if v is not None else None


def is_valid_interval(r: dict) -> bool:
    dt_s = r.get("dt_s")
    return isinstance(dt_s, (int, float)) and 5 <= dt_s <= 180 and sample_watts(r) is not None


def cmd_report(args: argparse.Namespace) -> None:
    records = load_records(args.days)
    raw_samples = [r for r in records if r.get("event") == "sample"]
    sleeps = [r for r in records if r.get("event") == "sleep"]

    if not raw_samples and not sleeps:
        print(f"No battery telemetry recorded in the last {args.days} day(s) ({LOG_DIR}).")
        print("Unplug AC and use the laptop normally; powerlog.timer samples once per minute.")
        return

    # Filter out bogus intervals (e.g. wake-from-AC-sleep gaps > 180s in older logs).
    valid_samples = [r for r in raw_samples if is_valid_interval(r)]
    skipped_gaps = len(raw_samples) - len(valid_samples)
    samples = valid_samples if valid_samples else raw_samples

    total_s = sum(float(r["dt_s"]) if is_valid_interval(r) else 60.0 for r in samples)
    total_wh = sum(
        (sample_watts(r) or 0.0) * (float(r["dt_s"]) if is_valid_interval(r) else 60.0) / 3600.0
        for r in samples
    )
    watts = [w for r in samples if (w := sample_watts(r)) is not None]
    full_whs = [r["full_wh"] for r in samples if r.get("full_wh")]
    full_wh = full_whs[-1] if full_whs else 45.5
    brights = [r["bright_pct"] for r in samples if r.get("bright_pct") is not None]
    c3s = [r["c3_pct"] for r in samples if r.get("c3_pct") is not None]
    disk_wrs = [
        r["disk_wr_kb"] * 60.0 / float(r["dt_s"])
        for r in samples
        if r.get("disk_wr_kb") is not None and is_valid_interval(r)
    ]
    bt_samples = [r["bt_on"] for r in samples if r.get("bt_on") is not None]

    # Daily breakdown
    by_day: dict[str, list[dict]] = collections.defaultdict(list)
    for r in samples:
        by_day[r["ts"][:10]].append(r)
    daily_summary = []
    for day in sorted(by_day):
        rows = by_day[day]
        ds = sum(float(r["dt_s"]) if is_valid_interval(r) else 60.0 for r in rows)
        dwh = sum(
            (sample_watts(r) or 0.0) * (float(r["dt_s"]) if is_valid_interval(r) else 60.0) / 3600.0
            for r in rows
        )
        dws = [w for r in rows if (w := sample_watts(r)) is not None]
        if not dws:
            continue
        daily_summary.append(
            {
                "day": day,
                "hours": round(ds / 3600.0, 2),
                "wh": round(dwh, 1),
                "avg_w": round(dwh / (ds / 3600.0), 2) if ds > 0 else 0.0,
                "median_w": round(statistics.median(dws), 2),
                "p90_w": round(percentile(dws, 90), 2),
                "boost_n": sum(1 for r in rows if r.get("boost") == 1),
                "hz120_n": sum(1 for r in rows if (r.get("refresh_hz") or 0) > 65),
                "plat_bad_n": sum(
                    1 for r in rows if r.get("platform_profile") and r["platform_profile"] != "low-power"
                ),
            }
        )

    # Power grouped by focused app
    by_focused: dict[str, list[dict]] = collections.defaultdict(list)
    for r in samples:
        by_focused[norm_app(r.get("focused"))].append(r)

    focused_summary = []
    for app, rows in by_focused.items():
        ws = [w for r in rows if (w := sample_watts(r)) is not None]
        mins = sum(float(r["dt_s"]) if is_valid_interval(r) else 60.0 for r in rows) / 60.0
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

    # Cumulative CPU by app (all vs while NOT focused) + top cmd hints
    cpu_total: dict[str, float] = collections.defaultdict(float)
    cpu_bg: dict[str, float] = collections.defaultdict(float)
    cpu_seen: dict[str, int] = collections.defaultdict(int)
    cmd_weights: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    for r in samples:
        foc = norm_app(r.get("focused"))
        dt_s = float(r["dt_s"]) if is_valid_interval(r) else 60.0
        for p in r.get("procs") or []:
            app = norm_app(p.get("app"))
            c = float(p.get("cpu", 0.0))
            cpu_total[app] += c * dt_s
            cpu_seen[app] += 1
            if app != foc:
                cpu_bg[app] += c * dt_s
            if p.get("cmd"):
                cmd_weights[app][p["cmd"]] += c * dt_s

    denom = max(total_s, 1.0)
    proc_summary = [
        {
            "app": app,
            "core_h": round(tot / 360000.0, 2),
            "avg_cpu_pct": round(tot / denom, 2),
            "bg_cpu_pct": round(cpu_bg[app] / denom, 2),
            "samples": cpu_seen[app],
            "cmds": [c for c, _ in cmd_weights[app].most_common(2)],
        }
        for app, tot in sorted(cpu_total.items(), key=lambda kv: kv[1], reverse=True)[:12]
    ]

    # Top spikes (>= 10W)
    spikes = []
    for r in samples:
        w = sample_watts(r)
        if w is not None and w >= 10.0:
            tp = []
            for p in (r.get("procs") or [])[:4]:
                lbl = f"{p['app']}[{p['cmd']}]" if p.get("cmd") else p["app"]
                tp.append(f"{lbl}({p['cpu']}%)")
            spikes.append(
                {
                    "ts": r["ts"],
                    "w": round(w, 2),
                    "focused": norm_app(r.get("focused")),
                    "bright_pct": r.get("bright_pct"),
                    "refresh_hz": r.get("refresh_hz"),
                    "boost": r.get("boost"),
                    "epp": r.get("epp"),
                    "platform_profile": r.get("platform_profile"),
                    "c3_pct": r.get("c3_pct"),
                    "swap_in_pg": r.get("swap_in_pg"),
                    "gpu_sclk_mhz": r.get("gpu_sclk_mhz"),
                    "top_procs": tp,
                }
            )
    spikes.sort(key=lambda x: x["w"], reverse=True)
    spikes = spikes[:8]

    # Top IRQs
    irq_sum: dict[str, float] = collections.defaultdict(float)
    for r in samples:
        for iq in r.get("irqs") or []:
            irq_sum[iq["name"]] += iq["rate"]
    irq_summary = [
        {"name": n, "avg_rate": round(irq_sum[n] / max(1, len(samples)), 1)}
        for n in sorted(irq_sum, key=lambda k: irq_sum[k], reverse=True)[:8]
    ]

    # Anomalies with watt impact
    anomaly_checks = {
        "boost_on": lambda r: r.get("boost") == 1,
        "epp_not_power": lambda r: bool(r.get("epp") and r.get("epp") != "power"),
        "cpu_max_gt_2000": lambda r: (r.get("cpu_max_mhz") or 0) > 2050,
        "platform_not_low_power": lambda r: bool(
            r.get("platform_profile") and r["platform_profile"] != "low-power"
        ),
        "refresh_gt_60": lambda r: (r.get("refresh_hz") or 0) > 65,
        "low_c3_lt_60": lambda r: r.get("c3_pct") is not None and r["c3_pct"] < 60,
        "swap_thrash": lambda r: (r.get("swap_in_pg") or 0) >= 1000,
    }
    anomalies: dict[str, int] = {}
    anomaly_impact: dict[str, dict] = {}
    for key, fn in anomaly_checks.items():
        matched = [w for r in samples if fn(r) and (w := sample_watts(r)) is not None]
        if matched:
            anomalies[key] = len(matched)
            anomaly_impact[key] = {
                "count": len(matched),
                "avg_w": round(statistics.mean(matched), 2),
            }

    sleep_summary = None
    if sleeps:
        tot_sleep_h = sum(s["sleep_s"] for s in sleeps) / 3600.0
        tot_sleep_wh = sum(s["sleep_wh"] for s in sleeps)
        worst = [
            {
                "ts": s["ts"],
                "hours": round(s["sleep_s"] / 3600.0, 2),
                "wh": round(s["sleep_wh"], 2),
                "w": round(s["sleep_w"], 3),
                "pct_from": s.get("pct_from"),
                "pct_to": s.get("pct_to"),
            }
            for s in sorted(sleeps, key=lambda x: x.get("sleep_w", 0), reverse=True)[:3]
            if s.get("sleep_w", 0) >= 0.3
        ]
        sleep_summary = {
            "spans": len(sleeps),
            "total_hours": round(tot_sleep_h, 2),
            "total_wh": round(tot_sleep_wh, 2),
            "avg_w": round(tot_sleep_wh / tot_sleep_h, 3) if tot_sleep_h > 0 else 0.0,
            "max_w": round(max(s["sleep_w"] for s in sleeps), 3),
            "worst": worst,
        }

    avg_w_all = round(total_wh / (total_s / 3600.0), 2) if total_s > 0 else None
    report = {
        "days": args.days,
        "samples": len(samples),
        "skipped_gap_samples": skipped_gaps,
        "battery_hours": round(total_s / 3600.0, 2),
        "total_wh": round(total_wh, 1),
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
        "daily": daily_summary,
        "by_focused": focused_summary,
        "top_procs": proc_summary,
        "spikes": spikes,
        "top_irqs": irq_summary,
        "anomalies": anomalies,
        "anomaly_impact": anomaly_impact,
    }

    if args.json:
        print(json.dumps(report, indent=2))
        return

    print(
        f"# Powerlog Report (last {args.days}d, {len(samples)} valid samples = {report['battery_hours']}h, {report['total_wh']} Wh)"
    )
    print()
    print("## Overview")
    print(
        f"- Draw: **{report['avg_w']} W avg** | median {report['median_w']} W | p90 {report['p90_w']} W | min {report['min_w']} W"
    )
    print(f"- Est. full-charge runtime ({full_wh} Wh): **~{report['est_runtime_h']}h**")
    print(
        f"- Avg brightness: {report['avg_bright_pct']}% | Avg C3 deep idle: {report['avg_c3_pct']}% | NVMe writes: {report['median_disk_wr_kb_min']} KB/min median ({report['avg_disk_wr_kb_min']} avg) | BT on: {report['bt_on_pct']}% of time"
    )
    if skipped_gaps:
        print(f"- Excluded {skipped_gaps} non-interval samples (priming or wake-from-AC gaps)")
    if sleep_summary:
        print(
            f"- Sleep drain ({sleep_summary['spans']} spans, {sleep_summary['total_hours']}h, {sleep_summary['total_wh']} Wh): **{sleep_summary['avg_w']} W avg** (max {sleep_summary['max_w']} W)"
        )
        for ws in sleep_summary["worst"]:
            print(
                f"  - `{ws['ts']}` {ws['w']} W ({ws['wh']} Wh over {ws['hours']}h, {ws['pct_from']}%->{ws['pct_to']}%)"
            )
    if anomaly_impact:
        parts = [f"{k}={v['count']} ({v['avg_w']} W)" for k, v in anomaly_impact.items()]
        print(f"- **Config anomalies on battery**: {', '.join(parts)}")
    print()

    if daily_summary:
        print("## Daily Summary")
        print("| Day | Hours | Wh | Avg W | Med W | p90 W | Boost | 120Hz | Plat!=SAV |")
        print("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
        for row in daily_summary:
            print(
                f"| {row['day']} | {row['hours']} | {row['wh']} | {row['avg_w']} | {row['median_w']} | {row['p90_w']} | {row['boost_n']} | {row['hz120_n']} | {row['plat_bad_n']} |"
            )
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
        print("## Top CPU Consumers on Battery")
        print("| App | Core-h | Avg CPU% | Bg CPU% | Samples | Cmd Hints |")
        print("|---|---:|---:|---:|---:|---|")
        for row in proc_summary:
            hints = ", ".join(row["cmds"]) if row["cmds"] else ""
            print(
                f"| {row['app']} | {row['core_h']} | {row['avg_cpu_pct']} | {row['bg_cpu_pct']} | {row['samples']} | {hints} |"
            )
        print()

    if spikes:
        print("## Top Power Spikes (>= 10 W)")
        for s in spikes:
            flags = []
            if s.get("boost") == 1:
                flags.append("boost")
            if s.get("epp") and s["epp"] != "power":
                flags.append(f"epp={s['epp']}")
            if s.get("platform_profile") and s["platform_profile"] != "low-power":
                flags.append(f"plat={s['platform_profile']}")
            if (s.get("refresh_hz") or 0) > 65:
                flags.append(f"{s['refresh_hz']}Hz")
            if s.get("c3_pct") is not None and s["c3_pct"] < 60:
                flags.append(f"c3={s['c3_pct']}%")
            if (s.get("swap_in_pg") or 0) >= 1000:
                flags.append(f"swpin={s['swap_in_pg']}")
            flag_str = f" [{' '.join(flags)}]" if flags else ""
            procs_str = ", ".join(s["top_procs"])
            print(
                f"- `{s['ts']}` **{s['w']} W**{flag_str} | focused=`{s['focused']}` | bright={s['bright_pct']}% | {procs_str}"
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
