# Folio search: destinations before operations

**Search answers “where?” A control answers “what can I do here?”** Typing
`disconnect` should help find the right control, not put a device disconnect
under Enter. A connector is the destination labeled **Control** in Search.

| Intent | Search or filtered Commands | Inside the control |
| --- | --- | --- |
| `wifi`, `wi-fi`, `wifi off` | Wi-Fi, once | Browse networks, toggle the radio, disconnect, copy IP, edit connections |
| `copy ip` | Wi-Fi | Copy IP address picks the first eligible local IPv4, not the SSID or public IP. It also works without a Wi-Fi association. |
| `disconnect` | Wi-Fi and Bluetooth are both valid | Choose the connection/device. An operation is only available when applicable. |
| Paired device name | Bluetooth, not a device operation | Choose Connect or Disconnect, then the device |
| `mute microphone` | Audio | Microphone mute is distinct from speaker mute. Enter on Volume toggles speaker mute. |
| `restart`, `shutdown` | Power | Select the session command and confirm |
| `refresh rate`, `night light` | Display | Choose a supported rate or toggle the light |
| `themes` or an available palette name | Themes | Apply the palette |
| `focus mode`, `dnd` | Standalone commands | The notification inbox contains messages, not these switches. |

When Home Manager enables `programs.rbw`, type `vault`, `bitwarden` or `rbw`
for **Lock**, **Unlock** and **Sync**. Use `unlock vault` to select Unlock
immediately. A bare `lock` still targets the screen. These actions manage the
local `rbw` session only. Authentication uses pinentry; Folio never lists
vault entries or copies passwords. Check the notification inbox for the result.

Search also includes apps, windows and projects. Commands limits discovery to controls
and commands. `@` and Super+P are shortcuts to Commands. A path such as
`@wifi off` is **already inside Wi-Fi**; it is not the same as searching for
`wifi off`. Enter opens a destination. Space completes a connector name or
shortcut, not an arbitrary matching task. Back returns to the originating query
when opened from its result. Ctrl+Shift+O walks the recorded navigation history.

## Why the same functions kept appearing

| Problem found | Rule now used |
| --- | --- |
| The flat action list was both a search index and the result list. Filtering just `wifi` broke down on partial searches. | Match child terms, keep the best score per owner and emit each destination once. Never deduplicate by rendered text. |
| Live detail text was searchable. A network named `nowifi` made Copy IP match `wifi`. | Use names, verbs, titles and declared keywords. Status is display-only. Paired device names are intentional routing keywords outside privacy mode. |
| Commands used `wifi`, Search used `cmd:Wi-Fi`. Only one was eligible for learning. | Use the historical result ID in both places. Keep the path token separate from the ID and the label. |
| Home could learn operations, and a user looking for a control could see the operation instead. | Learn control visits, not implicit recommendations to toggle devices. Keep an explicit pin or exact alias for an eligible operation. |
| A long list of devices, outputs or rates crowded out other results. | Aggregate before truncating Search. The number of destination rows is bounded by the registry, not the number of devices. |
| Duplicate Wi-Fi, Bluetooth and power definitions diverged on confirmation. | Use shared builders. Confirm Wi-Fi off, Bluetooth disconnect and destructive session commands. Opening a control never runs the operation. |
| The Wi-Fi row looked like a command. Back lost the query or selected a different row after reordering. | Show Control / Open Wi-Fi, restore the input and cursor, and resolve the destination by ID. |
| Popularity could change results while sharing. | Pause learning and suppress personalized ranking and frequent controls. Explicit favorites remain, with sensitive status omitted. |

## Ranking and exceptions

- **Home:** favorites in saved order, up to three unpinned frequent controls,
  open windows, then suggestions. Groups with no results disappear. Only actual
  selections contribute, not keystrokes or hover. There is no minimum-use
  threshold. Repeated and recent visits count more. The existing bounded log
  stores up to 128 selections with a 14-day weight half-life; no second usage
  database. Reset Ranking clears the saved weight for that ID.
- **Search:** hidden IDs stay hidden. Exact personal aliases win. Connector
  names and prefixes have priority over fuzzy matches. A learned boost affects
  rank, not permission to surface a nested action. Explicit favorites may opt a
  stable action into Home. Filtering and availability still apply.
- **Commands:** the unfiltered registry order is stable. It includes controls hidden
  from global search, so they remain reachable. Short path aliases such as `@t`
  select the same destination as `@theme`. Global personal aliases do not
  override these paths.
- **Fast paths:** explicit level keywords such as `vol` and `brih`, parsed level
  targets such as `vol 50`, and matching numeric refresh rates (`120`, `120 Hz`)
  can return a direct control. A fuzzy match alone cannot authorize this. The
  actual rate remains in mHz. `@d 60%` means brightness, `@d 60` a rate.
- **Boundary:** hiding a result affects discovery, not access control. Privacy
  mode is not a blanket screen redaction. Avoid sharing the device picker or
  network list if those names are sensitive.

## Extending and testing

1. Register one `Connector` in `src/state/mod.rs`: unique route, alias, title,
   persistent ID, group and keywords. Keep groups contiguous. Never derive new
   persistent IDs from translated labels, device addresses or status text.
2. Add the status and drilldown in `state/controls.rs`. Use the same row for
   Search and Commands. Keep probes off the rendering and typing paths.
3. Give each indexed child a `LauncherItem::connector()` owner in `state/items.rs`
   or explicit ownership in `state/commands.rs` (session commands). `None` means
   standalone. **Review this default** for every new action. Avoid indexing
   secrets and status strings. Add only unambiguous fast paths to `direct_shortcut`.
4. Check `root_commands` for discovery, `state/search.rs` for Home and ranking,
   `preferences.rs` for eligibility, and `state/nav.rs` for return behavior.
   Do not add a one-off query exclusion to the renderer or a second ranker.
5. Add a mock case to `src/render_test.rs`: partial and exact names, a child
   term, an ambiguous term, missing devices, an alias, a pin, privacy, and Back.
   Check one row per owner, primary action, and first-press confirmation without
   executing the operation. Run the lightweight checks in `AGENTS.md`; when a
   build is authorized, run the Rust tests and `render-test` there as well.

Known limits: matches route to the parent rather than preselecting a device;
this is intentional. The catalog still builds child rows synchronously from
cached data. Benchmark with many devices before adding more providers. A wired
IPv4 action currently lives under Wi-Fi; a separate Network control would be a
better owner if wired, VPN and interface selection grow into a larger workflow.

## Everyday phrasing

Search and filtered Commands share intent phrases. For example, `local ip`
opens Wi-Fi, `pair new device` opens Bluetooth, `sign out` opens Power,
`night shift` opens Display and `dark mode` opens Themes. These phrases do
not create new path aliases or bypass confirmation. `quiet mode` and
`focus timer` find the existing standalone notification switches.
