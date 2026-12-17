# Renderer decision — Milestone 1

## Decision

**Do not adopt `MasterKPG/rust-glass`.** Build a self-contained **Rust `wgpu` / WGSL Obsidian glass material pass** (`src/renderer.rs`, `src/shader.wgsl`) paired with **`cosmic-text` + `tiny-skia` + `resvg`** (`src/text.rs`, `src/icons.rs`) so text and native app icons are composited last and never refracted.

## Evaluation of `MasterKPG/rust-glass`

Inspected `https://github.com/MasterKPG/rust-glass` (`main`: `crates/rust-glass/Cargo.toml`, `src/lib.rs`, `src/app.rs`, `src/paint.rs`, `src/headless.rs`, `GUIDE.md`):

| Criterion (`ARCHITECTURE.md`) | Finding | Fit |
|---|---|---|
| License | Dual MIT / Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). | Compatible |
| Transparent Wayland `zwlr_layer_shell_v1` surface | `rust-glass` owns the window and event loop via `winit = "0.30.13"` (`app::run` creates a `winit::window::Window` and `accesskit_winit::Adapter`). `winit` does not expose `zwlr_layer_shell_v1` (overlay layer, zero exclusive zone, `KeyboardInteractivity::None`, `wl_surface::set_input_region`, targeted `wl_output`, or `ext_background_effect_surface_v1` rounded blur regions). | **Blocker** |
| Offscreen / externally hosted GPU renderer | `pub(crate) mod gpu` and `Renderer` are crate-private. Only `headless::Headless` runs without `winit`, creating a private `Gpu` and reading pixels back to CPU (`pixels()`). Driving a Wayland layer surface without forking `rust-glass` is not supported. | **Blocker** |
| Custom rounded path with top-rim label cutout | `GlassInst` / `GShapeInst` evaluates one uniform rounded-rect SDF for fill, bevel, and rim. `MaskInst` (`invert`) clips the whole glass draw (fill + rim together) rather than stopping only the top rim 5 px before/after the straddling identity while preserving the glass fill underneath. | **Mismatch** |
| Material & aesthetic alignment | Defaults to Apple Liquid Glass (chromatic dispersion fringes, adaptive light/dark flipping, bouncy liquid wobble). Folio requires fixed Obsidian dark glass (`#1c1c22` → `#303038`), zero rainbow fringes, stable center, and no bounce. | **Mismatch** |
| Dependency footprint & offline Nix build | Pulls `wgpu 30`, `winit 0.30.13`, `accesskit_winit 0.34.2`, `arboard 3`, `zeno 0.3.3`, `cosmic-text 0.19`. Reuses none of `folio-launcher`'s Wayland (`smithay-client-toolkit` + `calloop`) stack. | **Heavy** |

Per `ARCHITECTURE.md`: *"If the framework requires an incompatible window/event loop, prefer a small Rust wgpu/WGSL material pass over a framework fork. Don't claim rust-glass support if using a substitute."*

## Chosen architecture (`folio-notify` custom `wgpu`/WGSL pass)

- **Glass pass (`src/shader.wgsl`)**: Analytical rounded-rectangle SDF in physical pixels (with edge snapping at fractional scales). Uses ping-pong offscreen color targets (`scene-a` ↔ `scene-b`) drawn back-to-front (rear 2 → rear 1 → front) so the front card's beveled edges refract owned rear-card textures without screen capture or rainbow dispersion. Stops only the outer hairline, inner top specular highlight, and `#e6e4ff` rim 5 px before the icon and 5 px after the app name, while continuing the Obsidian fill behind the lower half of the identity and applying a smooth Gaussian dark feather behind the upper protruding half.
- **Foreground pass (`src/text.rs`, `src/icons.rs`)**: `cosmic-text` (Geist / Geist Mono / Noto Color Emoji / Arabic & Hebrew RTL) + `resvg`/`png` local themed icons rasterized to a premultiplied RGBA overlay texture and composited strictly last (`PREMULTIPLIED_ALPHA_BLENDING`), never refracted.
- **Wayland readiness (Milestone 2)**: The exact same `wgpu` pipelines render directly onto a `smithay-client-toolkit` transparent `LayerSurface` (`CompositeAlphaMode::PreMultiplied`) with `ext_background_effect_surface_v1` rounded blur regions and per-deck `wl_region` input masks.

## Measured Milestone 1 costs (hardware Vulkan, synthetic fixtures)

- **Hardware**: AMD Radeon Graphics (`RADV REMBRANDT`, Radeon 660M/680M), Vulkan (`radv`), NixOS.
- **Cold `wgpu` + font init**: `176.9 ms` (`fast` opt-level 2 profile).
- **Single deck at 2× scale (`864×276` px, including full GPU→CPU readback for PNG capture)**:
  - Text + icon rasterization: `0.16–0.34 ms` warm (`1.30 ms` cold first glyph shape)
  - GPU render + readback (1 / 2 / 3+ cards): `0.94–1.91 ms` warm (`14.24 ms` first pipeline compile/run)
- **Three decks at 2× scale (`864×694` px, 6 glass cards total)**:
  - Text + icon rasterization: `0.68–1.75 ms`
  - GPU render + readback: `3.53–4.12 ms`
- **Contrast verified on pure `#ffffff` backdrop**:
  - Card interior (`rgb(56, 56, 61)`): title `11.66:1`, body `10.16:1`, count `#c2b9f5` `6.41:1`
  - Protruding app-name upper half over Gaussian feather (`rgb(105, 105, 109)`): `5.03:1` (≥ 4.5:1 WCAG AA)
- **Limitations**: Headless Milestone 1 previews use synthetic backdrops and cannot validate live Niri `ext_background_effect_surface_v1` compositor blur, idle CPU/RSS, or real output refresh behavior — those will be measured in Milestones 2 and 4.
