# Folio launcher guide

Folio is a resident Rust Wayland launcher. The user wants fast keyboard
navigation, crisp text, restrained motion and real compositor blur. Keep
type-to-search available immediately on open. See [the desktop README](../README.md)
for the current shortcuts, Controls aliases and development commands.

## Where to make changes

- `src/main.rs` is the thin CLI and daemon entry point (`$XDG_RUNTIME_DIR/folio-launcher.sock`).
  `src/render_test.rs` holds the offline `render-test` fixtures, assertions and PNG renders.
- `src/wayland/` owns the daemon runtime, Wayland surfaces, input and background worker:
  - `wayland/mod.rs`: `DaemonApp`, Unix socket listener, calloop wiring and `run_daemon`.
  - `wayland/window.rs`: `ActiveWindow`, layer surface/subsurface lifecycle, blur region and `redraw`.
  - `wayland/input.rs`: keyboard shortcuts, panel/result key dispatch, repeat timer, keysym normalization and tests.
  - `wayland/pointer.rs`: `PointerHandler`, click/hover hit dispatch, level bar drag and wheel scroll.
  - `wayland/worker.rs`: `WorkerResult`, background probe/effect thread (`spawn_worker`) and result draining.
  - `wayland/protocol.rs`: SCTK / `wayland-client` protocol handlers and delegate macros.
  Keep blocking probes off the input and redraw paths.
- `src/state/` owns launcher state, prefixes, result building and activation:
  - `state/mod.rs`: `LauncherState`, `AsyncRequest`, `NavEntry`, `rebuild_items`, section helpers.
  - `state/items.rs`: `Mode`, `ItemKind`, `ItemAction`, `NoticeOp`, `LauncherItem` + item builders.
  - `state/nav.rs`: open/close/start, typing, history, probes, calc updates and scrolling.
  - `state/ui.rs`: headings, placeholders, hints, breadcrumbs, help bindings.
  - `state/activate.rs`: `activate`, password submit, notices, level/mute mutations, `wl-copy`.
  - `state/modes.rs`: files, clipboard, emoji, calc, notifications and tmux/SSH directory builders.
  - `state/controls.rs`: `connector_rows` (`@` root) and section drilldowns (`@w`, `@bt`, `@p`, `@t`).
  - `state/commands.rs`: `build_all_actions`, dynamic `bri`/`vol` level queries and action filtering.
  - `state/search.rs`: `build_windows_items` and `build_search_items` ranking.
  Typing always edits the query. Keep immediate close shortcuts ahead of prompt and menu dispatch.
- `src/levels.rs` handles native backlight (`/sys/class/backlight` + `brightnessctl`),
  volume/mute and PipeWire sinks (`wpctl`), plus typed `bri`/`vol` query parsing.
- `src/preferences.rs` handles local favorites, aliases, hiding, history and
  ranking. `build_search_items` resolves IDs against current results. Preserve
  the app ID across launch and focus, and the session name across project
  and tmux results. Only assign personal IDs to stable, non-sensitive rows.
  Save through the worker. Keep private history out of render fixtures.
- `connector_rows` serves both `@` and global search. Check `blue` ranks
  Bluetooth above Bluetooth Adapters while an explicit alias still wins.
  Keep PipeWire node IDs out of preferences.
- Global search, Commands, `@display` and `@audio` share `build_all_actions`.
  Preserve action IDs across label changes. Display rates are in mHz (probed
  and applied directly via Niri IPC in `src/niri.rs`). Round for search and labels only.
- `src/actions.rs` owns the searchable action menu, nested choices and
  confirmations. Route keyboard and pointer activation through the same
  checks. Preserve privacy filtering for clipboard entries and notifications.
- `src/render/` computes layout, paints the sheet and records hit targets:
  - `render/mod.rs`: `Renderer`, caches, chrome surface (`ensure_chrome`) and `render_frame` orchestration.
  - `render/layout.rs`: constants, `LogicalRect`, `HitTarget`, `HitMap`, `DisplayEntry`, `SheetLayout`, `compute_layout`, `max_rows`, `sheet_top`.
  - `render/header.rs`: search input, back navigation and nested control paths.
  - `render/rows.rs`: body list pane, selection/hover pills, section headers, row icons/meta/text, level bars and scrollbar.
  - `render/footer.rs`: compact utility icons, contextual hints and action labels.
  - `render/preview.rs`: split preview pane (`PreviewArea`) for themes, clipboard, calc, notices and general items.
  - `render/preview_file.rs`: file/directory/image/text split preview.
  - `render/overlays.rs`: `Ctrl+/` help overlay, `Ctrl+O` action menu panel and `draw_keycap_mono`.
  - `render/text.rs`: cosmic-text shaping/caching, elision, wrapped text, input caret/scrolling and font discovery.
  - `render/primitives.rs`: icon tiles, vector glyphs, rounded rect/circle/blit helpers, `copy_pixmap_to_wl_argb8888`, `render_full_preview`.
  Headers take space but are never selectable. Keep scrolling and hit tests
  aligned with the visible rows. `src/motion.rs` handles timing and reduced
  motion. Avoid scaling or blurring glyphs during transitions.
- `src/config.rs` loads paths and theme settings. `src/system.rs` probes and
  controls Wi-Fi/VPN (NetworkManager via `busctl`/`nmcli`/`ip`), Bluetooth
  (BlueZ via `busctl`/`rfkill`/`bluetoothctl`), power profiles and battery
  (UPower via `busctl`), and MPRIS media (`playerctl`). `src/qs_ipc.rs` connects
  to Quickshell only for shell-owned state and actions (bar, panels, canvas
  views, notifications, privacy, colour tint, night light, caffeine). See
  `src/niri.rs`, `src/apps.rs` and `src/sources.rs` for data providers, and
  `src/fuzzy.rs` and `src/math.rs` for search and calculation.
- `default.nix` defines the package, fonts, external tools and Home Manager
  user service. Check the sibling `niri/` configuration for compositor rules.
  A PNG alone cannot verify background blur.

## Builds and checks

The user has asked to avoid Rust builds because of laptop load. Unless
they request a build, stick to lightweight checks. From the repository root
run `bash -n scripts/launcher-dev.sh`, `just --dry-run launcher` and
`git diff --check`. To parse a changed Rust file without compiling, use
`rustfmt --edition 2024 --config skip_children=true --emit stdout FILE >/dev/null`.
Parsing does not check types or run tests.

When a build is requested, `CARGO_BUILD_JOBS=2 just launcher` uses the
flake dev shell and incremental profile. It also restarts the live user
service with a temporary ExecStart override. The script removes the override
after startup. `just launcher-reset` restores the installed version.
For tests without a service restart, use
`nix develop .#launcher --command cargo test --locked --profile fast --jobs 2 --manifest-path home/desktop/launcher/Cargo.toml`.
After a local build, run
`home/desktop/launcher/target/fast/folio-launcher render-test /tmp/folio-previews`
to exercise layout, motion and state assertions. The installed binary may
be older. Inspect screenshots for private window titles before sharing.

## Regression checklist

- Type shifted `@` and `?`, then release Shift first. Each prefix should fire
  once. Match repeat cancellation by raw keycode and stop repeat on mode changes.
- Compare `120`, `120 Hz`, `@d 120` and `@display 120hz`. Verify they select
  the same rate and learned suggestions never include Bluetooth addresses.
- Open connectors with Super+P. Try `@t`, Enter, then Ctrl+H. Verify Themes
  stays selected. Check Ctrl+Shift+O history, Alt+P preview and Ctrl+/ help.
- Use Ctrl+J/K, Ctrl+N/P and Ctrl+D/U, then keep typing into the same query.
- Open Actions with Ctrl+O. Filter to zero results. Cancel a confirmation
  with Ctrl+H. Holding activation must never confirm by repeat. Verify Escape
  and Ctrl+C close immediately even in menus and password prompts.
- Open Super+N, test Shift+Enter, Ctrl+Y and Delete. Check the unread count on exit
  and ensure screen sharing prevents reading or acknowledging notifications.
- Check `?flake` and existing `mode:~` favorites both open file search.
- Pin and reorder two commands, assign an alias and try an alias conflict.
  Check `Ctrl+R` recall, `Alt+H` restore and Reset Ranking. Verify that
  switching to privacy mode closes access to history.
- Check that password input treats `j`, `q`, spaces and slashes literally.
  Never log the password. Check light and dark desktop previews and reduced motion.
  The launcher keeps its own Obsidian surface across desktop palette changes.
  Search and Dashboard share a 760 × 492 sheet when space allows. The Commands
  directory reserves extra height for nine controls; do not resize per result.
