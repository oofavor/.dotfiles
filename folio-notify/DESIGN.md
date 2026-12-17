# Visual and interaction specification

## Three reference states

The sketches are schematic. The top border **stops before the icon and resumes after the app name**. Both icon and name are centered vertically on that border, half above and half inside the glass. They are not a header row, a separate pill or a caption sitting entirely above the card.

```text
1 message
╭── ◉ Telegram ───────────────────────────╮
│ Alice                                   │
│ Are you coming tonight?                 │
╰─────────────────────────────────────────╯

2 messages, same conversation
╭── ◉ Telegram ───────────────────────────╮
│ Alice                                2  │
│ We're leaving in an hour.               │
╰─────────────────────────────────────────╯
  ╰─────────────────────────────────────╯

3+ messages, same conversation
╭── ◉ Telegram ───────────────────────────╮
│ Alice                                5  │
│ Let me know when you're ready.          │
╰─────────────────────────────────────────╯
  ╰─────────────────────────────────────╯
    ╰─────────────────────────────────╯
```

Only the front card carries text. A different sender, even in Telegram, gets a separate complete deck. A count is the number of distinct active notifications in this preview, not the global unread count. Never invent messages from a replacement ID.

## Geometry in logical pixels

- Top right on the focused output. Retain the current bar clearance and side inset. Measure clearance to the **highest painted pixel**, including the protruding icon. Reserve no desktop space.
- Front: 376 × 68, radius 20. Rear cards: same height, widths 356 and 336, radii 18 and 16, translated down 7 and 14 from the front. Center all three. Draw back to front; expose real rounded lower lips, not lines. Rear opacity multipliers 0.78 and 0.52. Never add a fourth layer.
- Local origin at the front card's upper left. Native app icon 24 × 24 at (16, −12); app name begins at x=47, line center y=0. Mask the rim around the combined label bounds with 5 px clearance. Use a localized dark feather behind the identity for white wallpapers. No visible label box. Include extra transparent surface padding for antialiasing and shadow.
- Sender/title and message start x=16, line centers y=26 and 47. Right inset 16. Align the count to the trailing edge of the title; reserve its width before eliding. App 12 px Geist Medium, title 14 px Semibold, message 14 px Regular, count 12 px Geist Mono.
- Collapse whitespace, render plain text only. If summary equals app name or body, show the useful text once, vertically centered. Handle absent title/body without blank rows. Use a monogram for missing icons. Shape Unicode, emoji and RTL correctly; elide at grapheme boundaries. Full text remains in the inbox.
- Leave at least 12 px between painted decks including labels and rear lips. Fit up to three complete decks; shrink width to available space and reduce deck limit before clipping. At fractional scales snap edges in physical pixels, not text baselines independently.

## Obsidian glass

Use the launcher's fixed dark palette even over Paper. Panel `#1c1c22` at 80–90% opacity, lift toward `#303038` at the upper edge, white title, `#efeff2` body, `#c2b9f5` count, `#ff9389` urgent cue paired with an “Urgent” label. Start with `#e6e4ff` at 15% for the rim. Keep center stable, shadows soft, distortion localized to edges. Text and icons are composited last, never refracted. No rainbow fringes, continuous shimmer, permanent close buttons, timestamps or progress bars.

## Behavior

- Newest deck first. Arrival: 180 ms, 0.98 → 1 scale and 4 px downward settle. Same conversation: previous card recedes, newest settles in front over ~220 ms. Retarget from current position during bursts; no bounce. Reduced motion: instant state changes.
- Independent 5 s expiry per deck, 10 s for a critical front message. Refresh only the updated deck. Hover pauses its timer; resume remaining time on leave. Track by stable key, not slot. Avoid moving a different click target under a pressed pointer; cancel activation if the visible ID changes.
- Left click invokes the shown notification's default action or opens the Folio inbox. Right click hides that deck only. Expiry, hiding and overflow never mark read or dismiss inbox items. Preserve `Super+N` as keyboard access; never steal keyboard focus.
- Optional after MVP: intentional hover to fan out, scroll through messages, horizontal swipe to hide. Keep click alternatives and reduced motion. Do not make any essential action gesture-only.
