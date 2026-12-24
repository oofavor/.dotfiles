use serde::Deserialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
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
        if !hex.bytes().all(|c| c.is_ascii_hexdigit()) { return Self::new(0, 0, 0, 255); }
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

const DEFAULT_THEME_SWATCHES: &[ThemeSwatch] = &[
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
        bg: Rgba::new(0x09, 0x0a, 0x0c, 255),
        fg: Rgba::new(0xd4, 0xd5, 0xda, 255),
        accent: Rgba::new(0xf0, 0xf0, 0xf2, 255),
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

static LOADED_SWATCHES: OnceLock<Vec<ThemeSwatch>> = OnceLock::new();

pub fn load_theme_catalog(path: &Path) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
        return;
    };
    let parsed: Vec<ThemeSwatch> = items
        .into_iter()
        .filter_map(|v| {
            let obj = v.as_object()?;
            let id = obj.get("id")?.as_str()?.to_string();
            let name = obj.get("name")?.as_str()?.to_string();
            let is_light = obj.get("mode").and_then(|m| m.as_str()) == Some("light");
            let bg = Rgba::from_hex(obj.get("base00").and_then(|s| s.as_str())?);
            let fg = Rgba::from_hex(obj.get("base05").and_then(|s| s.as_str())?);
            let accent_key = obj.get("accent").and_then(|s| s.as_str()).unwrap_or("base08");
            let accent_hex = obj
                .get(accent_key)
                .or_else(|| obj.get("base08"))
                .and_then(|s| s.as_str())
                .unwrap_or("#ff8066");
            let accent = Rgba::from_hex(accent_hex);
            Some(ThemeSwatch {
                id: Box::leak(id.into_boxed_str()),
                name: Box::leak(name.into_boxed_str()),
                is_light,
                bg,
                fg,
                accent,
            })
        })
        .collect();
    if !parsed.is_empty() {
        let _ = LOADED_SWATCHES.set(parsed);
    }
}

pub fn theme_swatches() -> &'static [ThemeSwatch] {
    LOADED_SWATCHES
        .get()
        .map(Vec::as_slice)
        .unwrap_or(DEFAULT_THEME_SWATCHES)
}

pub fn swatch_for(id: &str) -> Option<ThemeSwatch> {
    theme_swatches().iter().copied().find(|s| s.id == id)
}

impl Theme {
    pub fn preset(id: &str) -> Self {
        // Mono uses an opaque silver-on-ink sheet. Keep Obsidian for the other palettes.
        let swatch = swatch_for(id)
            .or_else(|| swatch_for("mono"))
            .unwrap_or(DEFAULT_THEME_SWATCHES[2]);
        if swatch.id == "mono" {
            return Self {
                id: swatch.id.into(),
                name: swatch.name.into(),
                is_light: false,
                bg: swatch.bg,
                bg_alt: Rgba::from_hex("#191a1e"),
                panel_bg: Rgba::from_hex("#101114"),
                surface: Rgba::from_hex("#242529"),
                fg: swatch.fg,
                text_strong: Rgba::from_hex("#f0f0f2"),
                dim: Rgba::from_hex("#92959e"),
                outline: Rgba::from_hex("#383a40"),
                hairline: Rgba::from_hex("#242529"),
                accent: swatch.accent,
                secondary: Rgba::from_hex("#a7c9b3"),
                bar_alert: Rgba::from_hex("#f59d98"),
                scrim: Rgba::new(5, 6, 8, 92),
                last_mtime: None,
            };
        }
        Self {
            id: swatch.id.into(),
            name: swatch.name.into(),
            is_light: false,
            bg: Rgba::from_hex("#0d0d11"),
            bg_alt: Rgba::from_hex("#25252c"),
            panel_bg: Rgba::from_hex("#1c1c22"),
            surface: Rgba::from_hex("#303038"),
            fg: Rgba::from_hex("#efeff2"),
            text_strong: Rgba::from_hex("#ffffff"),
            dim: Rgba::from_hex("#b0afb9"),
            outline: Rgba::new(230, 228, 255, 39),
            hairline: Rgba::new(230, 228, 255, 22),
            accent: Rgba::from_hex("#c2b9f5"),
            secondary: Rgba::from_hex("#76dcaf"),
            bar_alert: Rgba::from_hex("#ff9389"),
            scrim: Rgba::new(8, 9, 14, 38),
            last_mtime: None,
        }
    }

    pub fn selection(&self) -> Rgba {
        self.accent.mix(self.fg, 0.38).alpha(0.14)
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
        let mut next = Self::preset(&obj.id);
        if let Some(name) = obj.name {
            next.name = name;
        }
        next.last_mtime = mtime;
        *self = next;
        true
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Default))]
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
    pub pdftocairo_bin: String,
    pub brightnessctl_bin: String,
    pub wpctl_bin: String,
    pub theme_switch_bin: String,
    pub lock_command: String,
    pub terminal_bin: String,
    pub editor_bin: String,
    pub rex_bin: String,
    pub rex_rune_bin: String,
    pub internal_output: String,
    pub bar_total: i32,
}

// The approved theme picker predates the silver Mono accent. Pin its inputs,
// including order, independently of the installed desktop theme catalog.
#[cfg(feature = "render-test")]
pub fn install_visual_catalog() {
    let mut fixtures = DEFAULT_THEME_SWATCHES.to_vec();
    fixtures.iter_mut().find(|s| s.id == "mono").unwrap().accent = Rgba::new(255, 96, 72, 255);
    LOADED_SWATCHES.set(fixtures).expect("install fixture before loading config");
}

pub fn socket_path(variable: &str, name: &str) -> PathBuf {
    env::var_os(variable).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into())).join(name)
    })
}

impl AppConfig {
    pub fn load() -> Self {
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let xdg_config = env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
        let xdg_state =
            env::var("XDG_STATE_HOME").unwrap_or_else(|_| format!("{home}/.local/state"));
        let env_or = |var: &str, fallback: &str| -> String {
            if let Ok(v) = env::var(var)
                && !v.is_empty()
            {
                return v;
            }
            fallback.to_string()
        };

        let fonts_dir = env::var("DASI_FONTS_DIR")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".local/share/fonts/dasi"));

        if let Ok(catalog) = env::var("DASI_THEME_CATALOG")
            && !catalog.is_empty()
        {
            load_theme_catalog(Path::new(&catalog));
        }

        let usage_file = PathBuf::from(&xdg_state).join("dasi-launcher/usage.json");

        Self {
            launcher_sock: socket_path("DASI_LAUNCHER_SOCK", "dasi-launcher.sock"),
            qs_sock: socket_path("DASI_QS_SOCK", "dasi-qs.sock"),
            theme_file: PathBuf::from(env_or(
                "DASI_THEME_FILE",
                &format!("{xdg_config}/theme/current.json"),
            )),
            notes_file: PathBuf::from(env_or(
                "DASI_NOTES_FILE",
                &format!("{home}/obsidian/Base/DUMP.md"),
            )),
            emoji_file: PathBuf::from(env_or("DASI_EMOJI_FILE", "")),
            usage_file,
            search_file: PathBuf::from(&xdg_config).join("dasi-launcher/search.json"),
            fonts_dir,
            qalc_bin: env_or("DASI_QALC", "qalc"),
            wl_copy_bin: env_or("DASI_WL_COPY", "wl-copy"),
            cliphist_bin: env_or("DASI_CLIPHIST", "cliphist"),
            magick_bin: env_or("DASI_MAGICK", "magick"),
            pdftocairo_bin: env_or("DASI_PDFTOCAIRO", "pdftocairo"),
            brightnessctl_bin: env_or("DASI_BRIGHTNESSCTL", "brightnessctl"),
            wpctl_bin: env_or("DASI_WPCTL", "wpctl"),
            theme_switch_bin: env_or("DASI_THEME_SWITCH", "theme-switch"),
            lock_command: env_or("DASI_LOCK_CMD", "swaylock"),
            terminal_bin: env::var("DASI_TERMINAL").unwrap_or_else(|_| "ghostty".into()),
            editor_bin: env::var("DASI_EDITOR")
                .ok()
                .filter(|s| !s.is_empty())
                .or_else(|| env::var("EDITOR").ok().filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "nvim".into()),
            rex_bin: env_or("DASI_REX", "rex"),
            rex_rune_bin: env_or("DASI_REX_RUNE", "rex-rune"),
            internal_output: env_or("DASI_INTERNAL_OUTPUT", ""),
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

#[test]
fn colors_reject_invalid_utf8_boundaries() {
    for invalid in ["#€", "#€€", "#ffzzff"] {
        assert_eq!(Rgba::from_hex(invalid), Rgba::new(0, 0, 0, 255));
    }
    assert_eq!(Rgba::from_hex("#abc"), Rgba::new(170, 187, 204, 255));
}
