use crate::assets::{DecodedImage, decode_png_bytes};
use crate::config::AppConfig;
use crate::niri::NiriState;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct EmojiEntry {
    pub ch: String,
    pub name_lower: String,
    pub pretty: String,
}

#[derive(PartialEq, Clone, Debug)]
pub struct TmuxEntry {
    pub is_session: bool,
    pub name: String,
    pub session_name: String,
    pub detail: String,
    pub path: String,
    pub window_id: Option<u64>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct SshEntry {
    pub is_tailnet: bool,
    pub online: bool,
    pub name: String,
    pub host: String,
    pub copy_value: String,
    pub detail: String,
}

#[derive(PartialEq, Clone, Debug)]
pub struct RexEntry {
    pub session_id: String,
    pub label: String,
    pub host_label: String,
    pub endpoint: Option<String>,
    pub is_local: bool,
}

#[derive(PartialEq, Clone, Debug)]
pub struct RexHost {
    pub label: String,
    pub endpoint: Option<String>,
    pub reachable: Option<bool>,
    pub is_local: bool,
}

pub fn load_emojis(path: &Path) -> Vec<EmojiEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(2000);
    for line in raw.lines() {
        if let Some((ch, name)) = line.split_once('\t') {
            let name_lower = name.trim().to_lowercase();
            let mut chars = name_lower.chars();
            let pretty = match chars.next() {
                Some(c) => c.to_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            };
            out.push(EmojiEntry {
                ch: ch.to_string(),
                name_lower,
                pretty,
            });
        }
    }
    out
}

pub fn probe_cliphist(cliphist_bin: &str) -> Vec<String> {
    let Ok(out) = crate::system::output(cliphist_bin, &["list"]) else { return Vec::new() };
    String::from_utf8_lossy(&out)
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Decode full entries, not the truncated previews, in marking order.
/// Do not replace the clipboard if any entry is unavailable or binary.
pub fn copy_clips(cfg: &AppConfig, ids: &[String]) -> Result<(), ()> {
    if ids.is_empty() { return Err(()); }
    let mut text = String::new();
    for (i, id) in ids.iter().enumerate() {
        let bytes = crate::system::clip_command(&cfg.cliphist_bin, "decode", id)?;
        if bytes.contains(&0) { return Err(()); }
        if i > 0 { text.push('\n'); }
        text.push_str(std::str::from_utf8(&bytes).map_err(|_| ())?);
    }
    copy_bytes(&cfg.wl_copy_bin, text.into_bytes())
}

pub fn copy_bytes(bin: &str, data: Vec<u8>) -> Result<(), ()> {
    use std::{io::Write, thread, time::{Instant, Duration}};
    if data.is_empty() { return Err(()); }
    let mut child = Command::new(bin).stdin(Stdio::piped()).stdout(Stdio::null())
        .stderr(Stdio::null()).spawn().map_err(|_| ())?;
    let mut stdin = child.stdin.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || { let _ = tx.send(stdin.write_all(&data)); });
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => return if status.success() && matches!(rx.recv_timeout(deadline.saturating_duration_since(Instant::now())), Ok(Ok(()))) { Ok(()) } else { Err(()) },
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(())
}

pub fn append_note(path: &Path, note: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("- {note}\n").as_bytes())
}

pub fn decode_clip_thumb(
    cfg: &AppConfig,
    clip_id: &str,
    format: &str,
    preview: bool,
) -> Option<DecodedImage> {
    // Full sheet at 2×: the clipboard image slot is 427 × 230 logical pixels.
    let (width, height) = if preview { (854, 460) } else { (72, 72) };
    let geometry = format!("{width}x{height}>");
    let child = Command::new("sh")
        .args([
            "-c",
            r#"printf "%s" "$1" | "$2" decode | "$3" -limit time 3 -limit disk 0 "$4:-[0]" -filter Lanczos -resize "$5" -strip -depth 8 -define png:compression-level=1 png:-"#,
            "sh",
            clip_id,
            &cfg.cliphist_bin,
            &cfg.magick_bin,
            format,
            &geometry,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    decode_png_bytes(&out.stdout, width, height)
}

fn terminal_for_client(
    mut pid: Option<i32>,
    parents: &HashMap<i32, i32>,
    niri: &NiriState,
) -> Option<u64> {
    for _ in 0..16 {
        let cur = pid?;
        let matches: Vec<u64> = niri
            .windows
            .values()
            .filter(|w| {
                w.pid == Some(cur) && w.app_id.as_deref() == Some("com.mitchellh.ghostty")
            })
            .map(|w| w.id)
            .collect();
        if !matches.is_empty() {
            return if matches.len() == 1 {
                Some(matches[0])
            } else {
                None
            };
        }
        pid = parents.get(&cur).copied();
    }
    None
}

pub fn probe_tmux(niri: &NiriState) -> Vec<TmuxEntry> {
    let home = env::var("HOME").unwrap_or_default();
    let mut clients: HashMap<String, i32> = HashMap::new();
    if let Ok(out) = Command::new("tmux")
        .args(["list-clients", "-F", "#{session_name}\t#{client_pid}"])
        .output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some((sess, pid_s)) = line.split_once('\t')
                && let Ok(pid) = pid_s.trim().parse::<i32>()
            {
                clients.insert(sess.to_string(), pid);
            }
        }
    }

    let mut parents: HashMap<i32, i32> = HashMap::new();
    if !clients.is_empty()
        && let Ok(out) = Command::new("ps").args(["-eo", "pid=,ppid="]).output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let mut it = line.split_whitespace();
            if let (Some(p), Some(pp)) = (it.next(), it.next())
                && let (Ok(pid), Ok(ppid)) = (p.parse::<i32>(), pp.parse::<i32>())
            {
                parents.insert(pid, ppid);
            }
        }
    }

    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Ok(res) = Command::new("tmux")
        .args([
            "list-sessions",
            "-F",
            "#{session_name}\t#{session_windows}w\t#{session_path}",
        ])
        .output()
        && res.status.success()
    {
        for line in String::from_utf8_lossy(&res.stdout).lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.is_empty() || parts[0].is_empty() {
                continue;
            }
            let name = parts[0].to_string();
            let wins = parts.get(1).copied().unwrap_or("");
            let path = parts.get(2).copied().unwrap_or("");
            let short_path = if !home.is_empty() && path.starts_with(&home) {
                format!("~{}", &path[home.len()..])
            } else {
                path.to_string()
            };
            let detail = match (wins.is_empty(), short_path.is_empty()) {
                (false, false) => format!("{wins} · {short_path}"),
                (false, true) => wins.to_string(),
                (true, false) => short_path,
                (true, true) => String::new(),
            };
            let window_id = terminal_for_client(clients.get(&name).copied(), &parents, niri);
            seen.insert(name.clone());
            out.push(TmuxEntry {
                is_session: true,
                session_name: name.clone(),
                name,
                detail,
                path: path.to_string(),
                window_id,
            });
        }
    }

    #[derive(serde::Deserialize)]
    struct Project {
        name: String,
        path: String,
    }
    let projects = Command::new("project-index")
        .output()
        .ok()
        .filter(|r| r.status.success())
        .and_then(|r| serde_json::from_slice::<Vec<Project>>(&r.stdout).ok())
        .unwrap_or_default();
    for Project { name, path } in projects {
        if seen.contains(&name) {
            continue;
        }
        let detail = if !home.is_empty() && path.starts_with(&home) {
            format!("~{}", &path[home.len()..])
        } else {
            path.clone()
        };
        out.push(TmuxEntry {
            is_session: false,
            session_name: name.clone(),
            name,
            detail,
            path,
            window_id: None,
        });
    }

    out
}

pub fn probe_ssh() -> Vec<SshEntry> {
    let home = env::var("HOME").unwrap_or_default();
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for rel in [".ssh/config", ".ssh/hosts", ".ssh/config.local"] {
        let path = format!("{home}/{rel}");
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed
                .strip_prefix("Host ")
                .or_else(|| trimmed.strip_prefix("Host\t"))
            {
                for host in rest.split_whitespace() {
                    if host.contains('*') || host.contains('?') || host.starts_with('!') {
                        continue;
                    }
                    if seen.insert(host.to_string()) {
                        out.push(SshEntry {
                            is_tailnet: false,
                            online: false,
                            name: host.to_string(),
                            host: host.to_string(),
                            copy_value: host.to_string(),
                            detail: "ssh config".to_string(),
                        });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));

    if let Ok(res) = Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        && res.status.success()
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&res.stdout)
        && let Some(peers) = val.get("Peer").and_then(|p| p.as_object())
    {
        let mut t_entries = Vec::new();
        for peer in peers.values() {
            let Some(name) = peer.get("HostName").and_then(|v| v.as_str()) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let ip = peer
                .get("TailscaleIPs")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let online = peer.get("Online").and_then(|v| v.as_bool()).unwrap_or(false);
            let host = if ip.is_empty() { name } else { ip };
            t_entries.push(SshEntry {
                is_tailnet: true,
                online,
                name: name.to_string(),
                host: host.to_string(),
                copy_value: host.to_string(),
                detail: if ip.is_empty() {
                    "tailnet".to_string()
                } else {
                    ip.to_string()
                },
            });
        }
        t_entries.sort_by(|a, b| a.name.cmp(&b.name));
        out.extend(t_entries);
    }

    out
}

fn parse_rex_sessions(
    raw: &[u8],
    host_label: &str,
    endpoint: Option<&str>,
    is_local: bool,
) -> Option<Vec<RexEntry>> {
    let val = serde_json::from_slice::<serde_json::Value>(raw).ok()?;
    let list = val.get("sessions")?.as_array()?;
    let mut out = Vec::with_capacity(list.len());
    for row in list {
        let Some(session_id) = row.get("session_id").and_then(|v| v.as_str()) else {
            continue;
        };
        if session_id.is_empty() {
            continue;
        }
        let label = row
            .get("label")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(session_id);
        out.push(RexEntry {
            session_id: session_id.to_string(),
            label: label.to_string(),
            host_label: host_label.to_string(),
            endpoint: endpoint.map(str::to_string),
            is_local,
        });
    }
    Some(out)
}

pub fn rex_deep_link(endpoint: &str, session_id: &str) -> String {
    fn enc(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                out.push('%');
                out.push(char::from_digit((b >> 4) as u32, 16).unwrap().to_ascii_uppercase());
                out.push(char::from_digit((b & 0x0f) as u32, 16).unwrap().to_ascii_uppercase());
            }
        }
        out
    }
    format!("rex://session?host={}&session={}", enc(endpoint), enc(session_id))
}

pub fn probe_rex_local(rex_bin: &str) -> (Vec<RexEntry>, Vec<RexHost>) {
    let mut local_endpoint: Option<String> = None;
    let mut remote_hosts: Vec<RexHost> = Vec::new();
    let mut seen: HashSet<String> = HashSet::from(["local".to_string()]);
    if let Ok(res) = Command::new(rex_bin)
        .args([
            "--autostart=false",
            "--timeout",
            "2s",
            "hosts",
            "list",
            "--json",
        ])
        .output()
        && res.status.success()
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&res.stdout)
    {
        local_endpoint = val
            .get("home")
            .and_then(|h| h.get("endpoint"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(list) = val.get("hosts").and_then(|v| v.as_array()) {
            for item in list {
                let Some(host) = item.get("host") else {
                    continue;
                };
                let Some(label) = host
                    .get("label")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if !seen.insert(label.to_string()) {
                    continue;
                }
                let endpoint = host
                    .get("endpoints")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                remote_hosts.push(RexHost {
                    label: label.to_string(),
                    endpoint,
                    reachable: None,
                    is_local: false,
                });
            }
        }
    }

    let ls = Command::new(rex_bin)
        .args(["--autostart=false", "--timeout", "2s", "ls", "--json"])
        .output()
        .ok()
        .filter(|r| r.status.success())
        .and_then(|r| parse_rex_sessions(&r.stdout, "local", local_endpoint.as_deref(), true));
    let local_ok = ls.is_some();
    let sessions = ls.unwrap_or_default();

    let mut hosts = vec![RexHost {
        label: "local".to_string(),
        endpoint: local_endpoint,
        reachable: Some(local_ok),
        is_local: true,
    }];
    hosts.extend(remote_hosts);
    (sessions, hosts)
}

pub fn probe_rex_remote(rex_bin: &str, host: &RexHost) -> (Vec<RexEntry>, bool) {
    let res = match Command::new(rex_bin)
        .args([
            "--autostart=false",
            "--timeout",
            "8s",
            "-S",
            &host.label,
            "ls",
            "--json",
        ])
        .output()
    {
        Ok(res) => res,
        Err(err) => {
            eprintln!("rex remote probe ({}) spawn failed: {err}", host.label);
            return (Vec::new(), false);
        }
    };
    if !res.status.success() {
        let stderr = String::from_utf8_lossy(&res.stderr);
        eprintln!(
            "rex remote probe ({}) failed ({}): {}",
            host.label,
            res.status,
            stderr.trim()
        );
        return (Vec::new(), false);
    }
    match parse_rex_sessions(&res.stdout, &host.label, host.endpoint.as_deref(), false) {
        Some(sessions) => (sessions, true),
        None => {
            eprintln!("rex remote probe ({}) returned unparseable JSON", host.label);
            (Vec::new(), false)
        }
    }
}

pub fn create_rex_session(rex_bin: &str, label: &str, server: Option<&str>) -> Option<String> {
    let mut cmd = Command::new(rex_bin);
    cmd.args(["--autostart=false", "--timeout", "8s"]);
    if let Some(host) = server {
        cmd.args(["-S", host]);
    }
    cmd.args(["session", "new"]);
    if !label.is_empty() {
        cmd.arg(label);
    }
    cmd.arg("--json");
    let res = cmd.output().ok()?;
    if !res.status.success() {
        let stderr = String::from_utf8_lossy(&res.stderr);
        eprintln!("rex session new failed ({}): {}", res.status, stderr.trim());
        return None;
    }
    let val = serde_json::from_slice::<serde_json::Value>(&res.stdout).ok()?;
    val.get("session_id")
        .or_else(|| val.get("session").and_then(|s| s.get("session_id")))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn kill_rex_session(rex_bin: &str, session_id: &str, server: Option<&str>) -> bool {
    let mut cmd = Command::new(rex_bin);
    cmd.args(["--autostart=false", "--timeout", "5s"]);
    if let Some(host) = server {
        cmd.args(["-S", host]);
    }
    cmd.args(["kill", session_id]);
    cmd.stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[derive(PartialEq, Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    pub name_lower: String,
    pub rel_path: String,
    pub rel_path_lower: String,
    pub parent_rel: String,
    pub abs_path: String,
    pub is_dir: bool,
    pub is_text: bool,
    pub ext: String,
    pub ext_lower: String,
    pub depth: u16,
}

impl FileEntry {
    pub fn new(
        name: String,
        rel_path: String,
        parent_rel: String,
        abs_path: String,
        is_dir: bool,
        is_text: bool,
        ext: String,
    ) -> Self {
        let name_lower = name.to_lowercase();
        let rel_path_lower = rel_path.to_lowercase();
        let ext_lower = ext.to_ascii_lowercase();
        let depth = rel_path.bytes().filter(|&b| b == b'/').count().min(u16::MAX as usize) as u16;
        Self {
            name,
            name_lower,
            rel_path,
            rel_path_lower,
            parent_rel,
            abs_path,
            is_dir,
            is_text,
            ext,
            ext_lower,
            depth,
        }
    }
}

#[derive(Clone, Debug)]
pub enum PreviewInfo {
    Dimensions(u32, u32),
    PdfFirstPage,
}

#[derive(Clone, Debug)]
pub enum FilePreviewContent {
    Unavailable,
    Text {
        lines: Vec<String>,
        total_bytes: u64,
        #[allow(dead_code)]
        truncated: bool,
    },
    Directory {
        entries: Vec<(String, bool)>,
        total_count: usize,
    },
    Image {
        img: DecodedImage,
        info: PreviewInfo,
        total_bytes: u64,
    },
    Binary {
        kind: String,
        total_bytes: u64,
    },
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else if val >= 100.0 {
        format!("{val:.0} {}", UNITS[idx])
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

pub fn is_text_file(name: &str, ext: &str) -> bool {
    let lower_ext = ext.to_ascii_lowercase();
    if matches!(
        lower_ext.as_str(),
        "rs" | "nix"
            | "toml"
            | "json"
            | "jsonc"
            | "yaml"
            | "yml"
            | "md"
            | "markdown"
            | "txt"
            | "sh"
            | "bash"
            | "zsh"
            | "fish"
            | "py"
            | "js"
            | "jsx"
            | "ts"
            | "tsx"
            | "mjs"
            | "cjs"
            | "lua"
            | "vim"
            | "c"
            | "h"
            | "cc"
            | "cpp"
            | "hpp"
            | "go"
            | "zig"
            | "java"
            | "kt"
            | "rb"
            | "php"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "xml"
            | "svg"
            | "qml"
            | "conf"
            | "cfg"
            | "ini"
            | "env"
            | "kdl"
            | "sql"
            | "csv"
            | "log"
            | "lock"
            | "gitignore"
            | "editorconfig"
            | "frag"
            | "vert"
            | "glsl"
    ) {
        return true;
    }
    let lower_name = name.to_ascii_lowercase();
    matches!(
        lower_name.as_str(),
        "justfile"
            | "makefile"
            | "dockerfile"
            | "readme"
            | "license"
            | "flake.lock"
            | ".bashrc"
            | ".zshrc"
            | ".profile"
            | ".gitconfig"
            | ".tmux.conf"
    )
}

fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
}

fn build_file_entry(abs: &str, home: &str, is_dir: bool) -> Option<FileEntry> {
    let clean = abs.trim_end_matches('/');
    if clean.is_empty() {
        return None;
    }
    let path = Path::new(clean);
    let name = path.file_name()?.to_string_lossy().to_string();
    let rel_path = if !home.is_empty() && clean.starts_with(home) {
        format!("~{}", &clean[home.len()..])
    } else {
        clean.to_string()
    };
    let parent_rel = path
        .parent()
        .map(|p| {
            let ps = p.to_string_lossy();
            if !home.is_empty() && ps.starts_with(home) {
                let tail = &ps[home.len()..];
                if tail.is_empty() {
                    "~".to_string()
                } else {
                    format!("~{tail}")
                }
            } else {
                ps.to_string()
            }
        })
        .unwrap_or_default();
    let ext = if is_dir {
        String::new()
    } else {
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    };
    let is_text = !is_dir && is_text_file(&name, &ext);
    Some(FileEntry::new(
        name,
        rel_path,
        parent_rel,
        clean.to_string(),
        is_dir,
        is_text,
        ext,
    ))
}

fn run_fd_scan(fd_bin: &str, root: &str, max_depth: &str, max_results: &str) -> Vec<String> {
    let Ok(out) = Command::new(fd_bin)
        .args([
            "--color=never",
            "--max-depth",
            max_depth,
            "--max-results",
            max_results,
            "--exclude",
            ".git",
            "--exclude",
            "node_modules",
            "--exclude",
            "target",
            "--exclude",
            ".venv",
            "--exclude",
            "__pycache__",
            "--exclude",
            "dist",
            "--exclude",
            "build",
            "--exclude",
            ".cache",
            ".",
            root,
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn probe_files(fd_bin: &str) -> Vec<FileEntry> {
    let home = env::var("HOME").unwrap_or_default();
    if home.is_empty() {
        return Vec::new();
    }

    let dotfiles = format!("{home}/.dotfiles");
    let has_dotfiles = Path::new(&dotfiles).is_dir();
    let (dot_paths, home_paths) = std::thread::scope(|s| {
        let dot_handle = has_dotfiles
            .then(|| s.spawn(|| run_fd_scan(fd_bin, &dotfiles, "5", "1000")));
        let home_paths = run_fd_scan(fd_bin, &home, "5", "3000");
        let dot_paths = dot_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        (dot_paths, home_paths)
    });
    let mut raw_paths = Vec::with_capacity(dot_paths.len() + home_paths.len());
    raw_paths.extend(dot_paths);
    raw_paths.extend(home_paths);

    // Fallback when fd is unavailable: bounded shallow scan of $HOME + ~/.dotfiles.
    if raw_paths.is_empty() {
        let mut stack = vec![(Path::new(&home).to_path_buf(), 0usize)];
        if has_dotfiles {
            stack.push((Path::new(&dotfiles).to_path_buf(), 0usize));
        }
        while let Some((dir, depth)) = stack.pop() {
            if depth >= 3 || raw_paths.len() >= 1500 {
                continue;
            }
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.')
                    || matches!(name.as_str(), "node_modules" | "target" | ".venv")
                {
                    continue;
                }
                let p = entry.path();
                let is_dir = p.is_dir();
                let mut s = p.to_string_lossy().to_string();
                if is_dir {
                    s.push('/');
                    stack.push((p, depth + 1));
                }
                raw_paths.push(s);
            }
        }
    }

    let mut seen = HashSet::with_capacity(raw_paths.len());
    let mut out = Vec::with_capacity(raw_paths.len());
    for raw in raw_paths {
        let is_dir = raw.ends_with('/') || Path::new(&raw).is_dir();
        let clean = raw.trim_end_matches('/');
        if !seen.insert(clean.to_string()) {
            continue;
        }
        if let Some(entry) = build_file_entry(clean, &home, is_dir) {
            out.push(entry);
        }
    }
    out
}

pub fn read_file_preview(cfg: &AppConfig, abs_path: &str) -> Option<FilePreviewContent> {
    let path = Path::new(abs_path);
    let meta = fs::metadata(path).ok()?;
    if meta.is_dir() {
        let mut all: Vec<(String, bool)> = fs::read_dir(path).ok()?
            .flatten()
            .map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                (name, is_dir)
            })
            .collect();
        let total_count = all.len();
        all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        let entries = all.into_iter().take(96).collect();
        return Some(FilePreviewContent::Directory {
            entries,
            total_count,
        });
    }

    let total_bytes = meta.len();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "pdf" && meta.is_file() {
        // Render into the existing bounded image cache without writing document data to disk.
        let page = Command::new("timeout")
            .args(["-k", "1s", "3s", &cfg.pdftocairo_bin])
            .args(["-png", "-singlefile", "-scale-to", "672", abs_path, "-"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| decode_png_bytes(&o.stdout, 672, 552));
        return Some(match page {
            Some(img) => FilePreviewContent::Image {
                img,
                info: PreviewInfo::PdfFirstPage,
                total_bytes,
            },
            None => FilePreviewContent::Binary {
                kind: "PDF preview unavailable".into(),
                total_bytes,
            },
        });
    }

    if is_image_ext(&ext) && total_bytes <= 25 * 1024 * 1024 {
        // Match the file pane at 2×. Resize once with a low-pass filter, including
        // for PNG screenshots (the icon decoder's bilinear pass loses fine text).
        let (width, height) = (672, 552);
        let geometry = format!("{width}x{height}>");
        let image = Command::new(&cfg.magick_bin)
            .args([
                "-limit", "time", "3", "-limit", "disk", "0",
                &format!("{abs_path}[0]"), "-auto-orient",
                // Prefix the PNG stream with the original, display-oriented size.
                "-format", "%w %h\n", "-write", "info:-",
                "-filter", "Lanczos", "-resize", &geometry,
                "-strip", "-depth", "8", "-define", "png:compression-level=1", "png:-",
            ])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let newline = o.stdout.iter().position(|&b| b == b'\n')?;
                let header = std::str::from_utf8(&o.stdout[..newline]).ok()?;
                let (w, h) = header.split_once(' ')?;
                let dimensions = (w.parse().ok()?, h.parse().ok()?);
                let img = decode_png_bytes(&o.stdout[newline + 1..], width, height)?;
                Some((img, dimensions))
            })
            .or_else(|| {
                // Keep PNG previews available without ImageMagick.
                if ext != "png" { return None; }
                let bytes = fs::read(path).ok()?;
                let mut decoder = png::Decoder::new(bytes.as_slice());
                let info = decoder.read_header_info().ok()?;
                Some((decode_png_bytes(&bytes, width, height)?, (info.width, info.height)))
            });
        if let Some((img, (w, h))) = image {
            return Some(FilePreviewContent::Image { img, info: PreviewInfo::Dimensions(w, h), total_bytes });
        }
    }

    use std::io::Read;
    let Ok(mut file) = fs::File::open(path) else {
        return Some(FilePreviewContent::Binary {
            kind: if ext.is_empty() {
                "Unreadable file".into()
            } else {
                format!("{} file", ext.to_uppercase())
            },
            total_bytes,
        });
    };
    let mut buf = vec![0u8; 16384];
    let n = file.read(&mut buf).unwrap_or(0);
    buf.truncate(n);

    let probe_len = n.min(1024);
    let looks_binary = buf[..probe_len].contains(&0);
    if looks_binary {
        let kind = if ext.is_empty() {
            "Binary file".into()
        } else {
            format!("{} binary", ext.to_uppercase())
        };
        return Some(FilePreviewContent::Binary { kind, total_bytes });
    }

    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text
        .lines()
        .take(96)
        .map(|l| {
            let expanded = l.replace('\t', "  ");
            if expanded.chars().count() > 120 {
                expanded.chars().take(120).collect()
            } else {
                expanded
            }
        })
        .collect();
    if lines.is_empty() {
        lines.push("(empty file)".into());
    }
    let truncated = (total_bytes as usize) > n || text.lines().count() > 96;
    Some(FilePreviewContent::Text {
        lines,
        total_bytes,
        truncated,
    })
}


#[cfg(test)]
mod operation_tests {
    use super::*;

    #[test]
    fn unavailable_copy_and_note_targets_fail() {
        assert!(copy_bytes("/nonexistent/dasi-test", vec![42]).is_err());
        assert!(copy_bytes("false", vec![42]).is_err());
        assert!(append_note(Path::new("/dev/null/notes"), "fixture").is_err());
    }
}
