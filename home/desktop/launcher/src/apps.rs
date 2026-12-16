use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8888 pixels (matches tiny_skia::Pixmap directly).
    pub data: Arc<Vec<u8>>,
}

#[derive(PartialEq, Clone, Debug)]
pub struct DesktopApp {
    pub id: String,
    pub id_lower: String,
    pub name: String,
    pub name_lower: String,
    pub generic_name: String,
    pub generic_lower: String,
    pub icon_name: String,
    pub keywords: String,
    pub keywords_lower: String,
    pub startup_wm_class: String,
    pub command: Vec<String>,
    pub terminal: bool,
    pub actions: Arc<Vec<DesktopAction>>,
}

struct AppData {
    list: Arc<Vec<DesktopApp>>,
    by_exact: HashMap<String, usize>,
    by_stem: HashMap<String, usize>,
}

impl AppData {
    fn new(apps: Vec<DesktopApp>) -> Self {
        let mut by_exact = HashMap::with_capacity(apps.len() * 2);
        let mut by_stem = HashMap::with_capacity(apps.len() * 3);
        for (idx, a) in apps.iter().enumerate() {
            by_exact.entry(a.id_lower.clone()).or_insert(idx);
            if !a.startup_wm_class.is_empty() {
                by_exact
                    .entry(a.startup_wm_class.to_lowercase())
                    .or_insert(idx);
            }
            if let Some(stem) = a.id_lower.rsplit('.').next() {
                by_stem.entry(stem.to_string()).or_insert(idx);
            }
            by_stem.entry(a.id_lower.clone()).or_insert(idx);
            by_stem.entry(a.name_lower.clone()).or_insert(idx);
            if !a.startup_wm_class.is_empty() {
                by_stem
                    .entry(a.startup_wm_class.to_lowercase())
                    .or_insert(idx);
            }
        }
        Self {
            list: Arc::new(apps),
            by_exact,
            by_stem,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct UsageFile {
    #[serde(default)]
    counts: HashMap<String, u32>,
}

#[derive(Clone)]
pub struct AppStore {
    apps: Arc<RwLock<Arc<AppData>>>,
    pub icons: Arc<RwLock<HashMap<String, Option<DecodedImage>>>>,
    pub usage: Arc<RwLock<Arc<HashMap<String, u32>>>>,
    fingerprint: Arc<RwLock<u64>>,
    refreshing: Arc<AtomicBool>,
    usage_path: PathBuf,
}

impl AppStore {
    pub fn load(usage_path: PathBuf, on_icons_ready: Option<calloop::ping::Ping>) -> Self {
        let dirs = desktop_entry_dirs();
        let fp = fingerprint_dirs(&dirs);
        let apps = scan_desktop_entries_in(&dirs);
        let usage = load_usage(&usage_path);
        let persist_prune = on_icons_ready.is_some();

        let data = Arc::new(AppData::new(apps));
        let list_for_bg = Arc::clone(&data.list);
        let store = Self {
            apps: Arc::new(RwLock::new(data)),
            icons: Arc::new(RwLock::new(HashMap::new())),
            usage: Arc::new(RwLock::new(Arc::new(usage))),
            fingerprint: Arc::new(RwLock::new(fp)),
            refreshing: Arc::new(AtomicBool::new(false)),
            usage_path,
        };

        store.prune_usage(&list_for_bg, persist_prune);
        store.decode_missing_icons_async(list_for_bg, on_icons_ready);
        store
    }

    /// Cheaply checks XDG desktop entry directories (including NixOS/Home Manager symlink targets
    /// and local `.desktop` mtimes) and rescans apps, icons, and stale usage counts if anything changed.
    pub fn refresh_if_changed(&self, on_ready: Option<calloop::ping::Ping>) -> bool {
        let dirs = desktop_entry_dirs();
        self.refresh_in_dirs(&dirs, true, on_ready)
    }

    fn refresh_in_dirs(
        &self,
        dirs: &[PathBuf],
        persist_usage: bool,
        on_ready: Option<calloop::ping::Ping>,
    ) -> bool {
        if self
            .refreshing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        struct ResetFlag<'a>(&'a AtomicBool);
        impl Drop for ResetFlag<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _guard = ResetFlag(&self.refreshing);

        let next_fp = fingerprint_dirs(dirs);
        let prev_fp = self.fingerprint.read().map(|g| *g).unwrap_or(0);
        if next_fp == prev_fp {
            return false;
        }

        let new_data = Arc::new(AppData::new(scan_desktop_entries_in(dirs)));
        let new_apps = Arc::clone(&new_data.list);
        if let Ok(mut g) = self.fingerprint.write() {
            *g = next_fp;
        }
        if let Ok(mut g) = self.apps.write() {
            *g = new_data;
        }
        self.prune_usage(&new_apps, persist_usage);

        // Drop icons for removed apps and clear previously-missing `None` icons so newly installed
        // icon themes/entries get resolved on this refresh.
        let active_icons: HashSet<&str> = new_apps
            .iter()
            .filter(|a| !a.icon_name.is_empty())
            .map(|a| a.icon_name.as_str())
            .collect();
        if let Ok(mut g) = self.icons.write() {
            g.retain(|k, v| v.is_some() && active_icons.contains(k.as_str()));
        }

        if let Some(ref ping) = on_ready {
            ping.ping();
        }
        self.decode_missing_icons_async(new_apps, on_ready);
        true
    }

    fn decode_missing_icons_async(
        &self,
        apps: Arc<Vec<DesktopApp>>,
        on_icons_ready: Option<calloop::ping::Ping>,
    ) {
        let icons_bg = self.icons.clone();
        thread::spawn(move || {
            let needs_any = icons_bg
                .read()
                .map(|g| {
                    apps.iter()
                        .any(|a| !a.icon_name.is_empty() && !g.contains_key(&a.icon_name))
                })
                .unwrap_or(true);
            if !needs_any {
                return;
            }
            let index = build_icon_index();
            let mut decoded_any = false;
            for app in apps.iter() {
                if app.icon_name.is_empty() {
                    continue;
                }
                let already = icons_bg
                    .read()
                    .map(|g| g.contains_key(&app.icon_name))
                    .unwrap_or(false);
                if already {
                    continue;
                }
                let img = resolve_and_decode_icon(&app.icon_name, &index, 48);
                if img.is_some() {
                    decoded_any = true;
                }
                if let Ok(mut g) = icons_bg.write() {
                    g.insert(app.icon_name.clone(), img);
                }
            }
            if decoded_any && let Some(ping) = on_icons_ready {
                ping.ping();
            }
        });
    }

    fn prune_usage(&self, apps: &[DesktopApp], persist: bool) {
        if apps.is_empty() {
            return;
        }
        let valid_ids: HashSet<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        let next = if let Ok(mut g) = self.usage.write() {
            let map = Arc::make_mut(&mut *g);
            let before = map.len();
            map.retain(|id, _| valid_ids.contains(id.as_str()));
            if map.len() == before {
                return;
            }
            map.clone()
        } else {
            return;
        };
        if persist {
            self.write_usage_async(next);
        }
    }

    fn write_usage_async(&self, counts: HashMap<String, u32>) {
        let path = self.usage_path.clone();
        thread::spawn(move || {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&UsageFile { counts }) {
                let _ = fs::write(&path, json);
            }
        });
    }

    pub fn snapshot_apps(&self) -> Arc<Vec<DesktopApp>> {
        self.apps
            .read()
            .map(|g| Arc::clone(&g.list))
            .unwrap_or_else(|_| Arc::new(Vec::new()))
    }

    pub fn snapshot_usage(&self) -> Arc<HashMap<String, u32>> {
        self.usage
            .read()
            .map(|g| Arc::clone(&*g))
            .unwrap_or_else(|_| Arc::new(HashMap::new()))
    }

    pub fn get_icon(&self, icon_name: &str) -> Option<DecodedImage> {
        if icon_name.is_empty() {
            return None;
        }
        self.icons
            .read()
            .ok()
            .and_then(|g| g.get(icon_name).cloned().flatten())
    }

    pub fn bump_usage(&self, app_id: &str) {
        let next = if let Ok(mut g) = self.usage.write() {
            let map = Arc::make_mut(&mut *g);
            *map.entry(app_id.to_string()).or_insert(0) += 1;
            map.clone()
        } else {
            return;
        };
        self.write_usage_async(next);
    }

    pub fn lookup_by_app_id(&self, app_id: &str) -> Option<DesktopApp> {
        if app_id.is_empty() {
            return None;
        }
        let lower = app_id.trim().to_lowercase();
        let alias = match lower.as_str() {
            "com.t3tools.t3code" => Some("t3code"),
            "code" => Some("vscode"),
            "antigravity" => Some("antigravity"),
            "antigravity ide" => Some("antigravity-ide"),
            "md.obsidian.obsidian" | "obsidian" => Some("obsidian"),
            "vesktop" => Some("vesktop"),
            "throne" => Some("throne"),
            _ => None,
        };
        let guard = self.apps.read().ok()?;
        let find_match = |needle: &str| -> Option<DesktopApp> {
            let n = needle.trim_end_matches(".desktop");
            if let Some(&idx) = guard.by_exact.get(n) {
                return guard.list.get(idx).cloned();
            }
            let stem = n.rsplit('.').next().unwrap_or(n);
            if let Some(&idx) = guard.by_stem.get(stem) {
                return guard.list.get(idx).cloned();
            }
            None
        };
        find_match(&lower).or_else(|| alias.and_then(find_match))
    }
}

fn load_usage(path: &Path) -> HashMap<String, u32> {
    if let Ok(raw) = fs::read_to_string(path)
        && let Ok(parsed) = serde_json::from_str::<UsageFile>(&raw)
    {
        return parsed.counts;
    }
    HashMap::new()
}

fn desktop_entry_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    let mut push_unique = |p: PathBuf| {
        if seen.insert(p.clone()) {
            dirs.push(p);
        }
    };
    if let Ok(home) = env::var("HOME") {
        push_unique(PathBuf::from(home).join(".local/share/applications"));
    }
    if let Ok(xdg) = env::var("XDG_DATA_DIRS") {
        for d in xdg.split(':').filter(|s| !s.is_empty()) {
            push_unique(PathBuf::from(d).join("applications"));
        }
    } else {
        push_unique(PathBuf::from("/usr/share/applications"));
    }
    dirs
}

fn fnv_write(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}

/// Fast deterministic fingerprint of all XDG `applications` directories.
/// For immutable `/nix/store/...` targets, the canonical store path changes atomically on every
/// NixOS / Home Manager / `nix profile` switch. For mutable dirs (`~/.local/share/applications`,
/// Flatpak exports, etc.), hashes every `.desktop` entry's name, link target, size, and mtime.
fn fingerprint_dirs(dirs: &[PathBuf]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for dir in dirs {
        fnv_write(&mut h, dir.as_os_str().as_bytes());
        fnv_write(&mut h, &[0]);
        match fs::canonicalize(dir) {
            Ok(canon) => {
                fnv_write(&mut h, &[1]);
                fnv_write(&mut h, canon.as_os_str().as_bytes());
                fnv_write(&mut h, &[0]);
                if !canon.starts_with("/nix/store")
                    && let Ok(entries) = fs::read_dir(&canon)
                {
                    let mut files: Vec<_> = entries
                        .flatten()
                        .filter(|e| {
                            e.path()
                                .extension()
                                .and_then(|s| s.to_str())
                                == Some("desktop")
                        })
                        .collect();
                    files.sort_by_key(|e| e.file_name());
                    for entry in files {
                        let name = entry.file_name();
                        fnv_write(&mut h, name.as_bytes());
                        fnv_write(&mut h, &[0]);
                        let path = entry.path();
                        if let Ok(target) = fs::read_link(&path) {
                            fnv_write(&mut h, &[2]);
                            fnv_write(&mut h, target.as_os_str().as_bytes());
                            fnv_write(&mut h, &[0]);
                        }
                        if let Ok(meta) = fs::metadata(&path) {
                            fnv_write(&mut h, &meta.len().to_le_bytes());
                            if let Ok(mtime) = meta.modified()
                                && let Ok(dur) = mtime.duration_since(UNIX_EPOCH)
                            {
                                fnv_write(&mut h, &dur.as_secs().to_le_bytes());
                                fnv_write(&mut h, &dur.subsec_nanos().to_le_bytes());
                            }
                        }
                    }
                }
            }
            Err(_) => {
                fnv_write(&mut h, &[0]);
            }
        }
    }
    h
}

fn scan_desktop_entries_in(dirs: &[PathBuf]) -> Vec<DesktopApp> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();

    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !seen.insert(stem.to_string()) {
                continue;
            }
            if let Some(app) = parse_desktop_file(stem, &path) {
                apps.push(app);
            }
        }
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn parse_desktop_file(id: &str, path: &Path) -> Option<DesktopApp> {
    let raw = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut generic_name = String::new();
    let mut icon = String::new();
    let mut exec_raw = String::new();
    let mut action_ids = "";
    let mut keywords = String::new();
    let mut wm_class = String::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        match k {
            "Type" => entry_type = v.to_string(),
            "Name" if name.is_empty() => name = v.to_string(),
            "GenericName" if generic_name.is_empty() => generic_name = v.to_string(),
            "Icon" if icon.is_empty() => icon = v.to_string(),
            "Exec" if exec_raw.is_empty() => exec_raw = v.to_string(),
            "Actions" => action_ids = v,
            "Keywords" if keywords.is_empty() => keywords = v.replace(';', " "),
            "StartupWMClass" if wm_class.is_empty() => wm_class = v.to_string(),
            "NoDisplay" => no_display = v.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = v.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden || name.is_empty() || exec_raw.is_empty()
    {
        return None;
    }

    let command = parse_exec_line(&exec_raw);
    if command.is_empty() {
        return None;
    }

    let id_str = id.to_string();
    let id_lower = id_str.to_lowercase();
    let name_lower = name.to_lowercase();
    let generic_lower = generic_name.to_lowercase();
    let keywords_lower = keywords.to_lowercase();
    Some(DesktopApp {
        id: id_str,
        id_lower,
        name,
        name_lower,
        generic_name,
        generic_lower,
        icon_name: icon,
        keywords,
        keywords_lower,
        startup_wm_class: wm_class,
        command,
        terminal,
        actions: Arc::new(desktop_actions(&raw, action_ids)),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct DesktopAction {
    pub id: String,
    pub name: String,
    pub command: Vec<String>,
}

// Only expose actions listed by the main entry, in the order specified by the app.
fn desktop_actions(raw: &str, ids: &str) -> Vec<DesktopAction> {
    ids.split(';')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .filter_map(|id| {
            let header = format!("[Desktop Action {id}]");
            let mut lines = raw.lines().map(str::trim);
            lines.find(|line| *line == header.as_str())?;
            let mut name = "";
            let mut exec = "";
            for line in lines.take_while(|line| !line.starts_with('[')) {
                if let Some(value) = line.strip_prefix("Name=") {
                    name = value.trim();
                }
                if let Some(value) = line.strip_prefix("Exec=") {
                    exec = value.trim();
                }
            }
            let command = parse_exec_line(exec);
            if name.is_empty() || command.is_empty() {
                return None;
            }
            Some(DesktopAction {
                id: id.into(),
                name: name.into(),
                command,
            })
        })
        .collect()
}

fn parse_exec_line(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = exec.chars().peekable();

    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == '\\' && q == '"' {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            } else if c == q {
                quote = None;
            } else {
                cur.push(c);
            }
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                }
                c if c.is_whitespace() => {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                }
                _ => cur.push(c),
            }
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }

    // Strip XDG desktop field codes (%f, %F, %u, %U, %i, %c, %k, etc.)
    tokens
        .into_iter()
        .filter_map(|t| {
            if t.starts_with('%') && t.len() == 2 {
                None
            } else if t == "%%" {
                Some("%".to_string())
            } else {
                Some(t)
            }
        })
        .collect()
}

fn build_icon_index() -> HashMap<String, PathBuf> {
    let mut roots = Vec::new();
    if let Ok(home) = env::var("HOME") {
        roots.push(PathBuf::from(&home).join(".local/share/icons"));
        roots.push(PathBuf::from(&home).join(".icons"));
    }
    if let Ok(xdg) = env::var("XDG_DATA_DIRS") {
        for d in xdg.split(':').filter(|s| !s.is_empty()) {
            roots.push(PathBuf::from(d).join("icons"));
            roots.push(PathBuf::from(d).join("pixmaps"));
        }
    }

    // Prioritize crisp scalable / 48x48 / 64x64 / 128x128 icons first.
    let subdirs = [
        "hicolor/scalable/apps",
        "hicolor/128x128/apps",
        "hicolor/64x64/apps",
        "hicolor/48x48/apps",
        "hicolor/256x256/apps",
        "hicolor/32x32/apps",
        "Papirus-Dark/48x48/apps",
        "Papirus-Dark/64x64/apps",
        "Papirus/48x48/apps",
        "Papirus/64x64/apps",
        "Adwaita/scalable/apps",
        "Adwaita/48x48/apps",
        "breeze/apps/48",
        "breeze-dark/apps/48",
        "",
    ];

    let mut index: HashMap<String, PathBuf> = HashMap::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        for sub in subdirs {
            let dir = if sub.is_empty() {
                root.clone()
            } else {
                root.join(sub)
            };
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase());
                if !matches!(ext.as_deref(), Some("svg") | Some("png")) {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    index.entry(stem.to_string()).or_insert(path);
                }
            }
        }
    }
    index
}

fn resolve_and_decode_icon(
    icon_name: &str,
    index: &HashMap<String, PathBuf>,
    target_size: u32,
) -> Option<DecodedImage> {
    let direct = Path::new(icon_name);
    let path = if direct.is_absolute() && direct.is_file() {
        direct.to_path_buf()
    } else if let Some(p) = index.get(icon_name) {
        p.clone()
    } else if let Some(p) = index.get(&icon_name.to_lowercase()) {
        p.clone()
    } else {
        return None;
    };

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("svg") => decode_svg(&path, target_size),
        Some("png") => decode_png_file(&path, target_size),
        _ => None,
    }
}

fn decode_svg(path: &Path, target_size: u32) -> Option<DecodedImage> {
    let bytes = fs::read(path).ok()?;
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&bytes, &opt).ok()?;
    let size = tree.size();
    if size.width() <= 0.0 || size.height() <= 0.0 {
        return None;
    }
    let mut pixmap = tiny_skia::Pixmap::new(target_size, target_size)?;
    let scale = (target_size as f32 / size.width()).min(target_size as f32 / size.height());
    let dx = (target_size as f32 - size.width() * scale) * 0.5;
    let dy = (target_size as f32 - size.height() * scale) * 0.5;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(DecodedImage {
        width: target_size,
        height: target_size,
        data: Arc::new(pixmap.take()),
    })
}

pub fn decode_png_bytes(bytes: &[u8], max_w: u32, max_h: u32) -> Option<DecodedImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let w = info.width;
    let h = info.height;
    if w == 0 || h == 0 {
        return None;
    }

    // Convert to premultiplied RGBA8888.
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    match info.color_type {
        png::ColorType::Rgba => {
            for (src, dst) in raw.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                let a = src[3] as u16;
                dst[0] = ((src[0] as u16 * a + 127) / 255) as u8;
                dst[1] = ((src[1] as u16 * a + 127) / 255) as u8;
                dst[2] = ((src[2] as u16 * a + 127) / 255) as u8;
                dst[3] = src[3];
            }
        }
        png::ColorType::Rgb => {
            for (src, dst) in raw.chunks_exact(3).zip(rgba.chunks_exact_mut(4)) {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for (src, dst) in raw.chunks_exact(2).zip(rgba.chunks_exact_mut(4)) {
                let a = src[1] as u16;
                let g = ((src[0] as u16 * a + 127) / 255) as u8;
                dst[0] = g;
                dst[1] = g;
                dst[2] = g;
                dst[3] = src[1];
            }
        }
        png::ColorType::Grayscale => {
            for (&g, dst) in raw.iter().zip(rgba.chunks_exact_mut(4)) {
                dst[0] = g;
                dst[1] = g;
                dst[2] = g;
                dst[3] = 255;
            }
        }
        _ => return None,
    }

    if w <= max_w && h <= max_h {
        return Some(DecodedImage {
            width: w,
            height: h,
            data: Arc::new(rgba),
        });
    }

    let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    let tw = ((w as f32 * scale).round() as u32).max(1);
    let th = ((h as f32 * scale).round() as u32).max(1);
    let src_pixmap = tiny_skia::PixmapRef::from_bytes(&rgba, w, h)?;
    let mut dst_pixmap = tiny_skia::Pixmap::new(tw, th)?;
    let paint = tiny_skia::PixmapPaint {
        opacity: 1.0,
        blend_mode: tiny_skia::BlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Bilinear,
    };
    dst_pixmap.draw_pixmap(
        0,
        0,
        src_pixmap,
        &paint,
        tiny_skia::Transform::from_scale(tw as f32 / w as f32, th as f32 / h as f32),
        None,
    );
    Some(DecodedImage {
        width: tw,
        height: th,
        data: Arc::new(dst_pixmap.take()),
    })
}

fn decode_png_file(path: &Path, target_size: u32) -> Option<DecodedImage> {
    let bytes = fs::read(path).ok()?;
    decode_png_bytes(&bytes, target_size, target_size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn only_listed_desktop_actions_with_commands_are_available() {
        let raw = "[Desktop Action private]\nName=Private Window\nExec=browser --private %U\n[Desktop Action other]\nName=Other\nExec=other\n[Desktop Action missing]\nName=Missing";
        let actions = desktop_actions(raw, "missing;private;");
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].name, "Private Window");
        assert_eq!(actions[0].command, ["browser", "--private"]);
    }

    #[test]
    fn live_refresh_indexes_new_removes_uninstalled_and_prunes_usage() {
        let root = env::temp_dir().join(format!(
            "folio-apps-refresh-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let local_dir = root.join("local");
        let gen1 = root.join("gen1");
        let gen2 = root.join("gen2");
        let profile_link = root.join("current");
        fs::create_dir_all(&local_dir).unwrap();
        fs::create_dir_all(&gen1).unwrap();
        fs::create_dir_all(&gen2).unwrap();

        let desktop = |name: &str, exec: &str| {
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\n")
        };
        fs::write(gen1.join("alpha.desktop"), desktop("Alpha", "alpha")).unwrap();
        fs::write(gen1.join("beta.desktop"), desktop("Beta", "beta")).unwrap();
        symlink(&gen1, &profile_link).unwrap();

        let dirs = vec![local_dir.clone(), profile_link.clone()];
        let initial_apps = scan_desktop_entries_in(&dirs);
        let store = AppStore {
            apps: Arc::new(RwLock::new(Arc::new(AppData::new(initial_apps)))),
            icons: Arc::new(RwLock::new(HashMap::new())),
            usage: Arc::new(RwLock::new(Arc::new(HashMap::from([
                ("alpha".to_string(), 5),
                ("beta".to_string(), 3),
                ("stale-gone".to_string(), 9),
            ])))),
            fingerprint: Arc::new(RwLock::new(fingerprint_dirs(&dirs))),
            refreshing: Arc::new(AtomicBool::new(false)),
            usage_path: root.join("usage.json"),
        };

        // Unchanged dirs -> fast no-op
        assert!(!store.refresh_in_dirs(&dirs, false, None));

        // 1. Add a new local app
        fs::write(local_dir.join("gamma.desktop"), desktop("Gamma", "gamma")).unwrap();
        assert!(store.refresh_in_dirs(&dirs, false, None));
        let ids: Vec<String> = store.snapshot_apps().iter().map(|a| a.id.clone()).collect();
        assert_eq!(ids, vec!["alpha", "beta", "gamma"]);
        // Stale usage pruned during refresh
        assert!(!store.snapshot_usage().contains_key("stale-gone"));

        // 2. Simulate NixOS/Home Manager profile switch removing beta and adding delta
        fs::write(gen2.join("alpha.desktop"), desktop("Alpha", "alpha")).unwrap();
        fs::write(gen2.join("delta.desktop"), desktop("Delta", "delta")).unwrap();
        fs::remove_file(&profile_link).unwrap();
        symlink(&gen2, &profile_link).unwrap();

        assert!(store.refresh_in_dirs(&dirs, false, None));
        let ids: Vec<String> = store.snapshot_apps().iter().map(|a| a.id.clone()).collect();
        assert_eq!(ids, vec!["alpha", "delta", "gamma"]);
        assert!(store.snapshot_usage().contains_key("alpha"));
        assert!(!store.snapshot_usage().contains_key("beta"));

        // 3. Hide alpha via local override
        fs::write(
            local_dir.join("alpha.desktop"),
            "[Desktop Entry]\nType=Application\nName=Alpha\nExec=alpha\nHidden=true\n",
        )
        .unwrap();
        assert!(store.refresh_in_dirs(&dirs, false, None));
        let ids: Vec<String> = store.snapshot_apps().iter().map(|a| a.id.clone()).collect();
        assert_eq!(ids, vec!["delta", "gamma"]);
        assert!(!store.snapshot_usage().contains_key("alpha"));

        let _ = fs::remove_dir_all(&root);
    }
}
