# Delivery plan and acceptance checklist

## Milestones

1. **Visual proof, isolated.** Read the existing code map and design. Verify rust-glass capabilities and licensing. Use synthetic fixtures only. Produce native-size screenshots of the three reference states on dark and bright backdrops, plus independent chats together. Include a short stacking-motion preview and renderer decision. Stop for design review before shell changes.
2. **State and surface.** Test grouping and deadlines with a fake clock. Build the transparent layer surface, input regions, output tracking, icon lookup and fallback. Test under an isolated Wayland compositor and private D-Bus session, not the user's running notification service.
3. **Integration behind an off-by-default switch.** Add a Folio-only bridge and package using the repo's Nix conventions. Pin dependencies and lockfile. Start one renderer with the graphical session; reconnect after shell reload. Preserve QML fallback and existing launcher IPC. No live switch without permission.
4. **Review.** Run Rust formatting, lint and tests, project `just check`, package build and Niri validation if changed. Verify on real Niri with permission; headless screenshots alone cannot validate compositor blur. Report exact commands, results, limitations, screenshots and measurements. Update `home/desktop/README.md` with the actual enable/disable path only after integration.

## Acceptance cases

| Stimulus | Expected result |
|---|---|
| Telegram Alice A1 → A2 → A3 → A4, distinct IDs | 0 → 1 → 2 → 2 rear lips. Latest text; no count → 2 → 3 → 4. |
| Alice A1 → Bob B1 → Alice A2 | Two decks: Alice 2 above Bob 1. Bob's deadline unchanged. |
| Same title in two apps or two distinct thread hints | Separate decks. Same hint with updated title stays grouped. |
| Replace same ID, then change its thread | No duplicate; old deck shrinks or disappears. Closing top reveals prior live item. |
| Four unrelated senders | At most three decks. Overflow remains unread in inbox. |
| Normal and critical together, hover one | Independent 5/10 s expiry. Hover pauses only its deck; leaving resumes. |
| Left click with/without default, right click, transparent gap | Correct action once / inbox opens / deck hides only / click reaches underlying window. |
| DND, focus, sharing, lock, sleep, open panel, each while visible and before arrival | Instant clear, no sensitive content sent while suppressed, no replay after return; urgent included. |
| Kill renderer or shell, broken socket, invalid frame, stale click, GPU failure | No stale surfaces, activation or duplicate popups. Inbox remains authoritative. QML handles future arrivals when Rust unavailable. |
| Missing icon, long app/title, markup, emoji, RTL, no body | Legible fallback, no overflow, markup execution or blank text row. |
| 800×600 and 1440×900, fractional scaling, output unplug, light/dark wallpaper | No clipped label, stray blur rectangle, overlap or blocked empty space. Text contrast ≥4.5:1 on tested backdrops. |
| Reduced motion, rapid bursts, idle | No motion when disabled. Bounded memory. No steady redraw when still, no surface when empty. |

Measure cold start, first frame, resident memory, idle CPU/GPU and frame times during bursts against QML. Report hardware and refresh rate; don't claim performance from software-rendered previews. Verify keyboard inbox access and meaningful accessible names without taking focus.

**Rollback:** disable Rust routing first, clear transient decks, stop the renderer and verify exactly one QML popup on the next arrival. No history migration or second daemon should be needed.
