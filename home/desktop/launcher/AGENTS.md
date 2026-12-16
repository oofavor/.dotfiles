# Folio launcher guide

Folio is a resident Rust Wayland launcher. The user wants fast keyboard
navigation, crisp text, restrained motion and real compositor blur. Keep
type-to-search available immediately on open. See [the desktop README](../README.md)
for the current shortcuts, Controls aliases and development commands.

## Where to make changes

- `src/main.rs` contains the CLI, daemon entry point and `render-test` scenarios.
  The client talks to the daemon over `$XDG_RUNTIME_DIR/folio-launcher.sock`.
- `src/wayland.rs` owns the event loop, layer surfaces, input dispatch, repeat
  timers, background effects and worker communication. Keep blocking probes
  off the input and redraw paths.
- `src/state.rs` builds results and handles prefixes, Controls paths, selection
  and activation. `Mode` describes the result source. Typing always edits the query.
  Keep immediate close shortcuts ahead of prompt and menu dispatch.
- `src/preferences.rs` handles local favorites, aliases, hiding, history and
  ranking. `build_search_items` resolves IDs against current results. Preserve
  the app ID across launch and focus, and the session name across project
  and tmux results. Only assign personal IDs to stable, non-sensitive rows.
  Save through the worker. Keep private history out of render fixtures.
- `connector_rows` serves both `@` and global search. Check `blue` ranks
  Bluetooth above Bluetooth Adapters while an explicit alias still wins.
  Dashboard links route through `Panels.qml`. Keep PipeWire node names out
  of preferences and resolve outputs by name again at selection time.
- Global search, Commands, `@display` and `@audio` share `build_all_actions`.
  Preserve action IDs across label changes. Display rates are in mHz. Round
  for search and labels only. The Quickshell fallback lives in
  `../rices/folio/quickshell/config/modules/panels/Launcher{,Controls}.qml`.
- `src/actions.rs` owns the searchable action menu, nested choices and
  confirmations. Route keyboard and pointer activation through the same
  checks. Preserve privacy filtering for clipboard entries and notifications.
- `src/render.rs` computes layout, paints the sheet and records hit targets.
  Headers take space but are never selectable. Keep scrolling and hit tests
  aligned with the visible rows. `src/motion.rs` handles timing and reduced
  motion. Avoid scaling or blurring glyphs during transitions.
- `src/config.rs` loads paths and theme settings. `src/qs_ipc.rs` connects to
  Quickshell. See `src/niri.rs`, `src/apps.rs` and `src/sources.rs` for data
  providers, and `src/fuzzy.rs` and `src/math.rs` for search and calculation.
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
  stays selected. Check Ctrl+O history, Alt+P preview and Ctrl+/ help.
- Use Ctrl+J/K, Ctrl+N/P and Ctrl+D/U, then keep typing into the same query.
- Open Actions with Alt+Enter. Filter to zero results. Cancel a confirmation
  with Ctrl+H. Holding activation must never confirm by repeat. Verify Escape
  and Ctrl+C close immediately even in menus and password prompts.
- Open Super+N, test Tab, Ctrl+Y and Delete. Check the unread count on exit
  and ensure screen sharing prevents reading or acknowledging notifications.
- Check `?flake` and existing `mode:~` favorites both open file search.
- Pin and reorder two commands, assign an alias and try an alias conflict.
  Check `Ctrl+R` recall, `Alt+H` restore and Reset Ranking. Verify that
  switching to privacy mode closes access to history.
- Check that password input treats `j`, `q`, spaces and slashes literally.
  Never log the password. Check light and dark themes and reduced motion.
