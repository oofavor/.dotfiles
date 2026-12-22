use crate::config::AppConfig;
use std::fs;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelKind {
    Brightness,
    Volume,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioOutput {
    pub id: u32,
    pub label: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemLevels {
    pub brightness_available: bool,
    pub brightness: u8,
    pub volume_available: bool,
    pub volume: u8,
    pub muted: bool,
    pub mic_muted: bool,
    pub audio_device_name: String,
    pub audio_outputs: Vec<AudioOutput>,
}

pub fn clamp_level(kind: LevelKind, pct: i32) -> u8 {
    match kind {
        LevelKind::Brightness => pct.clamp(1, 100) as u8,
        LevelKind::Volume => pct.clamp(0, 100) as u8,
    }
}

pub fn brightness_icon(pct: u8) -> &'static str {
    if pct < 34 {
        "brightness_low"
    } else if pct < 67 {
        "brightness_medium"
    } else {
        "brightness_high"
    }
}

pub fn volume_icon(pct: u8, muted: bool) -> &'static str {
    if muted || pct == 0 {
        "volume_off"
    } else if pct < 34 {
        "volume_mute"
    } else if pct < 67 {
        "volume_down"
    } else {
        "volume_up"
    }
}

/// Reads current backlight percentage directly from `/sys/class/backlight/*` (zero subprocesses).
pub fn probe_brightness() -> Option<u8> {
    probe_brightness_in(Path::new("/sys/class/backlight")).map(|(_, pct)| pct)
}

fn probe_brightness_in(dir: &Path) -> Option<(String, u8)> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(u64, String, u8)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(cur_s) = fs::read_to_string(path.join("brightness")) else {
            continue;
        };
        let Ok(max_s) = fs::read_to_string(path.join("max_brightness")) else {
            continue;
        };
        let (Ok(cur), Ok(max)) = (cur_s.trim().parse::<u64>(), max_s.trim().parse::<u64>()) else {
            continue;
        };
        if max == 0 {
            continue;
        }
        let pct = ((cur as f64 / max as f64) * 100.0).round().clamp(0.0, 100.0) as u8;
        let name = entry.file_name().to_string_lossy().to_string();
        let replace = match &best {
            None => true,
            Some((best_max, best_name, _)) => (max, &name) > (*best_max, best_name),
        };
        if replace {
            best = Some((max, name, pct));
        }
    }
    best.map(|(_, name, pct)| (name, pct))
}

/// Parses `wpctl get-volume` output like `"Volume: 0.50"` or `"Volume: 0.50 [MUTED]"`.
pub fn parse_wpctl_volume(raw: &str) -> Option<(u8, bool)> {
    let line = raw.lines().next()?.trim();
    let rest = line.strip_prefix("Volume:")?.trim();
    let num_str = rest.split_whitespace().next()?;
    let val: f64 = num_str.parse().ok()?;
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    let pct = (val * 100.0).round().clamp(0.0, 100.0) as u8;
    let muted = rest.contains("[MUTED]");
    Some((pct, muted))
}

/// Parses the `Audio -> Sinks:` section of `wpctl status`.
pub fn parse_wpctl_sinks(raw: &str) -> Vec<AudioOutput> {
    let mut in_audio = false;
    let mut in_sinks = false;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !line.starts_with(char::is_whitespace) && !trimmed.is_empty() {
            in_audio = trimmed == "Audio";
            in_sinks = false;
            continue;
        }
        if !in_audio {
            continue;
        }
        let stripped = trimmed
            .trim_start_matches(['│', '├', '└', '─', ' ', '\t'])
            .trim();
        if stripped.ends_with(':') {
            in_sinks = stripped == "Sinks:";
            continue;
        }
        if !in_sinks || stripped.is_empty() {
            continue;
        }
        let (active, rest) = if let Some(after) = stripped.strip_prefix('*') {
            (true, after.trim_start())
        } else {
            (false, stripped)
        };
        let Some((id_str, tail)) = rest.split_once('.') else {
            continue;
        };
        let Ok(id) = id_str.trim().parse::<u32>() else {
            continue;
        };
        if id == 0 || id == u32::MAX {
            continue;
        }
        let label = tail
            .rsplit_once("[vol:")
            .map(|(head, _)| head)
            .unwrap_or(tail)
            .trim()
            .to_string();
        if !label.is_empty() {
            out.push(AudioOutput { id, label, active });
        }
    }
    out
}

const COMMAND_TIMEOUT: Duration = Duration::from_millis(750);
const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";

// A socket lets us drain stdout while the child runs, with a deadline even
// if a descendant inherits stdout. Never wait for exit with a full pipe.
fn read_output(mut stream: UnixStream, deadline: Instant) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buf = [0; 8192];
    loop {
        let remaining = deadline.checked_duration_since(Instant::now())?;
        stream.set_read_timeout(Some(remaining)).ok()?;
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return Some(bytes);
        }
        if bytes.len() + n > 1024 * 1024 {
            return None;
        }
        bytes.extend_from_slice(&buf[..n]);
    }
}

fn run_control(bin: &str, args: &[&str]) -> Option<Vec<u8>> {
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    let (reader, writer) = UnixStream::pair().ok()?;
    let mut child = Command::new(bin)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::from(OwnedFd::from(writer)))
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(output) = read_output(reader, deadline) {
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success().then_some(output),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                _ => break,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

fn read_wpctl_node(wpctl_bin: &str, target: &str) -> Option<(u8, bool)> {
    let out = run_control(wpctl_bin, &["get-volume", target])?;
    parse_wpctl_volume(&String::from_utf8_lossy(&out))
}

fn read_wpctl_sinks(wpctl_bin: &str) -> Vec<AudioOutput> {
    let out = run_control(wpctl_bin, &["status"]).unwrap_or_default();
    parse_wpctl_sinks(&String::from_utf8_lossy(&out))
}

pub fn probe_all(wpctl_bin: &str) -> SystemLevels {
    let brightness = probe_brightness();
    let sink = read_wpctl_node(wpctl_bin, SINK);
    let source = read_wpctl_node(wpctl_bin, SOURCE);
    let audio_outputs = read_wpctl_sinks(wpctl_bin);
    let audio_device_name = audio_outputs
        .iter()
        .find(|o| o.active)
        .or_else(|| audio_outputs.first())
        .map(|o| o.label.clone())
        .unwrap_or_default();
    SystemLevels {
        brightness_available: brightness.is_some(),
        brightness: brightness.unwrap_or(0),
        volume_available: sink.is_some(),
        volume: sink.map(|(v, _)| v).unwrap_or(0),
        muted: sink.map(|(_, m)| m).unwrap_or(false),
        mic_muted: source.map(|(_, m)| m).unwrap_or(false),
        audio_device_name,
        audio_outputs,
    }
}

pub fn apply_level(cfg: &AppConfig, kind: LevelKind, pct: u8) -> bool {
    if pct != clamp_level(kind, i32::from(pct)) {
        return false;
    }
    match kind {
        LevelKind::Brightness => {
            // Match the exact backlight chosen by the probe, not an arbitrary LED.
            let Some((device, _)) = probe_brightness_in(Path::new("/sys/class/backlight")) else {
                return false;
            };
            run_control(
                &cfg.brightnessctl_bin,
                &["-q", "-c", "backlight", "-d", &device, "set", &format!("{pct}%")],
            ).is_some()
        }
        LevelKind::Volume => set_volume(pct, |args| run_control(&cfg.wpctl_bin, args).is_some()),
    }
}

fn set_volume(pct: u8, mut run: impl FnMut(&[&str]) -> bool) -> bool {
    run(&["set-volume", "-l", "1.0", SINK, &format!("{pct}%")])
        && (pct == 0 || run(&["set-mute", SINK, "0"]))
}

pub fn toggle_mute(cfg: &AppConfig, mic: bool) -> bool {
    let target = if mic { SOURCE } else { SINK };
    let Some((_, muted)) = read_wpctl_node(&cfg.wpctl_bin, target) else { return false };
    run_control(&cfg.wpctl_bin, &["set-mute", target, if muted { "0" } else { "1" }]).is_some()
        && read_wpctl_node(&cfg.wpctl_bin, target).is_some_and(|(_, now)| now != muted)
}

pub fn select_audio_output(cfg: &AppConfig, id: u32) -> bool {
    // Node IDs are transient and may now refer to e.g. a microphone.
    id != 0 && id != u32::MAX
        && read_wpctl_sinks(&cfg.wpctl_bin).iter().any(|sink| sink.id == id)
        && run_control(&cfg.wpctl_bin, &["set-default", &id.to_string()]).is_some()
}

fn parse_pct_token(tok: &str) -> Option<u8> {
    let digits = tok.strip_suffix('%').unwrap_or(tok);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = digits.parse().ok()?;
    (n <= 100).then_some(n as u8)
}

// One typo in a command prefix, not an arbitrary fuzzy substring. Keep
// short unrelated searches (vim, git, etc.) out of the system controls.
fn near_prefix(token: &str, word: &str) -> bool {
    if token.len() < 3 || !token.bytes().all(|b| b.is_ascii_alphabetic())
        || token.len() > word.len() + 1 {
        return false;
    }
    let common = token.bytes().zip(word.bytes()).take_while(|(a,b)| a == b).count();
    if common == token.len() { return true; }
    let a = &token[common..];
    let b = &word[common..];
    let swap = a.len() >= 2 && b.len() >= 2 && a.as_bytes()[0] == b.as_bytes()[1]
        && a.as_bytes()[1] == b.as_bytes()[0] && b[2..].starts_with(&a[2..]);
    swap || (token.len() >= 4 && common >= 1 && (b.starts_with(&a[1..])
        || (!b.is_empty() && (b[1..].starts_with(a) || b[1..].starts_with(&a[1..])))))
}

pub fn level_keyword(token: &str) -> Option<LevelKind> {
    match token {
        "backlight" | "dim" => Some(LevelKind::Brightness),
        "sound" | "audio" => Some(LevelKind::Volume),
        t if near_prefix(t, "brightness") => Some(LevelKind::Brightness),
        t if near_prefix(t, "volume") => Some(LevelKind::Volume),
        _ => None,
    }
}

/// Resolve relative changes against the last displayed level. Bare display
/// numbers always denote refresh rates, never brightness.
pub fn parse_level_query(q: &str, section: &str, levels: &SystemLevels) -> Option<(LevelKind, u8)> {
    let lower = q.trim().to_ascii_lowercase();
    let mut parts = lower.split_whitespace();
    let first = parts.next()?;
    let (kind, token) = if let Some(value) = parts.next() {
        if parts.next().is_some() { return None; }
        (level_keyword(first)?, value)
    } else {
        match section {
            "display" if first.ends_with('%') => (LevelKind::Brightness, first),
            "audio" => (LevelKind::Volume, first),
            _ => return None,
        }
    };
    let current = match (section, kind) {
        ("" | "display", LevelKind::Brightness) => levels.brightness,
        ("" | "audio", LevelKind::Volume) => levels.volume,
        _ => return None,
    };
    let n = i32::from(parse_pct_token(token.strip_prefix(['+', '-']).unwrap_or(token))?);
    let target = match token.as_bytes()[0] {
        b'+' => i32::from(current) + n,
        b'-' => i32::from(current) - n,
        _ => n,
    };
    Some((kind, clamp_level(kind, target)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_requires_all_requested_steps() {
        let mut calls = Vec::new();
        assert!(!set_volume(30, |args| {
            calls.push(args.join(" "));
            false
        }));
        assert_eq!(calls, ["set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 30%"]);
        assert!(!set_volume(30, |args| args[0] != "set-mute"));
        assert!(set_volume(0, |args| args[0] == "set-volume"));
        assert!(set_volume(30, |_| true));
    }

    #[test]
    fn partial_command_output_is_discarded_on_timeout() {
        use std::io::Write;
        let (reader, mut writer) = UnixStream::pair().unwrap();
        writer.write_all(b"Volume: 1.00").unwrap();
        assert_eq!(read_output(reader, Instant::now() + Duration::from_millis(10)), None);
    }

    #[test]
    fn ignores_reserved_sink_ids_and_invalid_volume() {
        assert!(parse_wpctl_sinks("Audio\n Sinks:\n 0. Core\n 4294967295. Invalid").is_empty());
        assert_eq!(parse_wpctl_volume("Volume: -1"), None);
    }

    #[test]
    fn parses_wpctl_volume_lines() {
        assert_eq!(parse_wpctl_volume("Volume: 0.50\n"), Some((50, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.50 [MUTED]\n"), Some((50, true)));
        assert_eq!(parse_wpctl_volume("Volume: 1.00"), Some((100, false)));
        assert_eq!(parse_wpctl_volume("Volume: 1.25"), Some((100, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.00 [MUTED]"), Some((0, true)));
        assert_eq!(parse_wpctl_volume("error"), None);
    }

    #[test]
    fn parses_wpctl_status_sinks() {
        let sample = "\
PipeWire 'pipewire-0' [1.2.0]
Audio
 ├─ Devices:
 │      46. Ryzen HD Audio Controller           [alsa]
 │
 ├─ Sinks:
 │  *   56. Ryzen HD Audio Controller Speaker   [vol: 0.50 MUTED]
 │      72. AirPods Pro                         [vol: 0.80]
 │
 ├─ Sources:
 │  *   58. Digital Microphone                  [vol: 1.00]

Video
 ├─ Sinks:
 │      99. Should Be Ignored                   [vol: 1.00]
";
        assert_eq!(
            parse_wpctl_sinks(sample),
            vec![
                AudioOutput {
                    id: 56,
                    label: "Ryzen HD Audio Controller Speaker".into(),
                    active: true,
                },
                AudioOutput {
                    id: 72,
                    label: "AirPods Pro".into(),
                    active: false,
                },
            ]
        );
    }

    #[test]
    fn parses_typed_level_queries_without_clashing_with_rates() {
        let levels = SystemLevels { brightness: 45, volume: 95, ..Default::default() };
        let parse = |q: &str, section: &str| parse_level_query(q, section, &levels);
        assert_eq!(level_keyword("brih"), Some(LevelKind::Brightness));
        assert_eq!(level_keyword("vl o"), None);
        assert_eq!(parse("BRIH 40", ""), Some((LevelKind::Brightness, 40)));
        assert_eq!(parse("brighntess +10", "display"), Some((LevelKind::Brightness, 55)));
        assert_eq!(parse("brih -60%", ""), Some((LevelKind::Brightness, 1)));
        assert_eq!(parse("vlo +10", ""), Some((LevelKind::Volume, 100)));
        assert_eq!(parse("volme -5", "audio"), Some((LevelKind::Volume, 90)));
        for q in ["vim 20", "brih 101", "vol ++5", "vol 5 0", "bri -", "vølü 2"] {
            assert_eq!(parse(q, ""), None);
        }
        assert_eq!(parse("brih 10", "audio"), None);
        assert_eq!(parse("bri 40", ""), Some((LevelKind::Brightness, 40)));
        assert_eq!(parse("brightness 0%", ""), Some((LevelKind::Brightness, 1)));
        assert_eq!(parse("vol 75%", ""), Some((LevelKind::Volume, 75)));
        assert_eq!(parse("volume 0", ""), Some((LevelKind::Volume, 0)));
        assert_eq!(parse("120", ""), None);
        assert_eq!(parse("120", "display"), None);
        assert_eq!(parse("120hz", "display"), None);
        assert_eq!(parse("45%", "display"), Some((LevelKind::Brightness, 45)));
        assert_eq!(parse("bri 80", "display"), Some((LevelKind::Brightness, 80)));
        assert_eq!(parse("60", "audio"), Some((LevelKind::Volume, 60)));
        assert_eq!(parse("60%", "audio"), Some((LevelKind::Volume, 60)));
        assert_eq!(parse("120", "audio"), None);
    }
}
