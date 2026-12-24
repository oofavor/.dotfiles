#[allow(dead_code)]
#[path = "../../src/actions.rs"]
mod actions;
#[allow(dead_code)]
#[path = "../../src/apps.rs"]
mod apps;
#[allow(dead_code)]
#[path = "../../src/assets.rs"]
mod assets;
#[allow(dead_code)]
#[path = "../../src/config.rs"]
mod config;
#[allow(dead_code)]
#[path = "../../src/controller.rs"]
mod controller;
mod engine;
#[allow(dead_code)]
#[path = "../../src/files/mod.rs"]
mod files;
#[allow(dead_code)]
#[path = "../../src/fuzzy.rs"]
mod fuzzy;
#[allow(dead_code)]
#[path = "../../src/layout/mod.rs"]
mod layout;
#[allow(dead_code)]
#[path = "../../src/levels.rs"]
mod levels;
#[allow(dead_code)]
#[path = "../../src/math.rs"]
mod math;
#[allow(dead_code)]
#[path = "../../src/motion.rs"]
mod motion;
#[allow(dead_code)]
#[path = "../../src/niri.rs"]
mod niri;
#[allow(dead_code)]
#[path = "../../src/preferences.rs"]
mod preferences;
#[allow(dead_code)]
#[allow(unused_imports)]
#[path = "../../src/presentation/mod.rs"]
mod presentation;
#[allow(dead_code)]
#[path = "../../src/qs_ipc.rs"]
mod qs_ipc;
#[allow(dead_code)]
#[path = "../../src/sources.rs"]
mod sources;
#[allow(dead_code)]
#[path = "../../src/state/mod.rs"]
mod state;
#[allow(dead_code)]
#[path = "../../src/system.rs"]
mod system;
mod view;

use gpui::{
    layer_shell::{KeyboardInteractivity, LayerShellOptions},
    prelude::*,
    *,
};

mod ipc;
use ipc::{Command, Op};

fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let check = args.iter().any(|arg| arg == "--check-ui");
    let smoke = check || args.iter().any(|arg| arg == "--smoke");
    let normal = args.iter().any(|arg| arg == "--window");
    let no_focus = smoke || args.iter().any(|arg| arg == "--no-focus");
    let mut positional = args.iter().filter(|arg| !arg.starts_with("--"));
    let first = positional.next().map(String::as_str).unwrap_or_default();
    let resident = first == "daemon";
    let command = match first {
        "open" => Some(Op::Open),
        "close" => Some(Op::Close),
        "toggle" => Some(Op::Toggle),
        "quit" => Some(Op::Quit),
        _ => None,
    };
    if let Some(cmd) = command {
        return ipc::send(&Command {
            cmd,
            prefix: positional.next().cloned().unwrap_or_default(),
        });
    }
    let (tx, commands) = async_channel::bounded(32);
    let _owner = if resident {
        Some(ipc::listen(tx)?)
    } else {
        tx.try_send(Command {
            cmd: Op::Open,
            prefix: first.to_owned(),
        })
        .unwrap();
        None
    };
    let (engine, events) = engine::DaemonApp::new();
    gpui_platform::application()
        .with_quit_mode(if resident {
            QuitMode::Explicit
        } else {
            QuitMode::LastWindowClosed
        })
        .run(move |cx| {
            let fonts = ["DASI_ICON_FONT", "DASI_SANS_FONT"]
                .into_iter()
                .filter_map(|key| {
                    std::env::var_os(key)
                        .and_then(|path| std::fs::read(path).ok())
                        .map(std::borrow::Cow::Owned)
                })
                .collect();
            if let Err(e) = cx.text_system().add_fonts(fonts) {
                eprintln!("Dasi fonts: {e}");
            }
            let launcher = cx.new(|cx| view::Launcher::new(engine, events, cx));
            let on_close = launcher.downgrade();
            cx.on_window_closed(move |cx, _| {
                let _ = on_close.update(cx, |this, _| this.closed());
            })
            .detach();
            cx.spawn(async move |cx| {
                let mut active: Option<WindowHandle<view::Launcher>> = None;
                while let Ok(command) = commands.recv().await {
                    if command.cmd == Op::Quit {
                        cx.update(|cx| cx.quit());
                        break;
                    }
                    if let Some(handle) = active.take()
                        && let Ok(open) =
                            handle.update(cx, |this, window, cx| this.command(&command, window, cx))
                    {
                        if open {
                            active = Some(handle);
                        }
                        continue;
                    }
                    if command.cmd == Op::Close {
                        continue;
                    }
                    let kind = if normal {
                        WindowKind::Normal
                    } else {
                        WindowKind::LayerShell(LayerShellOptions {
                            namespace: "dasi-gpui".into(),
                            keyboard_interactivity: if no_focus {
                                KeyboardInteractivity::None
                            } else {
                                KeyboardInteractivity::Exclusive
                            },
                            exclusive_zone: Some(px(0.)),
                            ..Default::default()
                        })
                    };
                    let bounds =
                        cx.update(|cx| Bounds::centered(None, size(px(760.), px(492.)), cx));
                    let options = WindowOptions {
                        app_id: Some("dasi-gpui".into()),
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        window_min_size: Some(size(px(320.), px(210.))),
                        kind,
                        focus: !no_focus,
                        window_background: WindowBackgroundAppearance::Blurred,
                        titlebar: None,
                        ..Default::default()
                    };
                    let root = launcher.clone();
                    let opening = cx.open_window(options, move |window, cx| {
                        root.update(cx, |this, cx| this.mount(&command.prefix, window, cx));
                        if check {
                            view::check_ui(root.clone(), window, 0);
                        } else if smoke {
                            window.on_next_frame(|window, _| {
                                window.on_next_frame(|window, _| window.remove_window())
                            });
                        }
                        root
                    });
                    match opening.await {
                        Ok(handle) => active = Some(handle),
                        Err(err) => {
                            eprintln!("Could not open Dasi: {err}");
                            if !resident {
                                std::process::exit(1);
                            }
                        }
                    }
                }
            })
            .detach();
        });
    Ok(())
}
