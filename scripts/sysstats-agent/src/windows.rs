use std::ffi::{c_char, c_int, c_uint, c_void};
use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use sysinfo::{
    Components, CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind,
    ProcessesToUpdate, RefreshKind, System,
};

use crate::model::*;

#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const c_char) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> c_int;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SystemProcessorPerformanceInformation {
    idle_time: i64,
    kernel_time: i64, // Includes idle_time on Windows
    user_time: i64,
    dpc_time: i64,
    interrupt_time: i64,
    interrupt_count: u32,
    _pad: u32,
}

type FnNtQuerySystemInformation =
    unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

struct WinCpuReader {
    nt_query: Option<FnNtQuerySystemInformation>,
    num_cpus: usize,
    prev: Vec<SystemProcessorPerformanceInformation>,
}

impl WinCpuReader {
    fn new(num_cpus: usize) -> Self {
        let nt_query = unsafe {
            let lib = LoadLibraryA(b"ntdll.dll\0".as_ptr() as *const c_char);
            if lib.is_null() {
                None
            } else {
                let sym = GetProcAddress(lib, b"NtQuerySystemInformation\0".as_ptr() as *const c_char);
                (!sym.is_null()).then(|| std::mem::transmute(sym))
            }
        };
        let mut r = Self {
            nt_query,
            num_cpus: num_cpus.max(1),
            prev: Vec::new(),
        };
        r.prev = r.sample_raw();
        r
    }

    fn sample_raw(&self) -> Vec<SystemProcessorPerformanceInformation> {
        let Some(f) = self.nt_query else {
            return Vec::new();
        };
        let mut buf = vec![SystemProcessorPerformanceInformation::default(); self.num_cpus];
        let byte_len = (buf.len() * std::mem::size_of::<SystemProcessorPerformanceInformation>()) as u32;
        let mut ret_len = 0u32;
        // SystemProcessorPerformanceInformation = 8
        let status = unsafe { f(8, buf.as_mut_ptr() as *mut c_void, byte_len, &mut ret_len) };
        if status != 0 {
            return Vec::new();
        }
        let count = (ret_len as usize) / std::mem::size_of::<SystemProcessorPerformanceInformation>();
        buf.truncate(count);
        buf
    }

    /// Returns (total_pct, user_pct, sys_pct, per_core_pct).
    fn read(&mut self) -> Option<(f64, f64, f64, Vec<f64>)> {
        let cur = self.sample_raw();
        if cur.is_empty() {
            return None;
        }
        if self.prev.len() != cur.len() {
            self.prev = cur;
            return Some((0.0, 0.0, 0.0, vec![0.0; self.prev.len()]));
        }

        let mut sum_idle = 0i128;
        let mut sum_kern = 0i128;
        let mut sum_user = 0i128;
        let mut per_core = Vec::with_capacity(cur.len());

        for (p, c) in self.prev.iter().zip(cur.iter()) {
            let d_idle = (c.idle_time - p.idle_time).max(0) as i128;
            let d_kern_incl = (c.kernel_time - p.kernel_time).max(0) as i128;
            let d_kern = (d_kern_incl - d_idle).max(0);
            let d_user = (c.user_time - p.user_time).max(0) as i128;
            let d_tot = d_idle + d_kern + d_user;
            let pct = if d_tot > 0 {
                round1((100.0 * (d_kern + d_user) as f64 / d_tot as f64).clamp(0.0, 100.0))
            } else {
                0.0
            };
            per_core.push(pct);
            sum_idle += d_idle;
            sum_kern += d_kern;
            sum_user += d_user;
        }

        self.prev = cur;
        let sum_tot = sum_idle + sum_kern + sum_user;
        if sum_tot <= 0 {
            return Some((0.0, 0.0, 0.0, per_core));
        }
        let tf = sum_tot as f64;
        let total_pct = round1((100.0 * (sum_kern + sum_user) as f64 / tf).clamp(0.0, 100.0));
        let user_pct = round1((100.0 * sum_user as f64 / tf).clamp(0.0, 100.0));
        let sys_pct = round1((100.0 * sum_kern as f64 / tf).clamp(0.0, 100.0));
        Some((total_pct, user_pct, sys_pct, per_core))
    }
}

// Minimal direct NVML FFI bindings (no external crate or nvml.lib link required)
#[repr(C)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type FnNvmlInit = unsafe extern "C" fn() -> c_int;
type FnNvmlDeviceGetHandleByIndex = unsafe extern "C" fn(c_uint, *mut *mut c_void) -> c_int;
type FnNvmlDeviceGetTemp = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_int;
type FnNvmlDeviceGetUtil = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> c_int;
type FnNvmlDeviceGetMem = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> c_int;
type FnNvmlDeviceGetPower = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_int;
type FnNvmlDeviceGetClock = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_int;

struct NvmlHandle {
    device: *mut c_void,
    get_temp: Option<FnNvmlDeviceGetTemp>,
    get_util: Option<FnNvmlDeviceGetUtil>,
    get_mem: Option<FnNvmlDeviceGetMem>,
    get_power: Option<FnNvmlDeviceGetPower>,
    get_clock: Option<FnNvmlDeviceGetClock>,
}

impl NvmlHandle {
    fn try_load() -> Option<Self> {
        unsafe {
            let candidates: &[&[u8]] = &[
                b"nvml.dll\0",
                b"C:\\Windows\\System32\\nvml.dll\0",
                b"C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll\0",
            ];
            let mut lib = std::ptr::null_mut();
            for c in candidates {
                lib = LoadLibraryA(c.as_ptr() as *const c_char);
                if !lib.is_null() {
                    break;
                }
            }
            if lib.is_null() {
                return None;
            }

            let init_ptr = GetProcAddress(lib, b"nvmlInit_v2\0".as_ptr() as *const c_char);
            if init_ptr.is_null() {
                return None;
            }
            let init_fn: FnNvmlInit = std::mem::transmute(init_ptr);
            if init_fn() != 0 {
                return None;
            }

            let handle_ptr = GetProcAddress(
                lib,
                b"nvmlDeviceGetHandleByIndex_v2\0".as_ptr() as *const c_char,
            );
            if handle_ptr.is_null() {
                return None;
            }
            let get_handle: FnNvmlDeviceGetHandleByIndex = std::mem::transmute(handle_ptr);
            let mut device = std::ptr::null_mut();
            if get_handle(0, &mut device) != 0 || device.is_null() {
                return None;
            }

            let load_sym = |name: &[u8]| -> *mut c_void {
                GetProcAddress(lib, name.as_ptr() as *const c_char)
            };

            let p_temp = load_sym(b"nvmlDeviceGetTemperature\0");
            let p_util = load_sym(b"nvmlDeviceGetUtilizationRates\0");
            let p_mem = load_sym(b"nvmlDeviceGetMemoryInfo\0");
            let p_pow = load_sym(b"nvmlDeviceGetPowerUsage\0");
            let p_clk = load_sym(b"nvmlDeviceGetClockInfo\0");

            Some(Self {
                device,
                get_temp: (!p_temp.is_null()).then(|| std::mem::transmute(p_temp)),
                get_util: (!p_util.is_null()).then(|| std::mem::transmute(p_util)),
                get_mem: (!p_mem.is_null()).then(|| std::mem::transmute(p_mem)),
                get_power: (!p_pow.is_null()).then(|| std::mem::transmute(p_pow)),
                get_clock: (!p_clk.is_null()).then(|| std::mem::transmute(p_clk)),
            })
        }
    }

    fn read(&self) -> (Option<GpuStats>, Option<TempSensor>) {
        let mut temp_c = None;
        let mut busy_pct = None;
        let mut sclk_mhz = None;
        let mut mclk_mhz = None;
        let mut power_w = None;
        let mut vram_used_mb = None;
        let mut vram_total_mb = None;

        unsafe {
            if let Some(f) = self.get_temp {
                let mut t = 0u32;
                // NVML_TEMPERATURE_GPU = 0
                if f(self.device, 0, &mut t) == 0 && t > 0 && t < 150 {
                    temp_c = Some(t as f64);
                }
            }
            if let Some(f) = self.get_util {
                let mut u = NvmlUtilization { gpu: 0, memory: 0 };
                if f(self.device, &mut u) == 0 {
                    busy_pct = Some(u.gpu as u64);
                }
            }
            if let Some(f) = self.get_mem {
                let mut m = NvmlMemory {
                    total: 0,
                    free: 0,
                    used: 0,
                };
                if f(self.device, &mut m) == 0 && m.total > 0 {
                    vram_used_mb = Some((m.used + 524_288) / 1_048_576);
                    vram_total_mb = Some((m.total + 524_288) / 1_048_576);
                }
            }
            if let Some(f) = self.get_power {
                let mut mw = 0u32;
                if f(self.device, &mut mw) == 0 {
                    power_w = Some(round2(mw as f64 / 1000.0));
                }
            }
            if let Some(f) = self.get_clock {
                let mut g = 0u32;
                // NVML_CLOCK_GRAPHICS = 0, NVML_CLOCK_MEM = 2
                if f(self.device, 0, &mut g) == 0 {
                    sclk_mhz = Some(g as u64);
                }
                let mut m = 0u32;
                if f(self.device, 2, &mut m) == 0 {
                    mclk_mhz = Some(m as u64);
                }
            }
        }

        let gpu = GpuStats {
            busy_pct,
            sclk_mhz,
            mclk_mhz,
            temp_c,
            power_w,
            vram_used_mb,
            vram_total_mb,
        };
        let sensor = temp_c.map(|c| TempSensor {
            id: "nvml:gpu".into(),
            chip: "nvidia".into(),
            label: "GPU (NVIDIA)".into(),
            c,
            crit_c: None,
            max_c: None,
        });
        (Some(gpu), sensor)
    }
}

pub struct Collector {
    host_id: String,
    meta: HostMeta,
    sys: System,
    win_cpu: WinCpuReader,
    disks: Disks,
    networks: Networks,
    components: Components,
    nvml: Option<NvmlHandle>,
    lhm_agent: ureq::Agent,
    lhm_next_probe: Instant,
    prev_instant: Instant,
    prev_proc_instant: Instant,
    last_procs: ProcSummary,
    last_disk_io: DiskIo,
}

impl Collector {
    pub fn new(host_override: Option<String>) -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage(),
        );

        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let components = Components::new_with_refreshed_list();

        let hostname = System::host_name()
            .unwrap_or_else(|| "windows".into())
            .to_ascii_lowercase();
        let host_id = host_override.unwrap_or_else(|| hostname.clone());

        let cpu_model = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Windows CPU".into());

        let os = System::long_os_version().unwrap_or_else(|| "Windows".into());
        let kernel = System::kernel_version().unwrap_or_default();
        let ts_ip = detect_tailscale_ip(&networks);
        let cpu_cores = sys.cpus().len().max(1);

        let meta = HostMeta {
            host_id: host_id.clone(),
            hostname,
            os,
            kernel,
            arch: std::env::consts::ARCH.to_string(),
            cpu_model,
            cpu_cores,
            mem_total_bytes: sys.total_memory(),
            tailscale_ip: ts_ip,
        };

        let lhm_agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(120))
            .timeout_read(Duration::from_millis(250))
            .build();
        let now = Instant::now();

        Self {
            host_id,
            meta,
            sys,
            win_cpu: WinCpuReader::new(cpu_cores),
            disks,
            networks,
            components,
            nvml: NvmlHandle::try_load(),
            lhm_agent,
            lhm_next_probe: now,
            prev_instant: now,
            prev_proc_instant: now,
            last_procs: ProcSummary {
                total: 0,
                top_cpu: Vec::new(),
                top_mem: Vec::new(),
            },
            last_disk_io: DiskIo {
                read_bps: 0.0,
                write_bps: 0.0,
            },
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
        let dt = now_inst.duration_since(self.prev_instant).as_secs_f64().max(0.1);
        self.prev_instant = now_inst;

        self.sys.refresh_cpu_frequency();
        self.sys.refresh_memory();
        self.disks.refresh(true);
        self.networks.refresh(true);
        self.components.refresh(true);

        if self.meta.tailscale_ip.is_none() {
            self.meta.tailscale_ip = detect_tailscale_ip(&self.networks);
        }

        // 1. CPU (native Win32 NtQuerySystemInformation for exact usr/sys & per-core %)
        let (cpu_pct, user_pct, sys_pct, per_core) = match self.win_cpu.read() {
            Some(v) => v,
            None => {
                self.sys.refresh_cpu_usage();
                let pct = round1(self.sys.global_cpu_usage() as f64);
                let pc = self
                    .sys
                    .cpus()
                    .iter()
                    .map(|c| round1(c.cpu_usage() as f64))
                    .collect();
                (pct, pct, 0.0, pc)
            }
        };
        let cpus = self.sys.cpus();
        let mut freq_sum = 0u64;
        let mut freq_max = 0u64;
        let mut freq_cnt = 0u64;
        for c in cpus {
            let f = c.frequency();
            if f > 0 {
                freq_sum += f;
                if f > freq_max {
                    freq_max = f;
                }
                freq_cnt += 1;
            }
        }
        let freq_avg_mhz = (freq_cnt > 0).then(|| freq_sum / freq_cnt);
        let freq_max_cur_mhz = (freq_cnt > 0).then_some(freq_max);

        // 2. Memory
        let mem_total = self.sys.total_memory();
        let mem_avail = self.sys.available_memory();
        let mem_used = mem_total.saturating_sub(mem_avail);
        let swap_total = self.sys.total_swap();
        let swap_used = self.sys.used_swap();
        let mem = MemStats {
            total_bytes: mem_total,
            used_bytes: mem_used,
            avail_bytes: mem_avail,
            cached_bytes: 0,
            pct: if mem_total > 0 {
                round1(100.0 * mem_used as f64 / mem_total as f64)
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
        };

        // 3. Temps, Fans, GPU, and live CPU clocks (LHM if available + NVML direct + sysinfo fallback)
        let mut temps: Vec<TempSensor> = Vec::new();
        let mut fans: Vec<FanSensor> = Vec::new();
        let mut gpu: Option<GpuStats> = None;

        // Try LibreHardwareMonitor / OpenHardwareMonitor local JSON if probe window is open
        let mut lhm_ctx = LhmContext::default();
        if now_inst >= self.lhm_next_probe {
            match self.lhm_agent.get("http://127.0.0.1:8085/data.json").call() {
                Ok(resp) => {
                    if let Ok(json) = serde_json::from_reader::<_, Value>(resp.into_reader()) {
                        parse_lhm_tree(&json, "", &mut temps, &mut fans, &mut lhm_ctx);
                    }
                }
                Err(_) => {
                    // Back off for 15s so we pick up LHM promptly once started without spamming
                    self.lhm_next_probe = now_inst + Duration::from_secs(15);
                }
            }
        }

        // Prefer live LHM CPU boost clocks over Windows's static nominal base frequency
        let (freq_avg_mhz, freq_max_cur_mhz) = if !lhm_ctx.cpu_clocks_mhz.is_empty() {
            let sum: f64 = lhm_ctx.cpu_clocks_mhz.iter().sum();
            let avg = (sum / lhm_ctx.cpu_clocks_mhz.len() as f64).round() as u64;
            let max = lhm_ctx
                .cpu_clocks_mhz
                .iter()
                .copied()
                .fold(0.0_f64, f64::max)
                .round() as u64;
            (Some(avg), Some(max))
        } else {
            (freq_avg_mhz, freq_max_cur_mhz)
        };

        // Direct NVIDIA NVML (sub-millisecond, zero subprocess)
        if let Some(ref nvml) = self.nvml {
            let (nv_gpu, nv_temp) = nvml.read();
            gpu = nv_gpu;
            if let Some(t) = nv_temp {
                if !temps.iter().any(|x| {
                    x.chip == "gpu"
                        && (x.label.to_ascii_lowercase().contains("gpu core")
                            || x.label.to_ascii_lowercase().contains("gpu (nvidia)"))
                }) {
                    temps.push(t);
                }
            }
        } else if lhm_ctx.gpu_load.is_some() || lhm_ctx.gpu_power.is_some() {
            let gtemp = temps
                .iter()
                .find(|x| x.chip == "gpu" || x.label.to_ascii_lowercase().contains("gpu"))
                .map(|x| x.c);
            gpu = Some(GpuStats {
                busy_pct: lhm_ctx.gpu_load,
                sclk_mhz: None,
                mclk_mhz: None,
                temp_c: gtemp,
                power_w: lhm_ctx.gpu_power,
                vram_used_mb: None,
                vram_total_mb: None,
            });
        }

        // Fallback to sysinfo Components (ACPI thermal zones, etc.) if we have no sensors yet
        if temps.is_empty() {
            for comp in self.components.list() {
                if let Some(t) = comp.temperature() {
                    if t > 1.0 && t < 150.0 {
                        let lbl = comp.label().to_string();
                        temps.push(TempSensor {
                            id: format!("win:{lbl}"),
                            chip: "thermal".into(),
                            label: lbl,
                            c: round1(t as f64),
                            crit_c: comp.critical().map(|c| round1(c as f64)),
                            max_c: comp.max().map(|m| round1(m as f64)),
                        });
                    }
                }
            }
        }

        // Sort temps so primary CPU -> GPU -> NVMe -> Motherboard appear cleanly in order
        temps.sort_by_key(|t| match t.chip.as_str() {
            "cpu" => 0,
            "gpu" => 1,
            "nvme" => 2,
            "motherboard" => 3,
            _ => 4,
        });

        let key_temps = pick_key_temps(&temps);

        // 4. Battery (via Win32 GetSystemPowerStatus; None on desktop PCs)
        let battery = read_windows_battery();

        // 5. Disks
        let mut disks = Vec::new();
        for d in self.disks.list() {
            let total = d.total_space();
            if total == 0 {
                continue;
            }
            let avail = d.available_space();
            let used = total.saturating_sub(avail);
            let pct = round1(100.0 * used as f64 / total as f64);
            let mount = d.mount_point().to_string_lossy().to_string();
            let dev = d.name().to_string_lossy().to_string();
            disks.push(DiskMount {
                device: if dev.is_empty() { mount.clone() } else { dev },
                mount,
                fstype: d.file_system().to_string_lossy().to_string(),
                total_bytes: total,
                used_bytes: used,
                avail_bytes: avail,
                pct,
            });
        }
        disks.sort_by(|a, b| a.mount.cmp(&b.mount));
        let root_disk_pct = disks
            .iter()
            .find(|d| d.mount.to_ascii_uppercase().starts_with("C:"))
            .or_else(|| disks.first())
            .map(|d| d.pct);

        // 6. Network throughput
        let mut rx_bps = 0.0;
        let mut tx_bps = 0.0;
        let mut ts_rx_bps = 0.0;
        let mut ts_tx_bps = 0.0;
        for (name, data) in self.networks.list() {
            let low = name.to_ascii_lowercase();
            let drx = data.received() as f64 / dt;
            let dtx = data.transmitted() as f64 / dt;
            if low.contains("tailscale") {
                ts_rx_bps += drx;
                ts_tx_bps += dtx;
            } else if !low.contains("loopback")
                && !low.contains("vethernet")
                && !low.contains("wsl")
                && !low.contains("docker")
            {
                rx_bps += drx;
                tx_bps += dtx;
            }
        }

        // 7. Processes & aggregate disk I/O (refresh every ~9s to minimize Win32 overhead)
        let num_cores = self.meta.cpu_cores.max(1) as f64;
        let proc_dt = now_inst.duration_since(self.prev_proc_instant).as_secs_f64().max(0.1);
        let (procs, disk_io) = if self.last_procs.total == 0 || proc_dt >= 8.5 {
            self.sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing()
                    .with_cpu()
                    .with_memory()
                    .with_disk_usage(),
            );
            let mut cpu_list: Vec<(f64, u32, String, u64)> = Vec::new();
            let mut mem_list: Vec<(u64, u32, String)> = Vec::new();
            let mut disk_r_bytes = 0u64;
            let mut disk_w_bytes = 0u64;
            let mut total_procs = 0usize;

            for (pid, proc_) in self.sys.processes() {
                total_procs += 1;
                let pid_u32 = pid.as_u32();
                if pid_u32 == 0 {
                    continue; // System Idle Process
                }
                let du = proc_.disk_usage();
                disk_r_bytes = disk_r_bytes.saturating_add(du.read_bytes);
                disk_w_bytes = disk_w_bytes.saturating_add(du.written_bytes);

                let cpu_u = proc_.cpu_usage() as f64 / num_cores;
                let rss = proc_.memory();
                if cpu_u >= 0.2 {
                    cpu_list.push((
                        cpu_u,
                        pid_u32,
                        proc_.name().to_string_lossy().to_string(),
                        rss,
                    ));
                }
                if rss > 0 {
                    mem_list.push((rss, pid_u32, proc_.name().to_string_lossy().to_string()));
                }
            }

            cpu_list.sort_by(|a, b| b.0.total_cmp(&a.0));
            cpu_list.truncate(8);
            mem_list.sort_by(|a, b| b.0.cmp(&a.0));
            mem_list.truncate(8);

            let p = ProcSummary {
                total: total_procs,
                top_cpu: cpu_list
                    .into_iter()
                    .map(|(pct, pid, name, rss)| ProcCpu {
                        pid,
                        name,
                        cpu_pct: round1(pct),
                        rss_mb: round1(rss as f64 / 1_048_576.0),
                    })
                    .collect(),
                top_mem: mem_list
                    .into_iter()
                    .map(|(rss, pid, name)| ProcMem {
                        pid,
                        name,
                        rss_mb: round1(rss as f64 / 1_048_576.0),
                    })
                    .collect(),
            };
            let dio = DiskIo {
                read_bps: round1(disk_r_bytes as f64 / proc_dt),
                write_bps: round1(disk_w_bytes as f64 / proc_dt),
            };
            self.prev_proc_instant = now_inst;
            self.last_procs = p.clone();
            self.last_disk_io = dio.clone();
            (p, dio)
        } else {
            (self.last_procs.clone(), self.last_disk_io.clone())
        };

        // Windows doesn't have Unix loadavg; report instantaneous normalized CPU load
        let load_est = round2((cpu_pct / 100.0) * num_cores);

        SamplePayload {
            host_id: self.host_id.clone(),
            ts: round2(now_wall),
            meta: self.meta.clone(),
            uptime_s: System::uptime() as f64,
            load: [load_est, load_est, load_est],
            cpu: CpuStats {
                pct: cpu_pct,
                user_pct,
                sys_pct,
                iowait_pct: 0.0,
                per_core,
                freq_avg_mhz,
                freq_max_cur_mhz,
                scaling_max_mhz: None,
                boost: None,
                epp: None,
                governor: None,
            },
            mem,
            temps,
            key_temps,
            fans,
            gpu,
            battery,
            disks,
            root_disk_pct,
            disk_io,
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

fn detect_tailscale_ip(networks: &Networks) -> Option<String> {
    for (_name, data) in networks.list() {
        for ipnet in data.ip_networks() {
            if let IpAddr::V4(v4) = ipnet.addr {
                let oct = v4.octets();
                if oct[0] == 100 && (oct[1] & 0xC0) == 64 {
                    return Some(v4.to_string());
                }
            }
        }
    }
    None
}

fn read_windows_battery() -> Option<BatteryStats> {
    let mut sps = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 255,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: u32::MAX,
        battery_full_life_time: u32::MAX,
    };
    let ok = unsafe { GetSystemPowerStatus(&mut sps) };
    if ok == 0 || (sps.battery_flag & 128) != 0 || sps.battery_life_percent == 255 {
        return None;
    }
    let ac_online = sps.ac_line_status == 1;
    let status = if (sps.battery_flag & 8) != 0 {
        "Charging"
    } else if ac_online && sps.battery_life_percent >= 99 {
        "Full"
    } else if ac_online {
        "AC"
    } else {
        "Discharging"
    };
    let rem_min = (sps.battery_life_time != u32::MAX).then(|| (sps.battery_life_time / 60) as u64);
    Some(BatteryStats {
        name: "BAT".into(),
        status: status.into(),
        pct: Some(sps.battery_life_percent as u64),
        power_w: None,
        wh: None,
        full_wh: None,
        health_pct: None,
        rem_min,
        ac_online,
    })
}

fn parse_lhm_number(s: &str) -> Option<f64> {
    let tok = s.split_whitespace().next()?;
    tok.replace(',', ".").parse::<f64>().ok()
}

#[derive(Default)]
struct LhmContext {
    gpu_load: Option<u64>,
    gpu_power: Option<f64>,
    cpu_clocks_mhz: Vec<f64>,
}

fn is_lhm_group_node(text: &str) -> bool {
    matches!(
        text,
        "Sensor"
            | "Temperatures"
            | "Fans"
            | "Load"
            | "Powers"
            | "Clocks"
            | "Voltages"
            | "Controls"
            | "Data"
            | "Throughput"
            | "Levels"
            | "Factors"
            | "SmallData"
            | "Currents"
            | "Noise"
            | "Energies"
    )
}

fn parse_lhm_tree(
    node: &Value,
    hw_parent: &str,
    temps: &mut Vec<TempSensor>,
    fans: &mut Vec<FanSensor>,
    ctx: &mut LhmContext,
) {
    let text = node.get("Text").and_then(|v| v.as_str()).unwrap_or("");
    let val_str = node.get("Value").and_then(|v| v.as_str()).unwrap_or("");
    let sensor_type = node.get("Type").and_then(|v| v.as_str()).unwrap_or("");
    let sensor_id = node
        .get("SensorId")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let next_parent = if sensor_type.is_empty() && !text.is_empty() && !is_lhm_group_node(text) {
        text
    } else {
        hw_parent
    };

    let sid = sensor_id.to_ascii_lowercase();
    let low = text.to_ascii_lowercase();
    let plow = hw_parent.to_ascii_lowercase();

    if sensor_type == "Temperature" {
        if let Some(c) = parse_lhm_number(val_str) {
            if c > 1.0 && c < 150.0 && temps.len() < 16 {
                let is_gpu = sid.contains("gpu")
                    || low.contains("gpu")
                    || plow.contains("nvidia")
                    || plow.contains("geforce")
                    || plow.contains("radeon");
                let is_cpu = !is_gpu
                    && (sid.starts_with("/amdcpu/")
                        || sid.starts_with("/intelcpu/")
                        || plow.contains("ryzen")
                        || plow.contains("intel")
                        || plow.contains("processor"));
                let is_storage = !is_gpu
                    && !is_cpu
                    && (sid.starts_with("/nvme/")
                        || sid.starts_with("/hdd/")
                        || plow.contains("nvme")
                        || plow.contains("ssd")
                        || low.contains("composite"));
                let is_mobo = !is_gpu && !is_cpu && !is_storage && sid.starts_with("/lpc/");

                if is_cpu {
                    let keep = low.contains("tctl")
                        || low.contains("tdie")
                        || low.contains("package")
                        || low.contains("ccd")
                        || low == "core average"
                        || low == "core max"
                        || low == "soc";
                    if keep {
                        let label = if low.contains("tctl") || low.contains("tdie") {
                            format!("CPU ({text})")
                        } else if !low.contains("cpu") {
                            format!("CPU {text}")
                        } else {
                            text.to_string()
                        };
                        let sensor = TempSensor {
                            id: format!("lhm:{sensor_id}:{text}"),
                            chip: "cpu".into(),
                            label,
                            c: round1(c),
                            crit_c: None,
                            max_c: None,
                        };
                        // Keep primary package / Tctl/Tdie sensor first
                        if low.contains("tctl") || low.contains("package") {
                            temps.insert(0, sensor);
                        } else {
                            temps.push(sensor);
                        }
                    }
                } else if is_gpu {
                    let keep = low.contains("gpu core")
                        || low.contains("hot spot")
                        || low.contains("memory junction")
                        || low == "gpu";
                    if keep {
                        temps.push(TempSensor {
                            id: format!("lhm:{sensor_id}:{text}"),
                            chip: "gpu".into(),
                            label: text.to_string(),
                            c: round1(c),
                            crit_c: None,
                            max_c: None,
                        });
                    }
                } else if is_storage {
                    let keep = low == "temperature"
                        || low.contains("composite")
                        || low == "temperature 1";
                    if keep {
                        let drv = hw_parent.trim();
                        let label = if !drv.is_empty() && !is_lhm_group_node(drv) {
                            format!("Drive ({drv})")
                        } else {
                            format!("Drive ({text})")
                        };
                        temps.push(TempSensor {
                            id: format!("lhm:{sensor_id}:{drv}"),
                            chip: "nvme".into(),
                            label,
                            c: round1(c),
                            crit_c: None,
                            max_c: None,
                        });
                    }
                } else if is_mobo {
                    let keep = low == "motherboard"
                        || low == "system"
                        || low.contains("vrm")
                        || low.contains("mos")
                        || low.contains("chipset")
                        || low.contains("pch")
                        || low == "cpu";
                    if keep {
                        let label = if low == "cpu" {
                            "CPU Socket (Mobo)".to_string()
                        } else {
                            text.to_string()
                        };
                        temps.push(TempSensor {
                            id: format!("lhm:{sensor_id}:{text}"),
                            chip: "motherboard".into(),
                            label,
                            c: round1(c),
                            crit_c: None,
                            max_c: None,
                        });
                    }
                }
            }
        }
    } else if sensor_type == "Fan" {
        if let Some(rpm) = parse_lhm_number(val_str) {
            let is_gpu_fan = sid.contains("gpu") || low.contains("gpu") || plow.contains("nvidia");
            // Skip disconnected 0-RPM motherboard fan headers; keep active fans and GPU fans
            if (rpm > 0.0 || is_gpu_fan) && rpm < 20_000.0 && fans.len() < 10 {
                let label = if is_gpu_fan && !low.contains("gpu") {
                    format!("GPU {text}")
                } else {
                    text.to_string()
                };
                fans.push(FanSensor {
                    id: format!("lhm:fan:{sensor_id}:{text}"),
                    chip: if is_gpu_fan { "gpu" } else { "motherboard" }.into(),
                    label,
                    rpm: rpm.round() as u64,
                });
            }
        }
    } else if sensor_type == "Clock" {
        if (sid.starts_with("/amdcpu/") || sid.starts_with("/intelcpu/"))
            && low.contains("core")
            && !low.contains("bus")
        {
            if let Some(mhz) = parse_lhm_number(val_str) {
                if mhz > 200.0 && mhz < 10_000.0 {
                    ctx.cpu_clocks_mhz.push(mhz);
                }
            }
        }
    } else if sensor_type == "Load" && text.eq_ignore_ascii_case("GPU Core") && ctx.gpu_load.is_none() {
        if let Some(v) = parse_lhm_number(val_str) {
            ctx.gpu_load = Some(v.round() as u64);
        }
    } else if sensor_type == "Power"
        && (sid.contains("gpu") || low.contains("gpu"))
        && ctx.gpu_power.is_none()
    {
        if let Some(w) = parse_lhm_number(val_str) {
            ctx.gpu_power = Some(round2(w));
        }
    }

    if let Some(children) = node.get("Children").and_then(|v| v.as_array()) {
        for ch in children {
            parse_lhm_tree(ch, next_parent, temps, fans, ctx);
        }
    }
}
