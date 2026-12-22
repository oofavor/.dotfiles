# Dasi launcher: separate behavior from painting

Status: implemented and verified offline. Live Wayland acceptance is pending. The sequence below records the original plan; see the verification record for actual scope and deviations.

## Verification record

- Starting point: the in-progress launcher working tree at `f1cdded` (not a clean checkout). The original 43 unit tests passed. Two pre-existing fixture conflicts blocked the render suite: the live silver Mono swatch versus the approved orange swatch, and the explicit `session <name>` syntax versus reversed fuzzy phrases. The test process now pins the historical swatches and checks explicit session restore in Search and the original connector in Controls. Production palettes, search behavior and `visual/approved.rs` were not changed.
- `cargo check`, 53 unit tests, the `render-test` executable and 257 Search/Controls phrases passed. The preview stub failed the SSH expectation before implementation. The dependency guard caught image rasterization in `apps.rs` before it moved to `assets.rs`. The migration was performed in working-tree slices, not separate commits.
- A temporary comparison checked old and new ordered hit maps on the same frames before removal of paint-generated targets. `traces.rs` exercises zero, one and three paints; `wayland/accessibility.rs` checks the offline tree. Presentation uses lazy borrowed rows and separate `SheetView` and `LauncherView` inputs rather than allocating a view per result.
- On this Linux x86_64 host with the same discovered fonts, all 37 PNGs were byte-identical to the original rendering code with equivalent fixtures. Checked both the default 47-app environment and isolated discovery with zero apps. Do not compare screenshots from different installed app sets. Approved Iris/Paper regions passed at 1×, 1.25×, 1.5× and 2×.
- The 4,000-file timing probe was backported to a temporary copy of the starting source for comparison. Example matched default runs, milliseconds (p50 / p95): query to frame 1.54 / 1.69 before, 1.53 / 1.64 after; scroll to frame 1.32 / 1.46 before, 1.33 / 1.63 after. Timings varied across alternating runs and are not an acceptance threshold. These measure offline processing, not compositor latency.
- No installed service was restarted or replaced. The live checks at the end of this file are still required before claiming desktop acceptance.

**Goal:** a user can type, navigate, scroll, inspect a preview and activate a result without a painter running. Painting the same frame zero, one or several times must not change selection, accessible actions or queued effects. Preserve today's visuals, shortcuts, privacy rules and responsiveness. Keep Tiny-Skia and Wayland; no redesign, new renderer, crate split or provider rewrite in this migration.

## Target ownership

```text
platform events + worker results + clock ticks
             -> controller -> state / actions -> existing effects and workers
                              |
                              v
                         presentation (what to show)
                              |
                              v
                         layout (where and how to interact)
                              |
                 +------------+-------------+
                 v            v             v
               paint       hit tests     accessibility
```

- `state/` owns queries, ranking, selection, permissions and activation. Keep `ItemAction` and `AsyncRequest` here. Never infer authorization from a visible button.
- `presentation/` maps state to borrowed display data, including labels, section membership and preview variants. No opaque escape hatch back to `LauncherState`, provider clients or executable actions. Borrow large assets; format only what is needed.
- `layout/` takes display data, viewport, motion sample and text metrics. It returns geometry, ordered targets, focus neighbors and viewport constraints. Share measured text with paint; no pixel buffer required.
- The controller resolves viewport changes **before** drawing. If selection changes, drop borrowed views and reproject before publishing the frame. Input and accessibility use the same committed geometry; invalidate stale targets on result changes.
- `render/` consumes immutable view, layout, theme and motion. It owns drawing and caches, not user interaction. `wayland/` translates device events and presents buffers.

## Test-first change protocol

1. **Characterize** the existing observable result using synthetic fixtures. A passing characterization is expected. Check sensitivity by deliberately changing the expected result locally, then undo that change.
2. **Red:** write a focused test for the new boundary. Start with a stub or incomplete adapter and observe the intended failure. Example: the SSH preview model emits no command while the fixture expects `ssh demo`.
3. **Green:** implement only that case. Compare old and new outputs on identical input while both paths exist. Never execute an action twice: compare recorded requests with fake providers, not live effects.
4. **Refactor:** switch one consumer, remove its old branch and keep the independent expected-value tests. Run both gates below. Record the failing case, passing checks and any remaining manual checks in the change description.

Keep each slice independently revertible, with tests separate from the behavior switch where useful. On a mismatch, stop and revert only the affected switch; retain the fixture. Do not update approved images to pass a refactor. Track pre-existing failures separately. Do not start a later phase on an unexplained difference.

## Original sequence (design checklist, not a test log)

### 0. Establish the baseline

- Run both gates on the starting revision. Inventory existing cases in `src/render_test.rs`, `src/reliability.rs`, `src/wayland/input.rs` and `src/visual/README.md` before adding more. Record revision, fonts, scales and machine. Use synthetic data, fixed clocks and fake worker replies; never save private history, credentials or real window titles.
- Add a small reusable event-trace fixture for ordinary `#[test]` cases. Observe query, ordered result identities, selected identity, viewport, panel state and sanitized requests. Cover typing → move → open → back and a late worker result. No compositor, probes or actual launches.
- Record warm query-to-frame and scroll timings on a fixed long list. Compare median and p95 on the same machine after each hot-path change; investigate reproducible slowdowns before proceeding. Keep timings out of flaky unit assertions.

### 1. Pilot: one preview field

- Start at the `ItemAction` match in `src/render/preview.rs`. Capture SSH, app command, project path and no-detail examples. Test `presentation::preview` first with `SshConnect { host: "demo", … }` → `Some("ssh demo")`, then the remaining arms. Match existing formatting exactly.
- Pass the computed detail to the drawing helper. Delete the matching formatting branch in paint. **Exit:** the helper can draw a synthetic detail without constructing a launcher, and the same fixture renders unchanged. Use this slice to validate the workflow before introducing a whole-screen model.

### 2. Project the rest of the interface

- Migrate one surface per change: remaining previews, rows and group labels, header/footer, dashboard, then overlays. Test empty/loading/error variants, favorite/window duplicates, marked clips, levels, confirmation states and password masking before switching each consumer.
- Move `group_title` policy from `src/render/layout.rs` into presentation. Test that section membership and result order match today and headers never acquire selectable identities. Keep sticky positioning in layout.
- Test privacy transitions with synthetic markers: restricted clipboard and notice content must not reach view data or accessible labels. Never snapshot raw password input. **Exit:** paint helpers need display data, not `ItemAction` or provider state.

### 3. Compute interactions without painting

- Extract `SheetLayout`, `LogicalRect`, `HitMap` and `HitTarget` into `src/layout/` with temporary re-exports. First compare old paint-generated and new layout-generated targets for the same frame, including ordering, clipping, scroll offsets and animated positions.
- Move target creation by surface. Probe both sides of row boundaries, pinned headers, overlapping panels, level bars, preview thresholds and fractional scales. Verify pointer and AccessKit resolve the same action and bounds; preserve noninteractive feedback.
- Switch `wayland/pointer.rs` and `wayland/accessibility.rs` to layout output. **Exit:** hit and accessibility tests run without `Renderer`; `render_frame` no longer returns a hit map.

### 4. Remove redraw-dependent state changes

- Characterize `follow_viewport`, `first_full`, panel capacity and help clamping in `wayland/window.rs`. Replay wheel → partial row → keyboard move, resize, result shrink, back navigation and reduced motion. Include an empty list and an open overlay.
- Move updates to an explicit controller step driven by input, resize, worker results and scroll ticks. Preserve logical navigation history; keep pixel offsets with the viewport. Test that a second resolution at the same time is stable.
- **Exit:** replay identical events and ticks with zero, one and repeated paints. Assert identical selected identities, scroll, accessible targets and request counts. No state mutation from painting or buffer submission.

### 5. Share interaction semantics

- Table-test dashboard directions at each edge, with and without media. Derive neighbors from the layout's grid description, replacing index arithmetic in `wayland/input.rs`. Preserve deliberate wrap and asymmetric moves.
- Route equivalent keyboard, pointer and accessibility actions through a common intent handler. Test matching effects, stale targets after reorder, immediate close, literal password typing, and that key repeat cannot confirm deletion. Keep physical key normalization and repeat timing in Wayland.
- **Exit:** a headless trace selects a result and records exactly one expected request; a stale or unauthorized activation records none.

### 6. Enforce the boundary and remove adapters

- Add a dependency check for forbidden imports: no renderer or Wayland in state/presentation/layout; no `LauncherState`, `ItemAction` or providers in paint. Prove the check catches a temporary violation. Remove transitional exports and dual paths. Keep backend color conversion in paint and image rasterization behind the asset decoder.
- Run both gates, repeat timing measurements and perform the live checks below. Update `AGENTS.md` to reflect final ownership. Defer a renderer trait until a second backend needs it.

## Verification gates

From the repository root, when Rust builds are authorized, run both commands. Neither requires restarting the live service. Use focused `cargo test` filters during red/green, then the full suite before merging each slice.

```sh
nix develop ./flakes/dasi-launcher --command cargo test --locked --profile fast --jobs 2 \
  --manifest-path flakes/dasi-launcher/Cargo.toml

out=$(mktemp -d) && nix develop ./flakes/dasi-launcher --command cargo run --locked \
  --profile fast --jobs 2 --manifest-path flakes/dasi-launcher/Cargo.toml \
  --features render-test -- render-test "$out"
```

The second command runs feature-gated assertions, not just PNG export. Existing approved pixel regions cover Iris and Paper theme pickers at 1×, 1.25×, 1.5× and 2×, not every surface. For other changed surfaces compare controlled before/after renders on the same host with fixed inputs and time. Inspect differences, including text outside the reference masks.

- [ ] **Live acceptance:** with approval, run the regression checklist in `AGENTS.md` on Wayland, including immediate typing, key repeat, pointer drag, screen-sharing privacy, focus announcements, fractional scaling, reduced motion and real compositor blur. Offline PNGs cannot establish these. Without build or session access, mark the corresponding gates pending, not passed.
