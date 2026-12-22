mod actions;
#[cfg(test)]
mod architecture;
#[cfg(test)]
mod traces;
mod apps;
mod assets;
mod config;
mod controller;
mod fuzzy;
mod levels;
mod layout;
mod math;
mod motion;
mod niri;
mod preferences;
mod presentation;
mod qs_ipc;
mod render;
#[cfg(feature = "render-test")]
mod render_test;
#[cfg(feature = "render-test")]
mod reliability;
#[cfg(feature = "render-test")]
mod visual_test;
mod sources;
mod state;
mod system;
mod wayland;

use crate::config::AppConfig;
use serde_json::json;
use std::env;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

fn runtime_sock(name: &str) -> PathBuf {
    let dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(dir).join(name)
}

fn send_daemon_cmd(cmd: &str, prefix: &str) -> Result<(), String> {
    let sock = env::var("DASI_LAUNCHER_SOCK")
        .map(PathBuf::from)
        .unwrap_or_else(|_| runtime_sock("dasi-launcher.sock"));
    let mut stream = UnixStream::connect(&sock)
        .map_err(|e| format!("cannot connect to {}: {e}", sock.display()))?;
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    let payload = json!({ "cmd": cmd, "prefix": prefix }).to_string() + "\n";
    stream
        .write_all(payload.as_bytes())
        .map_err(|e| format!("write failed: {e}"))?;
    Ok(())
}

fn run_qs_cli(args: &[String]) -> ExitCode {
    if args.len() < 2 {
        eprintln!("usage: dasi-launcher qs <target> <fn> [args...]");
        return ExitCode::from(2);
    }
    let target = &args[0];
    let func = &args[1];
    let rest: Vec<&str> = args[2..].iter().map(String::as_str).collect();
    let sock = env::var("DASI_QS_SOCK")
        .map(PathBuf::from)
        .unwrap_or_else(|_| runtime_sock("dasi-qs.sock"));

    match qs_ipc::call_qs(&sock, target, func, &rest) {
        Ok(resp) => {
            if !resp.is_empty() && resp != "ok" {
                println!("{resp}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("dasi-launcher qs: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return match send_daemon_cmd("toggle", "") {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("dasi-launcher: {e}");
                ExitCode::FAILURE
            }
        };
    }

    // Ultra-fast CLI dispatch paths: exit in <0.5ms without loading fonts/apps/Wayland!
    match args[0].as_str() {
        "toggle" | "open" | "close" => {
            let prefix = args.get(1).map(String::as_str).unwrap_or("");
            match send_daemon_cmd(&args[0], prefix) {
                Ok(()) => return ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("dasi-launcher: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "qs" => return run_qs_cli(&args[1..]),
        "daemon" => {
            let cfg = AppConfig::load();
            if let Err(e) = wayland::run_daemon(cfg) {
                eprintln!("dasi-launcher daemon error: {e}");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
        #[cfg(feature = "render-test")]
        "render-test" => {
            let out_dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp/dasi-render-test"));
            if let Err(e) = render_test::run_render_test(&out_dir) {
                eprintln!("render-test failed: {e}");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
        #[cfg(not(feature = "render-test"))]
        "render-test" => {
            eprintln!("dasi-launcher was built without the `render-test` feature");
            return ExitCode::from(2);
        }
        "-h" | "--help" | "help" => {
            println!(
                "dasi-launcher — sub-millisecond Wayland launcher & fast Quickshell IPC\n\
                 \n\
                 Usage:\n\
                 \x20 dasi-launcher daemon                 Run resident Wayland daemon\n\
                 \x20 dasi-launcher toggle [prefix]        Toggle launcher (or switch mode)\n\
                 \x20 dasi-launcher open [prefix]          Open launcher with optional prefix\n\
                 \x20 dasi-launcher close                  Close launcher\n\
                 \x20 dasi-launcher qs <target> <fn> [...] Fast Unix-socket IPC to Quickshell\n\
                 \x20 dasi-launcher render-test <dir>      Run logic checks, benchmark & PNG renders"
            );
            return ExitCode::SUCCESS;
        }
        other => {
            eprintln!("unknown subcommand: {other}");
            return ExitCode::from(2);
        }
    }
}
