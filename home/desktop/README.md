# A place for Desktop Environment config

- `launcher/` — standalone Rust Wayland launcher daemon and fast Quickshell socket IPC bridge.
- `niri/` — compositor layout, window rules, keybinds, idle/lock.
- `rices/folio/` contains the Quickshell desktop and its palette catalog.
  Home Manager generates `common/Generated.qml`.
- `themes/` generates live colors for Quickshell, Niri, Ghostty, tmux, Fish,
  Starship, Neovim, GTK, btop and Zathura.

## Folio

Middle-click the clock to toggle between Paper and the last dark palette.
Use `Mod+Ctrl+T` to choose a palette. All palettes use a 1 px window border,
12 px corners and a soft shadow.

Use `@tms` or `Mod+Ctrl+O` to search tmux sessions, `~/.dotfiles` and folders
in `~/projects`. Enter focuses a matching Ghostty window when it can be
identified, or opens a client on Code. Shift+Enter opens a client here.
Use `@ssh` or `Mod+Ctrl+S` to search SSH hosts and Tailscale peers. Enter connects and Shift+Enter copies the host.
Use `Mod+Space` then Tab to switch workspaces or send a window to another
workspace while keeping your place.

Ctrl-click the bracketed count or search for “focus mode” to hide the bar and quiet
ordinary notifications for 25 minutes. Search again to end early.
`Mod+Ctrl+B` reveals the bar without stopping the timer. A manually hidden
bar stays hidden when the timer ends.

The default fallback palette ("Soft Graphite") is defined in `modules/desktop/stylix.nix`.

## Launcher keyboard navigation

Open Folio with `Mod+Space` and start typing. Use `Ctrl+N` and `Ctrl+P` to move
without leaving search. Press `Ctrl+C`, `Esc`, or `Ctrl+[` to enter Normal mode
(works in both US and Russian keyboard layouts). Press `Esc`, `h`, or `q` from
Normal mode to step back or close Folio.

| Normal mode | Action |
| --- | --- |
| `j` / `k` | Select next / previous |
| `gg` / `G` | Jump to first / last |
| `H` / `M` / `L` | Top / middle / bottom of visible page |
| `Ctrl+D` / `Ctrl+U` | Move down / up half a page |
| `l` or Enter | Open the selection |
| `h` or Esc | Go back or cancel confirmation |
| `Ctrl+O` | Jump back through navigation history |
| `f` / `~` | Find files in `~` and `~/.dotfiles` with live split preview |
| `:` | Open Commands mode |
| Space | Toggle contextual actions popup (`Ctrl+K` in Insert) |
| `y` | Yank selected value (`Ctrl+Y` or `Ctrl+Shift+C` in Insert) |
| `p` | Toggle Telescope split preview pane (`Alt+P` in Insert) |
| `?` | Toggle contextual keymap overlay (`Ctrl+/` in Insert) |
| `i` / `a` / `I` / `/` | Resume typing (`c` / `x` clears and searches) |
| `q` | Close Folio |

Try `@`, `Ctrl+C`, then `j` and `l` to explore Controls (`@controls / wi-fi / connect`).
Press `h` to return to the same row or `Ctrl+O` to walk back through jump history.
In Insert mode, `Ctrl+W` deletes the previous word and `Ctrl+A` / `Ctrl+E` jump to
line start/end. The same motions work in Actions. Wi-Fi passwords always accept literal text.

## Launcher development

From the repository root, `just launcher` builds the incremental Cargo `fast`
profile at low priority and restarts only Folio. It defaults to four jobs.
Use `CARGO_BUILD_JOBS=2 just launcher` for a lighter build. The first run
still compiles dependencies. Further runs reuse `launcher/target/fast`.

The development binary runs until the next service restart. Use
`just launcher-reset` to return to the installed package immediately.
The Nix release build caches dependencies separately with Crane and keeps
the release optimizations. See [the launcher guide](launcher/AGENTS.md)
for architecture and checks.

## Launcher appearance

Folio uses the active palette and requests background blur inside the rounded
launcher panel. Niri disables Xray for `folio-launcher` so the blur samples
the windows beneath it. Without compositor blur, the panel becomes nearly opaque.
Search keeps the same height as results change. The Wi-Fi password prompt
uses a compact panel.

Type `@` for Controls. Exact aliases such as `@t` for Themes take priority
over partial matches. Enter and Space open the same section. Escape or
Backspace in an empty input returns to the parent with that row selected.

Set `FOLIO_REDUCED_MOTION=1` in the launcher service environment to keep
fades while disabling movement and the caret pulse. The default caret
stops pulsing after five idle seconds.

Run `folio-launcher render-test /tmp/folio-previews` to check layout and
motion, render sample screens and benchmark the renderer. The sample screens
use mock control data and can include real open-window titles.

### Actions for the selected result

Press `Ctrl+K` or click **Actions** to open the selected result’s menu. In Normal mode, press `/` first. Type to
filter the menu, use ↑/↓ or `Ctrl+P`/`Ctrl+N` to navigate, and press Enter to
choose. Escape goes back one level. `Ctrl+K` closes the entire menu. Your
original search stays in place. Outside the menu, Tab still switches to
system commands or completes a Controls path.

Apps can supply actions such as New Window through their desktop entries.
Windows can move to another workspace, toggle fullscreen or close. Closing a
window and deleting a clipboard entry both require confirmation. On a
project, the menu can open a terminal or file manager in its directory.
In Controls, try `@p` followed by `Ctrl+K` to jump to power profiles.

## Folio keybinds

| Keys            | Action                         |
| --------------- | ------------------------------ |
| `Mod+R` / `Mod+Space` | search apps, windows and actions |
| `Mod+A`         | dashboard                      |
| `Mod+N` / `B`   | focus notices / calendar       |
| `Mod+/`         | Folio shortcuts                |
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

On Folio, hover the app name to reveal the window title. Click a workspace tab to switch to it, or scroll over the tabs to cycle through workspaces.
Network warnings open Wi-Fi or Throne.
Click the bracketed count or press `Mod+N` to open notification history.
On Folio, opening it resets the count from, for example, `[03]` to `[–]`.
A slash indicates Do Not Disturb, as in `[/03]` or `[/]` when there’s nothing unread.
Later hides a popup and keeps it in the inbox. Expand an app’s group to see older messages.
On Folio, Ctrl-click the bracketed count or search for “focus timer” to start 25 minutes of quiet.
Click the countdown to end early. Manual Do Not Disturb stays as you set it.
Do Not Disturb, fullscreen, and Zen mode (hidden bar) send ordinary notifications
straight to the inbox. Critical alerts can still appear.
When PipeWire reports a screen share, Folio hides window titles, lyrics, clipboard entries
and notification content, including critical popups. Shared app windows remain visible.

Press `Mod+R` and type `@` for system controls. Try `@wifi c` to filter nearby networks,
`@bt pair` to discover devices, `@power profile` to switch profiles or `@theme` to change themes.
Use `Tab` to complete, `Enter` to select, `Esc` to go back and `Ctrl+U` to return to app search.

Use `@n` or `@notifications` to search by sender or message. `@n unread` filters unread messages.
Enter opens the selection, Tab lists actions, Delete dismisses it and Ctrl+C copies the text.
`@n dnd` toggles Do Not Disturb. `@n clear` asks for confirmation before clearing the inbox.

Clipboard search shows local image thumbnails, hex swatches, link domains and code previews.

Click the clock or battery for Curtain. Hover the battery for status and watts.
Wi-Fi, Bluetooth, Hz and Audio open dropdowns. Click outside or press `Esc`
to dismiss them. Toggle Awake beside VPN. The top bar shows AWAKE while it is on.
In the dashboard, press `A` for audio outputs, `R` for refresh rate, `W` for Wi-Fi
or `B` for Bluetooth. Press `N` to toggle night light. Press `P` to focus the
current power profile and use left or right to change it.
The directional shortcuts are `↑` brightness, `↓` power,
`←` Wi-Fi and `→` Bluetooth. `Tab` moves between controls, `Space` activates
one, and arrow keys adjust a focused slider. Click the speaker to mute. Open Audio
to select an output, mute the microphone or launch the mixer. Type `@` in search to switch themes.
`Ctrl+Tab` opens the inbox from Curtain. `Esc` closes the inbox. Shift-click the clock or click the date to open the
calendar under the clock, then use `←` / `→` to change months and `Home` for today.
`Esc` closes the calendar directly.
In search, `Tab` toggles actions. `Enter` focuses a matching window; `Shift+Enter`
launches its app instead when a desktop entry is available. Prefixes: `;` clipboard,
`:` emoji, `#` projects, `$` hosts, `@` themes, `=` calculator, `+` note, `>` command.

IPC from scripts: `quickshell ipc call panels toggle <launcher|control|dashboard|calendar|notices|power|wifi|bluetooth>`,
`quickshell ipc call panels launcher "<prefix>"` (launcher opened in a mode, e.g. `;` clipboard),
`quickshell ipc call notifications toggleDnd`, `quickshell ipc call toggles nightLight`,
`quickshell ipc call recorder <started|stopped>` (sent by `screen-record`; drives the bar timer).
