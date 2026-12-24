//! One explicitly opt-in resident launcher, isolated from the installed socket.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    time::Duration,
};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Open,
    Close,
    Toggle,
    Quit,
}
#[derive(Serialize, Deserialize)]
pub struct Command {
    pub cmd: Op,
    #[serde(default)]
    pub prefix: String,
}
fn path() -> io::Result<PathBuf> {
    if std::env::var_os("XDG_RUNTIME_DIR").is_none() && std::env::var_os("DASI_GPUI_SOCK").is_none()
    {
        return Err(io::Error::other("Set XDG_RUNTIME_DIR or DASI_GPUI_SOCK"));
    }
    Ok(crate::config::socket_path(
        "DASI_GPUI_SOCK",
        "dasi-gpui.sock",
    ))
}
pub fn send(command: &Command) -> io::Result<()> {
    let mut client = UnixStream::connect(path()?)?;
    client.set_write_timeout(Some(Duration::from_millis(250)))?;
    let mut bytes = serde_json::to_vec(command)?;
    bytes.push(b'\n');
    client.write_all(&bytes)
}
pub struct Owner {
    path: PathBuf,
    meta: fs::Metadata,
    _lock: fs::File,
}
impl Drop for Owner {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.ino() == self.meta.ino() && m.dev() == self.meta.dev())
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}
pub fn listen(tx: async_channel::Sender<Command>) -> io::Result<Owner> {
    let path = path()?;
    let lock = fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path.with_added_extension("lock"))?;
    lock.try_lock()
        .map_err(|_| io::Error::other("GPUI daemon is already running"))?;
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if !meta.file_type().is_socket()
            || !matches!(UnixStream::connect(&path),Err(e) if e.kind()==io::ErrorKind::ConnectionRefused)
        {
            return Err(io::Error::other("GPUI socket path is occupied"));
        }
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let owner = Owner {
        meta: fs::symlink_metadata(&path)?,
        path,
        _lock: lock,
    };
    std::thread::Builder::new()
        .name("dasi-gpui-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if stream
                    .set_read_timeout(Some(Duration::from_millis(250)))
                    .is_err()
                {
                    continue;
                }
                let mut line = Vec::new();
                if BufReader::new(stream.take(16384))
                    .read_until(b'\n', &mut line)
                    .is_ok()
                    && line.last() == Some(&b'\n')
                    && let Ok(command) = serde_json::from_slice(&line)
                {
                    let _ = tx.try_send(command);
                }
            }
        })?;
    Ok(owner)
}
