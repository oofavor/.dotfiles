# Dasi experiences

**Proposal · Classic stays the default.** An experience defines how Dasi looks
and responds. We should be able to replace a list with a grid, move the preview
or change what a click does without editing search, providers or Wayland code.

## What can change

| Owner | Responsibility |
| --- | --- |
| Experience | Screen composition, focus, navigation, input mappings, preview behavior and motion. |
| Shared UI | Named styles, reusable controls and layout helpers. One set of bounds for painting, pointer targets and accessibility. |
| Engine and controller | Search, ranking, stable result identity, action validation, privacy, confirmations and worker effects. |
| Platform | Wayland surfaces, physical input, text shaping, caching and Tiny-Skia drawing. |

**Example:** In Classic, a click activates a result. In an alternative design,
a click selects it and opens a preview; Enter activates it. Both send the same
activation intent to the controller. Neither can bypass confirmation or execute
a stale result. Shortcut hints and accessible actions follow the active mapping.

## How to customize

- **Settings** tune an existing experience: typography, density, colors, motion
  and bindings. Keep Home Manager as the source of truth. Reject invalid
  mappings without losing the last working configuration.
- **Rust** defines new screen structures and interaction rules. Compose small
  controls from privacy-filtered presentation data. Keep painting optional and
  free of side effects, as in the [existing architecture](ARCHITECTURE-MIGRATION.md).

## First proof: one screen, two experiences

1. Capture Classic search screenshots, input traces and warm opening latency.
2. Separate selection from activation in Search. Keep Classic behavior intact.
3. Add an opt-in split preview with click-to-select and Enter-to-activate.
   Reuse the same results, actions and preview provider.

**Done when** switching back restores Classic visuals and shortcuts; keyboard,
pointer and accessibility agree on the selected result; private previews stay
hidden; and matched benchmarks show no material slowdown. Prove this before
introducing a plugin API, a layout language or a repository-wide reorganization.
