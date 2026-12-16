use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct HostMeta {
    pub host_id: String,
    pub hostname: String,
    pub os: String,
    pub kernel: String,
    pub arch: String,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub mem_total_bytes: u64,
    pub tailscale_ip: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CpuStats {
    pub pct: f64,
    pub user_pct: f64,
    pub sys_pct: f64,
    pub iowait_pct: f64,
    pub per_core: Vec<f64>,
    pub freq_avg_mhz: Option<u64>,
    pub freq_max_cur_mhz: Option<u64>,
    pub scaling_max_mhz: Option<u64>,
    pub boost: Option<bool>,
    pub epp: Option<String>,
    pub governor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemStats {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub cached_bytes: u64,
    pub pct: f64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TempSensor {
    pub id: String,
    pub chip: String,
    pub label: String,
    pub c: f64,
    pub crit_c: Option<f64>,
    pub max_c: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KeyTemps {
    pub cpu_c: Option<f64>,
    pub gpu_c: Option<f64>,
    pub nvme_c: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FanSensor {
    pub id: String,
    pub chip: String,
    pub label: String,
    pub rpm: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GpuStats {
    pub busy_pct: Option<u64>,
    pub sclk_mhz: Option<u64>,
    pub mclk_mhz: Option<u64>,
    pub temp_c: Option<f64>,
    pub power_w: Option<f64>,
    pub vram_used_mb: Option<u64>,
    pub vram_total_mb: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatteryStats {
    pub name: String,
    pub status: String,
    pub pct: Option<u64>,
    pub power_w: Option<f64>,
    pub wh: Option<f64>,
    pub full_wh: Option<f64>,
    pub health_pct: Option<f64>,
    pub rem_min: Option<u64>,
    pub ac_online: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskMount {
    pub device: String,
    pub mount: String,
    pub fstype: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskIo {
    pub read_bps: f64,
    pub write_bps: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetStats {
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub ts_rx_bps: f64,
    pub ts_tx_bps: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcCpu {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f64,
    pub rss_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcMem {
    pub pid: u32,
    pub name: String,
    pub rss_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcSummary {
    pub total: usize,
    pub top_cpu: Vec<ProcCpu>,
    pub top_mem: Vec<ProcMem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SamplePayload {
    pub host_id: String,
    pub ts: f64,
    pub meta: HostMeta,
    pub uptime_s: f64,
    pub load: [f64; 3],
    pub cpu: CpuStats,
    pub mem: MemStats,
    pub temps: Vec<TempSensor>,
    pub key_temps: KeyTemps,
    pub fans: Vec<FanSensor>,
    pub gpu: Option<GpuStats>,
    pub battery: Option<BatteryStats>,
    pub disks: Vec<DiskMount>,
    pub root_disk_pct: Option<f64>,
    pub disk_io: DiskIo,
    pub net: NetStats,
    pub procs: ProcSummary,
}

#[inline]
pub fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[inline]
pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn pick_key_temps(temps: &[TempSensor]) -> KeyTemps {
    let mut cpu_c = None;
    let mut gpu_c = None;
    let mut nvme_c = None;

    for t in temps {
        let chip = t.chip.to_ascii_lowercase();
        let label = t.label.to_ascii_lowercase();
        if cpu_c.is_none()
            && (matches!(
                chip.as_str(),
                "k10temp" | "coretemp" | "zenpower" | "cpu_thermal" | "cpu"
            ) || label.contains("cpu"))
        {
            cpu_c = Some(t.c);
        } else if gpu_c.is_none()
            && (matches!(
                chip.as_str(),
                "amdgpu" | "nouveau" | "radeon" | "nvidia" | "nvml" | "gpu"
            ) || label.contains("gpu"))
        {
            gpu_c = Some(t.c);
        } else if nvme_c.is_none()
            && (chip == "nvme" || chip == "storage" || label.contains("nvme") || label.contains("ssd"))
        {
            nvme_c = Some(t.c);
        }
    }

    if cpu_c.is_none() {
        cpu_c = temps
            .iter()
            .find(|t| {
                let c = t.chip.to_ascii_lowercase();
                !matches!(c.as_str(), "nvidia" | "nvml" | "amdgpu" | "gpu" | "nvme" | "storage")
            })
            .map(|t| t.c);
    }

    KeyTemps {
        cpu_c,
        gpu_c,
        nvme_c,
    }
}
