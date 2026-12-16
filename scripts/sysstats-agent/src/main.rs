#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod model;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Collector;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows::Collector;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static STOP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
fn install_signal_handlers() {
    extern "C" fn handle_sig(_: libc::c_int) {
        STOP.store(true, Ordering::Relaxed);
    }
    unsafe {
        libc::signal(libc::SIGTERM, handle_sig as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, handle_sig as *const () as libc::sighandler_t);
    }
}

#[cfg(windows)]
fn install_signal_handlers() {
    // Attach to parent console when invoked manually from PowerShell/cmd,
    // while staying completely silent (no console window) under Task Scheduler.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    unsafe {
        AttachConsole(u32::MAX); // ATTACH_PARENT_PROCESS
    }
}

struct Config {
    hub: String,
    host: Option<String>,
    token_file: PathBuf,
    interval_ac: f64,
    interval_bat: f64,
    once: bool,
}

fn default_token_file() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(base) = env::var("LOCALAPPDATA") {
            return PathBuf::from(base).join("sysstats").join("token");
        }
        if let Ok(home) = env::var("USERPROFILE") {
            return PathBuf::from(home).join(".config").join("sysstats").join("token");
        }
        PathBuf::from("token")
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("sysstats").join("token");
        }
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home).join(".config").join("sysstats").join("token");
        }
        PathBuf::from("/etc/sysstats/token")
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = env::var("HOME").or_else(|_| env::var("USERPROFILE")) {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

fn parse_args() -> Config {
    let mut cfg = Config {
        hub: env::var("SYSSTATS_HUB")
            .unwrap_or_else(|_| "https://aeza.taila93728.ts.net:8787".into()),
        host: env::var("SYSSTATS_HOST").ok().filter(|s| !s.is_empty()),
        token_file: env::var("SYSSTATS_TOKEN_FILE")
            .ok()
            .filter(|s| !s.is_empty())
            .map(|s| expand_tilde(&s))
            .unwrap_or_else(default_token_file),
        interval_ac: env::var("SYSSTATS_INTERVAL_AC")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3.0),
        interval_bat: env::var("SYSSTATS_INTERVAL_BAT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(10.0),
        once: false,
    };

    let mut it = env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--hub" => {
                if let Some(v) = it.next() {
                    cfg.hub = v;
                }
            }
            "--host" => {
                if let Some(v) = it.next() {
                    cfg.host = Some(v);
                }
            }
            "--token-file" => {
                if let Some(v) = it.next() {
                    cfg.token_file = expand_tilde(&v);
                }
            }
            "--interval-ac" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    cfg.interval_ac = v;
                }
            }
            "--interval-bat" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    cfg.interval_bat = v;
                }
            }
            "--once" => {
                cfg.once = true;
            }
            "-h" | "--help" => {
                println!(
                    "sysstats-agent [OPTIONS]\n  \
                     --hub <URL>           Hub base URL (default: https://aeza.taila93728.ts.net:8787)\n  \
                     --host <NAME>         Override reported host ID\n  \
                     --token-file <PATH>   Path to bearer token file\n  \
                     --interval-ac <SEC>   Poll interval on AC power (default: 3)\n  \
                     --interval-bat <SEC>  Poll interval on battery (default: 10)\n  \
                     --once                Print one JSON sample and exit"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    cfg
}

fn load_token(token_file: &PathBuf) -> String {
    if let Ok(t) = env::var("SYSSTATS_TOKEN") {
        let trimmed = t.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Ok(t) = fs::read_to_string(token_file) {
        return t.trim().to_string();
    }
    String::new()
}

fn main() {
    install_signal_handlers();
    let cfg = parse_args();
    let mut collector = Collector::new(cfg.host);

    if cfg.once {
        thread::sleep(Duration::from_millis(500));
        let sample = collector.collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&sample).unwrap_or_else(|_| "{}".into())
        );
        return;
    }

    let ingest_url = format!("{}/api/ingest", cfg.hub.trim_end_matches('/'));
    let mut token = load_token(&cfg.token_file);
    let mut auth_header = if token.is_empty() {
        String::new()
    } else {
        format!("Bearer {token}")
    };

    // Persistent HTTP/1.1 connection pool: keeps a single TLS socket open to the hub
    // instead of doing a fresh TLS handshake on every push.
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout_write(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(5))
        .max_idle_connections_per_host(1)
        .user_agent("sysstats-agent-rs/0.1")
        .build();

    println!(
        "[sysstats-agent] started host={} hub={} interval={}s(AC)/{}s(BAT)",
        collector.host_id(),
        ingest_url,
        cfg.interval_ac,
        cfg.interval_bat
    );

    thread::sleep(Duration::from_secs(1));

    let mut json_buf: Vec<u8> = Vec::with_capacity(8192);
    let mut consecutive_failures: u32 = 0;

    while !STOP.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let sample = collector.collect();
        let on_battery = sample
            .battery
            .as_ref()
            .map(|b| !b.ac_online)
            .unwrap_or(false);
        let base_interval = if on_battery {
            cfg.interval_bat
        } else {
            cfg.interval_ac
        };

        if auth_header.is_empty() {
            token = load_token(&cfg.token_file);
            if !token.is_empty() {
                auth_header = format!("Bearer {token}");
            }
        }

        json_buf.clear();
        let push_res: Result<(), String> = match serde_json::to_writer(&mut json_buf, &sample) {
            Ok(()) => {
                let mut req = agent
                    .post(&ingest_url)
                    .set("Content-Type", "application/json");
                if !auth_header.is_empty() {
                    req = req.set("Authorization", &auth_header);
                }
                req.send_bytes(&json_buf)
                    .map(|resp| {
                        // Drain small response body so ureq returns the socket to the keep-alive pool
                        let _ = resp.into_string();
                    })
                    .map_err(|e| e.to_string())
            }
            Err(e) => Err(format!("serialize failed: {e}")),
        };

        let wait_s = match push_res {
            Ok(()) => {
                if consecutive_failures > 0 {
                    println!(
                        "[sysstats-agent] reconnected after {} failed push(es)",
                        consecutive_failures
                    );
                }
                consecutive_failures = 0;
                base_interval
            }
            Err(err) => {
                consecutive_failures = consecutive_failures.saturating_add(1);
                if consecutive_failures == 1 || consecutive_failures % 20 == 0 {
                    eprintln!(
                        "[sysstats-agent] push failed ({}): {}",
                        consecutive_failures, err
                    );
                }
                (2.0 * consecutive_failures.min(15) as f64)
                    .max(base_interval)
                    .min(30.0)
            }
        };

        let elapsed = t0.elapsed().as_secs_f64();
        let remaining = (wait_s - elapsed).max(0.2);
        let deadline = Instant::now() + Duration::from_secs_f64(remaining);
        while !STOP.load(Ordering::Relaxed) {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            thread::sleep((deadline - now).min(Duration::from_millis(250)));
        }
    }

    println!("[sysstats-agent] stopped cleanly");
}
