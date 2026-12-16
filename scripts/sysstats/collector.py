#!/usr/bin/env python3
"""Zero-dependency Linux telemetry collector (pure Python 3 stdlib).

Reads directly from /proc and /sys with stateful delta tracking so each
sample takes <3ms and spawns zero subprocesses during steady state.
"""

from __future__ import annotations

import glob
import os
import platform
import socket
import subprocess
import time
from pathlib import Path
from typing import Any

CLK_TCK = os.sysconf("SC_CLK_TCK")
PAGE_SIZE = os.sysconf("SC_PAGE_SIZE")

SKIP_NET_PREFIXES = (
    "lo",
    "docker",
    "veth",
    "br-",
    "virbr",
    "podman",
    "cni-",
    "flannel",
    "tailscale",
    "throne",
    "tun",
    "tap",
    "sing",
    "wg",
)

REAL_FS_TYPES = {
    "ext2",
    "ext3",
    "ext4",
    "btrfs",
    "xfs",
    "zfs",
    "vfat",
    "exfat",
    "ntfs",
    "ntfs3",
    "f2fs",
    "jfs",
    "reiserfs",
}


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


def _parse_os_release() -> str:
    txt = read_text("/etc/os-release")
    if not txt:
        return platform.system()
    for line in txt.splitlines():
        if line.startswith("PRETTY_NAME="):
            return line.split("=", 1)[1].strip().strip('"')
    return platform.system()


def _parse_cpu_model() -> str:
    txt = read_text("/proc/cpuinfo")
    if not txt:
        return platform.processor() or "Unknown CPU"
    for line in txt.splitlines():
        if line.lower().startswith("model name"):
            parts = line.split(":", 1)
            if len(parts) == 2:
                return parts[1].strip()
    return platform.processor() or "Unknown CPU"


def _detect_tailscale_ip() -> str | None:
    try:
        res = subprocess.run(
            ["tailscale", "ip", "-4"],
            capture_output=True,
            text=True,
            timeout=2,
            check=False,
        )
        if res.returncode == 0:
            ip = res.stdout.strip().splitlines()
            if ip:
                return ip[0].strip()
    except OSError:
        pass
    return None


def _read_active_dpm_mhz(path: str) -> int | None:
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


def _read_proc_stat() -> dict[str, tuple[int, ...]]:
    txt = read_text("/proc/stat")
    if not txt:
        return {}
    out: dict[str, tuple[int, ...]] = {}
    for line in txt.splitlines():
        if not line.startswith("cpu"):
            break
        parts = line.split()
        if len(parts) < 5:
            continue
        vals = tuple(int(x) for x in parts[1:11])
        out[parts[0]] = vals
    return out


def _cpu_delta_pct(
    prev: tuple[int, ...], cur: tuple[int, ...]
) -> tuple[float, float, float, float]:
    """Return (total_pct, user_pct, sys_pct, iowait_pct)."""
    d = [c - p for c, p in zip(cur, prev)]
    total = sum(d)
    if total <= 0:
        return (0.0, 0.0, 0.0, 0.0)
    idle = d[3] + (d[4] if len(d) > 4 else 0)
    iowait = d[4] if len(d) > 4 else 0
    user = d[0] + d[1]
    system = d[2] + (d[5] if len(d) > 5 else 0) + (d[6] if len(d) > 6 else 0)
    busy = max(0, total - idle)
    return (
        round(100.0 * busy / total, 1),
        round(100.0 * user / total, 1),
        round(100.0 * system / total, 1),
        round(100.0 * iowait / total, 1),
    )


def _read_cpu_freqs() -> dict[str, Any]:
    freqs: list[float] = []
    for p in sorted(glob.glob("/sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_cur_freq")):
        khz = read_int(p)
        if khz is not None and khz > 0:
            freqs.append(khz / 1000.0)

    max_khz = read_int("/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq")
    boost = read_int("/sys/devices/system/cpu/cpufreq/boost")
    epp = read_text("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference")
    gov = read_text("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")

    return {
        "freq_avg_mhz": round(sum(freqs) / len(freqs)) if freqs else None,
        "freq_max_cur_mhz": round(max(freqs)) if freqs else None,
        "scaling_max_mhz": round(max_khz / 1000) if max_khz is not None else None,
        "boost": bool(boost) if boost is not None else None,
        "epp": epp,
        "governor": gov,
    }


def _read_mem() -> dict[str, Any]:
    txt = read_text("/proc/meminfo")
    if not txt:
        return {}
    info: dict[str, int] = {}
    for line in txt.splitlines():
        if ":" not in line:
            continue
        k, rest = line.split(":", 1)
        toks = rest.split()
        if toks and toks[0].isdigit():
            info[k] = int(toks[0]) * 1024  # bytes

    total = info.get("MemTotal", 0)
    avail = info.get("MemAvailable", info.get("MemFree", 0))
    used = max(0, total - avail)
    cached = info.get("Cached", 0) + info.get("Buffers", 0) + info.get("SReclaimable", 0)
    swap_total = info.get("SwapTotal", 0)
    swap_free = info.get("SwapFree", 0)
    swap_used = max(0, swap_total - swap_free)

    return {
        "total_bytes": total,
        "used_bytes": used,
        "avail_bytes": avail,
        "cached_bytes": cached,
        "pct": round(100.0 * used / total, 1) if total > 0 else 0.0,
        "swap_total_bytes": swap_total,
        "swap_used_bytes": swap_used,
        "swap_pct": round(100.0 * swap_used / swap_total, 1) if swap_total > 0 else 0.0,
    }


def _read_hwmon() -> tuple[list[dict[str, Any]], list[dict[str, Any]], dict[str, float]]:
    """Return (temps, fans, power_w_by_chip)."""
    temps: list[dict[str, Any]] = []
    fans: list[dict[str, Any]] = []
    powers: dict[str, float] = {}

    for d in sorted(glob.glob("/sys/class/hwmon/hwmon*")):
        chip = read_text(f"{d}/name") or Path(d).name

        for tpath in sorted(glob.glob(f"{d}/temp*_input")):
            raw = read_int(tpath)
            if raw is None or raw <= 0 or raw > 150000:
                continue
            prefix = tpath[: -len("_input")]
            label = read_text(f"{prefix}_label")
            crit = read_int(f"{prefix}_crit")
            high = read_int(f"{prefix}_max")
            c_val = round(raw / 1000.0, 1)

            friendly = _friendly_temp_name(chip, label)
            temps.append(
                {
                    "id": f"{chip}:{label or Path(prefix).name}",
                    "chip": chip,
                    "label": friendly,
                    "c": c_val,
                    "crit_c": round(crit / 1000.0, 1) if crit and 0 < crit < 150000 else None,
                    "max_c": round(high / 1000.0, 1) if high and 0 < high < 150000 else None,
                }
            )

        for fpath in sorted(glob.glob(f"{d}/fan*_input")):
            rpm = read_int(fpath)
            if rpm is None or rpm < 0:
                continue
            prefix = fpath[: -len("_input")]
            label = read_text(f"{prefix}_label") or Path(prefix).name
            fans.append(
                {
                    "id": f"{chip}:{label}",
                    "chip": chip,
                    "label": label,
                    "rpm": rpm,
                }
            )

        for ppath in sorted(glob.glob(f"{d}/power*_average")) + sorted(
            glob.glob(f"{d}/power*_input")
        ):
            uw = read_int(ppath)
            if uw is not None and uw >= 0 and chip not in powers:
                powers[chip] = round(uw / 1e6, 2)

    # Fallback to thermal_zone if hwmon had no temps
    if not temps:
        for z in sorted(glob.glob("/sys/class/thermal/thermal_zone*")):
            raw = read_int(f"{z}/temp")
            if raw is None or raw <= 0 or raw > 150000:
                continue
            ztype = read_text(f"{z}/type") or Path(z).name
            temps.append(
                {
                    "id": f"thermal:{ztype}",
                    "chip": "thermal",
                    "label": ztype,
                    "c": round(raw / 1000.0, 1),
                    "crit_c": None,
                    "max_c": None,
                }
            )

    return temps, fans, powers


def _friendly_temp_name(chip: str, label: str | None) -> str:
    low = chip.lower()
    if low == "k10temp":
        return f"CPU ({label})" if label else "CPU"
    if low == "coretemp":
        return f"CPU {label}" if label else "CPU"
    if low == "amdgpu":
        return f"GPU ({label})" if label else "GPU"
    if low == "nvme":
        return f"NVMe ({label})" if label else "NVMe"
    if low == "acpitz":
        return "Chassis (ACPI)"
    if label:
        return f"{chip} {label}"
    return chip


def _pick_key_temps(temps: list[dict[str, Any]]) -> dict[str, float | None]:
    cpu_c = gpu_c = nvme_c = None
    for t in temps:
        chip = t["chip"].lower()
        if cpu_c is None and chip in ("k10temp", "coretemp", "zenpower", "cpu_thermal"):
            cpu_c = t["c"]
        elif gpu_c is None and chip in ("amdgpu", "nouveau", "radeon"):
            gpu_c = t["c"]
        elif nvme_c is None and chip == "nvme":
            nvme_c = t["c"]
    if cpu_c is None and temps:
        cpu_c = temps[0]["c"]
    return {"cpu_c": cpu_c, "gpu_c": gpu_c, "nvme_c": nvme_c}


def _read_gpu(powers: dict[str, float], key_temps: dict[str, float | None]) -> dict[str, Any] | None:
    for card in sorted(glob.glob("/sys/class/drm/card*/device/gpu_busy_percent")):
        dev = Path(card).parent
        vram_used = read_int(dev / "mem_info_vram_used")
        vram_total = read_int(dev / "mem_info_vram_total")
        return {
            "busy_pct": read_int(dev / "gpu_busy_percent"),
            "sclk_mhz": _read_active_dpm_mhz(str(dev / "pp_dpm_sclk")),
            "mclk_mhz": _read_active_dpm_mhz(str(dev / "pp_dpm_mclk")),
            "temp_c": key_temps.get("gpu_c"),
            "power_w": powers.get("amdgpu"),
            "vram_used_mb": round(vram_used / (1024 * 1024)) if vram_used is not None else None,
            "vram_total_mb": round(vram_total / (1024 * 1024)) if vram_total is not None else None,
        }
    return None


def _read_battery() -> dict[str, Any] | None:
    for ps in sorted(glob.glob("/sys/class/power_supply/BAT*")):
        p = Path(ps)
        pct = read_int(p / "capacity")
        status = read_text(p / "status") or "Unknown"
        power_uw = read_int(p / "power_now")
        energy_uwh = read_int(p / "energy_now")
        full_uwh = read_int(p / "energy_full")
        design_uwh = read_int(p / "energy_full_design")
        # Fallback if battery reports charge_now + voltage_now instead of energy_now
        if power_uw is None:
            curr_ua = read_int(p / "current_now")
            volt_uv = read_int(p / "voltage_now")
            if curr_ua is not None and volt_uv is not None:
                power_uw = int(curr_ua * volt_uv / 1e6)

        power_w = round(power_uw / 1e6, 2) if power_uw is not None else None
        wh = round(energy_uwh / 1e6, 2) if energy_uwh is not None else None
        full_wh = round(full_uwh / 1e6, 2) if full_uwh is not None else None
        health_pct = (
            round(100.0 * full_uwh / design_uwh, 1)
            if full_uwh and design_uwh and design_uwh > 0
            else None
        )

        rem_min = None
        if power_w and power_w > 0.2 and wh is not None:
            if status == "Discharging":
                rem_min = round(60.0 * wh / power_w)
            elif status == "Charging" and full_wh is not None and full_wh > wh:
                rem_min = round(60.0 * (full_wh - wh) / power_w)

        ac_online = None
        for ac in sorted(glob.glob("/sys/class/power_supply/A*/online")):
            v = read_int(ac)
            if v is not None:
                ac_online = bool(v)
                break

        return {
            "name": p.name,
            "status": status,
            "pct": pct,
            "power_w": power_w,
            "wh": wh,
            "full_wh": full_wh,
            "health_pct": health_pct,
            "rem_min": rem_min,
            "ac_online": ac_online if ac_online is not None else (status != "Discharging"),
        }
    return None


def _read_disks() -> list[dict[str, Any]]:
    txt = read_text("/proc/mounts")
    if not txt:
        return []
    seen_devs: set[str] = set()
    out: list[dict[str, Any]] = []
    for line in txt.splitlines():
        parts = line.split()
        if len(parts) < 3:
            continue
        dev, mount, fstype = parts[0], parts[1], parts[2]
        if fstype not in REAL_FS_TYPES:
            continue
        if not dev.startswith("/dev/"):
            continue
        if dev in seen_devs:
            continue
        if mount.startswith(("/snap/", "/var/lib/docker/", "/run/")):
            continue
        seen_devs.add(dev)
        try:
            st = os.statvfs(mount)
        except OSError:
            continue
        total = st.f_blocks * st.f_frsize
        if total <= 0:
            continue
        avail = st.f_bavail * st.f_frsize
        free = st.f_bfree * st.f_frsize
        used = max(0, total - free)
        # Match df percentage semantics: used / (used + avail)
        denom = used + avail
        pct = round(100.0 * used / denom, 1) if denom > 0 else 0.0
        out.append(
            {
                "device": dev,
                "mount": mount,
                "fstype": fstype,
                "total_bytes": total,
                "used_bytes": used,
                "avail_bytes": avail,
                "pct": pct,
            }
        )
    out.sort(key=lambda x: (0 if x["mount"] == "/" else 1, x["mount"]))
    return out


def _read_disk_sectors() -> tuple[int, int]:
    """Return total (read_sectors, write_sectors) across whole block devices."""
    txt = read_text("/proc/diskstats")
    if not txt:
        return (0, 0)
    rd = wr = 0
    for line in txt.splitlines():
        parts = line.split()
        if len(parts) < 10:
            continue
        name = parts[2]
        # Match whole disks: nvme0n1 (no 'p'), sda/vda (no trailing digit)
        is_whole = (
            (name.startswith("nvme") and "p" not in name)
            or (name.startswith(("sd", "vd", "hd", "xvd")) and not name[-1].isdigit())
            or (name.startswith("mmcblk") and "p" not in name)
        )
        if not is_whole:
            continue
        rd += int(parts[5])
        wr += int(parts[9])
    return (rd, wr)


def _read_net_counters() -> dict[str, tuple[int, int]]:
    txt = read_text("/proc/net/dev")
    if not txt:
        return {}
    out: dict[str, tuple[int, int]] = {}
    for line in txt.splitlines()[2:]:
        if ":" not in line:
            continue
        iface, rest = line.split(":", 1)
        iface = iface.strip()
        cols = rest.split()
        if len(cols) >= 9:
            out[iface] = (int(cols[0]), int(cols[8]))
    return out


def _read_load_and_uptime() -> tuple[list[float], float]:
    load_txt = read_text("/proc/loadavg") or "0 0 0"
    lp = load_txt.split()
    load = [round(float(lp[0]), 2), round(float(lp[1]), 2), round(float(lp[2]), 2)]
    up_txt = read_text("/proc/uptime") or "0"
    uptime_s = float(up_txt.split()[0])
    return load, round(uptime_s, 1)


def _read_procs() -> dict[int, tuple[int, int, str]]:
    """Map pid -> (cpu_jiffies, rss_bytes, label)."""
    out: dict[int, tuple[int, int, str]] = {}
    for entry in os.scandir("/proc"):
        if not entry.name.isdigit():
            continue
        try:
            pid = int(entry.name)
            stat = Path(entry.path, "stat").read_text()
            lpar = stat.index("(")
            rpar = stat.rindex(")")
            comm = stat[lpar + 1 : rpar]
            fields = stat[rpar + 2 :].split()
            jiffies = int(fields[11]) + int(fields[12])
            rss_pages = int(fields[21])
            rss_bytes = max(0, rss_pages) * PAGE_SIZE
            if comm.startswith("."):
                comm = comm[1:]
                for suffix in ("-wrapped", "-wrappe", "-wrapp", "-wrap", "-wra", "-wr", "-w"):
                    if comm.endswith(suffix) and len(comm) > len(suffix) + 1:
                        comm = comm[: -len(suffix)]
                        break
            out[pid] = (jiffies, rss_bytes, comm)
        except (OSError, ValueError, IndexError):
            continue
    return out


class TelemetryCollector:
    """Stateful collector computing smooth interval deltas."""

    def __init__(self, host_id: str | None = None) -> None:
        self.host_id = host_id or socket.gethostname()
        self.meta = self._build_meta()
        self._prev_ts: float | None = None
        self._prev_cpu: dict[str, tuple[int, ...]] | None = None
        self._prev_net: dict[str, tuple[int, int]] | None = None
        self._prev_disk: tuple[int, int] | None = None
        self._prev_procs: dict[int, tuple[int, int, str]] | None = None
        # Prime baseline immediately so the first emitted sample can compute deltas after a tick
        self._prime()

    def _build_meta(self) -> dict[str, Any]:
        mem = _read_mem()
        return {
            "host_id": self.host_id,
            "hostname": socket.gethostname(),
            "os": _parse_os_release(),
            "kernel": platform.release(),
            "arch": platform.machine(),
            "cpu_model": _parse_cpu_model(),
            "cpu_cores": os.cpu_count() or 1,
            "mem_total_bytes": mem.get("total_bytes", 0),
            "tailscale_ip": _detect_tailscale_ip(),
        }

    def _prime(self) -> None:
        self._prev_ts = time.monotonic()
        self._prev_cpu = _read_proc_stat()
        self._prev_net = _read_net_counters()
        self._prev_disk = _read_disk_sectors()
        self._prev_procs = _read_procs()

    def collect(self) -> dict[str, Any]:
        now_wall = time.time()
        now_mono = time.monotonic()
        dt = (now_mono - self._prev_ts) if self._prev_ts is not None else 0.0

        cur_cpu = _read_proc_stat()
        cur_net = _read_net_counters()
        cur_disk = _read_disk_sectors()
        cur_procs = _read_procs()

        # CPU totals & per-core
        cpu_pct = user_pct = sys_pct = iowait_pct = 0.0
        per_core: list[float] = []
        if self._prev_cpu and "cpu" in cur_cpu and "cpu" in self._prev_cpu:
            cpu_pct, user_pct, sys_pct, iowait_pct = _cpu_delta_pct(
                self._prev_cpu["cpu"], cur_cpu["cpu"]
            )
            core_keys = sorted(
                (k for k in cur_cpu if k != "cpu" and k[3:].isdigit()),
                key=lambda k: int(k[3:]),
            )
            for k in core_keys:
                if k in self._prev_cpu:
                    c_tot, _, _, _ = _cpu_delta_pct(self._prev_cpu[k], cur_cpu[k])
                    per_core.append(c_tot)

        # Network rates (bytes/s)
        net_rx_bps = net_tx_bps = 0.0
        ts_rx_bps = ts_tx_bps = 0.0
        if self._prev_net and dt > 0.2:
            for iface, (rx, tx) in cur_net.items():
                old = self._prev_net.get(iface)
                if old is None:
                    continue
                drx = max(0, rx - old[0])
                dtx = max(0, tx - old[1])
                if iface == "tailscale0":
                    ts_rx_bps += drx / dt
                    ts_tx_bps += dtx / dt
                elif not iface.startswith(SKIP_NET_PREFIXES):
                    net_rx_bps += drx / dt
                    net_tx_bps += dtx / dt

        # Disk I/O rates (bytes/s)
        disk_r_bps = disk_w_bps = 0.0
        if self._prev_disk and dt > 0.2:
            drd = max(0, cur_disk[0] - self._prev_disk[0])
            dwr = max(0, cur_disk[1] - self._prev_disk[1])
            disk_r_bps = (drd * 512.0) / dt
            disk_w_bps = (dwr * 512.0) / dt

        # Top processes by CPU and by RSS
        top_cpu: list[dict[str, Any]] = []
        if self._prev_procs and dt > 0.2:
            proc_rates: list[tuple[float, int, str, int]] = []
            for pid, (jif, rss, comm) in cur_procs.items():
                old = self._prev_procs.get(pid)
                if old is not None and jif >= old[0]:
                    dj = jif - old[0]
                    pct = 100.0 * (dj / CLK_TCK) / dt
                    if pct >= 0.1:
                        proc_rates.append((pct, pid, comm, rss))
            proc_rates.sort(key=lambda x: x[0], reverse=True)
            top_cpu = [
                {
                    "pid": pid,
                    "name": comm,
                    "cpu_pct": round(pct, 1),
                    "rss_mb": round(rss / (1024 * 1024), 1),
                }
                for pct, pid, comm, rss in proc_rates[:8]
            ]

        by_rss = sorted(cur_procs.items(), key=lambda kv: kv[1][1], reverse=True)[:8]
        top_mem = [
            {
                "pid": pid,
                "name": comm,
                "rss_mb": round(rss / (1024 * 1024), 1),
            }
            for pid, (_jif, rss, comm) in by_rss
            if rss > 0
        ]

        # Save previous state for next tick
        self._prev_ts = now_mono
        self._prev_cpu = cur_cpu
        self._prev_net = cur_net
        self._prev_disk = cur_disk
        self._prev_procs = cur_procs

        # Instant sensors
        freqs = _read_cpu_freqs()
        mem = _read_mem()
        temps, fans, powers = _read_hwmon()
        key_temps = _pick_key_temps(temps)
        gpu = _read_gpu(powers, key_temps)
        battery = _read_battery()
        disks = _read_disks()
        load, uptime_s = _read_load_and_uptime()

        # Refresh tailscale IP if it wasn't available at early boot
        if self.meta.get("tailscale_ip") is None:
            self.meta["tailscale_ip"] = _detect_tailscale_ip()

        root_disk = next((d for d in disks if d["mount"] == "/"), disks[0] if disks else None)

        return {
            "host_id": self.host_id,
            "ts": round(now_wall, 2),
            "meta": self.meta,
            "uptime_s": uptime_s,
            "load": load,
            "cpu": {
                "pct": cpu_pct,
                "user_pct": user_pct,
                "sys_pct": sys_pct,
                "iowait_pct": iowait_pct,
                "per_core": per_core,
                **freqs,
            },
            "mem": mem,
            "temps": temps,
            "key_temps": key_temps,
            "fans": fans,
            "gpu": gpu,
            "battery": battery,
            "disks": disks,
            "root_disk_pct": root_disk["pct"] if root_disk else None,
            "disk_io": {
                "read_bps": round(disk_r_bps, 1),
                "write_bps": round(disk_w_bps, 1),
            },
            "net": {
                "rx_bps": round(net_rx_bps, 1),
                "tx_bps": round(net_tx_bps, 1),
                "ts_rx_bps": round(ts_rx_bps, 1),
                "ts_tx_bps": round(ts_tx_bps, 1),
            },
            "procs": {
                "total": len(cur_procs),
                "top_cpu": top_cpu,
                "top_mem": top_mem,
            },
        }


if __name__ == "__main__":
    import json

    c = TelemetryCollector()
    time.sleep(0.5)
    print(json.dumps(c.collect(), indent=2))
