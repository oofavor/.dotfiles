# Dasi GPUI frontend

Run from the dotfiles root on Wayland with Rust 1.100+ and a working GPU driver.
The GPUI dev shell supplies the native libraries, fonts and emoji catalog. The
first build compiles GPUI and WGPU with two jobs. No service or binding changes
are needed.

```sh
just launcher-gpui                  # one-shot overlay
just launcher-gpui dashboard
just launcher-gpui '@power '        # trailing space enters the Power section
just launcher-gpui --window         # ordinary debugging window
```

Type to search. Use `@` for controls, `?` for files, `:` for emoji, `;` for
clipboard, `=` for calculations, `>` for commands, `+` for notes and `#` for
the dashboard. `Ctrl+/` shows shortcuts, `Ctrl+O` opens actions and `Esc`
dismisses the current overlay. `windows` is also accepted as a launch argument.

## Resident mode

Start `just launcher-gpui daemon` in one terminal. From another, use:

```sh
just launcher-gpui open dashboard
just launcher-gpui toggle '@'
just launcher-gpui close
just launcher-gpui quit
```

The process keeps providers warm and creates a fresh surface on open. Its
socket is `$XDG_RUNTIME_DIR/dasi-gpui.sock` (override: `DASI_GPUI_SOCK`).
The normal launcher keeps its own socket. **Actions are real**: the two
frontends share preferences, usage history, notes, system controls, Niri and
Quickshell. Avoid editing preferences in both processes at once. If Quickshell
is unavailable, private mode protects sensitive content and shell-specific
controls can appear unavailable.

## Verification

```sh
just launcher-gpui --smoke          # two frame callbacks without keyboard grab
just launcher-gpui --check-ui       # dispatch keys locally, never activate a result
nix develop ./flakes/dasi-launcher#gpui --command cargo test --locked -j2 --manifest-path flakes/dasi-launcher/gpui/Cargo.toml
```

GPUI uses its own manifest and lockfile. `src/engine.rs` connects the shared
state, dispatch, providers and workers to GPUI. `src/view.rs` and
`src/view/results.rs` draw the interface. `src/ipc.rs` handles resident commands.
The smoke and keyboard checks do not verify compositor blur, actual device
changes, screen-reader behavior, or input-method composition.

## Resident comparison

From `flakes/dasi-launcher`, with Python 3, Sway, grim and wtype on PATH:

```sh
nix develop . --command cargo build --locked -j2 --release
nix develop .#gpui --command cargo build --locked -j2 --release --manifest-path gpui/Cargo.toml
nix develop .#gpui --command python3 gpui/bench/compare.py "$(mktemp -d)" 20 \
  target/release/dasi-launcher gpui/target/release/dasi-gpui
```

The harness creates a temporary home, runtime directory and headless Sway
session. It launches each daemon separately. The first open is reported
separately; the medians and nearest-rank p95 values use only subsequent opens.
The output directory contains JSON samples, compositor traces and screenshots.

- Open: sending the socket command to the first non-null content buffer commit
  (the custom renderer draws into a subsurface). Layer creation is also timed.
- Key: compositor delivery of `a` to the next content buffer commit. The first
  input sample also checks that the image changes. An unrelated redraw could
  still affect an individual sample.
- Memory: process RSS while open, not private memory or GPU allocations.

These are observed protocol timings, not monitor presentation times. Sway with
Pixman under headless Wayland can exercise a different driver path from Niri.
Keep the load and power profile stable and verify the actual device separately.
