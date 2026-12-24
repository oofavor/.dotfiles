# Vicinae research for Dasi Launcher

**22 December 2026 · [Vicinae v0.31.2](https://github.com/vicinaehq/vicinae/releases/tag/v0.31.2), released 16 December · Linux, Wayland and Niri focus**

Vicinae is a useful reference for the parts of Dasi that Raycast cannot demonstrate on Linux: file freshness under an inotify budget, compositor-owned shortcuts, window focus, clipboard protocols and declarative configuration. Its strongest lesson is that **search coverage, freshness and selection stability are three separate problems**. Solve them independently.

This report relates the [tagged source](https://github.com/vicinaehq/vicinae/tree/v0.31.2), [official documentation](https://docs.vicinae.com/), and project screenshot to Dasi's [revised improvement plan](PROPOSED-IMPROVEMENTS.md), [search rules](SEARCH.md) and [Raycast research](RAYCAST-RESEARCH.md). Source links below are pinned; documentation may change. This is a source review, not a running comparison, performance benchmark or live Wayland acceptance test.

## 1. Decisions for the revised plan

| Dasi milestone | What Vicinae demonstrates | Recommendation for Dasi |
| --- | --- | --- |
| §0 Baseline | Async files can arrive after selection or even after the visible query has changed. | Fix late updates before adding providers. Test the identity of the activated item, not just its highlighted position. |
| §2 Discovery | One row can teach a command name, source, alias and chord. | Show the most useful shortcut that fits. Retain `Ctrl+O` for Actions, `Ctrl+H` for Back and `Ctrl+K` for navigation. |
| §4 Quicklinks and §5.1 commands | A named destination can consume the existing query without becoming a new app or extension. | Extend `webSearches` and the existing command schema. Support old `argv` lists; use explicit IDs for new entries. |
| §1A Files | Dedicated search and global file suggestions have different latency and coverage needs. | Start with `?` and an in-memory path index. Measure before adopting SQLite or a separate daemon. |
| §1B Global files | Minimum query length, delay, loading and fallback timing are independent controls. | Cap displayed files, not searchable paths. Keep files below explicit destinations and make **Show more files** preserve context. |
| §3 Grid | A shared grid can serve emoji and extensions with different cell content. | Build one accessible grid with an emoji implementation first. Keep the existing split preview and shared sheet. |
| §4 Clipboard and snippets | Copying a snippet and expanding it system-wide require very different access. | Keep `cliphist`, scope history to `;`, start with copy-only snippets, and explain pin lifetime. |
| §5.2 Providers | Simple menus, script commands and rich extensions serve distinct needs. | Prefer declared local commands, then bounded structured results. Do not start with a JavaScript runtime or store. |

## 2. What the interface teaches

![Vicinae project screenshot: favorites and suggestions with aliases, shortcut keycaps and a contextual footer](https://raw.githubusercontent.com/vicinaehq/vicinae/v0.31.2/extra/screenshot.png)

*Source: Vicinae repository, `extra/screenshot.png`. This is a project illustration, not proof of the current default theme or bindings.*

### Read one row from left to right

The selected **Switch Windows** row shows an icon, title, **Window Management** source, `w` alias, `Ctrl+Shift+W` chord and a trailing **Command** label. This answers three questions without opening Settings: what is this, which feature owns it, and how do I invoke it faster? Other rows show an alias without a chord. The row still reads naturally when optional fields disappear.

For Dasi, reserve room for the name and anything needed to distinguish the target, such as a workspace or parent directory. Show a short alias next. Drop repeated type labels before truncating a useful filename. Never hide the difference between two destructive targets to make room for a shortcut. Put the complete binding and its owner in `Ctrl+/` help.

### Structure, material and feedback

- **Header:** a single large search field. The first interaction is typing, not choosing a category. The screenshot uses a divider rather than a second box around the field.
- **Body:** Favorites and Suggestions share one alignment grid. Small colored icon tiles provide landmarks; one broad neutral highlight joins the selected row's labels and accessories. The muted material lets wallpaper show through without giving each row its own card.
- **Footer:** the illustrated clock occupies the left edge; the primary verb and Actions chord sit on the right. Dasi should keep useful context there rather than copy a clock already present in the desktop bar.
- **Actions:** the [QML popover](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/ui/qml/actions/ActionPanelPopover.qml) is 400 logical units wide, defaults to a maximum height of 400, leaves a six-unit gap and supports nested navigation. These are Vicinae values, not targets for Dasi. Preserve Dasi's close/back behavior and fit to the actual viewport.
- **Grid:** [EmojiGridView](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/ui/qml/views/EmojiGridView.qml) is a thin eight-column specialization of [GenericGridView](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/ui/qml/views/GenericGridView.qml). Its 64 × 64 image source size is not a measured cell size. [Emoji](https://docs.vicinae.com/emoji) supports pins and custom keywords. [Screenshots](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/builtins/screenshots/screenshots-extension.hpp) covers saved images, recordings and pasting the latest screenshot.
- **Theme:** [TOML themes](https://docs.vicinae.com/theming/getting-started) support inheritance, color manipulation and hot reload. [Matugen integration](https://docs.vicinae.com/theming/matugen) is optional. Dasi can keep its own Obsidian surface without coupling launcher readability to each wallpaper change.

**Grid acceptance case:** select the last emoji of a short final row, change the column count by resizing, then move up and down. Selection, pointer target, accessible name and footer should still identify the same symbol. When filtering removes it, move to a predictable valid cell. Skip section headings. This tests the shared layout model rather than one theme.

## 3. Search and ranking

### Ranking is not a single fuzzy score

The [root item manager](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/services/root-item-manager/root-item-manager.cpp#L142-L201) uses an fzf-style matcher. Title, untranslated title and alias use weight 1.0; subtitle uses 0.5. Keywords also participate. Candidates must meet a quality threshold before the visit boost applies. With alias prioritization enabled, matching alias prefixes outrank ordinary scores; shorter matching aliases win between prefixes. The [visit tracker](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/services/root-item-manager/visit-tracker.cpp) records a count and last-visit time by entry point.

Dasi's [preferences](src/preferences.rs) already offer a different strength: a repeated query contributes more than a generic visit, with decay over time. Do not replace that with item counts. Test the one interesting difference, prefix priority, before adopting it. If `b` promotes every custom alias beginning with `b`, ordinary app discovery can become less predictable. An exact alias should still win. A fuzzy child-operation match should still lead to its control, not execute it.

### Root search and fallbacks

The [root model](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/builtins/root/root-search-model.cpp) coordinates favorites, results, URL handling, color and calculator results, files and fallbacks. An exact item title can prevent a bare hostname interpretation from taking over. [Fallback commands](https://docs.vicinae.com/fallback-commands) reuse the query: a searchable view receives search text; a shortcut or no-view command receives an argument.

A useful Dasi distinction is **explicit instruction versus suggestion**. `vol 50` is an explicit level request. `invoice` might be a project, document or search term. `?invoice` explicitly chooses files. Never silently send the ambiguous text to the web merely because local results have not arrived.

### Late results: the important edge case

For optional global file search, Vicinae v0.31.2 defines a [minimum length of three](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/builtins/root/root-search-model.hpp) and a [50 ms single-shot delay](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/builtins/root/root-search-model.cpp#L64-L80). It withholds fallback rows while awaiting initial file results. On launch it requests cancellation of a running file query. On [completion](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/builtins/root/root-search-model.cpp#L304-L336) it checks the query text, rebuilds without the normal select-first reset, and distinguishes the default position from other selections. These are implementation choices, not measured timings or evidence that every race is solved.

**Dasi should keep the stronger generation check in the revised plan.** For `inv → invo → inv`, the first and third requests have the same text. A text comparison alone cannot distinguish them. Cancellation saves work; it is not the correctness guarantee. Reject outdated results before changing rows, loading flags, previews or Actions. Also invalidate requests on mode changes, close/reopen, root changes and entry into privacy mode.

### Dasi source findings for §0

- In [worker.rs](src/wayland/worker.rs), `Files`, `Tmux` and `Ssh` currently call `rebuild_items()` directly in their update paths. The revised prerequisite is justified.
- `rebuild_preserving_selected()` already prefers matching key **and** action, then falls back to key. It skips restoration while a panel is open. Test a refresh during Actions and while confirming, not only in the main list. If the target disappears, cancel or invalidate the operation rather than transferring it to its neighbor.
- [File rows](src/state/modes.rs) currently carry `rel_path` as their key and an absolute path in `OpenFile`. With configurable roots, test two identical relative paths. Use a unique transient identity such as root ID plus relative path for selection; never persist it as a personalization ID.
- [File presentation](src/state/modes.rs) selects the best 80 matches. That display limit is distinct from the scan caps in [sources.rs](src/sources.rs). Removing the latter improves coverage; removing the former could make large results more expensive. Define whether **Show more** means entering scoped search or paging every match.

## 4. File indexing: what to adopt and what to measure

[File Search](https://docs.vicinae.com/file-search) has two entry points: a dedicated command with recent files, category filters and previews, and optional asynchronous root results. Linux uses a separate indexer with a full initial scan, incremental maintenance and configurable roots and exclusions. The documentation explicitly warns about initial CPU load. macOS uses Spotlight; Windows can use Everything or Windows Search. These backends should not be conflated.

| Source evidence from the release | Meaning for Dasi |
| --- | --- |
| [SQLite schema](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/file-indexer/src/file-indexer/migrations.hpp#L45-L73) indexes paths with FTS5 trigrams and a second representation of abbreviated path components. | Full-text indexing technology can serve **filenames**, without indexing document contents. First test Dasi's current fuzzy matcher against a deeper in-memory collection. |
| [Query policy](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/file-indexer/src/file-indexer-query-policy.cpp) penalizes corrections and can preserve known words. | Do not let a typo suggestion outrank a correct filename. Add correction only if a repeatable query set shows a need. |
| [Important-directory watcher](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/file-indexer/src/important-dir-watcher-linux.cpp) has a depth budget of two and an 8,192-watch ceiling for that watcher. Missing coverage falls back to scans. | A limit on watching is not a limit on indexing. Do not copy 8,192 as a universal safe allowance: other processes share the user's quota. |
| [Query-quality tests](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/file-indexer/tests/query-quality.cpp) create real empty files with accents, separators, similar stems and numeric suffixes. | Build a synthetic corpus before optimizing. Assert the intended file ranks above lookalikes, not merely that the result list is nonempty. |

**Decision rule:** if the cold walk is acceptable and memory stays within the laptop's budget, stop at §1A. If repeated startup scans dominate, evaluate a private persistent cache. If changes are discovered too late, evaluate bounded watches plus periodic reconciliation. Those are different symptoms and need not lead to the same implementation. Keep the cache optional, owner-only and purge excluded roots; use aggregate measurements, never private filenames in traces.

## 5. Linux integration and configuration

### Niri, focus and global keys

The [Niri guide](https://docs.vicinae.com/quickstart/niri) starts a resident server, uses non-repeating compositor bindings to toggle it, and supports direct command launches via [deeplinks](https://docs.vicinae.com/deeplinks). The [Niri backend](https://github.com/vicinaehq/vicinae/blob/v0.31.2/src/server/src/services/window-manager/niri/niri.cpp) tracks windows, focus timestamps and workspaces via IPC. This is different from treating application names as window identities. Test two windows from the same desktop app on different workspaces.

The guide describes `ext-background-effect` for compositor blur and XDG activation tokens for focus handoff. A receiving app may not use a token. Test opening a browser URL when the browser is already running and when it is closed. Do not change global focus policy to mask an unverified bug. The [global shortcuts guide](https://docs.vicinae.com/global-shortcuts) lists Niri support for application-registered shortcuts as dependent on an experimental protocol. That is distinct from ordinary Niri bindings launching a CLI. Keep compositor chords declarative in Dasi and surface them in help.

### Configuration ownership

Vicinae's [ordinary JSONC imports](https://docs.vicinae.com/config) are merged before writable user settings. Its [Home Manager module](https://github.com/vicinaehq/vicinae/blob/v0.31.2/nix/home-manager-module.nix#L234-L307) instead builds an override layer with `VICINAE_OVERRIDES`, combining generated settings and supplied override files. This is a useful distinction between a default and a policy.

For Dasi, show **Managed by Home Manager** beside locked entries. On conflict, name the existing destination and explain where to edit it. A local change that looks successful and silently reverts at the next rebuild is worse than a clear read-only state. Keep secrets out of Nix-generated artifacts.

## 6. Productivity and privacy

| Vicinae feature | What Dasi can use |
| --- | --- |
| [Shortcuts](https://docs.vicinae.com/shortcuts) can target URLs and app URIs with arguments. | Make named Quicklinks searchable alongside existing `webSearches`. Test `C++ & Rust` and Unicode for exactly-once URL encoding. A local path is not a shell command. |
| [Clipboard](https://docs.vicinae.com/clipboard) supports tags, retention exceptions and ignored password-manager hints. Wayland support depends on environment; metadata and payloads are stored separately. | Keep `cliphist`. Explain that Dasi pins can survive a history wipe. Provide **Clear pins** and test both stores separately. File mode `0600` is access control, not encryption. Do not infer Linux encryption defaults from Windows or macOS documentation. |
| [Snippets](https://docs.vicinae.com/snippets) support placeholders, copy from the launcher and optional system-wide expansion. Linux expansion uses an input helper with access to input devices and injection. | Keep automatic expansion deferred. Search, expand date/time locally and copy without global keystroke observation. |
| [Calculator](https://docs.vicinae.com/calculator) supports Numen, Qalculate on Linux and optional SoulverCore. | Test dates, conversions and time zones against `eval_fast` and `qalc` before adding another backend. |
| [Browser integration](https://docs.vicinae.com/browser-extension) can search, focus and close tabs via native messaging. | An optional future provider, not a baseline dependency. Treat titles and URLs as sensitive; do not make tab history a side effect of global ranking. |
| [AI](https://docs.vicinae.com/ai) and [dictation](https://docs.vicinae.com/dictation) support local and remote choices. | Not required for the revised plan. Avoid introducing model downloads, background inference or cloud fallback into basic search. |
| [Telemetry](https://docs.vicinae.com/telemetry) documents an installation identifier, opt-out and deletion. | Keep Dasi's performance tests local and aggregate. Never record actual query text as performance instrumentation. |

The [built-in source tree](https://github.com/vicinaehq/vicinae/tree/v0.31.2/src/server/src/builtins) also includes notes, font browsing, power, media, system, browser, theme and developer tools. Their presence does not establish feature parity on every compositor. [Window support](https://docs.vicinae.com/window) varies by desktop.

## 7. Extensibility without copying the entire platform

Vicinae uses C++ and [Qt 6/QML](https://github.com/vicinaehq/vicinae/blob/v0.31.2/CMakeLists.txt), alongside TypeScript extension tooling. The repository ships a [GPLv3 license](https://github.com/vicinaehq/vicinae/blob/v0.31.2/LICENSE). The recommendations here concern behavior and tests, not importing implementation code.

1. **One-shot choice:** [dmenu mode](https://docs.vicinae.com/dmenu) turns newline-delimited input into a picker. If recurring local scripts only need a choice, this is a smaller interface than an always-running provider. Keep it optional.
2. **Named task:** [Script Commands](https://docs.vicinae.com/scripts/getting-started) separate arguments from [output presentation](https://docs.vicinae.com/scripts/modes): detailed text, compact notification, HUD or inline output. For Dasi, first support explicit `argv`, stable ID, icon, keywords and confirmation. A fixed command need not receive whatever the user types globally.
3. **Interactive integration:** [extensions](https://docs.vicinae.com/extensions/introduction) can describe lists, grids, details, forms, actions and feedback. [Raycast compatibility](https://docs.vicinae.com/extensions/raycast) is a project goal, not identical APIs or guaranteed support for macOS-specific extensions. Dasi can keep a small validated JSON response format instead. Enforce timeouts, output bounds, stale-response rejection and host-owned confirmation.

## 8. Suggested regression cases before feature work

These are proposed tests, not reported failures. Use synthetic data and follow the [build and privacy guidance](AGENTS.md).

| Case | Expected outcome |
| --- | --- |
| `inv → invo → inv`; complete replies in reverse order | Only the newest request updates rows, preview, status and actions. |
| Select a project; insert a tmux result above it | Enter still targets the selected project. Repeat with SSH and files. |
| Open Actions on a file and remove it during refresh | No action transfers to the next file; invalidated actions close or explain the change. |
| `root-a/docs/report.pdf` and `root-b/docs/report.pdf` swap order | Target and preview follow the original root and path. Neither enters learned preferences. |
| Toggle privacy while a file request is pending | Late replies do not reveal filenames, counts, previews or earlier queries. |
| Force a watch budget of zero, then rename a nested file | Reconciliation eventually removes the old name and exposes the new one; indexing coverage remains intact. |
| `disconnect`, `vol 50`, exact alias, partial alias | The first routes to controls, the second is explicit, the exact alias wins, and partial matches never authorize a device operation. |
| Search `C++ & Rust`, then cancel a Quicklink action | Query survives; no request is sent until the user commits. |
| Pin sample text, wipe history, then clear pins | Retention matches the documented distinction; both sources can be cleared intentionally. |

**Bottom line:** retain the revised order. The first implementation win is reliable selection under late updates. The most useful additions from Vicinae are a test corpus for file ranking, an explicit rule for fallbacks while files load, and ownership labels for configuration. None requires new infrastructure before measurement.
