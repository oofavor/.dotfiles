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
  and activation. `Mode` describes the result source. `InputMode` tracks
  Insert, Normal and the first key of `gg`. Keep those independent.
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

- Type a single shifted `@`, then release Shift first. Controls should open
  once. Match repeat cancellation by raw keycode and stop repeat on mode changes.
- Try `@t`, Enter, then back. Verify the Themes row stays selected. On an
  empty Controls field, Escape and Backspace should still go to the parent.
- Search, press Escape, try `j/k`, `gg/G`, `H/M/L`, `Ctrl+D/U`, then `/` and resume
  typing. Verify the query survives and the caret returns. Reopen in Insert.
- Navigate into `@controls` → `wi-fi` → `connect` and test `Ctrl+O` jump history.
  Toggle the Telescope split preview with `p` (Normal) or `Alt+P` (Insert), and `?` / `Ctrl+/`
  for the contextual keymap overlay. Press `:` in Normal mode for Commands (while `:` in
  Insert mode stays Emoji).
- Use Space in Normal mode or Ctrl+K to open Actions. Test filtering, an
  empty result set and going back. Cancel a confirmation without executing it.
  Holding an activation key must never confirm an action by repeat.
- Check that password input treats `j`, `q`, spaces and slashes literally.
  Never log the password. Check light and dark themes and reduced motion.
