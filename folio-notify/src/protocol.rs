use crate::layout::{DEFAULT_SIDE_INSET, DEFAULT_TOP_INSET_BAR_VISIBLE};
use crate::model::{Notice, Urgency};
use serde::{Deserialize, Deserializer, Serialize};
use std::env;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

/// Bridge wire protocol version (v1 per ARCHITECTURE.md).
pub const PROTOCOL_VERSION: u32 = 1;
/// Hard maximum single JSON frame size in bytes (64 KiB).
pub const MAX_FRAME_BYTES: usize = 64 * 1024;
/// Maximum queued unread bytes before treating the peer as desynced.
pub const MAX_BUFFER_BYTES: usize = 256 * 1024;

const MAX_SHORT_STR: usize = 192;
const MAX_HINT_STR: usize = 256;
const MAX_SUMMARY_STR: usize = 512;
const MAX_BODY_STR: usize = 2048;

fn default_top_inset() -> f32 {
    DEFAULT_TOP_INSET_BAR_VISIBLE
}

fn default_right_inset() -> f32 {
    DEFAULT_SIDE_INSET
}

fn deserialize_urgency<'de, D>(deserializer: D) -> Result<Urgency, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RawUrgency {
        Num(u8),
        Str(String),
    }

    match RawUrgency::deserialize(deserializer)? {
        RawUrgency::Num(0) => Ok(Urgency::Low),
        RawUrgency::Num(2) => Ok(Urgency::Critical),
        RawUrgency::Num(_) => Ok(Urgency::Normal),
        RawUrgency::Str(s) => match s.trim().to_ascii_lowercase().as_str() {
            "low" | "0" => Ok(Urgency::Low),
            "critical" | "urgent" | "2" => Ok(Urgency::Critical),
            _ => Ok(Urgency::Normal),
        },
    }
}

/// Messages sent from `folio-notify` (Rust) to the Quickshell preview bridge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ClientMsg {
    /// Sent only after the renderer backend initializes successfully.
    Hello { v: u32, ready: bool },
    /// Sent when the user left-clicks a visible notification card.
    Activate { epoch: u64, id: u32, seq: u64 },
}

impl ClientMsg {
    /// Encode as a single newline-terminated UTF-8 JSON frame.
    pub fn encode_line(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut bytes = serde_json::to_vec(self)?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}

/// Messages sent from the Quickshell preview bridge to `folio-notify` (Rust).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ShellMsg {
    State {
        v: u32,
        epoch: u64,
        suppressed: bool,
        #[serde(default)]
        focused_output: Option<String>,
        #[serde(default = "default_top_inset")]
        top_inset: f32,
        #[serde(default = "default_right_inset")]
        right_inset: f32,
        #[serde(default)]
        reduced_motion: bool,
    },
    Upsert {
        epoch: u64,
        seq: u64,
        id: u32,
        #[serde(default)]
        app_id: String,
        #[serde(default)]
        app_label: String,
        #[serde(default)]
        icon_key: Option<String>,
        #[serde(default)]
        thread_hint: Option<String>,
        #[serde(default)]
        summary: String,
        #[serde(default)]
        body: String,
        #[serde(default, deserialize_with = "deserialize_urgency")]
        urgency: Urgency,
    },
    Remove {
        epoch: u64,
        seq: u64,
        id: u32,
    },
}

impl ShellMsg {
    /// Convert a validated `Upsert` into a bounded `Notice` (never exceeding string caps).
    pub fn into_bounded_notice(self) -> Option<(u64, Notice)> {
        let ShellMsg::Upsert {
            epoch,
            seq,
            id,
            app_id,
            app_label,
            icon_key,
            thread_hint,
            summary,
            body,
            urgency,
        } = self
        else {
            return None;
        };
        Some((
            epoch,
            Notice {
                id,
                sequence: seq,
                app_id: truncate_utf8(app_id, MAX_SHORT_STR),
                app_label: truncate_utf8(app_label, MAX_SHORT_STR),
                icon_key: icon_key
                    .map(|s| truncate_utf8(s, MAX_HINT_STR))
                    .filter(|s| !s.is_empty()),
                thread_hint: thread_hint
                    .map(|s| truncate_utf8(s, MAX_HINT_STR))
                    .filter(|s| !s.is_empty()),
                summary: truncate_utf8(summary, MAX_SUMMARY_STR),
                body: truncate_utf8(body, MAX_BODY_STR),
                urgency,
            },
        ))
    }
}

/// Truncate a string to at most `max_bytes` along a valid UTF-8 char boundary.
pub fn truncate_utf8(mut s: String, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    FrameTooLarge,
    InvalidUtf8,
    MalformedJson,
    UnsupportedVersion(u32),
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FrameTooLarge => write!(f, "bridge frame exceeded {MAX_FRAME_BYTES} byte limit"),
            Self::InvalidUtf8 => write!(f, "bridge frame contained invalid UTF-8"),
            Self::MalformedJson => write!(f, "bridge frame contained malformed JSON"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported bridge protocol version {v}"),
        }
    }
}

/// Incremental newline-delimited JSON frame reader supporting partial and coalesced reads.
#[derive(Default)]
pub struct FrameReader {
    buf: Vec<u8>,
}

impl FrameReader {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(4096),
        }
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    /// Push raw bytes read from the Unix stream and drain all complete validated `ShellMsg` frames.
    /// Any malformed, non-UTF-8, oversized, or version-mismatched frame returns `Err` immediately
    /// without logging sensitive message fields.
    pub fn push_and_drain(&mut self, chunk: &[u8]) -> Result<Vec<ShellMsg>, FrameError> {
        if self.buf.len().saturating_add(chunk.len()) > MAX_BUFFER_BYTES {
            self.buf.clear();
            return Err(FrameError::FrameTooLarge);
        }
        self.buf.extend_from_slice(chunk);

        let mut out = Vec::new();
        loop {
            let Some(nl_pos) = self.buf.iter().position(|&b| b == b'\n') else {
                if self.buf.len() > MAX_FRAME_BYTES {
                    self.buf.clear();
                    return Err(FrameError::FrameTooLarge);
                }
                break;
            };

            if nl_pos > MAX_FRAME_BYTES {
                self.buf.clear();
                return Err(FrameError::FrameTooLarge);
            }

            let line_bytes: Vec<u8> = self.buf.drain(..=nl_pos).collect();
            let trimmed = line_bytes
                .strip_suffix(b"\n")
                .unwrap_or(&line_bytes)
                .strip_suffix(b"\r")
                .unwrap_or_else(|| line_bytes.strip_suffix(b"\n").unwrap_or(&line_bytes));
            if trimmed.is_empty() {
                continue;
            }

            let text = std::str::from_utf8(trimmed).map_err(|_| FrameError::InvalidUtf8)?;
            let msg: ShellMsg =
                serde_json::from_str(text).map_err(|_| FrameError::MalformedJson)?;
            if let ShellMsg::State { v, .. } = msg
                && v != PROTOCOL_VERSION
            {
                return Err(FrameError::UnsupportedVersion(v));
            }
            out.push(msg);
        }

        Ok(out)
    }
}

/// Default private per-user Unix socket path under `$XDG_RUNTIME_DIR/folio-notify/bridge.sock`.
pub fn default_socket_path() -> PathBuf {
    if let Ok(custom) = env::var("FOLIO_NOTIFY_SOCKET")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }
    if let Ok(runtime_dir) = env::var("XDG_RUNTIME_DIR")
        && !runtime_dir.trim().is_empty()
    {
        return PathBuf::from(runtime_dir)
            .join("folio-notify")
            .join("bridge.sock");
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/folio-notify-{uid}/bridge.sock"))
}

/// Verify via Linux `SO_PEERCRED` that the connected Unix socket peer runs as the current session UID.
pub fn verify_peer_uid(stream: &UnixStream) -> Result<(), String> {
    let fd = stream.as_raw_fd();
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(format!(
            "SO_PEERCRED failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let my_uid = unsafe { libc::geteuid() };
    if cred.uid != my_uid {
        return Err(format!(
            "bridge peer uid {} does not match session uid {}",
            cred.uid, my_uid
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_and_coalesced_frames() {
        let mut reader = FrameReader::new();
        let m1 = r#"{"type":"state","v":1,"epoch":7,"suppressed":false,"focused_output":"eDP-1","top_inset":42,"right_inset":18,"reduced_motion":false}"#;
        let m2 = r#"{"type":"upsert","epoch":7,"seq":1,"id":42,"app_id":"org.telegram.desktop","app_label":"Telegram","summary":"Alice","body":"Hi","urgency":2}"#;
        let combined = format!("{m1}\n{m2}\n");

        // Feed in tiny partial chunks
        let split_at = 25;
        let r1 = reader
            .push_and_drain(&combined.as_bytes()[..split_at])
            .unwrap();
        assert!(r1.is_empty());

        let r2 = reader
            .push_and_drain(&combined.as_bytes()[split_at..])
            .unwrap();
        assert_eq!(r2.len(), 2);
        assert!(matches!(
            &r2[0],
            ShellMsg::State {
                v: 1,
                epoch: 7,
                suppressed: false,
                focused_output: Some(out),
                ..
            } if out == "eDP-1"
        ));
        let (ep, notice) = r2[1].clone().into_bounded_notice().unwrap();
        assert_eq!(ep, 7);
        assert_eq!(notice.id, 42);
        assert_eq!(notice.urgency, Urgency::Critical);
    }

    #[test]
    fn rejects_oversized_malformed_and_wrong_version_frames() {
        let mut reader = FrameReader::new();
        let huge = vec![b'a'; MAX_FRAME_BYTES + 16];
        assert_eq!(
            reader.push_and_drain(&huge).unwrap_err(),
            FrameError::FrameTooLarge
        );

        let bad = b"not-json\n";
        assert_eq!(
            reader.push_and_drain(bad).unwrap_err(),
            FrameError::MalformedJson
        );

        let bad_ver = br#"{"type":"state","v":99,"epoch":1,"suppressed":true}"#;
        let mut line = bad_ver.to_vec();
        line.push(b'\n');
        assert_eq!(
            reader.push_and_drain(&line).unwrap_err(),
            FrameError::UnsupportedVersion(99)
        );
    }

    #[test]
    fn truncates_overlong_fields_safely_on_utf8_boundary() {
        let long_body = "🚀".repeat(1000); // 4000 bytes
        let bounded = truncate_utf8(long_body, MAX_BODY_STR);
        assert!(bounded.len() <= MAX_BODY_STR);
        assert!(bounded.is_char_boundary(bounded.len()));
    }

    #[test]
    fn encodes_client_messages_with_newline() {
        let hello = ClientMsg::Hello { v: 1, ready: true }
            .encode_line()
            .unwrap();
        assert!(hello.ends_with(b"\n"));
        let decoded: ClientMsg = serde_json::from_slice(&hello).unwrap();
        assert_eq!(decoded, ClientMsg::Hello { v: 1, ready: true });

        let act = ClientMsg::Activate {
            epoch: 3,
            id: 99,
            seq: 12,
        }
        .encode_line()
        .unwrap();
        let decoded_act: ClientMsg = serde_json::from_slice(&act).unwrap();
        assert_eq!(
            decoded_act,
            ClientMsg::Activate {
                epoch: 3,
                id: 99,
                seq: 12
            }
        );
    }
}
