use crate::presentation::{LauncherView, SheetView};
use crate::apps::AppStore;
use crate::config::{AppConfig, Rgba, Theme};
use crate::fuzzy;
use crate::levels;
use crate::math;
use crate::motion;
use crate::niri::{self, NiriClient};
use crate::qs_ipc::{QsNotice, QsNotifications, QsState, QsToggles};
use crate::render::{self, Renderer, render_full_preview};
use crate::layout::{self, compute_layout};
use crate::sources;
use crate::state::{ItemAction, LauncherState};
use crate::system::{
    BluetoothState, BtDevice, MediaState, PowerMode, PowerState, SystemAction, SystemState, WifiNet, WifiState,
};

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

fn mock_qs_state() -> QsState {
    QsState {
        bar_hidden: false,
        colour: true,
        privacy: false,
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

fn mock_system_state() -> SystemState {
    SystemState {
        battery: "82%".into(),
        wifi: WifiState {
            available: true,
            enabled: true,
            dev_path: "/org/freedesktop/NetworkManager/Devices/2".into(),
            iface: "wlan0".into(),
            active: "Studio-5G".into(),
            label: "Studio-5G".into(),
            icon: "wifi".into(),
            vpn_name: String::new(),
            networks: vec![
                WifiNet {
                    name: "Studio-5G".into(),
                    signal: 84,
                    connected: true,
                    known: true,
                    secure: true,
                    changing: false,
                    icon: "signal_wifi_4_bar".into(),
                },
                WifiNet {
                    name: "CoffeeShop_Guest".into(),
                    signal: 62,
                    connected: false,
                    known: false,
                    secure: true,
                    changing: false,
                    icon: "network_wifi_3_bar".into(),
                },
                WifiNet {
                    name: "iPhone Hotspot".into(),
                    signal: 45,
                    connected: false,
                    known: true,
                    secure: true,
                    changing: false,
                    icon: "network_wifi_2_bar".into(),
                },
            ],
        },
        bluetooth: BluetoothState {
            available: true,
            enabled: true,
            starting: false,
            adapter_path: "/org/bluez/hci0".into(),
            icon: "bluetooth".into(),
            power_error: String::new(),
            devices: vec![
                BtDevice {
                    name: "AirPods Pro".into(),
                    label: "AirPods Pro · 82%".into(),
                    address: "AA:BB:CC:DD:EE:01".into(),
                    path: "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01".into(),
                    paired: true,
                    connected: true,
                    pairing: false,
                    connecting: false,
                    icon: "headphones".into(),
                },
                BtDevice {
                    name: "HHKB Hybrid".into(),
                    label: "HHKB Hybrid".into(),
                    address: "AA:BB:CC:DD:EE:02".into(),
                    path: "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_02".into(),
                    paired: true,
                    connected: false,
                    pairing: false,
                    connecting: false,
                    icon: "keyboard".into(),
                },
            ],
        },
        power: PowerState {
            available: true,
            active_name: "Balanced".into(),
            active_icon: "balance".into(),
            modes: vec![
                PowerMode {
                    key: "silent".into(),
                    name: "Power saver".into(),
                    detail: "Maximum battery life".into(),
                    icon: "energy_savings_leaf".into(),
                    active: false,
                },
                PowerMode {
                    key: "balanced".into(),
                    name: "Balanced".into(),
                    detail: "Default performance".into(),
                    icon: "balance".into(),
                    active: true,
                },
                PowerMode {
                    key: "performance".into(),
                    name: "Performance".into(),
                    detail: "Peak CPU clock".into(),
                    icon: "speed".into(),
                    active: false,
                },
            ],
        },
        media: MediaState {
            active: true,
            playing: true,
            title: "Midnight City".into(),
            artist: "M83".into(),
            player: "spotify".into(),
        },
    }
}

fn save_png(path: &Path, pm: &tiny_skia::Pixmap) -> Result<(), Box<dyn std::error::Error>> {
    pm.save_png(path)?;
    Ok(())
}

pub fn run_render_test(out_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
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
    crate::config::install_visual_catalog();
    let cfg = AppConfig::load();
    let apps = AppStore::load(cfg.usage_file.clone(), None);
    // Give icon pre-rasterizer a brief moment so real app icons show up in render-test!
    std::thread::sleep(Duration::from_millis(120));
    let niri = NiriClient::start(None);
    let emojis = sources::load_emojis(&cfg.emoji_file);
    let mut renderer = Renderer::new(&cfg);
    let mut state = LauncherState::new(cfg, apps, niri, emojis);
    state.qs = mock_qs_state();
    state.sys = mock_system_state();
    state.levels = levels::SystemLevels {
        brightness_available: true,
        brightness: 70,
        volume_available: true,
        volume: 65,
        muted: false,
        mic_muted: false,
        audio_device_name: "Built-in Speakers".into(),
        audio_outputs: vec![levels::AudioOutput {
            id: 56,
            label: "Built-in Speakers".into(),
            active: true,
        }],
    };
    state.display = niri::DisplayInfo {
        output: "eDP-1".into(),
        width: 2560,
        height: 1600,
        rates: vec![60_000, 119_998],
        choice: 119_998,
    };
    state.prefs = Default::default();
    state.ranking = state.prefs.ranking(crate::preferences::now(), &state.apps.snapshot_usage());
    state.open = true;
    let app_count = state.apps.snapshot_apps().len();
    println!(
        "Init: {:.1}ms | apps={} | emojis={}",
        t_init.elapsed().as_secs_f64() * 1000.0,
        app_count,
        state.emojis.len()
    );

    // Consumed prefixes must never reappear when navigating back to Search.
    state.start("");
    state.insert_text("@");
    assert!(state.controls_root() && state.input.is_empty());
    {
        let v = crate::presentation::LauncherView::new(&state);
        let count = v.sheet.items.len();
        assert!(count > 1);
        assert_eq!(v.result_position(760, 1), Some(format!("1 / {count}")));
        assert_eq!(v.result_position(760, count), None, "no counter without overflow");
        assert_eq!(v.result_position(400, 1), None, "reserve room on narrow sheets");
    }
    state.backspace();
    assert!(state.active_prefix.is_empty() && state.input.is_empty() && state.cursor == 0);
    state.insert_text("#");
    assert!(state.dashboard());
    state.insert_text("@");
    state.backspace();
    assert!(state.dashboard());
    state.backspace();
    assert!(state.active_prefix.is_empty() && state.input.is_empty() && state.cursor == 0);
    state.insert_text("C");
    state.insert_text("#");
    assert_eq!(state.input, "C#");
    state.clear_input();
    state.start("@theme ");
    let mut palettes = motion::Motion::default();
    let at = Instant::now();
    palettes.frame(at, &state, 0., false);
    state.selected = 1;
    let highlight = palettes.frame(at + Duration::from_millis(200), &state, 40., false);
    assert_eq!(highlight.selection, 0., "theme highlight must match the new preview immediately");
    state.start("");

    state.stats = crate::state::dashboard::Stats {
        time: "23:17".into(), date: "Wednesday, December 16".into(), cpu: "12%".into(),
        memory: "6.2 GiB".into(), temperature: "47°C".into(),
    };
    state.shell_online = true;
    state.qs.toggles.night_light = true;
    state.start("dashboard");
    state.nav_history.clear(); // Direct open without a parent search.
    for (i, section) in ["wifi", "bluetooth", "power", "audio", "display"].iter().enumerate() {
        state.activate(i, false);
        assert_eq!(&state.locked_section, section);
        state.step_back();
        assert!(state.dashboard());
        assert_eq!(state.selected, i);
    }
    assert!(!state.can_step_back());
    let dashboard_layout = compute_layout(&SheetView::new(&state), 1280, 800);
    let selected = state.selected;
    state.insert_text("x");
    let search_layout = compute_layout(&SheetView::new(&state), 1280, 800);
    assert_eq!(dashboard_layout.sheet_h, search_layout.sheet_h);
    assert_eq!(dashboard_layout.sheet_w, search_layout.sheet_w);
    state.backspace();
    assert!(state.dashboard() && state.selected == selected);
    state.insert_text("wifi");
    state.clear_input();
    assert!(state.dashboard() && state.selected == selected);
    state.insert_text("=");
    state.backspace();
    assert!(state.dashboard() && state.selected == selected);
    state.insert_text("abc");
    assert!(!state.dashboard());
    assert_eq!(state.input, "abc");
    assert!(state.jump_back() && state.dashboard());
    state.toggle("");
    assert!(state.open && !state.dashboard());
    state.insert_text("test");
    state.clear_input();
    assert!(state.open && !state.dashboard(), "explicit Home switch must stick");
    state.toggle("dashboard");
    state.selected = 0;
    state.activate(0, false);
    state.start("@wifi connect ");
    state.backspace();
    assert_eq!(state.locked_section, "wifi");
    state.step_back();
    assert!(state.dashboard());
    state.selected = crate::state::dashboard::MEDIA + 1;
    state.toggle_panel();
    assert!(state.panel.as_ref().is_some_and(|p| p.len() > 0));
    state.qs.privacy = true;
    state.rebuild_items();
    assert_eq!(state.selected, crate::state::dashboard::VOLUME);
    assert!(state.panel.as_ref().is_some_and(|p| p.len() == 0));
    state.panel_back();
    assert_eq!(state.items.len(), crate::state::dashboard::MEDIA);
    for private in ["AirPods", "Studio-5G", "Built-in Speakers", "Midnight City"] {
        assert!(!state.items.iter().any(|item| item.detail.contains(private)));
    }
    state.qs.privacy = false;
    state.start("dashboard");
    assert_eq!(state.items.len(), crate::state::dashboard::MEDIA + 3);
    for (theme, width, height, scale) in [("iris", 1280, 800, 2.), ("paper", 1024, 720, 1.25), ("iris", 390, 600, 1.5)] {
        state.theme = Theme::preset(theme);
        let pm = render_full_preview(&mut renderer, &LauncherView::new(&state), width, height, scale, state.theme.bg);
        save_png(&out_dir.join(format!("dashboard-{theme}-{width}.png")), &pm)?;
    }
    state.start("");
    state.pending_requests.clear();
    state.qs = mock_qs_state();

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
            "09b_iris_power_choices.png",
            "iris",
            Box::new(|s| {
                use crate::presentation::ControlMark;
                s.sys.power = mock_system_state().power;
                s.start("@power profile ");
                s.selected = 0;
                let view = LauncherView::new(s);
                assert_eq!(view.control_mark(&view.sheet.items.at(0)), Some(ControlMark::Choice(false)));
                assert_eq!(view.control_mark(&view.sheet.items.at(1)), Some(ControlMark::Choice(true)));
            }),
        ),
        (
            "10_iris_wifi_password.png",
            "iris",
            Box::new(|s| {
                s.start("@wifi connect ");
                s.pending_network = Some("CoffeeShop_Guest".into());
                s.insert_text("studio5g2026");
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
                s.start("@");
                s.selected = 1;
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
            "15b_clipboard_image.png",
            "iris",
            Box::new(|s| {
                s.start(";");
                s.clip_entries = vec![
                    "42\t[[ binary data 294 KB png 977x418 ]]".into(),
                    "41\t#b6a0ff".into(),
                    "40\thttps://example.org".into(),
                    "39\tA short note".into(),
                ];
                s.loading_clip = false;
                s.rebuild_items();
                let pixels: Vec<u8> = (0..977 * 418).flat_map(|i| {
                    let x = (i % 977) as f32 / 977.0;
                    let y = (i / 977) as f32 / 418.0;
                    [(40.0 + 180.0 * x) as u8, (50.0 + 150.0 * y) as u8, 205, 255]
                }).collect();
                let image = crate::assets::DecodedImage {
                    width: 977, height: 418, data: std::sync::Arc::new(pixels),
                };
                s.clip_thumbs.insert("42".into(), image.clone());
                s.clip_preview = Some(("42".into(), Some(image)));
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
                if s.items.len() > 1 {
                    s.selected = 1;
                }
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
            "18b_file_image.png",
            "iris",
            Box::new(|s| {
                s.file_entries = [
                    "Mono.png",
                    "Obscura-2560x1600.png",
                    "20250430_21h30m28s_grim.png",
                    "Screenshot 2025-12-28 at 16-28-52 Центры контроля.png",
                ].into_iter().map(|name| crate::files::FileEntry::new(
                    name.into(), format!("~/Pictures/Dasi/{name}"), "~/Pictures/Dasi".into(),
                    format!("/home/demo/Pictures/Dasi/{name}"), false, false, "png".into(),
                )).collect();
                let pixels = (0..640 * 400).flat_map(|i| {
                    let value = (i % 640 * 255 / 640) as u8;
                    [value, value, value, 255]
                }).collect();
                s.file_previews.insert(
                    "/home/demo/Pictures/Dasi/Mono.png".into(),
                    crate::sources::FilePreviewContent::Image {
                        img: crate::assets::DecodedImage {
                            width: 640, height: 400, data: std::sync::Arc::new(pixels),
                        },
                        info: crate::sources::PreviewInfo::Dimensions(2560, 1600),
                        total_bytes: 420_000,
                    },
                );
                s.loading_files = false;
                s.start("?");
            }),
        ),
        (
            "19_iris_vim_files.png",
            "iris",
            Box::new(|s| {
                s.file_entries = vec![
                    crate::files::FileEntry::new(
                        "flake.nix".into(),
                        "~/.dotfiles/flake.nix".into(),
                        "~/.dotfiles".into(),
                        "/home/demo/.dotfiles/flake.nix".into(),
                        false,
                        true,
                        "nix".into(),
                    ),
                    crate::files::FileEntry::new(
                        "state.rs".into(),
                        "~/.dotfiles/home/desktop/launcher/src/state.rs".into(),
                        "~/.dotfiles/home/desktop/launcher/src".into(),
                        "/home/demo/.dotfiles/home/desktop/launcher/src/state.rs".into(),
                        false,
                        true,
                        "rs".into(),
                    ),
                    crate::files::FileEntry::new(
                        "render.rs".into(),
                        "~/.dotfiles/home/desktop/launcher/src/render.rs".into(),
                        "~/.dotfiles/home/desktop/launcher/src".into(),
                        "/home/demo/.dotfiles/home/desktop/launcher/src/render.rs".into(),
                        false,
                        true,
                        "rs".into(),
                    ),
                    crate::files::FileEntry::new(
                        "launcher".into(),
                        "~/.dotfiles/home/desktop/launcher".into(),
                        "~/.dotfiles/home/desktop".into(),
                        "/home/demo/.dotfiles/home/desktop/launcher".into(),
                        true,
                        false,
                        String::new(),
                    ),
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
        (
            "21_paper_notice_actions.png",
            "paper",
            Box::new(|s| {
                s.start("@notifications github");
                s.open_notice_actions();
                assert!(s.action_notice.is_some());
            }),
        ),
    ];

    for (filename, theme_id, setup) in scenarios {
        state.theme = Theme::preset(theme_id);
        state.open = true;
        state.show_help = false;
        state.preview_modes.clear();
        state.active_prefix.clear();
        state.locked_section.clear();
        state.locked_action.clear();
        state.pending_network = None;
        state.action_notice = None;
        state.nav_history.clear();
        setup(&mut state);
        if std::env::var_os("DASI_COOK_SKIP_APPROVED").is_none()
            && matches!(filename, "07_iris_themes.png" | "18_paper_vim_themes.png")
        {
            crate::visual_test::check(&mut renderer, &state, out_dir)?;
        }
        let pm = render_full_preview(&mut renderer, &LauncherView::new(&state), 1280, 800, 2.0, state.theme.bg);
        save_png(&out_dir.join(filename), &pm)?;
        println!(
            "Rendered {filename:<28} items={} heading={:?}",
            state.items.len(),
            state.heading()
        );
    }
    render_motion_strip(&mut renderer, &mut state, out_dir)?;

    // Glass can wash out on the opposite desktop polarity. Capture both
    // extremes with a real scrim and the same file results before/after typing.
    let previous_theme = state.theme.clone();
    renderer.glass = true;
    for id in ["paper", "iris"] {
        state.theme = Theme::preset(id);
        for (name, value) in [("black", 0), ("white", 255)] {
            let bg = Rgba::new(value, value, value, 255);
            state.start("?");
            for (stage, query) in [("empty", ""), ("typed", "f")] {
                if !query.is_empty() {
                    state.insert_text(query);
                }
                assert_eq!(state.mode_icon(), "folder");
                let pm = render_full_preview(&mut renderer, &LauncherView::new(&state), 1280, 800, 1., bg);
                save_png(&out_dir.join(format!("files_{id}_{name}_{stage}.png")), &pm)?;
            }
        }
    }
    renderer.glass = false;
    state.theme = previous_theme;
    for prefix in ["", "windows", "actions", "?", ";", "=", ":", "+", ">", "@", "@wifi "] {
        state.start(prefix);
        let icon = state.mode_icon();
        let layout = compute_layout(&SheetView::new(&state), 1280, 800);
        let hits = layout.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
        let back = |map: &layout::HitMap| map.targets.iter().find_map(|(r, target)| {
            matches!(target, layout::HitTarget::Back).then_some((r.x, r.w))
        });
        assert_eq!(back(&hits).is_some(), state.can_step_back());
        state.insert_text("x");
        assert_eq!(icon, state.mode_icon());
        let typed = compute_layout(&SheetView::new(&state), 1280, 800);
        let after = typed.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
        assert_eq!(back(&hits), back(&after));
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
    state.panel.as_mut().unwrap().edit("dasi");
    state.run_panel_action();
    state.start("zzdasi");
    assert_eq!(state.items[0].key, "mode:@");
    run_action(&mut state, "Hide from Search");
    assert!(!state.items.iter().any(|row| row.key == "mode:@"));
    state.undo_hide();
    assert_eq!(state.items[state.selected].key, "mode:@");
    run_action(&mut state, "Hide from Search");
    state.open_search_list(false);
    state.rebuild_items();
    state.run_panel_action();
    assert_eq!(state.items[0].key, "mode:@");
    state.activate(0, false);
    state.start("");
    state.open_search_list(true);
    state.run_panel_action();
    assert_eq!(state.input, "zzdasi");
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
    // A live network name can also match the detail of Copy IP address.
    let label = std::mem::replace(&mut state.sys.wifi.label, "nowifi".into());
    for (query, section) in [("wifi", "wifi"), ("Wi-Fi", "wifi"), ("bluetooth", "bluetooth"),
                            ("audio", "audio"), ("display", "display"), ("themes", "theme")] {
        state.start(query);
        let mut related = state.items.iter().filter(|row| row.connector() == Some(section));
        assert!(matches!(related.next().map(|row| &row.action), Some(ItemAction::EnterPrefix(_))));
        assert!(related.next().is_none(), "duplicate result for {query}");
        crate::reliability::filter_controls(&mut state, query);
        assert_eq!(state.items[0].connector(), Some(section), "Commands: {query}");
        assert_eq!(state.items.iter().filter(|r| r.connector() == Some(section)).count(), 1);
    }
    state.sys.wifi.label = label;
    crate::reliability::rankings(&mut state);
    // Child terms find a destination, never a device operation or destructive command.
    for (query, key) in [("copy ip", "cmd:Wi-Fi"), ("wifi off", "cmd:Wi-Fi"),
                         ("airpods", "cmd:Bluetooth"), ("restart", "cmd:Power & display"),
                         ("refresh rate", "mode:@display"), ("mute microphone", "cmd:Audio")] {
        for controls in [false, true] {
            if controls {
                crate::reliability::filter_controls(&mut state, query);
            } else {
                state.start(query);
            }
            assert_eq!(state.items.iter().filter(|r| r.key == key).count(), 1, "{query}");
            assert!(!state.items.iter().any(|r| r.confirm ||
                (r.connector().is_some() && r.destination().is_none())), "{query}");
        }
    }
    for (query, key) in [("night shift", "mode:@display"), ("sound settings", "cmd:Audio"),
        ("pair new device", "cmd:Bluetooth"), ("sign out", "cmd:Power & display"),
        ("local ip", "cmd:Wi-Fi"), ("dark mode", "mode:@theme")] {
        for controls in [false, true] {
            if controls {
                crate::reliability::filter_controls(&mut state, query);
            } else {
                state.start(query);
            }
            assert_eq!(state.items[0].key, key, "{query}");
            assert!(state.items[0].destination().is_some());
        }
    }
    state.start("@copy");
    assert!(state.completion().is_empty());
    state.start("disconnect");
    for key in ["cmd:Wi-Fi", "cmd:Bluetooth"] {
        assert_eq!(state.items.iter().filter(|r| r.key == key).count(), 1);
    }
    state.start("copy ip");
    state.cursor = 2;
    let idx = state.items.iter().position(|row| row.key == "cmd:Wi-Fi").unwrap();
    state.activate(idx, false);
    assert_eq!(state.locked_section, "wifi");
    assert!(state.items.iter().any(|row| row.key == "cmd:wifi.copyIp"));
    state.step_back();
    assert_eq!((state.input.as_str(), state.cursor), ("copy ip", 2));
    assert_eq!(state.items[state.selected].key, "cmd:Wi-Fi");
    state.prefs = Default::default();
    // Commands and Search learn the same stable IDs. Promotions are capped and never
    // duplicated as favorites, learned while sharing, or shown in privacy mode.
    for key in ["cmd:Audio", "cmd:Bluetooth", "mode:@display", "cmd:Wi-Fi", "cmd:Wi-Fi"] {
        state.start("@");
        let idx = state.items.iter().position(|row| row.key == key).unwrap();
        state.activate(idx, false);
    }
    state.start("");
    assert!(!state.items.iter().any(|row| row.destination().is_some()));
    // Simulate the next daemon startup, not just reopening the sheet.
    state.ranking = state.prefs.ranking(crate::preferences::now(), &state.apps.snapshot_usage());
    state.rebuild_items();
    assert_eq!(state.items[0].key, "cmd:Wi-Fi");
    assert_eq!(state.items.iter().filter(|row| row.destination().is_some()).count(), 3);
    state.prefs.favorites.push("cmd:Wi-Fi".into());
    state.rebuild_items();
    assert_eq!(state.items.iter().filter(|row| row.key == "cmd:Wi-Fi").count(), 1);
    state.qs.privacy = true;
    state.rebuild_items();
    assert_eq!(state.items.iter().filter(|row| row.destination().is_some()).count(), 1);
    assert!(state.items[0].detail.is_empty());
    state.qs.privacy = false;
    state.prefs = Default::default();
    state.ranking = state.prefs.ranking(crate::preferences::now(), &state.apps.snapshot_usage());
    state.prefs.managed.insert("myip".into(), "cmd:wifi.copyIp".into());
    state.start("myip");
    assert_eq!(state.items[0].key, "cmd:wifi.copyIp");
    state.prefs = Default::default();
    state.start("@d ");
    assert!(state.items.iter().all(|item| item.connector() == Some("display")));
    assert!(state.items.iter().any(|item| item.key == "cmd:display.brightness"));
    state.start("@d 45%");
    assert_eq!(state.items[0].name, "Set brightness to 45%");
    assert!(state.items[0].key.is_empty());
    state.start("brih");
    assert_eq!(state.items[0].key, "cmd:display.brightness");
    state.start("brih +10");
    assert_eq!(state.items[0].name, "Set brightness to 80%");
    state.start("vlo -5");
    assert_eq!(state.items[0].name, "Set volume to 60%");
    state.start("bri 40");
    assert_eq!(state.items[0].name, "Set brightness to 40%");
    assert!(state.items[0].key.is_empty());
    // Applying a theme must leave the picker open with the same palette selected.
    state.start("@theme ");
    let palette = state.items.iter().position(|row| !row.active).unwrap();
    state.activate(palette, false);
    let Some(crate::state::AsyncRequest::Theme(ticket, _)) = state.pending_requests.pop() else {
        panic!("expected theme change");
    };
    assert!(!state.effects.finish(ticket, true));
    state.rebuild_items();
    assert!(state.open && state.selected == palette && state.locked_section == "theme");
    state.effects.interact();
    // A successful toggle refreshes the current row rather than dismissing the sheet.
    for (query, key) in [
        ("keep awake", "cmd:toggles.caffeine"),
        ("@a mute", "cmd:audio.toggleMute"),
        ("@a mute", "cmd:audio.toggleMicMute"),
        ("@a ", "cmd:audio.volume"),
    ] {
        state.start(query);
        let idx = state.items.iter().position(|row| row.key == key).expect(key);
        // A history write can follow the control request. Check just this activation.
        let before = state.pending_requests.len();
        state.activate(idx, false);
        let mut toggles = state.pending_requests.drain(before..).filter_map(|request| match request {
            crate::state::AsyncRequest::Shell { ticket, .. }
            | crate::state::AsyncRequest::ToggleMute { ticket, .. } => Some(ticket),
            _ => None,
        });
        let ticket = toggles.next().unwrap_or_else(|| panic!("expected a toggle for {key}"));
        assert!(toggles.next().is_none(), "duplicate toggle for {key}");
        drop(toggles);
        assert!(!state.effects.finish(ticket, true), "{key} requested close");
        assert!(state.open && state.effects.status().is_none());
    }
    state.effects.interact();
    state.start("@a mute");
    assert!(state.items.iter().any(|row| row.key == "cmd:audio.toggleMute"));
    state.levels.volume_available = false;
    state.start("@a ");
    assert!(state.items.iter().any(|row| row.key == "cmd:audio.toggleMute"));
    state.levels.volume_available = true;
    state.start("@a ");
    assert!(!state.items.iter().any(|row| row.key == "cmd:audio.toggleMute"));
    assert_eq!(state.items[0].name, "Use Built-in Speakers");
    assert!(state.items[0].key.is_empty());
    assert!(state.items.iter().any(|item| item.key == "cmd:audio.volume"));
    assert!(!state.items.iter().any(|item| item.key == "cmd:Audio"));
    assert!(state.items.iter().all(|item| item.connector() == Some("audio")));
    state.selected = state
        .items
        .iter()
        .position(|item| item.key == "cmd:audio.volume")
        .unwrap();
    assert!(state.step_selected_level(5));
    assert_eq!(state.levels.volume, 70);
    state.pending_requests.clear();
    state.start("@a 60");
    assert_eq!(state.items[0].name, "Set volume to 60%");
    assert!(state.items[0].key.is_empty());
    state.start("vol 80%");
    assert_eq!(state.items[0].name, "Set volume to 80%");
    assert!(state.items[0].key.is_empty());
    for (query, key) in [("blue", "cmd:Bluetooth"), ("wi", "cmd:Wi-Fi"),
        ("aud", "cmd:Audio"), ("disp", "mode:@display"), ("pow", "cmd:Power & display"),
        ("them", "mode:@theme"), ("notif", "cmd:Notifications"), ("tmux", "mode:@tms"), ("ssh", "mode:@ssh")] {
        state.start(query);
        assert_eq!(state.items[0].key, key);
    }
    state.tmux_entries.push(sources::TmuxEntry {
        is_session: false, name: "Demo".into(), session_name: "demo-session".into(),
        detail: String::new(), path: "/home/demo".into(), window_id: None,
    });
    state.prefs.managed.insert("workbench".into(), "project:demo-session".into());
    state.start("workbench");
    assert_eq!(state.items[0].key, "project:demo-session");
    state.tmux_entries.pop();
    state.prefs.managed.remove("workbench");
    state.prefs.managed.insert("blue".into(), "mode:~".into());
    state.start("blue");
    assert_eq!(state.items[0].key, "mode:~");
    state.prefs = Default::default();
    state.start("airpods");
    assert!(state.items.iter().any(|item| item.key == "cmd:Bluetooth"));
    state.qs.privacy = true;
    state.rebuild_items();
    assert!(!state.items.iter().any(|item| item.key == "cmd:Bluetooth" || item.detail.contains("AirPods")));
    state.qs.privacy = false;

    // Changing the result count must not resize the sheet or move the footer.
    state.preview_modes.clear();
    state.show_help = false;
    state.start("");
    let home = compute_layout(&SheetView::new(&state), 1280, 800);
    let mut motion = motion::Motion::default();
    let now = Instant::now();
    let still = motion::Motion::default().frame(now, &state, 0., true);
    assert!(!still.moving && !still.pulse && still.opacity == 1.);
    motion.frame(now, &state, 0., false);
    state.insert_text("no-such-result-493821");
    assert!(!state.show_help);
    let empty = compute_layout(&SheetView::new(&state), 1280, 800);
    assert_eq!((home.sheet_w, home.sheet_h), (760, 492));
    assert_eq!(home.sheet_w, empty.sheet_w);
    assert!(empty.entries.is_empty());
    assert_eq!(empty.sheet_h, home.sheet_h);
    assert_eq!(empty.footer_y, home.footer_y);
    assert_eq!(motion.frame(now + Duration::from_millis(150), &state, 0., false).offset, 0.);
    state.start("=2+2");
    for width in [320, 1280] {
        let single = compute_layout(&SheetView::new(&state), width, 800);
        assert_eq!(single.preview_w, 0);
        assert!(matches!(single.entries.as_slice(), [layout::DisplayEntry::Row(0)]));
        let y = single.row_y(0, state.active_row_height() as f32).unwrap();
        assert_eq!(single.sheet_h, home.sheet_h);
        assert_eq!(single.footer_y, home.footer_y);
        let hits = single.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
        for scale in [1., 1.25, 1.5, 2.] {
            let map = single.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, scale));
            assert_eq!(map.hit(100., y + 110.), Some(layout::HitTarget::Row(0)));
            assert_ne!(map.hit(100., y + 120.), Some(layout::HitTarget::Row(0)));
        }
        assert!(matches!(hits.hit(100., y + 10.), Some(layout::HitTarget::Row(0))));
        assert!(hits.targets.iter().any(|(_, target)| matches!(target, layout::HitTarget::ActivateSelected)));
        assert_eq!(hits.targets.iter().any(|(_, target)| matches!(target, layout::HitTarget::TogglePreview)), width == 1280);
    }
    state.toggle_panel();
    assert_eq!(compute_layout(&SheetView::new(&state), 1280, 800).sheet_h, home.sheet_h);
    state.panel_back();
    state.start("@");
    let frame = motion.frame(now + Duration::from_millis(165), &state, 0., false);
    assert_eq!(frame.offset, 6.);
    let settled = motion.frame(now + Duration::from_millis(330), &state, 0., false);
    assert!(!settled.moving && settled.offset == 0.);
    let reduced = motion.frame(now + Duration::from_millis(350), &state, 40., true);
    assert_eq!((reduced.selection, reduced.lift, reduced.pulse), (0., 0, false));
    let row_h = state.active_row_height() as f32;
    for height in [480, 600, 800] {
        let layout = compute_layout(&SheetView::new(&state), 1280, height);
        if let Some(y) = layout.row_y(layout.visible_rows.saturating_sub(1), row_h) {
            assert!(y + row_h <= (layout::SHADOW_PAD_TOP + layout.footer_y) as f32);
        }
    }

    // Search, @ and the legacy actions binding share one directory.
    let keys = |s: &LauncherState| s.items.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
    let combined = keys(&state);
    assert!(combined.iter().any(|key| key == "mode:@theme"));
    assert!(combined.iter().any(|key| key == "mode:~"));
    assert!(!combined.iter().any(|key| key == "mode:@"));
    assert!(state.items.iter().filter(|row| row.destination().is_some()).all(|row| row.badge.is_empty()));
    for (query, key) in [("controls", "mode:@"), ("connectors", "mode:@"), ("dashboard", "mode:dashboard")] {
        state.start("");
        state.insert_text(query);
        assert_eq!(state.items[0].key, key, "{query}");
        state.activate(0, false);
        if key == "mode:@" {
            assert!(state.controls_root());
            assert_eq!(keys(&state), combined);
        } else {
            assert!(state.dashboard());
        }
        assert!(state.can_step_back());
        state.step_back();
        assert!(state.active_prefix.is_empty());
        assert_eq!((state.input.as_str(), state.cursor), (query, query.len()));
    }
    state.start("actions");
    assert_eq!(keys(&state), combined);

    // Browsing hides nested commands, but direct searches retain the same safeguards.
    for key in ["cmd:Wi-Fi", "cmd:Bluetooth", "mode:@display", "cmd:Audio", "cmd:Power & display", "mode:@theme",
                "cmd:notifications.toggleFocus", "cmd:notifications.toggleDnd"] {
        assert_eq!(combined.iter().filter(|k| k.as_str() == key).count(), 1, "{key}");
    }
    assert!(!state.items.iter().any(|row| matches!(row.connector(),
        Some("wifi" | "bluetooth" | "display" | "audio" | "theme" | "power"))
        && !matches!(row.action, ItemAction::EnterPrefix(_))));
    assert!(!combined.iter().any(|key| key == "cmd:Restart machine"));
    for (query, key) in [("@restart", "cmd:Power & display"), ("@power ", "restart"),
                         ("@120hz", rate_id), ("@ip address", "cmd:Wi-Fi")] {
        state.start(query);
        assert!(state.items.iter().any(|row| row.key == key), "{query}");
    }
    // A single matching device makes the picker shorter than the usual body minimum.
    for query in ["@bluetooth connect ", "@bluetooth disconnect "] {
        state.start(query);
        assert_eq!(state.items.len(), 1, "{query}");
        for height in [340, 800] {
            let picker = compute_layout(&SheetView::new(&state), 1280, height);
            assert_eq!(picker.visible_rows, 1, "{query}");
            assert!(picker.sheet_h < height);
        }
    }
    for (query, wifi) in [("@wifi off", true), ("@bluetooth disconnect ", false)] {
        state.start(query);
        let idx = state.items.iter().position(|row| match &row.action {
            ItemAction::System { action: SystemAction::WifiToggle, .. } => wifi,
            ItemAction::System { action: SystemAction::BtDisconnect { .. }, .. } => !wifi,
            _ => false,
        }).unwrap_or_else(|| panic!("missing action for {query}"));
        assert!(state.items[idx].confirm, "{query}");
        let pending = state.pending_requests.len();
        state.activate(idx, false);
        assert!(!state.armed.is_empty());
        assert_eq!(state.pending_requests.len(), pending);
    }
    state.start("@");
    let controls = compute_layout(&SheetView::new(&state), 1280, 800);
    let groups: Vec<_> = controls.entries.iter().filter_map(|entry| match entry {
        layout::DisplayEntry::Header { title, .. } => Some(title.as_str()),
        _ => None,
    }).collect();
    assert!(groups.starts_with(&["Connectivity", "System", "Developer"]));
    assert_eq!(controls.visible_rows, 9);
    // Scroll through a heading into the first row. Both its paint and hit area
    // must stop at the input, and the final row must clear the footer.
    let small = compute_layout(&SheetView::new(&state), 1280, 360);
    assert!(small.visible_rows < controls.visible_rows);
    let partial = layout::layout_at(&SheetView::new(&state), 1280, 360, Some(35.));
    assert_eq!(partial.first_full, 1);
    let y = partial.row_y(0, row_h).unwrap();
    assert_eq!(small.row_y(0, row_h).unwrap() - y, 35.);
    let map = partial.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    let list = map.list_rect.unwrap();
    assert_eq!(map.hit(100., list.y + 2.), Some(layout::HitTarget::Row(0)));
    assert!(!matches!(map.hit(100., list.y - 1.), Some(layout::HitTarget::Row(_))));
    assert!(!matches!(map.hit(100., list.y + list.h + 1.), Some(layout::HitTarget::Row(_))));
    let end = layout::layout_at(&SheetView::new(&state), 1280, 360, Some(f32::MAX));
    assert_eq!(end.scroll_y, end.scroll_limit);
    assert_eq!(end.row_y(state.items.len() - 1, row_h).unwrap() + row_h, list.y + list.h);
    // Only Home pins headings. Use two known control destinations as fixtures.
    assert!(partial.sticky_header.is_none());
    let destinations: Vec<_> = state.items.iter().filter(|i| i.destination().is_some()).cloned().collect();
    state.start("");
    let favorites = std::mem::replace(&mut state.prefs.favorites, vec![destinations[0].key.clone()]);
    state.items = destinations;
    let pinned = layout::layout_at(&SheetView::new(&state), 1280, 360, Some(12.));
    assert_eq!(pinned.sticky_header, Some(("Favorites", 24.)));
    let map = pinned.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    let top = map.list_rect.unwrap().y;
    assert_eq!(map.hit(100., top + 18.), None);
    assert_eq!(map.hit(100., top + 25.), Some(layout::HitTarget::Row(0)));
    let pushing = layout::layout_at(&SheetView::new(&state), 1280, 360, Some(56.));
    assert_eq!(pushing.sticky_header, Some(("Frequent controls", 35.)));
    assert!(matches!(pushing.entries.first(), Some(layout::DisplayEntry::Row(1))));
    let map = pushing.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    assert_eq!(map.hit(100., top + 8.), None);
    assert_eq!(map.hit(100., top + 36.), Some(layout::HitTarget::Row(1)));
    let next = layout::layout_at(&SheetView::new(&state), 1280, 360, Some(66.));
    assert_eq!(next.sticky_header, Some(("Frequent controls", 25.)));
    assert_eq!(pushing.row_y(1, 42.).unwrap() - next.row_y(1, 42.).unwrap(), 10.);
    // A heading changes the distance scrolled, not the marker's resting position.
    state.prefs.favorites = state.items[..5].iter().map(|row| row.key.clone()).collect();
    let home_row = state.active_row_height() as f32;
    state.selected = 4;
    let before = compute_layout(&SheetView::new(&state), 1280, 430);
    state.viewport_y = Some(before.scroll_y);
    state.move_selection(1, before.max_rows);
    let after = compute_layout(&SheetView::new(&state), 1280, 430);
    assert_eq!(after.scroll_y - before.scroll_y, home_row + 25.);
    assert_eq!(before.row_y(4, home_row), after.row_y(5, home_row));
    state.viewport_y = Some(after.scroll_y);
    state.move_selection(-1, after.max_rows);
    assert_eq!(compute_layout(&SheetView::new(&state), 1280, 430).scroll_y, after.scroll_y);
    // Crossing back at the top leaves the selection directly below Favorites.
    state.viewport_y = Some(24. + 5. * home_row);
    let back = compute_layout(&SheetView::new(&state), 1280, 430);
    assert_eq!(back.row_y(4, home_row), Some(top + 24.));
    state.prefs.favorites = favorites;
    state.start("@");
    let wheel = motion::ListScroll::retarget(None, 0., 84., 200., true, now);
    let (mid, moving) = wheel.sample(now + Duration::from_millis(40));
    assert!(moving && mid > 0. && mid < 84.);
    assert_eq!(wheel.sample(now + Duration::from_millis(160)), (84., false));
    let direct = motion::ListScroll::retarget(None, 0., 3.5, 200., false, now);
    assert_eq!(direct.sample(now), (3.5, false));
    for (alias, key) in [("d", "display"), ("a", "audio"), ("t", "theme"), ("p", "power"), ("bt", "bluetooth"), ("n", "notifications")] {
        state.start(&format!("@{alias}"));
        assert_eq!(state.items[0].connector(), Some(key));
        state.activate(0, false);
        assert_eq!(state.locked_section, key);
        state.step_back();
        assert_eq!(state.items[state.selected].connector(), Some(key));
    }
    state.start("@power profile ");
    state.backspace();
    assert_eq!(state.items[state.selected].key, "profile");
    state.start("@bluetooth ");
    state.sys.bluetooth.devices.clear();
    state.rebuild_items();
    assert!(!state.items.iter().any(|item| item.key == "disconnect"));

    state.start("@notifications ");
    assert!(state.inbox());
    state.pending_requests.clear();
    state.start("@");
    assert!(state.pending_requests.iter().any(|r| matches!(r, crate::state::AsyncRequest::ReadNotices(ids) if !ids.is_empty())));
    state.start("@notifications ");
    state.activate(state.selected, true);
    assert!(state.action_notice.is_some());
    assert!(state.copy_selected_quick());
    let Some(crate::state::AsyncRequest::CopyText(ticket, text)) = state.pending_requests.pop() else {
        panic!("expected a notification copy");
    };
    assert!(!text.is_empty());
    assert!(!state.effects.finish(ticket, true));
    state.effects.interact();
    assert!(state.open && state.action_notice.is_some());
    state.qs.notifications.items.swap(0, 1);
    state.rebuild_items();
    state.step_back();
    assert_eq!(state.selected, 1, "Back should follow the notification, not its index");
    state.qs.notifications.items.swap(0, 1);
    state.rebuild_items();
    state.open_notice_actions();
    state.qs.privacy = true;
    state.rebuild_items();
    assert!(state.action_notice.is_none() && state.items.is_empty());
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
    state.preview_modes.clear();
    state.start("@theme ");
    assert!(state.preview_visible());
    state.toggle_preview();
    assert!(!state.preview_visible());
    state.preview_modes.clear();
    state.start("");
    state.pending_requests.clear();
    state.insert_text("?");
    state.insert_text("flake");
    assert_eq!(state.mode(), crate::state::Mode::Files);
    assert_eq!(state.context_path(), vec!["?"]);
    assert!(state.preview_visible());
    assert_eq!(state.items[0].name, "flake.nix");
    let files = compute_layout(&SheetView::new(&state), 1280, 800);
    assert!(files.preview_w > 0);
    assert_eq!(files.sheet_w, home.sheet_w);
    assert_eq!(files.surface_w, home.surface_w);
    state.start("?render.rs");
    assert!(state.visible_file_path().unwrap().ends_with("/render.rs"));
    state.toggle_preview();
    assert_eq!(compute_layout(&SheetView::new(&state), 1280, 800).preview_w, 0);
    state.toggle_preview();
    assert!(compute_layout(&SheetView::new(&state), 1280, 800).preview_w > 0);
    state.start("?state.rs");
    assert!(state.visible_file_path().unwrap().ends_with("/state.rs"));
    let Some(ItemAction::OpenFile { path, .. }) = state.items.first().map(|row| &row.action) else {
        panic!("expected a file result");
    };
    let path = path.clone();
    state.preview_path.clone_from(&path);
    state.preview_line = 7;
    state.start("@");
    state.preview_modes.insert(crate::state::Mode::Search, false);
    state.preview_line = 0;
    assert!(state.jump_back() && state.preview_visible());
    assert_eq!(state.preview_line, 7);
    assert_eq!(state.preview_path, path);
    state.qs.privacy = true;
    assert!(!state.preview_visible());
    state.qs.privacy = false;
    state.file_previews.insert(path.clone(), sources::FilePreviewContent::Unavailable);
    state.toggle_preview();
    assert!(!state.preview_visible());
    state.toggle_preview();
    assert!(state.preview_visible() && !state.file_previews.contains_key(&path));
    state.active_prefix.clear();
    assert!(!state.preview_visible());
    let search = compute_layout(&SheetView::new(&state), 1280, 800);
    let hits = search.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    assert!(hits.targets.iter().any(|(_, target)| matches!(target, layout::HitTarget::TogglePreview)));
    state.file_previews.insert(path.clone(), sources::FilePreviewContent::Unavailable);
    state.toggle_preview();
    assert_eq!(state.visible_file_path(), Some(path.as_str()));
    assert!(!state.file_previews.contains_key(&path));
    state.preview_modes.clear();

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
    assert_eq!(state.items[state.selected].key, "mode:@theme");

    state.start(";");
    state.clip_entries = vec!["1\tFirst".into(), "2\tSecond".into()];
    state.rebuild_items();
    state.activate(0, false);
    let Some(crate::state::AsyncRequest::ClipAction { ticket, delete: false, .. }) = state.pending_requests.pop() else {
        panic!("expected a clipboard copy");
    };
    assert!(!state.effects.finish(ticket, true));
    state.effects.interact();
    // Shift-clicking a different row must start a fresh confirmation.
    // Never invoke the user's cliphist if this regression returns.
    let cliphist = std::mem::take(&mut state.cfg.cliphist_bin);
    state.activate(1, true);
    state.activate(0, true);
    state.cfg.cliphist_bin = cliphist;
    assert_eq!(state.armed, "Delete");
    let compact = compute_layout(&SheetView::new(&state), 320, 340);
    let hits = compact.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    for target in [layout::HitTarget::ConfirmDelete, layout::HitTarget::Back] {
        assert!(hits.targets.iter().any(|(rect, t)| *t == target && rect.w >= 44.));
    }
    assert_eq!(state.clip_entries.len(), 2);
    state.step_back();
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

    state.mark_clip();
    assert_eq!(state.marked_clips, ["2"]);
    state.qs.privacy = true;
    state.rebuild_items();
    assert!(state.marked_clips.is_empty());
    state.qs.privacy = false;
    state.start("@wifi connect ");
    state.sys = mock_system_state();
    state.rebuild_items();
    assert!(state.primary_action_label().is_empty());
    state.activate(2, false);
    let attempt = state.wifi_epoch;
    let wifi_layout = compute_layout(&SheetView::new(&state), 1280, 800);
    let progress = renderer.render_sheet(&LauncherView::new(&state), &wifi_layout, 1.5);
    save_png(&out_dir.join("22_wifi_connecting.png"), &progress)?;
    assert_eq!(state.items[2].badge, "Connecting…");
    assert!(state.primary_action_label().is_empty());
    let queued = state.pending_requests.len();
    state.activate(2, false);
    assert_eq!(queued, state.pending_requests.len());
    assert!(!state.finish_wifi(attempt.wrapping_sub(1), true, WifiState::default()));
    assert!(state.finish_wifi(attempt, false, mock_system_state().wifi));
    state.rebuild_items();
    let failure = renderer.render_sheet(&LauncherView::new(&state), &wifi_layout, 1.5);
    save_png(&out_dir.join("23_wifi_retry.png"), &failure)?;
    assert_eq!(state.primary_action_label(), "Retry");
    state.activate(2, false);
    assert_eq!(state.pending_network.as_deref(), Some("iPhone Hotspot"));
    state.insert_text("test only");
    state.submit_password();
    assert!(state.password.is_empty());
    assert!(!state.finish_wifi(attempt, false, WifiState::default()));
    let mut connected = mock_system_state().wifi;
    connected.networks[2].connected = true;
    assert!(state.finish_wifi(state.wifi_epoch, true, connected));
    assert!(state.failed_wifi.is_none() && state.connecting_wifi.is_none());
    state.pending_requests.clear();
    state.sys = mock_system_state();
    state.pending_network = Some("Test".into());
    state.submit_password();
    assert!(state.pending_network.is_some() && state.wifi_error);
    state.insert_text("à b");
    state.delete_text(true);
    state.backspace();
    state.password_cursor = 0;
    state.insert_text("z");
    state.delete_text(false);
    assert_eq!(state.password, "z");
    state.step_back();
    assert!(state.pending_network.is_none() && state.password.is_empty());
    assert_eq!(state.password_cursor, 0);
    assert!(!state.items.is_empty());
    for (query, key) in [(";", "Ctrl+Space"), ("?", "Alt+↑ / Alt+↓"), ("@n ", "Ctrl+O")] {
        state.start(query);
        assert_eq!(state.help_bindings()[0].1, key, "{query}");
    }
    for op in ["lock", "unlock", "sync"] {
        state.prefs.vault.insert(op.into(), format!("/mock/vault-{op}"));
    }
    for query in ["vaultwarden", "@vault", "rbw", "bitwarden"] {
        state.start(query);
        assert_eq!(state.items.iter().filter(|i| i.key.starts_with("vault:")).count(), 3, "{query}");
    }
    state.start("unlock vaultwarden");
    assert_eq!(state.items[0].key, "vault:unlock");
    assert!(!state.items[0].personal());
    assert_eq!(state.primary_action_label(), "Unlock");
    for query in ["", "lock", "@lock"] {
        state.start(query);
        assert!(!state.items.iter().any(|i| i.key.starts_with("vault:")));
    }
    state.prefs.vault.clear();
    state.start("=12+3");
    let narrow = compute_layout(&SheetView::new(&state), 320, 340);
    let hits = narrow.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    for target in [layout::HitTarget::ActivateSelected, layout::HitTarget::TogglePanel] {
        assert!(hits.targets.iter().any(|(_, t)| *t == target));
    }
    state.toggle_panel();
    let hits = narrow.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    assert!(!hits.targets.iter().any(|(_, t)| *t == layout::HitTarget::PanelBack));
    state.toggle_panel();
    let text = |n| sources::FilePreviewContent::Text {
        lines: vec![String::new(); n], total_bytes: 0, truncated: false,
    };
    assert_eq!(narrow.file_scroll_limit(&text(1)), 0);
    assert!(narrow.file_scroll_limit(&text(40)) < 39);
    assert!(narrow.file_scroll_limit(&text(40)) > compute_layout(&SheetView::new(&state), 840, 900).file_scroll_limit(&text(40)));
    state.cursor = 1;
    state.delete_text(false);
    assert_eq!(state.calc_result, "4");
    state.start("@");
    state.follow_viewport(2, 2);
    assert_eq!(state.selected, 2);
    state.toggle_help();
    state.help_query = "preview".into();
    assert!(state.help_bindings().iter().all(|(_, _, v)| v.contains("preview")));
    assert!(!state.help_bindings().is_empty());
    state.help_query = "preview alt".into();
    assert!(state.help_bindings().iter().any(|(_, key, _)| *key == "Alt+P"));
    state.help_query.clear();
    let small = compute_layout(&SheetView::new(&state), 320, 340);
    assert_eq!(small.help_grid().1, 1);
    let hits = small.hit_map(&LauncherView::new(&state), &Default::default(), &mut render::TextMetrics(&mut renderer, 1.));
    assert!(!hits.targets.iter().any(|(_, target)| matches!(target, layout::HitTarget::TogglePreview)));
    state.toggle_help();
    state.prefs.web_searches.insert("docs".into(), "https://example.org/?q={query}".into());
    state.start("docs Rust & Nix");
    assert!(matches!(&state.items[0].action, crate::state::ItemAction::ExecDetached(args)
        if args[1] == "https://example.org/?q=Rust%20%26%20Nix"));
    state.prefs.web_open_command = vec!["python3".into(), "dasi-zen-search.py".into()];
    assert_eq!(state.web_command("https://example.org/?q={query}", "a & b"),
        ["python3", "dasi-zen-search.py", "https://example.org/?q=a%20%26%20b"]);
    state.prefs.web_engines = ["First", "Second"].into_iter().map(|name| {
        crate::preferences::WebEngine {
            name: name.into(),
            url: format!("https://example.org/{name}?q={{query}}"),
        }
    }).collect();
    state.start("docs Rust & Nix");
    assert!(matches!(state.items[0].action, crate::state::ItemAction::ExecDetached(_)));
    let web = state.items.last().unwrap();
    assert!(matches!(&web.action, crate::state::ItemAction::WebSearch(q) if q == "docs Rust & Nix"));
    assert!(web.key.is_empty());
    state.selected = state.items.len() - 1;
    state.toggle_panel();
    let engines = state.panel.as_mut().unwrap();
    assert_eq!(engines.choice(0).unwrap().label, "First");
    engines.edit("Second");
    assert_eq!(engines.choice(0).unwrap().label, "Second");
    state.run_panel_action();
    assert!(matches!(state.pending_requests.last(), Some(crate::state::AsyncRequest::Launch(_, args, true))
        if args.as_slice() == ["python3", "dasi-zen-search.py", "https://example.org/Second?q=docs%20Rust%20%26%20Nix"]));
    for input in ["", "?flake"] {
        state.start(input);
        assert!(!state.items.iter().any(|i| matches!(i.action, crate::state::ItemAction::WebSearch(_))));
    }
    state.prefs.web_engines.clear();
    state.prefs.web_open_command.clear();
    state.prefs.web_searches.clear();

    // 3. Benchmarks for hot paths (all targeting sub-20ms, ideally <5ms).
    let stats = |mut s: Vec<f64>| -> (f64, f64, f64, f64) {
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let avg = s.iter().sum::<f64>() / s.len() as f64;
        (s[0], s[s.len() / 2], avg, s[s.len() - 1])
    };

    crate::reliability::check(&mut state);
    // 3a. Warm render_sheet (home) @2x
    state.theme = Theme::preset("iris");
    state.open = true;
    state.start("");
    let layout = compute_layout(&SheetView::new(&state), 1280, 800);
    let _ = renderer.render_sheet(&LauncherView::new(&state), &layout, 2.0);
    let _ = renderer.render_sheet(&LauncherView::new(&state), &layout, 2.0);
    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        let pm = renderer.render_sheet(&LauncherView::new(&state), &layout, 2.0);
        std::hint::black_box(&pm);
        samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (min, p50, avg, max) = stats(samples);
    println!(
        "Benchmark render_sheet home ({}x{} @2x = {}x{}px, {} rows): min={:.2}ms p50={:.2}ms avg={:.2}ms max={:.2}ms",
        layout.surface_w, layout.surface_h, layout.surface_w * 2, layout.surface_h * 2, layout.visible_rows,
        min, p50, avg, max
    );

    // 3b. Caret in-place repaint + SHM blits @2x
    let pm = renderer.last_frame().unwrap();
    let mut shm_buf = vec![0u8; pm.data().len()];
    let mut abgr_s = Vec::with_capacity(20);
    let mut argb_s = Vec::with_capacity(20);
    for _ in 0..20 {
        let pm = renderer.last_frame().unwrap();
        let t = Instant::now();
        render::copy_pixmap_to_wl_abgr8888(pm, &mut shm_buf, 1.0);
        std::hint::black_box(&shm_buf);
        abgr_s.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        render::copy_pixmap_to_wl_argb8888(pm, &mut shm_buf, 1.0);
        std::hint::black_box(&shm_buf);
        argb_s.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (_, abgr_p50, _, _) = stats(abgr_s);
    let (_, argb_p50, _, _) = stats(argb_s);
    let mut caret_s = Vec::with_capacity(20);
    for i in 0..20 {
        let a = if i % 2 == 0 { 0.4 } else { 0.9 };
        let t = Instant::now();
        let dmg = renderer.repaint_caret_in_place(state.theme.text_strong.alpha(a));
        std::hint::black_box(&dmg);
        caret_s.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (_, caret_p50, _, _) = stats(caret_s);
    println!(
        "Benchmark blit/caret @2x: caret_in_place p50={:.3}ms  abgr8888_blit p50={:.2}ms  argb8888_blit p50={:.2}ms",
        caret_p50, abgr_p50, argb_p50
    );

    // 3c. Switch opacity to force cold chrome @2x; desktop palettes now share it.
    renderer.glass = true;
    let t_chrome = Instant::now();
    renderer.prewarm_chrome(&LauncherView::new(&state), &layout, 2.0);
    println!(
        "Benchmark cold chrome ({}x{} @2x): {:.2}ms",
        layout.surface_w,
        layout.surface_h,
        t_chrome.elapsed().as_secs_f64() * 1000.0
    );

    // 3d. Warm render_sheet Mode::Files with code preview @2x
    renderer.glass = false;
    state.start("?flake");
    let file_layout = compute_layout(&SheetView::new(&state), 1280, 800);
    let _ = renderer.render_sheet(&LauncherView::new(&state), &file_layout, 2.0);
    let mut file_r_s = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        let pm = renderer.render_sheet(&LauncherView::new(&state), &file_layout, 2.0);
        std::hint::black_box(&pm);
        file_r_s.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (min, p50, avg, max) = stats(file_r_s);
    println!(
        "Benchmark render_sheet files+preview ({}x{} @2x, preview_w={}): min={:.2}ms p50={:.2}ms avg={:.2}ms max={:.2}ms",
        file_layout.surface_w, file_layout.surface_h, file_layout.preview_w, min, p50, avg, max
    );

    // 3e. Search benchmark (global search + 4000-file search)
    let mut search_s = Vec::with_capacity(40);
    for q in ["fir", "term", "vol", "wifi", "disp", "blu", "set", "code"] {
        for _ in 0..5 {
            let t = Instant::now();
            state.start(q);
            std::hint::black_box(&state.items);
            search_s.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    let (_, search_p50, _, search_max) = stats(search_s);
    let mut big_files = Vec::with_capacity(4000);
    for i in 0..4000usize {
        let dir = format!("~/.dotfiles/home/desktop/pkg_{}/src", i % 64);
        let name = format!("module_{i:04}_handler.rs");
        let rel = format!("{dir}/{name}");
        let abs = format!("/home/demo/.dotfiles/home/desktop/pkg_{}/src/{name}", i % 64);
        big_files.push(crate::files::FileEntry::new(
            name, rel, dir, abs, false, true, "rs".into(),
        ));
    }
    state.file_entries = big_files;
    state.loading_files = false;
    let mut fsearch_s = Vec::with_capacity(20);
    for q in ["?handler", "?mod042", "?pkg_12/src", "?0399", "?"] {
        for _ in 0..4 {
            let t = Instant::now();
            state.start(q);
            std::hint::black_box(&state.items);
            fsearch_s.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    let (_, fsearch_p50, _, fsearch_max) = stats(fsearch_s);
    println!(
        "Benchmark search: global p50={:.2}ms max={:.2}ms | files(4000) p50={:.2}ms max={:.2}ms",
        search_p50, search_max, fsearch_p50, fsearch_max
    );

    // Include projection, layout, interaction geometry and paint in the same sample.
    // Wall-clock results are informational, never CI thresholds.
    for scroll in [false, true] {
        state.start("?handler");
        let mut samples = Vec::new();
        for index in 0..44 {
            let start = Instant::now();
            if !scroll {
                state.start(if index % 2 == 0 { "?module" } else { "?handler" });
            }
            let pixels = scroll.then_some(index as f32 * 15.5);
            let (layout, _) = crate::controller::resolve_viewport(&mut state, 1280, 800, pixels, None);
            let view = LauncherView::new(&state);
            let frame = Default::default();
            let (hits, footer) = layout.interactions(&view, &frame, &mut render::TextMetrics(&mut renderer, 1.));
            std::hint::black_box(hits);
            std::hint::black_box(renderer.paint(&view, &layout, 1., &frame, footer));
            if index >= 4 {
                samples.push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
        samples.sort_by(f64::total_cmp);
        println!("Benchmark {} to frame (4000 files): p50={:.2}ms p95={:.2}ms",
            if scroll { "scroll" } else { "query" }, samples[19], samples[37]);
    }

    // Resident Search open through first paint. No compositor or worker execution.
    {
        let mut samples = Vec::with_capacity(40);
        for index in 0..44 {
            state.close();
            state.pending_requests.clear();
            let start = Instant::now();
            state.open_with("");
            let (sheet, _) = crate::controller::resolve_viewport(&mut state, 1280, 800, None, None);
            let view = LauncherView::new(&state);
            let frame = Default::default();
            let (hits, footer) = sheet.interactions(&view, &frame, &mut render::TextMetrics(&mut renderer, 1.));
            std::hint::black_box(hits);
            std::hint::black_box(renderer.paint(&view, &sheet, 1., &frame, footer));
            if index >= 4 {
                samples.push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
        samples.sort_by(f64::total_cmp);
        println!("Benchmark Classic warm Search to frame @1x: p50={:.2}ms p95={:.2}ms",
            samples[19], samples[37]);
    }

    // Measure the shortcut and subsequent keyboard movement through paint, not
    // just construction of the menu. Use a fixed built-in control, not a local app.
    state.start("@");
    for scale in [1., 2.] {
        let mut open = Vec::new();
        let mut step = Vec::new();
        for trial in 0..24 {
            for opening in [true, false] {
                let start = Instant::now();
                if opening {
                    state.toggle_panel();
                } else {
                    state.panel.as_mut().expect("Actions menu").step(1);
                }
                let (sheet, _) = crate::controller::resolve_viewport(&mut state, 1280, 800, None, None);
                let view = LauncherView::new(&state);
                let frame = Default::default();
                let (hits, footer) = sheet.interactions(&view, &frame, &mut render::TextMetrics(&mut renderer, scale));
                std::hint::black_box(hits);
                if opening {
                    std::hint::black_box(renderer.paint(&view, &sheet, scale, &frame, footer));
                } else {
                    std::hint::black_box(renderer.paint_panel_update(&view, &sheet, scale, &frame, footer));
                    if trial == 0 {
                        let cached = renderer.last_frame().unwrap().data().to_vec();
                        let full = renderer.render_frame(&view, &sheet, scale, &frame);
                        assert!(cached.as_slice() == full.data(), "cached Actions paint differs from full paint");
                    }
                }
                if trial >= 4 {
                    let samples = if opening { &mut open } else { &mut step };
                    samples.push(start.elapsed().as_secs_f64() * 1000.);
                }
            }
            state.panel = None;
        }
        for (name, mut samples) in [("open", open), ("step", step)] {
            samples.sort_by(f64::total_cmp);
            println!("Benchmark Actions {name} @{scale}x: p50={:.2}ms p95={:.2}ms", samples[9], samples[18]);
        }
    }

    Ok(())
}

/// Renders a 4x5 motion contact sheet (`motion_strip.png`) sampling quartic ease-out transitions
/// across t = 0, 25, 55, 95, 150ms so visual critics can evaluate motion choreography deterministically.
fn render_motion_strip(
    renderer: &mut Renderer,
    state: &mut LauncherState,
    out_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

    let saved_theme = state.theme.clone();
    let saved_levels = state.levels.clone();
    state.theme = Theme::preset("iris");
    state.open = true;
    state.show_help = false;
    state.preview_modes.clear();
    state.panel = None;
    state.pending_network = None;
    state.action_notice = None;
    state.nav_history.clear();

    let times_ms = [0u64, 25, 55, 95, 150];
    let cell_w = 440u32;
    let cell_h = 290u32;
    let pad = 12u32;
    let cols = times_ms.len() as u32;
    let rows = 4u32;
    let total_w = pad + cols * (cell_w + pad);
    let total_h = pad + rows * (cell_h + pad);
    let mut sheet = Pixmap::new(total_w, total_h).ok_or("motion_strip pixmap alloc")?;
    sheet.fill(Color::from_rgba8(14, 15, 22, 255));

    let blit_cell = |dst: &mut Pixmap, src: &Pixmap, col: u32, row: u32, alpha: f32| {
        let sx = cell_w as f32 / src.width() as f32;
        let sy = cell_h as f32 / src.height() as f32;
        let s = sx.min(sy);
        let dx = pad as f32 + col as f32 * (cell_w + pad) as f32 + (cell_w as f32 - src.width() as f32 * s) * 0.5;
        let dy = pad as f32 + row as f32 * (cell_h + pad) as f32 + (cell_h as f32 - src.height() as f32 * s) * 0.5;
        let paint = PixmapPaint {
            opacity: alpha.clamp(0.0, 1.0),
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        };
        dst.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_scale(s, s).post_translate(dx, dy), None);
    };

    let t0 = Instant::now();
    let settled = t0 + Duration::from_millis(500);

    // Row 0: Intra-section selection glide (row 2 -> row 4 inside Applications, 84px)
    {
        state.start("");
        let layout = compute_layout(&SheetView::new(state), 1280, 800);
        let row_h = state.active_row_height() as f32;
        let mut m = motion::Motion::default();
        state.selected = 2;
        let p2 = layout.row_y(2, row_h).unwrap_or(0.);
        let _ = m.frame(t0, state, p2, false);
        let _ = m.frame(settled, state, p2, false);
        state.selected = 4;
        let p4 = layout.row_y(4, row_h).unwrap_or(0.);
        for (c, &dt) in times_ms.iter().enumerate() {
            let f = m.frame(settled + Duration::from_millis(dt), state, p4, false);
            let pm = renderer.render_frame(&LauncherView::new(state), &layout, 2.0, &f);
            blit_cell(&mut sheet, pm, c as u32, 0, 1.0);
        }
    }

    // Row 1: Mode transition (Search -> Commands `@`)
    {
        state.start("");
        let mut m = motion::Motion::default();
        let _ = m.frame(t0, state, 0., false);
        let _ = m.frame(settled, state, 0., false);
        state.start("@");
        let layout = compute_layout(&SheetView::new(state), 1280, 800);
        for (c, &dt) in times_ms.iter().enumerate() {
            let f = m.frame(settled + Duration::from_millis(dt), state, 0., false);
            let pm = renderer.render_frame(&LauncherView::new(state), &layout, 2.0, &f);
            blit_cell(&mut sheet, pm, c as u32, 1, 1.0);
        }
    }

    // Row 2: Actions popover enter (`Ctrl+O` on Bluetooth)
    {
        state.start("@");
        state.selected = 1;
        let mut m = motion::Motion::default();
        let _ = m.frame(t0, state, 0., false);
        let _ = m.frame(settled, state, 0., false);
        state.toggle_panel();
        let layout = compute_layout(&SheetView::new(state), 1280, 800);
        for (c, &dt) in times_ms.iter().enumerate() {
            let f = m.frame(settled + Duration::from_millis(dt), state, 0., false);
            let pm = renderer.render_frame(&LauncherView::new(state), &layout, 2.0, &f);
            blit_cell(&mut sheet, pm, c as u32, 2, 1.0);
        }
        state.panel = None;
    }

    // Row 3: Dashboard volume slider glide (65% -> 25%)
    {
        state.levels.volume = 65;
        state.start("dashboard");
        state.selected = 3;
        let mut m = motion::Motion::default();
        let _ = m.frame(t0, state, 0., false);
        let _ = m.frame(settled, state, 0., false);
        state.levels.volume = 25;
        state.rebuild_items();
        let layout = compute_layout(&SheetView::new(state), 1280, 800);
        for (c, &dt) in times_ms.iter().enumerate() {
            let f = m.frame(settled + Duration::from_millis(dt), state, 0., false);
            let pm = renderer.render_frame(&LauncherView::new(state), &layout, 2.0, &f);
            blit_cell(&mut sheet, pm, c as u32, 3, 1.0);
        }
    }

    state.theme = saved_theme;
    state.levels = saved_levels;
    save_png(&out_dir.join("motion_strip.png"), &sheet)?;
    println!("Rendered motion_strip.png             4 sequences x 5 frames");
    Ok(())
}
