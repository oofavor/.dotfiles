use serde::Deserialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_hex(s: &str) -> Self {
        let hex = s.trim().trim_start_matches('#');
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
            return Self::new(r, g, b, 255);
        }
        if hex.len() == 3 {
            let expand = |i| {
                let v = u8::from_str_radix(&hex[i..i + 1], 16).unwrap_or(0);
                v * 17
            };
            return Self::new(expand(0), expand(1), expand(2), 255);
        }
        Self::new(0, 0, 0, 255)
    }

    pub fn alpha(self, a: f32) -> Self {
        let alpha = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self::new(self.r, self.g, self.b, alpha)
    }

    pub fn mix(self, other: Self, amount: f32) -> Self {
        let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
        Self::new(blend(self.r, other.r), blend(self.g, other.g), blend(self.b, other.b), blend(self.a, other.a))
    }

    pub fn to_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }

    /// Premultiplied ARGB8888 little-endian bytes [B, G, R, A] for wl_shm.
    pub fn to_wl_argb8888(self) -> [u8; 4] {
        let a = self.a as u16;
        let premul = |c: u8| ((c as u16 * a + 127) / 255) as u8;
        [premul(self.b), premul(self.g), premul(self.r), self.a]
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub is_light: bool,
    pub bg: Rgba,
    pub bg_alt: Rgba,
    pub panel_bg: Rgba,
    pub surface: Rgba,
    pub fg: Rgba,
    pub text_strong: Rgba,
    pub dim: Rgba,
    pub outline: Rgba,
    pub hairline: Rgba,
    pub accent: Rgba,
    pub secondary: Rgba,
    pub bar_alert: Rgba,
    pub scrim: Rgba,
    last_mtime: Option<SystemTime>,
}

#[derive(Deserialize)]
struct LiveThemeJson {
    id: String,
    name: Option<String>,
    mode: Option<String>,
    accent: Option<String>,
    secondary: Option<String>,
    base08: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeSwatch {
    pub id: &'static str,
    pub name: &'static str,
    pub is_light: bool,
    pub bg: Rgba,
    pub fg: Rgba,
    pub accent: Rgba,
}

const THEME_SWATCHES: &[ThemeSwatch] = &[
    ThemeSwatch {
        id: "ember",
        name: "Ember & Mint",
        is_light: false,
        bg: Rgba::new(0x0c, 0x0d, 0x0f, 255),
        fg: Rgba::new(0xef, 0xef, 0xf2, 255),
        accent: Rgba::new(0xff, 0x80, 0x66, 255),
    },
    ThemeSwatch {
        id: "iris",
        name: "Iris & Apricot",
        is_light: false,
        bg: Rgba::new(0x0c, 0x0d, 0x0f, 255),
        fg: Rgba::new(0xef, 0xef, 0xf2, 255),
        accent: Rgba::new(0xb6, 0xa0, 0xff, 255),
    },
    ThemeSwatch {
        id: "mono",
        name: "Mono",
        is_light: false,
        bg: Rgba::new(0x1a, 0x19, 0x18, 255),
        fg: Rgba::new(0xdc, 0xd7, 0xcb, 255),
        accent: Rgba::new(0xff, 0x60, 0x48, 255),
    },
    ThemeSwatch {
        id: "paper",
        name: "Paper",
        is_light: true,
        bg: Rgba::new(0xf2, 0xef, 0xe8, 255),
        fg: Rgba::new(0x1d, 0x1c, 0x1a, 255),
        accent: Rgba::new(0xba, 0x31, 0x19, 255),
    },
];

pub fn theme_swatches() -> &'static [ThemeSwatch] {
    THEME_SWATCHES
}

pub fn swatch_for(id: &str) -> Option<ThemeSwatch> {
    theme_swatches().iter().copied().find(|s| s.id == id)
}

impl Theme {
    pub fn preset(id: &str) -> Self {
        match id {
            "paper" => {
                let bg = Rgba::from_hex("#f4f3f0");
                let fg = Rgba::from_hex("#1a1a1a");
                let signal = Rgba::from_hex("#d93829");
                let dim = Rgba::from_hex("#625f5a");
                Self {
                    id: "paper".into(),
                    name: "Paper".into(),
                    is_light: true,
                    bg,
                    bg_alt: Rgba::from_hex("#eae8e3"),
                    panel_bg: bg,
                    surface: Rgba::from_hex("#dfddd7"),
                    fg,
                    text_strong: Rgba::from_hex("#0d0d0d"),
                    dim,
                    outline: Rgba::from_hex("#c6c4be"),
                    hairline: Rgba::new(0, 0, 0, 24),
                    accent: signal,
                    secondary: Rgba::from_hex("#229954"),
                    bar_alert: signal,
                    scrim: Rgba::new(0, 0, 0, 18),
                    last_mtime: None,
                }
            }
            "ember" => Self::raycast_dark(
                "ember",
                "Ember & Mint",
                Rgba::from_hex("#ff8066"),
                Rgba::from_hex("#92d8c0"),
                Rgba::from_hex("#ff6363"),
            ),
            "iris" => Self::raycast_dark(
                "iris",
                "Iris & Apricot",
                Rgba::from_hex("#b6a0ff"),
                Rgba::from_hex("#ffbd85"),
                Rgba::from_hex("#ff6363"),
            ),
            _ => Self::raycast_dark(
                "mono",
                "Mono",
                Rgba::from_hex("#ff6363"),
                Rgba::from_hex("#38c97a"),
                Rgba::from_hex("#ff6363"),
            ),
        }
    }

    fn raycast_dark(
        id: &str,
        name: &str,
        accent: Rgba,
        secondary: Rgba,
        bar_alert: Rgba,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            is_light: false,
            bg: Rgba::from_hex("#0a0a0a"),
            bg_alt: Rgba::from_hex("#29292d"),
            panel_bg: Rgba::from_hex("#19191c"),
            surface: Rgba::from_hex("#37373c"),
            fg: Rgba::from_hex("#ffffff"),
            text_strong: Rgba::from_hex("#ffffff"),
            dim: Rgba::from_hex("#acacb4"),
            outline: Rgba::from_hex("#505058"),
            hairline: Rgba::from_hex("#2c2c2c"),
            accent,
            secondary,
            bar_alert,
            scrim: Rgba::new(0, 0, 0, 30),
            last_mtime: None,
        }
    }

    pub fn load(path: &Path) -> Self {
        let mut t = Self::preset("mono");
        t.reload_if_changed(path);
        t
    }

    pub fn reload_if_changed(&mut self, path: &Path) -> bool {
        let Ok(meta) = fs::metadata(path) else {
            return false;
        };
        let mtime = meta.modified().ok();
        if mtime.is_some() && mtime == self.last_mtime {
            return false;
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return false;
        };
        let Ok(obj) = serde_json::from_str::<LiveThemeJson>(&raw) else {
            return false;
        };
        let is_paper = obj.id == "paper" || obj.mode.as_deref() == Some("light");
        let mut next = if is_paper {
            Self::preset("paper")
        } else {
            let mut base = Self::preset(&obj.id);
            if let Some(n) = obj.name {
                base.name = n;
            }
            if let Some(c) = obj.accent.as_deref().map(Rgba::from_hex) {
                base.accent = c;
            }
            if let Some(c) = obj.secondary.as_deref().map(Rgba::from_hex) {
                base.secondary = c;
            }
            if let Some(c) = obj.base08.as_deref().map(Rgba::from_hex) {
                base.bar_alert = c;
            }
            base
        };
        next.last_mtime = mtime;
        *self = next;
        true
    }
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub launcher_sock: PathBuf,
    pub qs_sock: PathBuf,
    pub theme_file: PathBuf,
    pub notes_file: PathBuf,
    pub emoji_file: PathBuf,
    pub usage_file: PathBuf,
    pub search_file: PathBuf,
    pub fonts_dir: PathBuf,
    pub qalc_bin: String,
    pub wl_copy_bin: String,
    pub cliphist_bin: String,
    pub magick_bin: String,
    pub theme_switch_bin: String,
    pub lock_command: String,
    pub terminal_bin: String,
    pub editor_bin: String,
    pub fd_bin: String,
    pub bar_total: i32,
}

fn parse_generated_qml_string(contents: &str, key: &str) -> Option<String> {
    let needle = format!("readonly property string {key}: \"");
    let start = contents.find(&needle)? + needle.len();
    let rest = &contents[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

impl AppConfig {
    pub fn load() -> Self {
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let xdg_config = env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
        let xdg_state =
            env::var("XDG_STATE_HOME").unwrap_or_else(|_| format!("{home}/.local/state"));
        let runtime_dir = PathBuf::from(
            env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into()),
        );

        let generated_path = PathBuf::from(&xdg_config).join("quickshell/common/Generated.qml");
        let gen_qml = fs::read_to_string(&generated_path).unwrap_or_default();

        let env_or = |var: &str, qml_key: &str, fallback: &str| -> String {
            if let Ok(v) = env::var(var)
                && !v.is_empty()
            {
                return v;
            }
            if !qml_key.is_empty()
                && let Some(v) = parse_generated_qml_string(&gen_qml, qml_key)
                && !v.is_empty()
            {
                return v;
            }
            fallback.to_string()
        };

        let fonts_dir = env::var("FOLIO_FONTS_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".local/share/fonts/folio"));

        let usage_file = PathBuf::from(&xdg_state).join("folio-launcher/usage.json");

        Self {
            launcher_sock: runtime_dir.join("folio-launcher.sock"),
            qs_sock: runtime_dir.join("folio-qs.sock"),
            theme_file: PathBuf::from(env_or(
                "FOLIO_THEME_FILE",
                "themeFile",
                &format!("{xdg_config}/theme/current.json"),
            )),
            notes_file: PathBuf::from(env_or(
                "FOLIO_NOTES_FILE",
                "notesFile",
                &format!("{home}/obsidian/Base/DUMP.md"),
            )),
            emoji_file: PathBuf::from(env_or("FOLIO_EMOJI_FILE", "emojiFile", "")),
            usage_file,
            search_file: PathBuf::from(&xdg_config).join("folio-launcher/search.json"),
            fonts_dir,
            qalc_bin: env_or("FOLIO_QALC", "qalc", "qalc"),
            wl_copy_bin: env_or("FOLIO_WL_COPY", "wlCopy", "wl-copy"),
            cliphist_bin: env_or("FOLIO_CLIPHIST", "cliphist", "cliphist"),
            magick_bin: env_or("FOLIO_MAGICK", "magick", "magick"),
            theme_switch_bin: env_or("FOLIO_THEME_SWITCH", "themeSwitch", "theme-switch"),
            lock_command: env_or("FOLIO_LOCK_CMD", "", "swaylock"),
            terminal_bin: env::var("FOLIO_TERMINAL").unwrap_or_else(|_| "ghostty".into()),
            editor_bin: env::var("FOLIO_EDITOR")
                .ok()
                .filter(|s| !s.is_empty())
                .or_else(|| env::var("EDITOR").ok().filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "nvim".into()),
            fd_bin: env_or("FOLIO_FD", "", "fd"),
            bar_total: 28,
        }
    }

    pub fn note_name(&self) -> String {
        self.notes_file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("DUMP.md")
            .to_string()
    }
}
