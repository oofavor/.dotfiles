use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs::{self, File};
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::model::*;

const SKIP_NET_PREFIXES: &[&str] = &[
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
];

const REAL_FS_TYPES: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "zfs", "vfat", "exfat", "ntfs", "ntfs3", "f2fs", "jfs",
    "reiserfs",
];

#[derive(Clone, Copy, Default)]
struct CpuTimes {
    vals: [u64; 10],
}

pub struct Collector {
    host_id: String,
    meta: HostMeta,
    clk_tck: f64,
    page_size: u64,
    cpu_freq_paths: Vec<PathBuf>,
    drm_dev: Option<PathBuf>,
    bat_dir: Option<PathBuf>,
    ac_online_path: Option<PathBuf>,
    prev_instant: Instant,
    prev_cpu_total: Option<CpuTimes>,
    prev_cpu_cores: Vec<CpuTimes>,
    prev_net: HashMap<String, (u64, u64)>,
    prev_disk_sectors: (u64, u64),
    prev_procs: HashMap<u32, u64>,
    prev_proc_instant: Instant,
    last_procs: ProcSummary,
    scratch: String,
}

impl Collector {
    pub fn new(host_override: Option<String>) -> Self {
        let hostname = read_trimmed("/proc/sys/kernel/hostname").unwrap_or_else(|| "linux".into());
        let host_id = host_override.unwrap_or_else(|| hostname.clone());

        let clk_tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;

        let cpu_freq_paths = discover_cpu_freq_paths();
        let drm_dev = discover_drm_dev();
        let bat_dir = discover_battery_dir();
        let ac_online_path = discover_ac_online_path();

        let mem = read_mem();
        let meta = HostMeta {
            host_id: host_id.clone(),
            hostname,
            os: parse_os_release(),
            kernel: read_trimmed("/proc/sys/kernel/osrelease").unwrap_or_default(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_model: parse_cpu_model(),
            cpu_cores: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
            mem_total_bytes: mem.total_bytes,
            tailscale_ip: detect_tailscale_ip(),
        };

        let mut scratch = String::with_capacity(8192);
        let (prev_cpu_total, prev_cpu_cores) = read_proc_stat(&mut scratch);
        let prev_net = read_net_counters(&mut scratch);
        let prev_disk_sectors = read_disk_sectors(&mut scratch);
        let prev_procs = read_procs_baseline(&mut scratch);
        let now = Instant::now();

        Self {
            host_id,
            meta,
            clk_tck,
            page_size,
            cpu_freq_paths,
            drm_dev,
            bat_dir,
            ac_online_path,
            prev_instant: now,
            prev_cpu_total,
            prev_cpu_cores,
            prev_net,
            prev_disk_sectors,
            prev_procs,
            prev_proc_instant: now,
            last_procs: ProcSummary {
                total: 0,
                top_cpu: Vec::new(),
                top_mem: Vec::new(),
            },
            scratch,
        }
    }

    pub fn host_id(&self) -> &str {
        &self.host_id
    }

    pub fn collect(&mut self) -> SamplePayload {
        let now_wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let now_inst = Instant::now();
        let dt = now_inst.duration_since(self.prev_instant).as_secs_f64();
        self.prev_instant = now_inst;

        // 1. CPU totals + per-core
        let (cur_total, cur_cores) = read_proc_stat(&mut self.scratch);
        let (cpu_pct, user_pct, sys_pct, iowait_pct) = match (self.prev_cpu_total, cur_total) {
            (Some(p), Some(c)) => cpu_delta_pct(p, c),
            _ => (0.0, 0.0, 0.0, 0.0),
        };
        let mut per_core = Vec::with_capacity(cur_cores.len());
        for (i, c) in cur_cores.iter().enumerate() {
            if let Some(p) = self.prev_cpu_cores.get(i) {
                per_core.push(cpu_delta_pct(*p, *c).0);
            }
        }
        self.prev_cpu_total = cur_total;
        self.prev_cpu_cores = cur_cores;

        // 2. CPU frequencies & power knobs
        let (freq_avg_mhz, freq_max_cur_mhz, scaling_max_mhz, boost, epp, governor) =
            read_cpu_freqs(&self.cpu_freq_paths, &mut self.scratch);

        // 3. Network rates
        let cur_net = read_net_counters(&mut self.scratch);
        let mut rx_bps = 0.0;
        let mut tx_bps = 0.0;
        let mut ts_rx_bps = 0.0;
        let mut ts_tx_bps = 0.0;
        if dt > 0.2 {
            for (iface, &(rx, tx)) in &cur_net {
                if let Some(&(prx, ptx)) = self.prev_net.get(iface) {
                    let drx = rx.saturating_sub(prx) as f64 / dt;
                    let dtx = tx.saturating_sub(ptx) as f64 / dt;
                    if iface == "tailscale0" {
                        ts_rx_bps += drx;
                        ts_tx_bps += dtx;
                    } else if !SKIP_NET_PREFIXES.iter().any(|p| iface.starts_with(p)) {
                        rx_bps += drx;
                        tx_bps += dtx;
                    }
                }
            }
        }
        self.prev_net = cur_net;

        // 4. Disk I/O rates
        let cur_disk = read_disk_sectors(&mut self.scratch);
        let (disk_r_bps, disk_w_bps) = if dt > 0.2 {
            let dr = cur_disk.0.saturating_sub(self.prev_disk_sectors.0) as f64 * 512.0 / dt;
            let dw = cur_disk.1.saturating_sub(self.prev_disk_sectors.1) as f64 * 512.0 / dt;
            (round1(dr), round1(dw))
        } else {
            (0.0, 0.0)
        };
        self.prev_disk_sectors = cur_disk;

        // 5. Processes (re-scan /proc/<pid>/stat at most every ~9s; reuse cached list in between)
        let proc_dt = now_inst.duration_since(self.prev_proc_instant).as_secs_f64();
        let procs = if self.last_procs.total == 0 || proc_dt >= 8.5 {
            let (p, next_prev_procs) = read_procs(
                &self.prev_procs,
                proc_dt,
                self.clk_tck,
                self.page_size,
                &mut self.scratch,
            );
            self.prev_procs = next_prev_procs;
            self.prev_proc_instant = now_inst;
            self.last_procs = p.clone();
            p
        } else {
            self.last_procs.clone()
        };

        // 6. Instant sensors
        let mem = read_mem();
        let (temps, fans, powers) = read_hwmon(&mut self.scratch);
        let key_temps = pick_key_temps(&temps);
        let gpu = self
            .drm_dev
            .as_deref()
            .and_then(|d| read_gpu(d, &powers, &key_temps, &mut self.scratch));
        let battery = self
            .bat_dir
            .as_deref()
            .and_then(|b| read_battery(b, self.ac_online_path.as_deref()));
        let disks = read_disks(&mut self.scratch);
        let root_disk_pct = disks
            .iter()
            .find(|d| d.mount == "/")
            .or_else(|| disks.first())
            .map(|d| d.pct);
        let (load, uptime_s) = read_load_and_uptime(&mut self.scratch);

        if self.meta.tailscale_ip.is_none() {
            self.meta.tailscale_ip = detect_tailscale_ip();
        }

        SamplePayload {
            host_id: self.host_id.clone(),
            ts: round2(now_wall),
            meta: self.meta.clone(),
            uptime_s,
            load,
            cpu: CpuStats {
                pct: cpu_pct,
                user_pct,
                sys_pct,
                iowait_pct,
                per_core,
                freq_avg_mhz,
                freq_max_cur_mhz,
                scaling_max_mhz,
                boost,
                epp,
                governor,
            },
            mem,
            temps,
            key_temps,
            fans,
            gpu,
            battery,
            disks,
            root_disk_pct,
            disk_io: DiskIo {
                read_bps: disk_r_bps,
                write_bps: disk_w_bps,
            },
            net: NetStats {
                rx_bps: round1(rx_bps),
                tx_bps: round1(tx_bps),
                ts_rx_bps: round1(ts_rx_bps),
                ts_tx_bps: round1(ts_tx_bps),
            },
            procs,
        }
    }
}

fn read_into(path: impl AsRef<Path>, buf: &mut String) -> bool {
    buf.clear();
    match File::open(path) {
        Ok(mut f) => f.read_to_string(buf).is_ok(),
        Err(_) => false,
    }
}

fn read_trimmed(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_i64(path: impl AsRef<Path>) -> Option<i64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn read_u64_buf(path: impl AsRef<Path>, buf: &mut String) -> Option<u64> {
    if !read_into(path, buf) {
        return None;
    }
    buf.trim().parse().ok()
}

fn parse_os_release() -> String {
    if let Ok(txt) = fs::read_to_string("/etc/os-release") {
        for line in txt.lines() {
            if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
                return rest.trim().trim_matches('"').to_string();
            }
        }
    }
    "Linux".to_string()
}

fn parse_cpu_model() -> String {
    if let Ok(txt) = fs::read_to_string("/proc/cpuinfo") {
        for line in txt.lines() {
            if line.starts_with("model name") || line.starts_with("Model name") {
                if let Some((_, val)) = line.split_once(':') {
                    return val.trim().to_string();
                }
            }
        }
    }
    "Unknown CPU".to_string()
}

fn detect_tailscale_ip() -> Option<String> {
    unsafe {
        let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifap) != 0 {
            return None;
        }
        let mut result = None;
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            if !ifa.ifa_addr.is_null() && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET {
                let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let ip = Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr));
                let oct = ip.octets();
                // Tailscale CGNAT range 100.64.0.0/10
                if oct[0] == 100 && (oct[1] & 0xC0) == 64 {
                    result = Some(ip.to_string());
                    break;
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(ifap);
        result
    }
}

fn discover_cpu_freq_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") else {
        return paths;
    };
    let mut indexed: Vec<(usize, PathBuf)> = Vec::new();
    for ent in entries.flatten() {
        let name = ent.file_name();
        let s = name.to_string_lossy();
        if let Some(rest) = s.strip_prefix("cpu") {
            if let Ok(idx) = rest.parse::<usize>() {
                let p = ent.path().join("cpufreq/scaling_cur_freq");
                if p.exists() {
                    indexed.push((idx, p));
                }
            }
        }
    }
    indexed.sort_by_key(|(idx, _)| *idx);
    paths.extend(indexed.into_iter().map(|(_, p)| p));
    paths
}

fn discover_drm_dev() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/drm").ok()?;
    let mut cards: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("card") && !n.contains('-'))
                .unwrap_or(false)
        })
        .collect();
    cards.sort();
    for card in cards {
        let dev = card.join("device");
        if dev.join("gpu_busy_percent").exists() {
            return Some(dev);
        }
    }
    None
}

fn discover_battery_dir() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    let mut bats: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("BAT"))
                .unwrap_or(false)
        })
        .collect();
    bats.sort();
    bats.into_iter().next()
}

fn discover_ac_online_path() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    let mut acs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with('A'))
                .unwrap_or(false)
        })
        .collect();
    acs.sort();
    for ac in acs {
        let p = ac.join("online");
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn read_proc_stat(buf: &mut String) -> (Option<CpuTimes>, Vec<CpuTimes>) {
    if !read_into("/proc/stat", buf) {
        return (None, Vec::new());
    }
    let mut total = None;
    let mut cores = Vec::new();
    for line in buf.lines() {
        if !line.starts_with("cpu") {
            break;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else { continue };
        let mut ct = CpuTimes::default();
        for (i, tok) in parts.take(10).enumerate() {
            ct.vals[i] = tok.parse().unwrap_or(0);
        }
        if tag == "cpu" {
            total = Some(ct);
        } else if tag[3..].bytes().all(|b| b.is_ascii_digit()) {
            cores.push(ct);
        }
    }
    (total, cores)
}

fn cpu_delta_pct(prev: CpuTimes, cur: CpuTimes) -> (f64, f64, f64, f64) {
    let mut d = [0u64; 10];
    let mut total = 0u64;
    for i in 0..10 {
        d[i] = cur.vals[i].saturating_sub(prev.vals[i]);
        total += d[i];
    }
    if total == 0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let idle = d[3] + d[4];
    let iowait = d[4];
    let user = d[0] + d[1];
    let sys = d[2] + d[5] + d[6];
    let busy = total.saturating_sub(idle);
    let tf = total as f64;
    (
        round1(100.0 * busy as f64 / tf),
        round1(100.0 * user as f64 / tf),
        round1(100.0 * sys as f64 / tf),
        round1(100.0 * iowait as f64 / tf),
    )
}

fn read_cpu_freqs(
    freq_paths: &[PathBuf],
    buf: &mut String,
) -> (
    Option<u64>,
    Option<u64>,
    Option<u64>,
    Option<bool>,
    Option<String>,
    Option<String>,
) {
    let mut sum_khz = 0u64;
    let mut max_khz = 0u64;
    let mut count = 0u64;
    for p in freq_paths {
        if let Some(khz) = read_u64_buf(p, buf) {
            if khz > 0 {
                sum_khz += khz;
                if khz > max_khz {
                    max_khz = khz;
                }
                count += 1;
            }
        }
    }
    let avg_mhz = (count > 0).then(|| (sum_khz / count + 500) / 1000);
    let max_cur_mhz = (count > 0).then(|| (max_khz + 500) / 1000);
    let scaling_max_mhz = read_u64_buf("/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq", buf)
        .map(|k| (k + 500) / 1000);
    let boost = read_u64_buf("/sys/devices/system/cpu/cpufreq/boost", buf).map(|v| v != 0);
    let epp = read_trimmed("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference");
    let governor = read_trimmed("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor");
    (avg_mhz, max_cur_mhz, scaling_max_mhz, boost, epp, governor)
}

fn read_mem() -> MemStats {
    let Ok(txt) = fs::read_to_string("/proc/meminfo") else {
        return MemStats {
            total_bytes: 0,
            used_bytes: 0,
            avail_bytes: 0,
            cached_bytes: 0,
            pct: 0.0,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            swap_pct: 0.0,
        };
    };
    let mut total = 0u64;
    let mut free = 0u64;
    let mut avail = None;
    let mut buffers = 0u64;
    let mut cached = 0u64;
    let mut sreclaim = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;

    for line in txt.lines() {
        let Some((k, rest)) = line.split_once(':') else {
            continue;
        };
        let kb: u64 = rest
            .split_whitespace()
            .next()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let bytes = kb * 1024;
        match k {
            "MemTotal" => total = bytes,
            "MemFree" => free = bytes,
            "MemAvailable" => avail = Some(bytes),
            "Buffers" => buffers = bytes,
            "Cached" => cached = bytes,
            "SReclaimable" => sreclaim = bytes,
            "SwapTotal" => swap_total = bytes,
            "SwapFree" => swap_free = bytes,
            _ => {}
        }
    }

    let avail_bytes = avail.unwrap_or(free);
    let used_bytes = total.saturating_sub(avail_bytes);
    let swap_used = swap_total.saturating_sub(swap_free);
    MemStats {
        total_bytes: total,
        used_bytes,
        avail_bytes,
        cached_bytes: cached + buffers + sreclaim,
        pct: if total > 0 {
            round1(100.0 * used_bytes as f64 / total as f64)
        } else {
            0.0
        },
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_used,
        swap_pct: if swap_total > 0 {
            round1(100.0 * swap_used as f64 / swap_total as f64)
        } else {
            0.0
        },
    }
}

fn friendly_temp_name(chip: &str, label: Option<&str>) -> String {
    match chip.to_ascii_lowercase().as_str() {
        "k10temp" => label
            .map(|l| format!("CPU ({l})"))
            .unwrap_or_else(|| "CPU".into()),
        "coretemp" => label
            .map(|l| format!("CPU {l}"))
            .unwrap_or_else(|| "CPU".into()),
        "amdgpu" => label
            .map(|l| format!("GPU ({l})"))
            .unwrap_or_else(|| "GPU".into()),
        "nvme" => label
            .map(|l| format!("NVMe ({l})"))
            .unwrap_or_else(|| "NVMe".into()),
        "acpitz" => "Chassis (ACPI)".into(),
        _ => match label {
            Some(l) => format!("{chip} {l}"),
            None => chip.to_string(),
        },
    }
}

fn read_hwmon(buf: &mut String) -> (Vec<TempSensor>, Vec<FanSensor>, HashMap<String, f64>) {
    let mut temps = Vec::new();
    let mut fans = Vec::new();
    let mut powers: HashMap<String, f64> = HashMap::new();

    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let chip = read_trimmed(dir.join("name")).unwrap_or_else(|| {
                dir.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            });
            let Ok(files) = fs::read_dir(&dir) else {
                continue;
            };
            let mut names: Vec<String> = files
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .collect();
            names.sort();

            for fname in &names {
                if fname.starts_with("temp") && fname.ends_with("_input") {
                    let Some(raw) = read_i64(dir.join(fname)) else {
                        continue;
                    };
                    if raw <= 0 || raw > 150_000 {
                        continue;
                    }
                    let prefix = &fname[..fname.len() - "_input".len()];
                    let label = read_trimmed(dir.join(format!("{prefix}_label")));
                    let crit = read_i64(dir.join(format!("{prefix}_crit")))
                        .filter(|&v| v > 0 && v < 150_000)
                        .map(|v| round1(v as f64 / 1000.0));
                    let max_c = read_i64(dir.join(format!("{prefix}_max")))
                        .filter(|&v| v > 0 && v < 150_000)
                        .map(|v| round1(v as f64 / 1000.0));
                    let friendly = friendly_temp_name(&chip, label.as_deref());
                    temps.push(TempSensor {
                        id: format!("{chip}:{}", label.as_deref().unwrap_or(prefix)),
                        chip: chip.clone(),
                        label: friendly,
                        c: round1(raw as f64 / 1000.0),
                        crit_c: crit,
                        max_c,
                    });
                } else if fname.starts_with("fan") && fname.ends_with("_input") {
                    let Some(rpm) = read_u64_buf(dir.join(fname), buf) else {
                        continue;
                    };
                    let prefix = &fname[..fname.len() - "_input".len()];
                    let label = read_trimmed(dir.join(format!("{prefix}_label")))
                        .unwrap_or_else(|| prefix.to_string());
                    fans.push(FanSensor {
                        id: format!("{chip}:{label}"),
                        chip: chip.clone(),
                        label,
                        rpm,
                    });
                }
            }

            // Prefer power*_average then power*_input
            for suffix in ["_average", "_input"] {
                if powers.contains_key(&chip) {
                    break;
                }
                for fname in &names {
                    if fname.starts_with("power") && fname.ends_with(suffix) {
                        if let Some(uw) = read_u64_buf(dir.join(fname), buf) {
                            powers.insert(chip.clone(), round2(uw as f64 / 1_000_000.0));
                            break;
                        }
                    }
                }
            }
        }
    }

    // Fallback to thermal_zone if hwmon had no temps
    if temps.is_empty() {
        if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
            let mut zones: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("thermal_zone"))
                        .unwrap_or(false)
                })
                .collect();
            zones.sort();
            for z in zones {
                let Some(raw) = read_i64(z.join("temp")) else {
                    continue;
                };
                if raw <= 0 || raw > 150_000 {
                    continue;
                }
                let ztype = read_trimmed(z.join("type")).unwrap_or_else(|| "thermal".into());
                temps.push(TempSensor {
                    id: format!("thermal:{ztype}"),
                    chip: "thermal".into(),
                    label: ztype,
                    c: round1(raw as f64 / 1000.0),
                    crit_c: None,
                    max_c: None,
                });
            }
        }
    }

    (temps, fans, powers)
}

fn read_active_dpm_mhz(path: &Path, buf: &mut String) -> Option<u64> {
    if !read_into(path, buf) {
        return None;
    }
    for line in buf.lines() {
        if line.contains('*') {
            for tok in line.split_whitespace() {
                if tok.len() > 3 && tok[tok.len() - 3..].eq_ignore_ascii_case("mhz") {
                    if let Ok(v) = tok[..tok.len() - 3].parse::<u64>() {
                        return Some(v);
                    }
                }
            }
        }
    }
    None
}

fn read_gpu(
    dev: &Path,
    powers: &HashMap<String, f64>,
    key_temps: &KeyTemps,
    buf: &mut String,
) -> Option<GpuStats> {
    let busy_pct = read_u64_buf(dev.join("gpu_busy_percent"), buf);
    let sclk_mhz = read_active_dpm_mhz(&dev.join("pp_dpm_sclk"), buf);
    let mclk_mhz = read_active_dpm_mhz(&dev.join("pp_dpm_mclk"), buf);
    let vram_used_mb =
        read_u64_buf(dev.join("mem_info_vram_used"), buf).map(|b| (b + 524_288) / 1_048_576);
    let vram_total_mb =
        read_u64_buf(dev.join("mem_info_vram_total"), buf).map(|b| (b + 524_288) / 1_048_576);

    Some(GpuStats {
        busy_pct,
        sclk_mhz,
        mclk_mhz,
        temp_c: key_temps.gpu_c,
        power_w: powers.get("amdgpu").copied(),
        vram_used_mb,
        vram_total_mb,
    })
}

fn read_battery(bat_dir: &Path, ac_online_path: Option<&Path>) -> Option<BatteryStats> {
    let name = bat_dir
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let pct = read_i64(bat_dir.join("capacity")).map(|v| v.max(0) as u64);
    let status = read_trimmed(bat_dir.join("status")).unwrap_or_else(|| "Unknown".into());

    let mut power_uw = read_i64(bat_dir.join("power_now"));
    if power_uw.is_none() {
        if let (Some(curr), Some(volt)) = (
            read_i64(bat_dir.join("current_now")),
            read_i64(bat_dir.join("voltage_now")),
        ) {
            power_uw = Some((curr as i128 * volt as i128 / 1_000_000) as i64);
        }
    }

    let energy_uwh = read_i64(bat_dir.join("energy_now"));
    let full_uwh = read_i64(bat_dir.join("energy_full"));
    let design_uwh = read_i64(bat_dir.join("energy_full_design"));

    let power_w = power_uw.map(|u| round2(u.abs() as f64 / 1_000_000.0));
    let wh = energy_uwh.map(|u| round2(u as f64 / 1_000_000.0));
    let full_wh = full_uwh.map(|u| round2(u as f64 / 1_000_000.0));
    let health_pct = match (full_uwh, design_uwh) {
        (Some(f), Some(d)) if d > 0 => Some(round1(100.0 * f as f64 / d as f64)),
        _ => None,
    };

    let rem_min = match (power_w, wh) {
        (Some(w), Some(cur_wh)) if w > 0.2 => {
            if status == "Discharging" {
                Some((60.0 * cur_wh / w).round() as u64)
            } else if status == "Charging" {
                full_wh
                    .filter(|&f| f > cur_wh)
                    .map(|f| (60.0 * (f - cur_wh) / w).round() as u64)
            } else {
                None
            }
        }
        _ => None,
    };

    let ac_online = ac_online_path
        .and_then(read_i64)
        .map(|v| v != 0)
        .unwrap_or_else(|| status != "Discharging");

    Some(BatteryStats {
        name,
        status,
        pct,
        power_w,
        wh,
        full_wh,
        health_pct,
        rem_min,
        ac_online,
    })
}

fn read_disks(buf: &mut String) -> Vec<DiskMount> {
    if !read_into("/proc/mounts", buf) {
        return Vec::new();
    }
    let mut seen_devs = HashSet::new();
    let mut out = Vec::new();
    for line in buf.lines() {
        let mut parts = line.split_whitespace();
        let (Some(dev), Some(mount), Some(fstype)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if !REAL_FS_TYPES.contains(&fstype) || !dev.starts_with("/dev/") {
            continue;
        }
        if mount.starts_with("/snap/")
            || mount.starts_with("/var/lib/docker/")
            || mount.starts_with("/run/")
        {
            continue;
        }
        if !seen_devs.insert(dev.to_string()) {
            continue;
        }
        let Ok(c_mount) = CString::new(mount) else {
            continue;
        };
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_mount.as_ptr(), &mut st) } != 0 {
            continue;
        }
        let frsize = st.f_frsize as u64;
        let total = (st.f_blocks as u64).saturating_mul(frsize);
        if total == 0 {
            continue;
        }
        let avail = (st.f_bavail as u64).saturating_mul(frsize);
        let free = (st.f_bfree as u64).saturating_mul(frsize);
        let used = total.saturating_sub(free);
        let denom = used + avail;
        let pct = if denom > 0 {
            round1(100.0 * used as f64 / denom as f64)
        } else {
            0.0
        };
        out.push(DiskMount {
            device: dev.to_string(),
            mount: mount.to_string(),
            fstype: fstype.to_string(),
            total_bytes: total,
            used_bytes: used,
            avail_bytes: avail,
            pct,
        });
    }
    out.sort_by(|a, b| {
        let ak = if a.mount == "/" { 0 } else { 1 };
        let bk = if b.mount == "/" { 0 } else { 1 };
        ak.cmp(&bk).then_with(|| a.mount.cmp(&b.mount))
    });
    out
}

fn read_disk_sectors(buf: &mut String) -> (u64, u64) {
    if !read_into("/proc/diskstats", buf) {
        return (0, 0);
    }
    let mut rd = 0u64;
    let mut wr = 0u64;
    for line in buf.lines() {
        let mut parts = line.split_whitespace();
        let _maj = parts.next();
        let _min = parts.next();
        let Some(name) = parts.next() else { continue };
        let is_whole = (name.starts_with("nvme") && !name.contains('p'))
            || ((name.starts_with("sd")
                || name.starts_with("vd")
                || name.starts_with("hd")
                || name.starts_with("xvd"))
                && !name
                    .as_bytes()
                    .last()
                    .map(|b| b.is_ascii_digit())
                    .unwrap_or(false))
            || (name.starts_with("mmcblk") && !name.contains('p'));
        if !is_whole {
            continue;
        }
        // parts is now at index 3 (reads completed). index 5 = sectors read, index 9 = sectors written
        let _r_comp = parts.next();
        let _r_mrg = parts.next();
        let r_sec = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let _r_ms = parts.next();
        let _w_comp = parts.next();
        let _w_mrg = parts.next();
        let w_sec = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        rd += r_sec;
        wr += w_sec;
    }
    (rd, wr)
}

fn read_net_counters(buf: &mut String) -> HashMap<String, (u64, u64)> {
    let mut out = HashMap::new();
    if !read_into("/proc/net/dev", buf) {
        return out;
    }
    for line in buf.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let mut cols = rest.split_whitespace();
        let rx = cols.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        // tx bytes is column 8 (0-indexed)
        let tx = cols.nth(7).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        out.insert(iface.trim().to_string(), (rx, tx));
    }
    out
}

fn read_load_and_uptime(buf: &mut String) -> ([f64; 3], f64) {
    let mut load = [0.0; 3];
    if read_into("/proc/loadavg", buf) {
        for (i, tok) in buf.split_whitespace().take(3).enumerate() {
            load[i] = round2(tok.parse().unwrap_or(0.0));
        }
    }
    let uptime = if read_into("/proc/uptime", buf) {
        round1(
            buf.split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0),
        )
    } else {
        0.0
    };
    (load, uptime)
}

fn clean_nix_comm(comm: &str) -> String {
    let Some(stripped) = comm.strip_prefix('.') else {
        return comm.to_string();
    };
    for suffix in [
        "-wrapped", "-wrappe", "-wrapp", "-wrap", "-wra", "-wr", "-w",
    ] {
        if let Some(base) = stripped.strip_suffix(suffix) {
            if base.len() > 1 {
                return base.to_string();
            }
        }
    }
    stripped.to_string()
}

fn parse_proc_stat_line(line: &str, page_size: u64) -> Option<(&str, u64, u64)> {
    let lpar = line.find('(')?;
    let rpar = line.rfind(')')?;
    if rpar <= lpar || rpar + 2 >= line.len() {
        return None;
    }
    let comm = &line[lpar + 1..rpar];
    let mut fields = line[rpar + 2..].split_whitespace();
    // field 11 = utime, field 12 = stime, field 21 = rss (0-indexed after state)
    let utime: u64 = fields.nth(11)?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    let rss_pages: i64 = fields.nth(8)?.parse().ok()?;
    let rss_bytes = rss_pages.max(0) as u64 * page_size;
    Some((comm, utime + stime, rss_bytes))
}

fn read_procs_baseline(buf: &mut String) -> HashMap<u32, u64> {
    let mut out = HashMap::with_capacity(384);
    let Ok(entries) = fs::read_dir("/proc") else {
        return out;
    };
    let mut path_buf = String::with_capacity(32);
    for ent in entries.flatten() {
        let fname = ent.file_name();
        let Some(s) = fname.to_str() else { continue };
        let Ok(pid) = s.parse::<u32>() else { continue };
        path_buf.clear();
        path_buf.push_str("/proc/");
        path_buf.push_str(s);
        path_buf.push_str("/stat");
        if read_into(&path_buf, buf) {
            if let Some((_, jif, _)) = parse_proc_stat_line(buf, 4096) {
                out.insert(pid, jif);
            }
        }
    }
    out
}

fn read_procs(
    prev: &HashMap<u32, u64>,
    dt: f64,
    clk_tck: f64,
    page_size: u64,
    buf: &mut String,
) -> (ProcSummary, HashMap<u32, u64>) {
    let mut next_prev = HashMap::with_capacity(prev.len().max(256));
    let mut cpu_candidates: Vec<(f64, u32, String, u64)> = Vec::with_capacity(64);
    let mut mem_candidates: Vec<(u64, u32, String)> = Vec::with_capacity(64);
    let mut total = 0usize;

    if let Ok(entries) = fs::read_dir("/proc") {
        let mut path_buf = String::with_capacity(32);
        for ent in entries.flatten() {
            let fname = ent.file_name();
            let Some(s) = fname.to_str() else { continue };
            let Ok(pid) = s.parse::<u32>() else { continue };
            path_buf.clear();
            path_buf.push_str("/proc/");
            path_buf.push_str(s);
            path_buf.push_str("/stat");
            if !read_into(&path_buf, buf) {
                continue;
            }
            let Some((comm, jif, rss_bytes)) = parse_proc_stat_line(buf, page_size) else {
                continue;
            };
            total += 1;
            next_prev.insert(pid, jif);

            let mut cleaned: Option<String> = None;
            if dt > 0.2 {
                if let Some(&old_jif) = prev.get(&pid) {
                    if jif > old_jif {
                        let pct = 100.0 * ((jif - old_jif) as f64 / clk_tck) / dt;
                        if pct >= 0.1 {
                            let name = clean_nix_comm(comm);
                            cleaned = Some(name.clone());
                            cpu_candidates.push((pct, pid, name, rss_bytes));
                        }
                    }
                }
            }

            if rss_bytes > 0 {
                // Keep only processes that beat current 8th-largest once full, or keep all if small
                if mem_candidates.len() < 16 || rss_bytes > mem_candidates.last().map(|x| x.0).unwrap_or(0) {
                    let name = cleaned.unwrap_or_else(|| clean_nix_comm(comm));
                    mem_candidates.push((rss_bytes, pid, name));
                    if mem_candidates.len() > 24 {
                        mem_candidates.sort_by(|a, b| b.0.cmp(&a.0));
                        mem_candidates.truncate(8);
                    }
                }
            }
        }
    }

    cpu_candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    cpu_candidates.truncate(8);
    let top_cpu = cpu_candidates
        .into_iter()
        .map(|(pct, pid, name, rss)| ProcCpu {
            pid,
            name,
            cpu_pct: round1(pct),
            rss_mb: round1(rss as f64 / 1_048_576.0),
        })
        .collect();

    mem_candidates.sort_by(|a, b| b.0.cmp(&a.0));
    mem_candidates.truncate(8);
    let top_mem = mem_candidates
        .into_iter()
        .map(|(rss, pid, name)| ProcMem {
            pid,
            name,
            rss_mb: round1(rss as f64 / 1_048_576.0),
        })
        .collect();

    (
        ProcSummary {
            total,
            top_cpu,
            top_mem,
        },
        next_prev,
    )
}
