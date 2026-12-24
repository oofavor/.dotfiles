# Dasi Launcher — proposed improvements

**Status:** Proposals, not implemented changes. Grounded in the current tree, [Raycast research](RAYCAST-RESEARCH.md), [Dasi search rules](SEARCH.md) and [architecture plan](ARCHITECTURE-MIGRATION.md).

**Guiding rule:** borrow interaction patterns, not platform weight. Keep Dasi's Rust/Wayland/Tiny-Skia stack lean, preserve destination-first search and privacy boundaries, and let Home Manager stay the source of truth for declarative configuration.

## 0. Prerequisites — finish the baseline before adding features

- **Complete live Wayland acceptance** for the [architecture migration](ARCHITECTURE-MIGRATION.md) (immediate typing, key repeat, pointer drag, privacy transitions, AccessKit focus, fractional scaling, reduced motion and live compositor blur on Niri).
- **Fix existing async selection jumps:** [`WorkerResult::Files`, `Tmux` and `Ssh`](src/wayland/worker.rs) still call `rebuild_items()` directly instead of `rebuild_preserving_selected()`. Unify all late worker updates behind stable-identity preservation and query/epoch guards before adding heavier providers.

## 1. Find files reliably — first milestone

[`probe_files()`](src/sources.rs) currently shells out to `fd` with hard caps of 3,000 home entries and 1,000 dotfiles entries at depth five, rescanned every 30 seconds on open. Files beyond those caps cannot be found even by exact name. Build this in two stages so daemon complexity is earned by measurements.

### 1A. Reliable coverage and async queries in `?` mode

| Proposal | How to tell it works |
| --- | --- |
| Make file roots and exclusions configurable in [`module.nix`](module.nix) / `search.json`. Replace the depth-5/count-capped `fd` snapshot with a background walk into an in-memory path index. | Find a permitted file six directories deep. Excluded paths (`.git`, `node_modules`, `target`, `.cache`, user exclusions) never appear. |
| Run file matching off the UI thread with monotonic query generation IDs; drop stale replies and preserve selection by path identity. | Type a second query before the first finishes. No stale row flashes, and Enter activates the selected item rather than a late arrival. |
| Distinguish indexing in progress, no matches, inaccessible folders and unavailable providers. | An unfinished scan shows indexing status instead of "No results." An unreadable root surfaces a clear, actionable message. |

### 1B. Global Search integration and freshness (after measuring 1A)

| Proposal | How to tell it works |
| --- | --- |
| Add an optional, capped **Files** section to global Search (async, never blocking keystrokes) with a **Show more files** row that carries the query into `?`. | `invoice` shows a matching document below exact aliases and controls; `?invoice` shows the full file list. `Ctrl+H` restores the original query and selection. |
| Measure cold-scan time, idle memory and CPU on real `$HOME` before adding persistence or live watchers. Only add an on-disk cache (`0o600`) and `inotify` watching if measurements justify it, with a watch-count ceiling and mtime-based fallback so `fs.inotify.max_user_watches` is never exhausted. | Rename, move and delete a file; verify results update and survive restart without spiking idle CPU or failing on large trees. |

Keep file contents out of the index. Treat paths as sensitive: restrict any cache to `0o600`, purge excluded roots immediately on config change, keep file paths out of ranking/search history and suppress file suggestions in privacy mode. Make recent files a separate opt-in.

## 2. Make existing commands easier to discover

Build on what Dasi already has rather than duplicating it:

- **Teach shortcuts in context:** [`help_bindings()`](src/state/ui.rs) already makes `Ctrl+/` searchable across built-in keys and prefixes (`?`, `;`, `:`, `#`, `@`, `=`, `>`, `+`). Extend it with personal/Nix-managed aliases and declared compositor chords, and show an alias or prefix badge inline on rows when space permits.
- **Organize `Ctrl+O` Actions:** group actions in [`src/actions.rs`](src/actions.rs) into Primary, Copy, Personalize and Manage when unfiltered; flatten groups while filtering. Name the selected target explicitly during destructive confirmations and keep the parent selection intact after cancelling with `Ctrl+H`.
- **Explain typed arguments:** [`desk_command()`](src/state/search.rs) already validates `timer`, `remind` and `session` without executing incomplete inputs, but returns one generic example row on error. Replace that with field-specific hints (e.g. bad duration vs. missing label vs. out-of-range time) while preserving valid typed commands.
- **Expose configuration ownership:** [`Preferences`](src/preferences.rs) already tracks Nix-managed (`managed` / `configured`) separately from local overrides (`aliases` / `favorites`). Label Nix-managed entries in the UI and explain alias conflicts in `EditAlias` instead of silently shadowing managed values. Keep `Ctrl+K` for navigation and `Ctrl+O` for Actions.

## 3. Add a reusable grid where visual scanning wins

| Proposal | First use and acceptance check |
| --- | --- |
| Reusable grid view | Start with `:` emoji using the `presentation → layout → render` pipeline. Support 2D arrow/Vim navigation, visible selection, AccessKit grid targets and a footer naming the selected symbol and primary action. Reuse the same grid for screenshots and wallpapers. |
| Incremental detail views | Extend the existing split preview pane ([`preview.rs`](src/render/preview.rs) / [`preview_file.rs`](src/render/preview_file.rs)) when a new surface needs metadata or multiline inspection, rather than introducing a parallel detail framework. |

**Defer for now:**
- **Generic multi-field Form view:** building a form widget toolkit in Tiny-Skia (focus traversal, multi-field text editing, validation, AccessKit) is poor ROI when Home Manager already owns declarative config and single-field prompts (`EditAlias`, Wi-Fi password) cover quick edits. Revisit only if 3+ workflows genuinely require multi-field in-launcher editing.
- **Compact mode & empty-search dashboard summary:** these pull empty Search in opposite directions, and dynamic compact-to-expanded resizing risks Wayland layer-shell / Niri blur flicker. Keep the shared `760 × 492` sheet and `#` Dashboard unless daily use proves a strong need.

## 4. Reduce repetitive work

- **Quicklinks (extending existing `webSearches`):** [`module.nix`](module.nix) `webSearches` and [`web_command()`](src/state/commands.rs) already handle HTTPS templates and `{query}` percent-encoding, but only trigger on an exact leading keyword. Evolve them into named, fuzzy-searchable Quicklinks with optional `{query}` arguments and local destinations (paths/directories), configured declaratively in Home Manager first.
- **Snippets:** searchable reusable text (declarative and/or local `0o600` JSON) with copy action and simple placeholders (`{date}`, `{time}`). Keep OS-wide auto-expansion separate; it requires a Wayland input-method/virtual-keyboard strategy.
- **Clipboard (`;` mode):** keep `cliphist` as the history backend. Add type filters (All, Text, Links, Images, Colors, Code — already classified in [`src/state/modes.rs`](src/state/modes.rs)), pins, edit-before-copy and Save as Snippet. Store pinned payloads in Dasi's own `0o600` file (text-only initially, or size-capped copies) so pins outlive `cliphist` rotation/wipe, include a clear-pins action and keep all clipboard content out of global Search, ranking history and privacy mode.
- **Screenshots & calculator:** browse screenshots via the §3 reusable grid. Keep local OCR opt-in/deferred to respect laptop CPU and battery budgets. Extend [`src/math.rs`](src/math.rs) only where `eval_fast` and `qalc` concretely fall short (e.g. color formats, timestamps/dates, time zones).

## 5. Extend Dasi without changing its core for every workflow

1. **Upgrade declarative Home Manager commands:** [`module.nix`](module.nix) already supports `programs.dasi-launcher.commands` as `attrsOf (listOf str)`. Extend it (backwards-compatibly) to accept structured entries with explicit stable `id`, `name`, `icon`, `keywords`, `confirm` and `argv`. Add **Open Dotfiles** in [`home/desktop/launcher.nix`](../../home/desktop/launcher.nix) as the reference example.
2. **Trusted local script providers:** allow declared local scripts returning a small, validated JSON schema of rows and actions. Enforce timeouts, output-size caps, query-generation checks and graceful handling of missing executables on the worker thread.
3. **Keep core policy in Dasi:** rendering, keyboard semantics, confirmations, privacy filtering and permissions stay owned by Dasi. A slow or failing script must never block typing or leave stale results behind.

**Explicitly deferred:** extension marketplace, cloud sync, AI chat/agents, file-content indexing, OS-wide snippet expansion, generic form builder and always-on screenshot OCR.

## Suggested execution order

1. **§0 Baseline:** live Wayland acceptance + `rebuild_preserving_selected()` for `Files`/`Tmux`/`Ssh`.
2. **Quick wins (§2 + §4 Quicklinks + §5.1):** grouped Actions, inline aliases/prefixes, Nix vs. local ownership/conflicts, structured Home Manager commands and named Quicklinks.
3. **§1A File search:** configurable roots/exclusions, deep background index and async query-epoch matching in `?` mode.
4. **§3 Emoji grid** and **§1B Global Search files** (with measured persistence/watcher decision).
5. **§4 Clipboard/Snippets/Screenshots** and **§5.2 Trusted script providers** as concrete workflows justify them.

## Checks for every milestone

- Preserve destination-first search: `disconnect` finds controls, not an immediately executable device operation. Explicit shortcuts such as `vol 50` and `@wifi off` still work.
- Keep typing responsive while providers update. Measure warm-open latency, keystroke-to-result time, idle memory and CPU before and after each change on the same machine, covering both typical and slow/large cases.
- Verify keyboard, pointer and AccessKit targets together. Replay synthetic traces with zero, one and repeated paints. Check privacy mode, reduced motion, narrow windows, fractional scaling and real compositor blur on Niri.
- Follow the [project checks and build budget](AGENTS.md). Use synthetic fixtures only — never real clipboard contents, window titles or credentials.
