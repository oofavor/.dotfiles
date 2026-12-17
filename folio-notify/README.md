# folio-notify · implementation handoff

**Status: design only.** No crate, daemon, build integration or renderer exists here yet. This folder is at the dotfiles repository root. Read these documents before implementing:

1. [Design](DESIGN.md) — the three sketches translated into geometry, material and interactions.
2. [Architecture](ARCHITECTURE.md) — Rust renderer, Quickshell boundary, proposed IPC and failure behavior.
3. [Delivery and tests](DELIVERY.md) — implementation sequence, acceptance cases and rollback.

## Brief for the next AI

Build a presentation-only Rust overlay for Folio on Niri. Start with a **standalone visual prototype using synthetic data**. Evaluate [MasterKPG/rust-glass](https://github.com/MasterKPG/rust-glass) first. Show one, two and three-plus messages before touching the live shell. Ask for visual approval before integration.

The defining details are the app identity **straddling the upper edge**, the progressively narrower glass cards underneath, and separate decks for different people in the same app. Match the launcher's Obsidian material, not a generic notification center. The rest of the rice stays minimal and unchanged.

Keep Quickshell as the sole notification server. Do not fork the launcher, change the bar, migrate the inbox, capture the desktop, or modify unrelated work. Inspect the working tree first: this repo may contain staged and unstaged user edits. Treat measurements as prototype targets; the visual relationships and privacy rules are requirements.

## Existing code map (paths from repo root)

Under `home/desktop/rices/folio/quickshell/config/`:

- `shell.qml` instantiates `NotificationPopup {}`. Retain the component as fallback.
- `modules/osd/NotificationPopup.qml` is the current flat preview stack. Preserve its suppression, focused output, click semantics and timing, not its visual layout.
- `services/Notifs.qml` owns `NotificationServer`, `arrived`, `unread`, history, focus, DND and activation. `groupKey()` gives an app label, not a conversation ID.
- `services/FastIpc.qml` serves launcher requests, not a live event stream. `services/Niri.qml` provides focused output and desktop entry lookup. `common/Logic.js` provides `plain()`.

Elsewhere: `home/desktop/launcher/src/config.rs` defines Obsidian; `launcher/src/wayland/` under the same desktop directory shows existing Wayland conventions. Check `home/desktop/niri/default.nix` for layer rules. `home/desktop/notifications.nix` sends battery alerts; it is **not** the notification server.
