mod actions;
mod apps;
mod config;
mod fuzzy;
mod math;
mod motion;
mod niri;
mod preferences;
mod qs_ipc;
mod render;
mod sources;
mod state;
mod wayland;

use crate::apps::AppStore;
use crate::config::{AppConfig, Theme};
use crate::niri::NiriClient;
use crate::qs_ipc::{QsBluetooth, QsBtDevice, QsNotice, QsNotifications, QsPower, QsState, QsWifi, QsWifiNet};
use crate::render::{Renderer, compute_layout, render_full_preview};
use crate::state::LauncherState;

use serde_json::json;
use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

fn runtime_sock(name: &str) -> PathBuf {
    let dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(dir).join(name)
}

fn send_daemon_cmd(cmd: &str, prefix: &str) -> Result<(), String> {
    let sock = env::var("FOLIO_LAUNCHER_SOCK")
        .map(PathBuf::from)
        .unwrap_or_else(|_| runtime_sock("folio-launcher.sock"));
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
        eprintln!("usage: folio-launcher qs <target> <fn> [args...]");
        return ExitCode::from(2);
    }
    let target = &args[0];
    let func = &args[1];
    let rest: Vec<&str> = args[2..].iter().map(String::as_str).collect();
    let sock = env::var("FOLIO_QS_SOCK")
        .map(PathBuf::from)
        .unwrap_or_else(|_| runtime_sock("folio-qs.sock"));

    match qs_ipc::call_qs(&sock, target, func, &rest) {
        Ok(resp) => {
            if !resp.is_empty() && resp != "ok" {
                println!("{resp}");
            }
            ExitCode::SUCCESS
        }
        Err(_) => {
            // Fallback to native quickshell ipc call if FastIpc isn't running yet.
            let mut cmd = Command::new("quickshell");
            cmd.args(["ipc", "call", target, func]);
            for a in &args[2..] {
                cmd.arg(a);
            }
            match cmd.status() {
                Ok(st) if st.success() => ExitCode::SUCCESS,
                Ok(st) => ExitCode::from(st.code().unwrap_or(1) as u8),
                Err(e) => {
                    eprintln!("folio-launcher qs: FastIpc and quickshell fallback failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return match send_daemon_cmd("toggle", "") {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("folio-launcher: {e}");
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
                    // Fallback to Quickshell launcher via FastIpc if daemon isn't running.
                    let sock = env::var("FOLIO_QS_SOCK")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| runtime_sock("folio-qs.sock"));
                    let fallback_ok = match args[0].as_str() {
                        "close" => qs_ipc::call_qs(&sock, "panels", "close", &[]).is_ok(),
                        "toggle" if prefix.is_empty() => {
                            qs_ipc::call_qs(&sock, "panels", "toggle", &["launcher"]).is_ok()
                        }
                        _ => qs_ipc::call_qs(&sock, "panels", "launcher", &[prefix]).is_ok(),
                    };
                    if fallback_ok {
                        return ExitCode::SUCCESS;
                    }
                    eprintln!("folio-launcher: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "qs" => return run_qs_cli(&args[1..]),
        "daemon" => {
            let cfg = AppConfig::load();
            if let Err(e) = wayland::run_daemon(cfg) {
                eprintln!("folio-launcher daemon error: {e}");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
        "render-test" => {
            let out_dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp/folio-render-test"));
            if let Err(e) = run_render_test(&out_dir) {
                eprintln!("render-test failed: {e}");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
        "-h" | "--help" | "help" => {
            println!(
                "folio-launcher — sub-millisecond Wayland launcher & fast Quickshell IPC\n\
                 \n\
                 Usage:\n\
                 \x20 folio-launcher daemon                 Run resident Wayland daemon\n\
                 \x20 folio-launcher toggle [prefix]        Toggle launcher (or switch mode)\n\
                 \x20 folio-launcher open [prefix]          Open launcher with optional prefix\n\
                 \x20 folio-launcher close                  Close launcher\n\
                 \x20 folio-launcher qs <target> <fn> [...] Fast Unix-socket IPC to Quickshell\n\
                 \x20 folio-launcher render-test <dir>      Run logic checks, benchmark & PNG renders"
            );
            return ExitCode::SUCCESS;
        }
        other => {
            eprintln!("unknown subcommand: {other}");
            return ExitCode::from(2);
        }
    }
}

fn mock_qs_state() -> QsState {
    use crate::qs_ipc::{QsAudio, QsDisplay, QsMedia, QsPowerMode, QsToggles};
    QsState {
        bar_hidden: false,
        view: "minimal".into(),
        theme_id: "iris".into(),
        theme_name: "Iris & Apricot".into(),
        colour: true,
        privacy: false,
        battery: "82%".into(),
        wifi: QsWifi {
            available: true,
            enabled: true,
            active: "Studio-5G".into(),
            label: "Studio-5G".into(),
            icon: "wifi".into(),
            vpn_name: String::new(),
            networks: vec![
                QsWifiNet {
                    name: "Studio-5G".into(),
                    signal: 84,
                    connected: true,
                    known: true,
                    secure: true,
                    changing: false,
                    icon: "wifi".into(),
                },
                QsWifiNet {
                    name: "CoffeeShop_Guest".into(),
                    signal: 62,
                    connected: false,
                    known: false,
                    secure: true,
                    changing: false,
                    icon: "wifi_2_bar".into(),
                },
                QsWifiNet {
                    name: "iPhone Hotspot".into(),
                    signal: 45,
                    connected: false,
                    known: true,
                    secure: true,
                    changing: false,
                    icon: "wifi_2_bar".into(),
                },
            ],
        },
        bluetooth: QsBluetooth {
            available: true,
            enabled: true,
            starting: false,
            label: "AirPods Pro".into(),
            icon: "bluetooth_connected".into(),
            power_error: String::new(),
            devices: vec![
                QsBtDevice {
                    name: "AirPods Pro".into(),
                    label: "AirPods Pro · 82%".into(),
                    address: "AA:BB:CC:DD:EE:01".into(),
                    paired: true,
                    connected: true,
                    pairing: false,
                    connecting: false,
                    icon: "headphones".into(),
                },
                QsBtDevice {
                    name: "HHKB Hybrid".into(),
                    label: "HHKB Hybrid".into(),
                    address: "AA:BB:CC:DD:EE:02".into(),
                    paired: true,
                    connected: false,
                    pairing: false,
                    connecting: false,
                    icon: "keyboard".into(),
                },
            ],
        },
        power: QsPower {
            available: true,
            active_name: "Balanced".into(),
            active_icon: "balance".into(),
            modes: vec![
                QsPowerMode {
                    id: 0,
                    key: "saver".into(),
                    name: "Power saver".into(),
                    detail: "Maximum battery life".into(),
                    icon: "energy_savings_leaf".into(),
                    active: false,
                },
                QsPowerMode {
                    id: 1,
                    key: "balanced".into(),
                    name: "Balanced".into(),
                    detail: "Default performance".into(),
                    icon: "balance".into(),
                    active: true,
                },
                QsPowerMode {
                    id: 2,
                    key: "performance".into(),
                    name: "Performance".into(),
                    detail: "Peak CPU clock".into(),
                    icon: "speed".into(),
                    active: false,
                },
            ],
        },
        display: QsDisplay {
            available: true,
            choice: 119_998,
            rates: vec![60_000, 119_998],
        },
        audio: QsAudio {
            muted: false,
            mic_muted: false,
            volume: 65,
            device_name: "Built-in Speakers".into(),
            outputs: vec![qs_ipc::QsOutput {
                name: "speaker".into(),
                label: "Built-in Speakers".into(),
                active: true,
            }],
        },
        media: QsMedia {
            active: true,
            playing: true,
            title: "Midnight City".into(),
            artist: "M83".into(),
        },
        toggles: QsToggles {
            night_light: false,
            caffeine: false,
            dnd: false,
            focus_seconds: 1560,
        },
        notifications: QsNotifications {
            count: 2,
            unread_count: 1,
            items: vec![
                QsNotice {
                    id: 1,
                    sender: "GitHub".into(),
                    summary: "PR #42 approved by reviewer".into(),
                    body: "Looks great — ready to merge into main.".into(),
                    unread: true,
                    ago: "2m".into(),
                    actions: vec![],
                },
                QsNotice {
                    id: 2,
                    sender: "System".into(),
                    summary: "Backup finished".into(),
                    body: "Snapshot saved to studio-nas (14.2 GB).".into(),
                    unread: false,
                    ago: "18m".into(),
                    actions: vec![],
                },
            ],
        },
    }
}

fn save_png(path: &Path, pm: &tiny_skia::Pixmap) -> Result<(), Box<dyn std::error::Error>> {
    pm.save_png(path)?;
    Ok(())
}

fn run_render_test(out_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(out_dir)?;

    // 1. Unit checks for fuzzy, math, and state logic.
    assert!(
        fuzzy::fuzzy_score("gty", &["Ghostty"]).is_some(),
        "fuzzy gty -> Ghostty"
    );
    assert!(
        fuzzy::fuzzy_score("ff", &["Firefox"]).is_some(),
        "fuzzy ff -> Firefox"
    );
    assert!(math::looks_like_math("240 * 1.15"));
    assert_eq!(math::eval_fast("240 * 1.15").as_deref(), Some("276"));
    assert_eq!(math::eval_fast("sqrt(144) + 2^3").as_deref(), Some("20"));
    assert!(!math::looks_like_math("ghostty"));

    let t_init = Instant::now();
    let cfg = AppConfig::load();
    let apps = AppStore::load(cfg.usage_file.clone(), None);
    // Give icon pre-rasterizer a brief moment so real app icons show up in render-test!
    std::thread::sleep(Duration::from_millis(120));
    let niri = NiriClient::start(None);
    let emojis = sources::load_emojis(&cfg.emoji_file);
    let mut renderer = Renderer::new(&cfg);
    let mut state = LauncherState::new(cfg, apps, niri, emojis);
    state.qs = mock_qs_state();
    state.prefs = Default::default();
    state.open = true;
    let app_count = state.apps.apps.read().map(|v| v.len()).unwrap_or(0);
    println!(
        "Init: {:.1}ms | apps={} | emojis={}",
        t_init.elapsed().as_secs_f64() * 1000.0,
        app_count,
        state.emojis.len()
    );

    // 2. Render suite across themes and modes.
    let scenarios: Vec<(&str, &str, Box<dyn Fn(&mut LauncherState)>)> = vec![
        (
            "01_iris_home.png",
            "iris",
            Box::new(|s| {
                s.start("");
            }),
        ),
        (
            "02_paper_home.png",
            "paper",
            Box::new(|s| {
                s.start("");
            }),
        ),
        (
            "03_iris_fuzzy_gty.png",
            "iris",
            Box::new(|s| {
                s.start("");
                s.insert_text("gty");
            }),
        ),
        (
            "04_iris_calc.png",
            "iris",
            Box::new(|s| {
                s.start("=240 * 1.15 + sqrt(144)");
            }),
        ),
        (
            "05_iris_controls.png",
            "iris",
            Box::new(|s| {
                s.start("@");
            }),
        ),
        (
            "06_iris_wifi_ghost.png",
            "iris",
            Box::new(|s| {
                s.start("@wifi ");
                s.insert_text("co");
            }),
        ),
        (
            "07_iris_themes.png",
            "iris",
            Box::new(|s| {
                s.start("@theme ");
            }),
        ),
        (
            "08_iris_emoji.png",
            "iris",
            Box::new(|s| {
                s.start(":fire");
            }),
        ),
        (
            "09_iris_armed_power.png",
            "iris",
            Box::new(|s| {
                s.start("@power ");
                if let Some(idx) = s.items.iter().position(|it| it.confirm) {
                    s.activate(idx, false);
                }
            }),
        ),
        (
            "10_iris_wifi_password.png",
            "iris",
            Box::new(|s| {
                s.start("@wifi connect ");
                s.pending_network = Some("CoffeeShop_Guest".into());
                s.password = "hunter2".into();
                s.rebuild_items();
            }),
        ),
        (
            "11_paper_notifications.png",
            "paper",
            Box::new(|s| {
                s.start("@notifications ");
            }),
        ),
        (
            "12_iris_actions.png",
            "iris",
            Box::new(|s| {
                s.start("@bt");
                s.toggle_panel();
            }),
        ),
        (
            "13_paper_actions.png",
            "paper",
            Box::new(|s| {
                s.start("=2+2");
                s.toggle_panel();
                s.panel.as_mut().unwrap().edit("expression");
            }),
        ),
        (
            "14_iris_selection.png",
            "iris",
            Box::new(|s| {
                s.start("");
                if s.items.len() > 2 {
                    s.selected = 1;
                }
            }),
        ),
        (
            "15_iris_vim_preview_clip.png",
            "iris",
            Box::new(|s| {
                s.start(";");
                s.clip_entries = vec![
                    "42\tnix develop --cores 2 .#launcher --command cargo test --profile fast".into(),
                    "41\t#b6a0ff".into(),
                    "40\thttps://github.com/nvim-telescope/telescope.nvim".into(),
                    "39\tgit commit --amend --no-edit".into(),
                ];
                s.loading_clip = false;
                s.rebuild_items();
            }),
        ),
        (
            "16_iris_vim_help.png",
            "iris",
            Box::new(|s| {
                s.start("");
                s.toggle_help();
            }),
        ),
        (
            "17_iris_vim_controls_crumb.png",
            "iris",
            Box::new(|s| {
                s.start("@");
                s.start("@wifi ");
                s.start("@wifi connect ");
            }),
        ),
        (
            "18_paper_vim_themes.png",
            "paper",
            Box::new(|s| {
                s.start("@theme ");
                if s.items.len() > 1 {
                    s.selected = 1;
                }
            }),
        ),
        (
            "19_iris_vim_files.png",
            "iris",
            Box::new(|s| {
                s.file_entries = vec![
                    crate::sources::FileEntry {
                        name: "flake.nix".into(),
                        rel_path: "~/.dotfiles/flake.nix".into(),
                        parent_rel: "~/.dotfiles".into(),
                        abs_path: "/home/demo/.dotfiles/flake.nix".into(),
                        is_dir: false,
                        is_text: true,
                        ext: "nix".into(),
                    },
                    crate::sources::FileEntry {
                        name: "state.rs".into(),
                        rel_path: "~/.dotfiles/home/desktop/launcher/src/state.rs".into(),
                        parent_rel: "~/.dotfiles/home/desktop/launcher/src".into(),
                        abs_path: "/home/demo/.dotfiles/home/desktop/launcher/src/state.rs".into(),
                        is_dir: false,
                        is_text: true,
                        ext: "rs".into(),
                    },
                    crate::sources::FileEntry {
                        name: "render.rs".into(),
                        rel_path: "~/.dotfiles/home/desktop/launcher/src/render.rs".into(),
                        parent_rel: "~/.dotfiles/home/desktop/launcher/src".into(),
                        abs_path: "/home/demo/.dotfiles/home/desktop/launcher/src/render.rs".into(),
                        is_dir: false,
                        is_text: true,
                        ext: "rs".into(),
                    },
                    crate::sources::FileEntry {
                        name: "launcher".into(),
                        rel_path: "~/.dotfiles/home/desktop/launcher".into(),
                        parent_rel: "~/.dotfiles/home/desktop".into(),
                        abs_path: "/home/demo/.dotfiles/home/desktop/launcher".into(),
                        is_dir: true,
                        is_text: false,
                        ext: String::new(),
                    },
                ];
                s.file_previews.insert(
                    "/home/demo/.dotfiles/flake.nix".into(),
                    crate::sources::FilePreviewContent::Text {
                        lines: vec![
                            "{".into(),
                            "  description = \"NixOS & Home Manager\";".into(),
                            "".into(),
                            "  inputs = {".into(),
                            "    nixpkgs.url = \"github:nixos/nixpkgs\";".into(),
                            "    home-manager.url = \"github:nix-community/home-manager\";".into(),
                            "    niri.url = \"github:sodiboo/niri-flake\";".into(),
                            "  };".into(),
                            "".into(),
                            "  outputs = { self, nixpkgs, ... }: {".into(),
                            "    nixosConfigurations.laptop = mkHost {};".into(),
                            "  };".into(),
                            "}".into(),
                        ],
                        total_bytes: 1842,
                        truncated: true,
                    },
                );
                s.loading_files = false;
                s.start("?");
                let folder = s.items.iter().find(|row| row.name == "launcher").unwrap();
                assert_eq!(folder.kind_label(), "Folder");
            }),
        ),
        (
            "20_iris_long_query.png",
            "iris",
            Box::new(|s| {
                s.start(&format!("{}visible-end", "длинный-запрос-".repeat(10)));
                assert!(!s.empty_message().contains("visible-end"));
            }),
        ),
    ];

    for (filename, theme_id, setup) in scenarios {
        state.theme = Theme::preset(theme_id);
        state.open = true;
        state.show_help = false;
        state.preview_override = None;
        state.active_prefix.clear();
        state.locked_section.clear();
        state.locked_action.clear();
        state.pending_network = None;
        state.action_notice = None;
        state.nav_history.clear();
        setup(&mut state);
        let pm = render_full_preview(&mut renderer, &state, 1280, 800, 2.0);
        save_png(&out_dir.join(filename), &pm)?;
        println!(
            "Rendered {filename:<28} items={} heading={:?}",
            state.items.len(),
            state.heading()
        );
    }

    // Exercise the same contextual commands as keyboard and pointer activation.
    state.prefs.favorites = vec!["mode:@".into(), "mode:~".into()];
    state.start("");
    assert_eq!(state.items[0].key, "mode:@");
    assert_eq!(state.items[1].key, "mode:~");
    let run_action = |s: &mut LauncherState, label: &str| {
        s.toggle_panel();
        s.panel.as_mut().unwrap().edit(label);
        s.run_panel_action();
    };
    run_action(&mut state, "Move Favorite Down");
    assert_eq!(state.items[0].key, "mode:~");
    assert_eq!(state.selected, 1);
    run_action(&mut state, "Edit Search Alias");
    state.prefs.managed.insert("zz".into(), "mode:~".into());
    let panel = state.panel.as_mut().unwrap();
    panel.edit("zz");
    state.run_panel_action();
    assert!(state.panel.as_ref().unwrap().editing_alias());
    state.panel.as_mut().unwrap().edit("folio");
    state.run_panel_action();
    state.start("zzfolio");
    assert_eq!(state.items[0].key, "mode:@");
    run_action(&mut state, "Hide from Search");
    assert!(!state.items.iter().any(|row| row.key == "mode:@"));
    state.open_search_list(false);
    state.rebuild_items();
    state.run_panel_action();
    assert_eq!(state.items[0].key, "mode:@");
    state.activate(0, false);
    state.start("");
    state.open_search_list(true);
    state.run_panel_action();
    assert_eq!(state.input, "zzfolio");
    state.open_search_list(true);
    state.qs.privacy = true;
    state.rebuild_items();
    assert_eq!(state.panel.as_ref().unwrap().len(), 0);
    state.qs.privacy = false;
    state.prefs = Default::default();

    // A rounded search must still apply the exact compositor rate in mHz.
    let rate_id = "cmd:display.setChoice:119998";
    state.start("");
    assert!(!state.items.iter().any(|item| item.key == rate_id));
    for query in ["120", "120hz", "120 Hz", "@d 120", "@display 120hz"] {
        state.start(query);
        assert_eq!(state.items[0].key, rate_id);
        assert_eq!(state.items[0].badge, "Current");
        assert_eq!(state.items[0].connector(), Some("display"));
    }
    state.prefs.managed.insert("hz".into(), rate_id.into());
    state.start("hz");
    assert_eq!(state.items[0].key, rate_id);
    state.prefs.favorites.push(rate_id.into());
    state.start("");
    assert_eq!(state.items[0].key, rate_id);
    state.prefs = Default::default();
    for (query, key) in [("wifi", "cmd:Wi-Fi"), ("bluetooth", "cmd:Bluetooth"), ("audio", "cmd:Audio")] {
        state.start(query);
        assert!(state.items.iter().any(|item| item.key == key));
    }
    state.start("refresh rate");
    assert!(state.items.iter().any(|item| item.key == rate_id));
    state.start("@d ");
    assert!(state.items.iter().all(|item| item.connector() == Some("display")));
    state.start("@a ");
    assert_eq!(state.items[0].name, "Use Built-in Speakers");
    assert!(state.items[0].key.is_empty());
    assert!(!state.items.iter().any(|item| item.key == "cmd:Audio"));
    assert!(state.items.iter().all(|item| item.connector() == Some("audio")));
    for (query, key) in [("blue", "cmd:Bluetooth"), ("wi", "cmd:Wi-Fi"),
        ("aud", "cmd:Audio"), ("disp", "mode:@display"), ("pow", "cmd:Power & display"),
        ("them", "mode:@theme"), ("notif", "cmd:Notifications"), ("tmux", "mode:@tms"), ("ssh", "mode:@ssh")] {
        state.start(query);
        assert_eq!(state.items[0].key, key);
    }
    state.prefs.managed.insert("blue".into(), "mode:~".into());
    state.start("blue");
    assert_eq!(state.items[0].key, "mode:~");
    state.prefs = Default::default();
    state.start("headphones");
    assert!(state.items.iter().any(|item| item.name.contains("AirPods Pro · 82%") && item.key.is_empty()));
    state.qs.privacy = true;
    state.rebuild_items();
    assert!(!state.items.iter().any(|item| item.name.contains("AirPods")));
    state.qs.privacy = false;

    // Check layout stability and interrupted transitions with a deterministic clock.
    state.preview_override = None;
    state.show_help = false;
    state.start("");
    let home = compute_layout(&state, 1280, 800);
    let mut motion = motion::Motion::default();
    let now = Instant::now();
    motion.frame(now, &state, 0., false);
    state.insert_text("no-such-result-493821");
    assert!(!state.show_help);
    let empty = compute_layout(&state, 1280, 800);
    assert_eq!(home.sheet_h, empty.sheet_h);
    assert_eq!(home.footer_y, empty.footer_y);
    assert_eq!(motion.frame(now + Duration::from_millis(150), &state, 0., false).offset, 0.);
    state.start("@");
    let frame = motion.frame(now + Duration::from_millis(165), &state, 0., false);
    assert_eq!(frame.offset, 6.);
    let settled = motion.frame(now + Duration::from_millis(330), &state, 0., false);
    assert!(!settled.moving && settled.offset == 0.);
    let reduced = motion.frame(now + Duration::from_millis(350), &state, 40., true);
    assert_eq!((reduced.selection, reduced.lift, reduced.pulse), (0., 0, false));
    let row_h = state.active_row_height() as f32;
    for height in [480, 600, 800] {
        let layout = compute_layout(&state, 1280, height);
        if let Some(y) = layout.row_y(layout.visible_rows.saturating_sub(1), row_h) {
            assert!(y + row_h <= (render::SHADOW_PAD_TOP + layout.footer_y) as f32);
        }
    }

    let controls = compute_layout(&state, 1280, 800);
    let groups: Vec<_> = controls.entries.iter().filter_map(|entry| match entry {
        render::DisplayEntry::Header { title, .. } => Some(title.as_str()),
        _ => None,
    }).collect();
    assert_eq!(groups, ["Connectivity", "System", "Developer"]);
    assert_eq!(controls.visible_rows, 9);
    for (alias, key) in [("d", "display"), ("a", "audio"), ("t", "theme"), ("p", "power"), ("bt", "bluetooth"), ("n", "notifications")] {
        state.start(&format!("@{alias}"));
        assert_eq!(state.items[0].key, key);
        state.activate(0, false);
        assert_eq!(state.locked_section, key);
        state.step_back();
        assert_eq!(state.items[state.selected].key, key);
    }
    state.start("@power profile ");
    state.backspace();
    assert_eq!(state.items[state.selected].key, "profile");
    state.start("@bluetooth ");
    state.qs.bluetooth.devices.clear();
    state.rebuild_items();
    assert!(!state.items.iter().any(|item| item.key == "disconnect"));

    state.start("@notifications ");
    assert!(state.inbox());
    state.pending_requests.clear();
    state.start("@");
    assert!(state.pending_requests.iter().any(|r| matches!(r, crate::state::AsyncRequest::ReadNotices(ids) if !ids.is_empty())));
    state.qs.privacy = true;
    state.start("@notifications ");
    state.pending_requests.clear();
    state.start("@");
    assert!(!state.pending_requests.iter().any(|r| matches!(r, crate::state::AsyncRequest::ReadNotices(_))));
    state.qs.privacy = false;
    state.nav_history.clear();
    state.start("@");
    state.start("@wifi ");
    state.start("@wifi connect ");
    assert_eq!(state.context_path(), vec!["@", "wi-fi", "connect"]);
    assert!(state.jump_back());
    assert_eq!(state.context_path(), vec!["@", "wi-fi"]);
    assert!(state.jump_back());
    assert_eq!(state.context_path(), vec!["@"]);
    state.toggle_help();
    assert!(state.show_help);
    assert!(!state.has_actions());
    state.toggle_help();
    assert!(!state.show_help);
    state.preview_override = None;
    state.start("@theme ");
    assert!(state.preview_visible());
    state.toggle_preview();
    assert!(!state.preview_visible());
    state.preview_override = None;
    state.start("");
    state.insert_text("?");
    state.insert_text("flake");
    assert_eq!(state.mode(), crate::state::Mode::Files);
    assert_eq!(state.context_path(), vec!["?"]);
    assert!(state.preview_visible());
    assert_eq!(state.items[0].name, "flake.nix");

    // Panel input is independent. A refresh must track the original target.
    state.start("@");
    state.selected = 2;
    state.toggle_panel();
    state.panel.as_mut().unwrap().edit("profile");
    assert_eq!(state.panel.as_ref().unwrap().len(), 1);
    state.rebuild_items();
    state.run_panel_action();
    assert_eq!(state.locked_action, "profile");
    state.start("@t");
    state.toggle_panel();
    state.panel.as_mut().unwrap().edit("zzzzzz");
    state.run_panel_action();
    assert_eq!(state.panel.as_ref().unwrap().len(), 0);
    state.panel_back();
    assert_eq!(state.input, "t");
    assert_eq!(state.items[state.selected].key, "theme");

    state.start(";");
    state.clip_entries = vec!["1\tFirst".into(), "2\tSecond".into()];
    state.rebuild_items();
    state.toggle_panel();
    state.clip_entries.reverse();
    state.rebuild_items();
    assert_eq!(state.items[state.selected].clip_id, "1");
    state.panel.as_mut().unwrap().edit("delete");
    state.run_panel_action();
    assert!(state.panel.as_ref().unwrap().confirming);
    state.panel_back();
    assert!(!state.panel.as_ref().unwrap().confirming);
    state.clip_entries.retain(|entry| entry.starts_with("2\t"));
    state.rebuild_items();
    assert_eq!(state.panel.as_ref().unwrap().len(), 0);
    state.panel_back();
    assert!(state.panel.is_none());

    // 3. Benchmark warm render_sheet (what actually runs on every hotkey open / keystroke).
    state.theme = Theme::preset("iris");
    state.open = true;
    state.start("");
    let layout = compute_layout(&state, 1280, 800);
    // Warm up 2 frames
    let _ = renderer.render_sheet(&state, &layout, 2.0);
    let _ = renderer.render_sheet(&state, &layout, 2.0);

    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        let (pm, _) = renderer.render_sheet(&state, &layout, 2.0);
        std::hint::black_box(&pm);
        samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg: f64 = samples.iter().sum::<f64>() / samples.len() as f64;
    let min = samples[0];
    let p50 = samples[samples.len() / 2];
    let max = samples[samples.len() - 1];
    println!(
        "Benchmark render_sheet ({}x{} @2x = {}x{}px, {} rows): min={:.2}ms p50={:.2}ms avg={:.2}ms max={:.2}ms",
        layout.surface_w,
        layout.surface_h,
        layout.surface_w * 2,
        layout.surface_h * 2,
        layout.visible_rows,
        min,
        p50,
        avg,
        max
    );

    Ok(())
}
