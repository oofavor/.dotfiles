# A place for Desktop Environment config

- `launcher.nix` — wires the `flakes/dasi-launcher` flake (Rust Wayland launcher daemon and fast Quickshell socket IPC bridge).
- `niri/` — compositor layout, window rules, keybinds, idle/lock.
- `rices/dasi/` contains the Quickshell desktop and its palette catalog.
  Home Manager generates `common/Generated.qml`.
- `themes/` generates live colors for Quickshell, Niri, Ghostty, tmux, Fish,
  Starship, Neovim, GTK, btop and Zathura.

## Dasi

Middle-click the clock to toggle between Paper and the last dark palette.
Use `Mod+Ctrl+T` to choose a palette. Mono uses a 1 px border, 6 px corners
and no window shadows.

### Mono and the keyboard panels

Use `theme-switch mono` for the dark palette. Select **Words** at the bottom of
an empty workspace if a different view is saved. Its waves slow down on battery
and stop for reduced motion. The desktop hides media details while sharing.

- **Mod+/**: search by task, key or alias (`worktree`, `ocr`, `ssh`). Tab and
  Shift+Tab filter groups. Use arrows, Ctrl+J/K or Page Up/Down to navigate.
  Enter opens only rows marked ↵. Escape clears filters, then closes.
- **Mod+B**: select a date with arrows. Page Up/Down change month, Home returns
  to today, Enter copies `YYYY-MM-DD`. The left column shows ISO week numbers.
- **Mod+Esc**: select a session action with 1–5, J/K or arrows. Enter reviews
  logout, restart or shutdown; press Enter again to confirm or Escape to cancel.

Run `node --test home/desktop/rices/dasi/quickshell/test-panels.mjs` to check
calendar math and shortcut lookup without a running compositor.

### Development

`Mod+grave` toggles a floating scratch terminal. Hiding it detaches its private
tmux client without stopping your shell. Fish notifies you about unfocused
commands after 15 seconds, without sending command arguments.

Use `@tmux` or `Mod+Ctrl+O` to search tmux sessions and Git checkouts under
`~/code`, plus `~/.dotfiles` and `~/obsidian`. TMS and Dasi share `project-index`;
run `project-index --refresh` to bypass the 30-second cache. Choose a repo and
press `Ctrl+O` → Manage Git worktrees to create or remove a checkout. Switch
between checkouts from the same project list. New trees live under `~/code/.worktrees`.
Enter focuses a matching Ghostty window when it can be
identified, or opens a client on Code. Use `Ctrl+O` → Open on this workspace to open a client here.
Use `@ssh` or `Mod+Ctrl+S` to search SSH hosts and Tailscale peers. Enter connects and `Ctrl+O` offers copy options.

Ctrl-click the notification indicator or search for “focus mode” to hide the bar for 25 minutes. Search again to end early.
`Mod+Ctrl+B` reveals the bar without stopping the timer. A manually hidden
bar stays hidden when the timer ends.

The default fallback palette ("Soft Graphite") is defined in `modules/desktop/stylix.nix`.

## Timers and sessions

In `Super+Space`, type `timer 15m tea` (seconds, minutes or hours, up to 24h)
or `remind 17:00 meeting` (next local occurrence). The bar shows the next
deadline without its label. `timer cancel` asks before removing the next item.
Timers survive shell reloads in `$XDG_RUNTIME_DIR/dasi-timers.json`, not reboots.
Completion uses normal Dasi notifications and respects Do Not Disturb.

`session save work` saves a named preset after confirmation. `session work`
opens missing apps, moves one window per supported app to its saved named
workspace and restores focus. It doesn't close other apps or restore documents,
terminal contents or exact window geometry. Names use letters, digits, `_` or `-`.
Niri login restores the last nonempty snapshot automatically; first login opens
Ghostty, Zen and Throne. Snapshots under `$XDG_STATE_HOME/dasi-sessions`
(default `~/.local/state/dasi-sessions`) contain only app IDs, slots and focus.
See `niri/session.py` for the supported apps and their launchers.

## Dasi Dashboard

`Super+D` toggles the dashboard (`dasi-launcher toggle dashboard`). It uses the
same daemon and themes as Search. Type to search, or press `Ctrl+/` for help.

- Navigate with the arrow keys. `Enter` opens details or activates
  a switch. `Ctrl+H` returns to the selected tile. `Esc` closes Dasi.
- `Space` toggles Wi-Fi, Bluetooth or mute when the corresponding control is
  selected. On a slider, use left/right for 5% steps, or hold `Shift` for 1%.
  You can also drag the slider or scroll over its row.
- The player appears only when active. Screen-sharing privacy hides playback
  details, the network name and device names. A dash on a switch means Dasi
  cannot reach the shell. Dashboard polling stops when the view is hidden.

## Launcher keyboard navigation

Open with `Super+Space` and type immediately. Search for `controls` or `connectors`
to browse system controls, or `dashboard` for quick settings and media. You can
also search directly for a control such as `themes`, `audio` or `notifications`.
The optional shortcuts are `@` for Controls, `#` for Dashboard and `?` for files.
Press `Super+N` for the inbox. Try `?flake` or `@wifi connect `.

| Keys | Action |
| --- | --- |
| `Esc` or `Ctrl+C` | Close immediately, including from menus and prompts |
| `Ctrl+H` | Back one level or cancel a prompt |
| `Ctrl+Shift+O` | Jump back through navigation history |
| `Ctrl+J` / `Ctrl+K` or `Ctrl+N` / `Ctrl+P` | Next / previous result |
| `Ctrl+D` / `Ctrl+U` | Half page down / up |
| `Enter` or `Ctrl+L` | Open selection |
| `Backspace` | Return to Search after typing `@` or `#` |
| `Ctrl+O` | Toggle Actions |
| `Alt+P` | Toggle preview |
| `Ctrl+Y` | Copy selection |
| `Ctrl+/` | Toggle shortcut help; type to filter, arrows or wheel to scroll |
| `Ctrl+Z` | Undo the last hide in this launcher session |
| `Alt+↑` / `Alt+↓` | Scroll a text or directory preview (or use the wheel over it) |
| `Ctrl+Space` / `Ctrl+Y` | Mark clipboard text entries, then copy them together in marking order |
| `Ctrl+R` | Recall a search |
| `Alt+H` | Restore hidden results in search or reveal a password in its prompt |
| `Ctrl+W` | Delete previous word |
| `Ctrl+A` / `Ctrl+E` | Start / end of input |

### Level controls and shortcuts

Type `brih` or `vol` to select the corresponding slider, then press `Alt+←/→`
to adjust it in 5-point steps (add Shift for 1 point). Type `brih 40`,
`brightness +10`, or `vlo -5%` and press Enter to apply the displayed target.
The launcher stays open after applying a level. Brightness stays within 1–100%, volume
within 0–100%. `@d 60` still selects a refresh rate; `@d 60%` sets brightness.

File search ranks the last eight directories opened this session first for an
empty query. Clipboard marks are cleared on leaving the view. Screen sharing
clears both lists. Ctrl+Y joins marked text with newlines; Enter copies only
the current entry. The Wayland layer publishes accessible controls through
AccessKit/AT-SPI without exposing Wi-Fi passwords.

In regular search, select **Search the web** below local matches. Enter opens
Google in the existing Zen window, starting Zen if needed. Ctrl+O picks an
engine for this search only.
The first entry in `programs.dasi-launcher.webEngines` is the default; an
empty list disables the row. `?` still searches files.

Optional Home Manager configuration (commands run as argv, not shell code):

```nix
programs.dasi-launcher = {
  commands."Open logs" = [ "ghostty" "-e" "journalctl" "--user" ];
  webSearches.docs = "https://docs.rs/releases/search?query={query}";
  webSearches.github = "https://github.com/";
};
```

Type `docs serde` or `github` and press Enter. Search terms are URL-encoded;
typing alone makes no web requests.

### Finding a setting

From two characters onward, connector name prefixes outrank apps and open
windows. Type `blue` for Bluetooth, `aud` for Audio or `disp` for Display.
Type the longer app name to narrow the results. Exact personal aliases win.

Search returns the control that owns a task. `copy ip` finds Wi-Fi, `restart`
finds Power and `refresh rate` finds Display. Open the control to choose the
action. `disconnect` can find both Wi-Fi and Bluetooth. A paired device name
finds Bluetooth, not a disconnect button. `Ctrl+H` returns to the search.

For precise shortcuts, `120` or `120hz` selects the matching refresh rate;
`vol 50` targets 50% volume. Press Enter to apply. `@d ` opens Display,
`@a ` opens Audio and `@w ` opens Wi-Fi. See the [search behavior and design
notes](../../flakes/dasi-launcher/SEARCH.md) for exceptions, ranking and regression checks.

## Personalizing Dasi

Select an app, a command, a project in `@tmux` or a host in `@ssh`. Open Actions
with `Ctrl+O`. Choose **Pin to Favorites**, then use
**Move Favorite Up** or **Move Favorite Down** to reorder. Home shows
Favorites, up to three frequent controls, recent open windows and suggestions.
Opening a control in Search or Controls counts toward the same ranking. Pins do not
repeat in Frequent controls. The Controls list keeps its fixed order. Empty groups disappear. A running app can appear as its most recently focused window.

- **Edit Search Alias** assigns a shortcut such as `ff`. Press Enter to save,
  or clear the field and press Enter to remove the local alias. An exact alias
  puts its result first. You still press Enter to open it.
- **Hide from Search** removes a result from Home and global search. Press
  `Alt+H` in global search to find and restore it. Dedicated lists such as
  Commands and SSH keep their entries.
- `Ctrl+R` in global search recalls a recent query without launching anything.
  **Reset Ranking** clears a result’s learned weight and history after confirmation.

Dasi keeps the last 128 eligible selections in
`$XDG_STATE_HOME/dasi-launcher/preferences.json` (normally under
`~/.local/state`). Weight halves every 14 days. Only short searches matching
a result name or alias appear in history. Shell input, passwords, clipboard
contents, file searches and SSH connections are excluded. Explicit SSH pins
and aliases store the host ID locally. Privacy mode pauses learning and
disables history and preference editing.

Use **Copy Result ID** in Actions to get the exact ID for Home Manager.
For example, the following pins Connectors and Files and assigns a shortcut.

```nix
programs.dasi-launcher = {
  favorites = [ "mode:@" "mode:~" ];
  aliases.ff = "mode:~";
};
```

Changing the configured list reapplies its order ahead of local pins.
Managed aliases take priority. Keep private host names and project IDs in
local preferences because the Nix configuration enters the store.

File search keeps the ID `mode:~` for existing favorites and aliases. Type `?` to search.

## Launcher development

From the repository root, `just launcher` builds the incremental Cargo `fast`
profile at low priority and restarts only Dasi. It defaults to four jobs.
Use `CARGO_BUILD_JOBS=2 just launcher` for a lighter build. The first run
can take longer while Cargo compiles dependencies. `just launcher` and
`just test-launcher` share the `flakes/dasi-launcher/target/fast` cache.
The launcher uses light optimization for quick edits, while dependencies
stay optimized. To measure a rebuild including restart, run `time just launcher`
after a source edit.

The development binary runs until the next service restart. Use
`just launcher-reset` to return to the installed package immediately.
Nix caches release dependencies separately with Crane. It keeps optimization
level 3 and tests, but uses 16 codegen units and skips link-time optimization
for faster switches. A standalone `cargo build --release` still uses ThinLTO.
See [the launcher guide](../../flakes/dasi-launcher/AGENTS.md)
for architecture and checks.

## Launcher appearance

Dasi uses the active palette and requests background blur inside the rounded
launcher panel. Niri disables Xray for `dasi-launcher` so the blur samples
the windows beneath it. Without compositor blur, the panel becomes nearly opaque.
Search keeps a fixed size as results change.
Results fade near the footer when there’s more to scroll. Previews split the panel without widening it.
Home and the connector list show section headings until you start typing.
Files mode always shows a preview when space permits. In global search, select a
file and press `Alt+P` to show or hide its preview. Themes, clipboard entries and
notifications start with previews on. Press `Ctrl+/` to find shortcuts.

Search for `controls` to browse controls and standalone commands. Enter opens a control;
type there to filter its actions. Turning off Wi-Fi and disconnecting a
Bluetooth device require a second Enter.
Dasi stays open for changes you make in place, including themes, audio outputs,
refresh rates, power profiles, toggles, media controls, copies and quick notes.
The footer shows progress and the result. In Audio, press Enter on Volume to
mute or unmute the speakers. Opening an app, window, notification or separate
panel dismisses Dasi.
`@` and `Super+A` open the same list. Exact aliases such as `@t` for Themes take priority
over partial matches. Enter and Space open the same section. `Ctrl+H` or
Backspace in an empty input returns to the parent with that row selected.

Set `DASI_REDUCED_MOTION=1` in the launcher service environment to keep
fades while disabling movement and the caret pulse. The default caret
stops pulsing after five idle seconds.

Run `dasi-launcher render-test /tmp/dasi-previews` to check layout and
motion, render sample screens and benchmark the renderer. The sample screens
use mock control data and can include real open-window titles.

### Actions for the selected result

Press `Ctrl+O` or click **Actions**. Type to filter, move with `Ctrl+J/K`
and press Enter to choose. `Ctrl+H` returns one level. `Ctrl+O` closes the
menu and preserves the query. Press `→` to accept a suggested completion.

Apps can supply actions such as New Window. Windows support fullscreen and
close. Closing a window and deleting a clipboard entry require confirmation.
Projects can open a terminal or file manager in their directory.

## Dasi keybinds

Edit `niri/keys.json` to remap the shortcuts shown in Dasi. Niri and the
shortcut sheet read the same key combinations; actions stay in `niri/bindings.nix`
and `screen-tools.nix`. `niri/slots.nix` defines the ordered workspace names and
app matches. The host assigns the numbered slots to physical displays.


| Keys            | Action                         |
| --------------- | ------------------------------ |
| `Mod+R` / `Mod+Space` | search apps, windows and actions |
| `Mod+A` | launcher controls and commands |
| `Mod+N` / `Mod+B` | launcher inbox / calendar     |
| `Mod+/`         | Dasi shortcuts                |
| `Mod+Shift+N`   | toggle Do Not Disturb          |
| `Mod+Escape`    | power menu                     |
| `Mod+Alt+L`     | lock                           |
| `Mod+O`         | overview                       |
| `Mod+Shift+S`   | screenshot (region)            |
| `Mod+Shift+A`   | screenshot region → annotate   |
| `Mod+Shift+R`   | start/stop recording monitor   |
| `Mod+Shift+P`   | pick color (hex → clipboard)   |
| `Mod+Shift+T`   | OCR region → clipboard         |
| `Mod+Ctrl+B`    | toggle the bar                 |
| `Mod+Ctrl+O`    | tmux and projects              |
| `Mod+Ctrl+V`    | clipboard history              |
| `Mod+Ctrl+.`    | emoji picker                   |
| `Mod+Ctrl+T`    | live theme switcher (`@theme`)      |
| `Mod+Shift+/`   | all keybinds                   |

On Dasi, hover the app name to reveal the window title and click it to open `dasi-launcher`. Click a workspace tab to switch to it, or scroll over the tabs to cycle through workspaces.
System tray icons live directly in the right rail and collapse to `TRAY` when crowded.
Network warnings open `@wifi` in the launcher or Throne.
Click the bracketed count, press `Super+N` or enter `@n ` to open the launcher
inbox. Up to three previews stack at the top right of the focused screen.
Messages from the same app and conversation (or matching title if no thread
hint is available) share a card showing the latest message and a count.
Each stack stays for 5 seconds (10 for urgent alerts). Hover to pause its timer,
expand long messages and browse the conversation. The newest message stays
pinned above scrollable, full-width older messages. The group grows up to 45%
of the screen height, with a fade when more messages remain below.
Click a message to open it, or use × or right-click to hide
the stack without marking it read. Apps can update progress in place with a
numeric `value` hint and a replacement ID. Previews respect reduced motion.
Do Not Disturb, focus mode, screen sharing, the lock
screen and open shell panels suppress previews, including urgent ones.
Leaving the inbox marks the loaded
notifications read. Screen sharing hides notification content, window titles,
lyrics and clipboard entries. Shared app windows remain visible.

Search by sender or message with `@notifications `. Try `@n unread` to filter.
Enter opens a notification, `Ctrl+O` lists actions, Delete dismisses and `Ctrl+Y`
copies the text. Copying keeps the launcher open and shows **Copy complete**
when the clipboard is updated. `@n clear` asks for confirmation. `@n dnd` toggles Do Not
Disturb, indicated by a slash in the bar count.

Try `@wifi c` to filter networks, `@bt pair` to discover devices,
`@power profile` to switch profiles or `@theme` to change themes.

Clipboard search shows local image thumbnails, hex swatches, link domains and code previews.

Click the battery to open `@power` in the launcher (right-click cycles power profiles, middle-click toggles Awake, scroll adjusts brightness). Hover the battery for status and watts. The top bar shows `AWAKE` while idle sleep is inhibited.
Click the clock to open the calendar under the clock (right-click toggles Do Not Disturb, middle-click toggles Paper/dark), then use `←` / `→` to change months and `Home` for today. `Esc` closes the calendar directly.
Empty workspaces show a continuous dithered wind field with pointer ripples and synced lyrics. Gusts change its speed and shape, and playback increases the flow. It pauses under tiled windows, panels, overview, lock and reduced motion. After editing `Wind.frag`, rebuild its `.qsb` with the command in the shader header.
In search, Enter focuses a matching window. Use `Ctrl+O` to launch another instance
when a desktop entry is available. Use `;` for clipboard, `:` for emoji,
`@tmux` for tmux sessions, `@rex` for Rex sessions, `@ssh` for hosts, `=` for math, `+` for notes and `>` for shell commands.

## Notification previews

Quickshell owns both the inbox and the previews. `services/Notifs.qml` tracks
notifications; `modules/osd/NotificationPopup.qml` groups them and manages expiry;
`NotificationCard.qml` draws each card. Niri applies blur to the card regions and
excludes the `qs-notification` layer from screencasts. No separate daemon is needed.

Cards lean toward the pointer and settle back on leave. Plain alerts have no
hover toolbar. Only app-provided actions and inline replies add a button row.
Drag right or right-click to hide without marking read. **Reply** appears for apps providing native inline replies; Enter
sends and Escape cancels. App images and local player art can expand on hover.
Dasi does not download remote artwork. Sounds are off by default.

The local inbox saves up to 100 text entries for seven days under Quickshell's
private `notifications` state directory. Storage is plaintext, not encrypted.
Transient alerts and those marked `x-dasi-private` are skipped. Restored entries
have no live actions, images or reply drafts. Use `@n clear` to erase history.
Use `quickshell ipc call notifications configure APP_KEY SETTING VALUE` with the
lowercase desktop entry or app name. `sound` accepts 0 (off), 1 (message), 2 (bell)
or 3 (complete); `save` and `preview` accept 0 or 1.
`quickshell ipc call notifications muted` lists muted app keys. To restore one,
run `quickshell ipc call notifications configure APP_KEY preview 1` or use
`quickshell ipc call notifications unmuteAll` to restore them all.

To test the stack, close any open panels, turn off Do Not Disturb, then run:

```sh
notify-send -a Dasi Alice 'First message'
notify-send -a Dasi Alice 'Second message'
notify-send -a Dasi Alice 'Third message'
notify-send -a Dasi Bob 'Separate conversation'
```

IPC from scripts: `quickshell ipc call panels toggle <calendar|power|keys|launcher|notices|wifi|bluetooth|audio|refresh|power_mode>`,
`quickshell ipc call panels launcher "<prefix>"` (spawns `dasi-launcher` in a mode, e.g. `;` clipboard),
`quickshell ipc call notifications toggleDnd`, `quickshell ipc call toggles nightLight`,
`quickshell ipc call recorder <started|stopped>` (sent by `screen-record`; drives the bar timer).
