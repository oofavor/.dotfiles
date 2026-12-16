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

Ctrl-click the bracketed count or search for “focus mode” to hide the bar for 25 minutes. Search again to end early.
`Mod+Ctrl+B` reveals the bar without stopping the timer. A manually hidden
bar stays hidden when the timer ends.

The default fallback palette ("Soft Graphite") is defined in `modules/desktop/stylix.nix`.

## Folio Dashboard

`Super+D` toggles the dashboard (`folio-launcher toggle dashboard`). It uses the
same daemon and themes as Search. Type to search, or press `Ctrl+/` for help.

- Navigate with arrows or `Tab` / `Shift+Tab`. `Enter` opens details or activates
  a switch. `Ctrl+H` returns to the selected tile. `Esc` closes Folio.
- `Space` toggles Wi-Fi, Bluetooth or mute when the corresponding control is
  selected. On a slider, use left/right for 5% steps, or hold `Shift` for 1%.
  You can also drag the slider or scroll over its row.
- The player appears only when active. Screen-sharing privacy hides playback
  details, the network name and device names. A dash on a switch means Folio
  cannot reach the shell. Dashboard polling stops when the view is hidden.

## Launcher keyboard navigation

Open with `Super+Space` and type immediately. Use `Super+P` or `@` for connectors,
`Super+N` for the inbox and `?` for files. Try `?flake` or `@wifi connect `.

| Keys | Action |
| --- | --- |
| `Esc` or `Ctrl+C` | Close immediately, including from menus and prompts |
| `Ctrl+H` | Back one level or cancel a prompt |
| `Ctrl+O` | Jump back through navigation history |
| `Ctrl+J` / `Ctrl+K` or `Ctrl+N` / `Ctrl+P` | Next / previous result |
| `Ctrl+D` / `Ctrl+U` | Half page down / up |
| `Enter` or `Ctrl+L` | Open selection |
| `Alt+Enter` | Toggle Actions |
| `Alt+P` | Toggle preview |
| `Ctrl+Y` | Copy selection |
| `Ctrl+/` | Toggle shortcut help |
| `Ctrl+R` | Recall a search |
| `Alt+H` | Restore hidden results in search or reveal a password in its prompt |
| `Ctrl+W` | Delete previous word |
| `Ctrl+A` / `Ctrl+E` | Start / end of input |

### Finding a setting

From two characters onward, connector name prefixes outrank apps and open
windows. Type `blue` for Bluetooth, `aud` for Audio or `disp` for Display.
Type the longer app name to narrow the results. Exact personal aliases win.

Type `120`, `120hz` or `refresh rate` in global search to see supported rates
for the built-in screen. Enter applies the selected rate. Auto chooses the
lowest rate on battery and the highest on AC. The footer suggests a connector
for related actions. Try `@d ` or `@display ` for refresh rates and night light,
and `@a ` or `@audio ` for audio output, volume mute and microphone mute.

Search for a paired Bluetooth device by name to connect or disconnect it.
Disconnect asks for confirmation. Device actions stay out of history and
are hidden from global search during screen sharing.

## Personalizing Folio

Select an app, a command, a project in `@tms` or a host in `@ssh`. Open Actions
with `Alt+Enter`. Choose **Pin to Favorites**, then use
**Move Favorite Up** or **Move Favorite Down** to reorder. Home shows
Favorites, suggestions based on usage and recent open windows. Empty groups
disappear. A running app can appear as its most recently focused window.

- **Edit Search Alias** assigns a shortcut such as `ff`. Press Enter to save,
  or clear the field and press Enter to remove the local alias. An exact alias
  puts its result first. You still press Enter to open it.
- **Hide from Search** removes a result from Home and global search. Press
  `Alt+H` in global search to find and restore it. Dedicated lists such as
  Commands and SSH keep their entries.
- `Ctrl+R` in global search recalls a recent query without launching anything.
  **Reset Ranking** clears a result’s learned weight and history after confirmation.

Folio keeps the last 128 eligible selections in
`$XDG_STATE_HOME/folio-launcher/preferences.json` (normally under
`~/.local/state`). Weight halves every 14 days. Only short searches matching
a result name or alias appear in history. Shell input, passwords, clipboard
contents, file searches and SSH connections are excluded. Explicit SSH pins
and aliases store the host ID locally. Privacy mode pauses learning and
disables history and preference editing.

Use **Copy Result ID** in Actions to get the exact ID for Home Manager.
For example, the following pins Connectors and Files and assigns a shortcut.

```nix
ofavor.desktop.launcher = {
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

Type `@` for connectors. Exact aliases such as `@t` for Themes take priority
over partial matches. Enter and Space open the same section. `Ctrl+H` or
Backspace in an empty input returns to the parent with that row selected.

Set `FOLIO_REDUCED_MOTION=1` in the launcher service environment to keep
fades while disabling movement and the caret pulse. The default caret
stops pulsing after five idle seconds.

Run `folio-launcher render-test /tmp/folio-previews` to check layout and
motion, render sample screens and benchmark the renderer. The sample screens
use mock control data and can include real open-window titles.

### Actions for the selected result

Press `Alt+Enter` or click **Actions**. Type to filter, move with `Ctrl+J/K`
and press Enter to choose. `Ctrl+H` returns one level. `Alt+Enter` closes the
menu and preserves the query. Tab switches between search and commands or
completes a connector path.

Apps can supply actions such as New Window. Windows support fullscreen and
close. Closing a window and deleting a clipboard entry require confirmation.
Projects can open a terminal or file manager in their directory.

## Folio keybinds

| Keys            | Action                         |
| --------------- | ------------------------------ |
| `Mod+R` / `Mod+Space` | search apps, windows and actions |
| `Mod+A`         | dashboard                      |
| `Mod+P`         | launcher connectors            |
| `Mod+N` / `Mod+B` | launcher inbox / calendar     |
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
Click the bracketed count, press `Super+N` or enter `@n ` to open the launcher
inbox. Folio keeps notification history and the unread count. There are no
popups, including for critical alerts. Leaving the inbox marks the loaded
notifications read. Screen sharing hides notification content, window titles,
lyrics and clipboard entries. Shared app windows remain visible.

Search by sender or message with `@notifications `. Try `@n unread` to filter.
Enter opens a notification, Tab lists actions, Delete dismisses and `Ctrl+Y`
copies the text. `@n clear` asks for confirmation. `@n dnd` toggles Do Not
Disturb, indicated by a slash in the bar count.

Try `@wifi c` to filter networks, `@bt pair` to discover devices,
`@power profile` to switch profiles or `@theme` to change themes.

Clipboard search shows local image thumbnails, hex swatches, link domains and code previews.

Click the clock or battery for Curtain. Hover the battery for status and watts.
Wi-Fi, Bluetooth, Hz and Audio open their launcher connectors. The Wi-Fi and
Bluetooth connectors include shortcuts to the advanced settings apps.
Press `Esc` to close the launcher. Toggle Awake beside VPN. The top bar shows AWAKE while it is on.
In the dashboard, press `A` for audio outputs, `R` for refresh rate, `W` for Wi-Fi
or `B` for Bluetooth. Press `N` to toggle night light. Press `P` to focus the
current power profile and use left or right to change it.
The directional shortcuts are `↑` brightness, `↓` power,
`←` Wi-Fi and `→` Bluetooth. `Tab` moves between controls, `Space` activates
one, and arrow keys adjust a focused slider. Click the speaker to mute. Open Audio
to select an output, mute the microphone or launch the mixer. Type `@theme` in search to switch themes.
`Ctrl+Tab` opens the inbox from Curtain. `Esc` closes the inbox. Shift-click the clock or click the date to open the
calendar under the clock, then use `←` / `→` to change months and `Home` for today.
`Esc` closes the calendar directly.
In search, Enter focuses a matching window. Shift+Enter launches its app
when a desktop entry is available. Use `;` for clipboard, `:` for emoji,
`@tms` for projects, `@ssh` for hosts, `=` for math, `+` for notes and `>` for shell commands.

IPC from scripts: `quickshell ipc call panels toggle <launcher|control|dashboard|calendar|notices|power|wifi|bluetooth|audio|refresh>`,
`quickshell ipc call panels launcher "<prefix>"` (launcher opened in a mode, e.g. `;` clipboard),
`quickshell ipc call notifications toggleDnd`, `quickshell ipc call toggles nightLight`,
`quickshell ipc call recorder <started|stopped>` (sent by `screen-record`; drives the bar timer).
