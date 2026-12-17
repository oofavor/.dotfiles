# Proposed architecture — not an existing API

## Ownership

Applications → Quickshell `NotificationServer` → preview bridge → `folio-notify` → Wayland layer surface. Requests to activate a notification travel back through the bridge. Only Quickshell touches notification objects, D-Bus actions, history and unread state. Rust owns transient deck membership, input, layout, animation and drawing. Don't create a second `org.freedesktop.Notifications` owner.

## Renderer decision

Evaluate rust-glass against a transparent Wayland layer-shell surface, offscreen textures, custom rounded paths with a label cutout, text/icon composition, native scaling and event-driven redraw. Verify actual API, license, dependency pins and offline Nix build before adopting. Record the decision and measured cost. If the framework requires an incompatible window/event loop, prefer a small Rust wgpu/WGSL material pass over a framework fork. Don't claim rust-glass support if using a substitute.

Wayland does not supply pixels behind arbitrary windows. Refract **owned rear-card textures** through front edges; request compositor blur only when supported. Check the launcher's background-effect protocol and Niri rule; its namespace does not cover notifications. Supply rounded blur regions, never a large rectangular blur behind empty gaps. If unsupported, use tinted glass with sufficient opacity. No screen capture, screenshot polling or wallpaper sampling. If GPU setup fails, leave QML previews enabled.

Use a transparent overlay layer, dedicated namespace `folio-notify`, zero exclusive zone, no keyboard focus. Input regions cover interactive deck shapes only. Transparent margins and gaps pass clicks through. Handle focused-output changes, disconnects, scale changes and GPU loss. Unmap when empty; render on damage or active animation only. Keep the rendering loop asleep when stationary. Avoid storing message content on disk or logging it.

## Bridge contract (v1 proposal)

Use a dedicated persistent Unix stream socket under a private per-user directory in `$XDG_RUNTIME_DIR`. Quickshell hosts; Rust connects. Restrict access to the session user, accept one renderer, check peer identity where supported. Don't change the launcher's one-shot `FastIpc` protocol or poll its history snapshot. Frame UTF-8 JSON with newlines, limit frames to 64 KiB, bound queues and strings, handle partial/coalesced writes and reject malformed input. Escape via JSON serialization. Never evaluate text or pass it to a shell.

| Direction | Event | Required meaning |
|---|---|---|
| Rust → shell | `hello` | Protocol version, renderer ready after successful backend initialization. |
| Shell → Rust | `state` | Version, fresh session epoch, suppressed flag, focused output, top/right insets, reduced motion. Send on connect and relevant changes, before arrivals. |
| Shell → Rust | `upsert` | Epoch, sequence, ID, app ID, app label, icon key, optional thread hint, plain summary and body, urgency. Only new eligible arrivals or replacements. |
| Shell → Rust | `remove` | Epoch, sequence, ID. Closed, read or cleared notification. |
| Rust → shell | `activate` | Epoch, ID and last upsert sequence for the clicked item. Shell revalidates current eligibility and routes default action or inbox. |

Use ordered events, ignore stale epochs and duplicates. On desync, disconnect, reset or protocol mismatch, drop all previews and reconnect with backoff; **never replay history**. Resolve local themed icons from trusted desktop metadata, not URLs supplied by notification bodies. Bound decoded icon dimensions. No arbitrary action strings from the renderer.

## Privacy and fallback

Start suppressed. Gate before sending any message fields: `Notifs.dnd`, positive `focusSeconds`, `Privacy.screen`, `Lock.locked`, `Lock.sleeping`, or nonempty `Panels.current` suppress everything, even urgent alerts. On suppression immediately clear queued content, send a reset via suppressed `state` with a fresh epoch, unmap without exit animation, drop deck data and invalidate pending clicks. Unsuppress with an empty view. Disconnect also clears Rust surfaces. Test actual screen-sharing detection separately from simulated flags.

Use one preview routing decision per arrival: QML by default; Rust only after successful handshake while enabled. Hide the previous backend's previews on handoff. On failure, return future arrivals to QML without replay, duplication or changing inbox ownership. Keep privacy checks shared between paths.

## Grouping algorithm

1. Remove any previous copy of this notification ID before inserting, including when a replacement changes title or thread. A replacement must not increase count.
2. Key by a tuple of stable desktop entry (fallback app name) and conversation hint (`x-conversation-id` or `x-thread-id` when supplied), else cleaned summary, else notification ID. Distinguish hint, summary and ID namespaces. Never group solely by app. Same-title chats without distinct metadata are ambiguous; verify real Telegram payloads with consent, do not promise perfect sender detection.
3. Prepend the item to its deck, move that deck to the top, reset only its deadline. Store distinct live IDs in recency order. Bound retained preview data during floods. Evict oldest excess decks from presentation only.
4. On removal, reveal the next live item, update count/depth and preserve the remaining deadline. Drop empty decks. Hide and expiry discard the whole preview deck locally. New messages after expiry start at one.
