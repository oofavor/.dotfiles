# Raycast Launcher — a field guide to the interface and product

**22 December 2026 · Desktop v2 · macOS visuals, Windows differences, iOS companion**

> **Platform scope:** Raycast does not offer a Linux client. Its [official FAQ](https://www.raycast.com/faq) says there are no current plans for one. Dasi is a separate Rust/Wayland launcher. This document studies Raycast as a design reference, not as a Linux dependency.

## What applies to Dasi

The most useful pattern is to make the destination easy to find and the action easy to verify. Dasi already makes this distinction in [its search rules](SEARCH.md). For example, typing `wifi off` in global search should find **Wi-Fi** once. Enter opens the control; it should not silently switch off the radio. An explicit path such as `@wifi off` is already inside that control.

The following comparisons are based on [Dasi's project guide](AGENTS.md) and [architecture notes](ARCHITECTURE-MIGRATION.md), not a live test. The last column suggests checks, not new requirements or claims of missing functionality.

| Raycast pattern | Dasi counterpart | What to check |
|---|---|---|
| Search first, then choose a verb | Search, Commands and `Ctrl+O` Actions | Search for `disconnect`. Wi-Fi and Bluetooth can both match; neither should disconnect on first selection. |
| Inline shortcut hints | Footer and `Ctrl+/` help | Show Dasi's actual bindings. `Ctrl+K` moves up in Dasi, so copying Raycast's Windows Actions shortcut would conflict. |
| Reversible navigation | `Ctrl+H` goes back; Esc and `Ctrl+C` close immediately | Filter Actions, cancel a confirmation and return to the original selection without executing it. Do not copy Raycast's Esc behavior wholesale. |
| Predictable aliases and learned ranking | Stable IDs, aliases, favorites and ranking in [preferences](src/preferences.rs) | Compare `blue` before and after assigning an alias. Preserve explicit intent across app launch and focus changes. |
| Scoped results and preview | `?flake` file search and `Alt+P` preview | Verify the selected file, preview and primary action stay in sync when background results arrive. |
| Responsive, legible surfaces | Shared 760 × 492 sheet when space permits, compositor blur and reduced motion | Check type-to-search on first open, text at fractional scale and contrast over real light and dark windows. A PNG alone cannot verify compositor blur. |
| History and contextual data | Privacy filtering before presentation | Switch privacy mode on while browsing history. Check clipboard, notifications and previews for stale content. Never use private data in fixtures. |

**Implementation boundary:** borrow the interaction behavior, not Raycast's WebView stack. In Dasi, keep state transitions outside painting, use the same targets for pointer input and accessibility, and keep blocking provider work off the input path. A useful regression test is to replay the same input with zero, one and repeated paints and compare selection and effects.

## Guide to the research

- [01 · Follow one query through the interface](#01-follow-one-query-through-the-interface)
- [02 · Visual anatomy and layout](#02-visual-anatomy-and-layout)
- [03 · Search, ranking and state transitions](#03-search-ranking-and-state-transitions)
- [04 · Keyboard, mouse and feedback](#04-keyboard-mouse-and-feedback)
- [05 · Built-in feature atlas](#05-built-in-feature-atlas)
- [06 · AI: different entry points for different jobs](#06-ai-different-entry-points-for-different-jobs)
- [07 · Extensions, automation and architecture](#07-extensions-automation-and-architecture)
- [08 · Platforms, accounts and privacy](#08-platforms-accounts-and-privacy)
- [09 · Design conclusions and what to test](#09-design-conclusions-and-what-to-test)
- [10 · Source directory](#10-source-directory)

Raycast lets you find something, decide what to do with it, and get back to the app you were using. The important design decision is **separating the thing from the action**. Search for a PDF once. Open it with Return, reveal it through Actions, copy its path, or choose another app. You don't have to learn four search commands. Once you know the key for Actions, it also works on an emoji, a calendar event, a GitHub result, or a widget.

This report separates **documented behavior**, **observations from Raycast's screenshots**, and **design interpretation**. The baseline is the [macOS 2.18 release, December 18](https://www.raycast.com/changelog), [Windows product page](https://www.raycast.com/windows), [v2 manual](https://manual.raycast.com/new-in-v2), [developer API](https://developers.raycast.com/api-reference/user-interface), and [engineering account](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast). This is desk research, not a hands-on benchmark or an accessibility certification. Examples describe supported paths, not recordings of live sessions. The appendix indexes the manual, including topics outside the launcher. Store examples are representative, not an inventory of thousands of independently changing extensions.

## 01 Follow one query through the interface

![Compact launcher with Ask AI hint](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/newinv2-design-compact.png)

**At rest.** In Compact mode, an empty launcher can be almost entirely an input. A small brand mark, insertion caret and “Search for apps and commands…” establish the purpose. “Ask AI” and a Tab keycap advertise a second interpretation of the same text without adding a mode switch in front of it. Optional widgets and favorite icons change this otherwise spare state.

![Invoice results and web search alternatives](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/mac-newinv2-fsroot.png)

**Type `invoice`.** The input stays where it was. Two PDFs appear under Files, with their parent directory in quieter text. The first is selected. Below, “Use ‘invoice’ with…” offers Google, DuckDuckGo and Bing. These are destinations for the existing query, not more files. Notice how the footer says **Open** rather than a generic **OK**. Raycast's own example shows alternate destinations even alongside local hits; the Settings guide specifically describes fallbacks for no matches. Don't assume every query always shows both.

**Act now or refine.** Return opens the selected document. Open Actions and search for “path” to copy the path instead. If the names aren't enough, invoke Search Files for a richer browser. This is a distinct command, not a claim that every root result expands automatically.

![File search with image preview and metadata](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/mac-newinv2-fsimage.png)

**Compare before opening.** In the dedicated file view, the mark becomes a back chevron, the placeholder narrows to files, and a type filter sits opposite it. This example filters images. The left column supports rapid scanning; the right confirms the photograph, location, type and size. The footer still says Open. The view changes how you identify the file, not how you act on it.

**Why it works:** a known item costs almost no navigation. Uncertainty costs one additional layer at a time: more results, more evidence, or more verbs. The launcher doesn't force all three on the first screen. [Search Bar](https://manual.raycast.com/search-bar) · [File Search](https://manual.raycast.com/file-search) · [Action Panel](https://manual.raycast.com/action-panel)

## 02 Visual anatomy and layout

![Expanded favorites, detail of command and shortcut labels](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/mac-newinv2-hero.jpg)

### Read the list as a sentence

| Region | What is visible | What it tells you |
|---|---|---|
| Header | One left-aligned text field, larger than row labels; leading identity or back control; right-side hint or filter | Where the typing goes and what it searches |
| Section label | Small muted text, sometimes a count | Why otherwise different objects appear together |
| Icon | Familiar app art, file glyph or colorful command icon in a stable slot | Recognize items before reading |
| Primary title | Highest-contrast text in the row | The object or command you are choosing |
| Subtitle | Quieter inline source, parent folder or extension name | Resolve collisions without another line |
| Accessories | Alias pill, shortcut keycaps, right-aligned type or metadata | How to reach this faster, or what type it is |
| Selection | One broad rounded tonal highlight behind the entire row | Which object Return and Actions currently refer to |
| Footer | Context or utility control at left; action verb, Return glyph, Actions and chord at right | What will happen if you commit now |

Look at **Search Files · File Search · fs · shortcut** in the image. Four levels simultaneously name the operation, attribute it to a feature, teach its abbreviation and expose a direct key. Only the first needs to dominate. Compare the quieter rows below: a row should not need a permanent toolbar to explain itself.

### Shape, material and density

- **Window:** a floating horizontal rectangle with rounded corners, a fine perimeter highlight and a soft surrounding shadow. No permanent sidebar, title bar or traffic lights in the transient launcher. Settings deliberately has all three conventional window controls on Mac.
- **Depth:** dark translucent material over a blurred desktop; desktop brightness still influences the surface. The selected row is lighter, not an opaque brand-colored bar. The action popover adds a separate contour and shadow over a still-readable parent. On macOS Tahoe the team identifies the material as Liquid Glass; Windows uses acrylic effects. These are platform treatments, not one universal opacity.
- **Color:** near-neutral surfaces give saturation to icons, emoji and previews. White or near-white labels, quieter gray metadata, darker keycap fills and restrained borders form the hierarchy. Destructive extension actions can use red. Color is much more prominent in image content and Settings toggles than in everyday navigation.
- **Typography:** a compact sans serif with sentence-like input prompts, short title-style commands and smaller support text. Keycaps isolate symbols rather than spelling out modifiers in the row. The screenshots do not prove a specific font file, weight, tracking, blur kernel or theme token. Website fonts are not evidence of desktop fonts.
- **Spacing:** align icon slots, text starts and right-side accessory groups. Keep gaps within a row smaller than the space separating groups. Section captions provide structure without a divider between every row. The footer remains legible over the fading bottom edge of long content.
- **Scale:** the official file examples have a 2,000 × 1,250 image canvas. The launcher occupies roughly 1,500 × 950 image pixels, about **1.58:1**. The header is about one eighth of its height and a single result about one twelfth. The file split is approximately 38:62. The compact example is roughly 12:1. These are visual estimates in exported images, not OS points or product constraints. The hero and recorder are close-ups; their image edges aren't the launcher bounds.

### The grid is a different search strategy

![Emoji grid and Paste to Finder action](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/newinv2-design-emoji.png)

A grid makes sense when the image is the identifier. Pinned, Frequently Used and category sections shorten the path without asking the user to remember a name. The selected tile has a visible outline; the bottom label identifies **Black Heart**, and **Paste to Finder** names the destination in this example. Dense visual recognition above; precise textual confirmation below. Emoji offers 6–10 columns, while Screenshots offers 3–6 because a screenshot requires more detail. [Emoji](https://manual.raycast.com/emoji-symbols) · [Screenshots](https://manual.raycast.com/screenshots)

### Small controls with their own context

![Dictation results with inline hotkey editor](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/mac-newinv2-hotkeyfn.png)

![Close-up of the side-specific shortcut recorder](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/newinv2-design-hotkeyrecorder.png)

The recorder sits over the lower-right corner, close to the Actions entry point. The underlying result remains highlighted. Within the recorder a small prompt sits at the top, the chord takes the central space, and the footer repeats the target's icon and name. The small side marker on a modifier is functional: the left and right keys can mean different things. The enlarged view shows why a plain text box would be insufficient. The popover is editing a binding, not running the selected command. [Hotkey recorder](https://manual.raycast.com/command-aliases-and-hotkeys)

### Settings is a separate workspace

![General settings and interface size controls](https://fz1sd71lwhbqy6sh.public.blob.vercel-storage.com/raycast/images/app/new-in-v2/mac-newinv2-settings.png)

A searchable sidebar and persistent detail column suit configuration, which needs comparison and revisiting. The screenshot groups account and general preferences above individual feature entries. A setting's label and optional help stay left; switches, picker values, key recorders and previews align right. Window Mode uses miniature visual examples instead of relying on the words Compact and Expanded. The interface-size control demonstrates its own effect with three differently sized “Aa” labels.

**Appearance controls:** follow system or pick independent light/dark themes. Default, Large and Larger scale windows and controls together. Chat and Notes also have independent content zoom. Theme Studio previews background color or gradient, primary and support colors; duplicate, switch, share as a URL or copy JSON. Interface size, window mode, grid density and theme solve different problems. [Settings](https://manual.raycast.com/settings) · [Themes](https://manual.raycast.com/themes) · [Engineering](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)

## 03 Search, ranking and state transitions

**Root Search** is the home list. **Search Bar** is the input, also used inside commands. A **command** is an entry point; an **action** is something you can do to the current item. A command can run immediately, accept arguments, open a view, or hand work off elsewhere.

| State | Useful behavior | Exit or next step |
|---|---|---|
| Hidden | Global shortcut summons over the active app; input is ready | Type immediately or invoke a direct command hotkey |
| Empty compact | Search bar, optionally favorite icons and widgets | Type or open Actions to expand; losing focus collapses it |
| Empty expanded | Favorites, recent files, relevant upcoming events, optional widget row; exact mix depends on settings and permissions | Select, browse, recall history or type |
| Results | Heterogeneous matches grouped by source or purpose | Move selection; primary verb and available actions follow it |
| Argument entry | Up to three inline fields, including text, password or dropdown | Alias plus space can focus the first; arrows move between arguments |
| Command view | Scoped placeholder, filters, list, grid, detail or form | Push a deeper view, act, or return |
| Action Panel | Search verbs for the selected item, not the global corpus | Choose an action, descend into a submenu, or dismiss one layer |
| No useful match | Configurable fallback commands can reuse the query | Search the web, run a script, or ask Quick AI if configured |
| Dismissed | Previous app is available again; a paste may be the output | Pop to Root controls immediate reset versus resuming for up to 180 seconds |

### How a query wins

The [Search Bar manual](https://manual.raycast.com/search-bar) gives this priority order, not an exact numerical formula:

1. Exact alias.
2. Alias prefix.
3. Fuzzy match against the title.
4. Matches in subtitles and keywords.
5. Frecency: how often and how recently a result was chosen for that query.

`slk` can find Slack; `iCal` can match Calendar through alternate names. Repeatedly choosing Calendar for `cal` can promote it. An explicit alias is a more predictable answer to a collision. Aliases use strict prefixes, normalize to lowercase and accept letters, digits and spaces. Users can reset ranking per item, disable noisy commands, choose Low/Medium/High sensitivity (High is **stricter**), reorder favorites, clear query history and configure sources. Favorites organize the empty state; learned ranking adapts typed results. They are separate controls.

**Input recognition:** a domain may acquire `https://` and browser actions; a path can open in Finder or Explorer; an expression gets a computed answer; a color gets a swatch and conversion actions. A question can go to Quick AI with Tab. A fallback is not the same as an ordinary result: it consumes what the user already typed. Fallback order can be changed independently of favorites.

**File search has two indexes.** v2's own Rust process scans filenames and follows filesystem events. The default scope includes home and, on Mac, Applications. Hidden files, caches, `node_modules` and ignore rules such as `.gitignore`, `.ignore` and `.rayignore` affect visibility. Optional **Content Search** uses Spotlight or Windows Search and requires coverage by that system index. A name match working while a text match fails is therefore plausible. Screenshot OCR is another distinct path. Folder browsing remembers sorting by name, creation or modification date. [File Search](https://manual.raycast.com/file-search) · [Technical account](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)

### Empty search can be useful without typing

Up to four [widgets](https://manual.raycast.com/widgets) sit above results. Options documented include weather, schedule, next event, now playing, Focus, flight tracking, AI sessions, AI usage and Notes. They can be resized, reordered and hidden. From the first result go up to the strip; move horizontally, press Return for the main action or open Actions. In compact mode Down can select widgets before the result list expands. Typing removes the strip from the query workspace. A widget is a live object with actions, not just a bookmark.

## 04 Keyboard, mouse and feedback

| Intent | macOS | Windows |
|---|---|---|
| Summon, per General settings guide | Option + Space; often remapped to Command + Space | Windows key on fresh installs |
| Move by item / page / section | ↑ ↓ / Option + ↑ ↓ / Command + ↑ ↓ | ↑ ↓ / Alt + ↑ ↓ / Ctrl + ↑ ↓ |
| Primary action | Return | Enter |
| Secondary action where supplied; submit form | Command + Return | Ctrl + Enter |
| Search actions | Command + K | Ctrl + K |
| Jump to root | Command + Esc | Shift + Esc |
| Close window | Command + W | Ctrl + W |
| Settings; search within Settings | Command + comma; Command + F | Ctrl + comma; Ctrl + F |
| Form field forward / back | Tab / Shift + Tab | Tab / Shift + Tab |
| Parent folder in root file navigation | Shift + Tab | Shift + Tab |

**A documentation conflict worth knowing:** [Keyboard Shortcuts](https://manual.raycast.com/keyboard-shortcuts) and [Search Bar](https://manual.raycast.com/search-bar) give different opening chords from [Settings](https://manual.raycast.com/settings). The table favors the installation-specific Settings explanation. Check General on the actual device. Spotlight, Siri and input-source shortcuts can compete on Mac. The Action Panel page also lists more than one chord for favoriting; read the in-app hint for that context.

**Esc is contextual.** Back out of a submenu or panel, cancel a form, or return from a command. The search guide describes clearing a populated query before closing an empty root; keyboard preferences can instead close and reset immediately. Backspace in an empty search can navigate back. Don't assume one global handler. Tab also changes meaning between Quick AI, forms and command arguments.

**Actions are a second search engine.** The first action is the default, available without opening the panel. Actions otherwise appear in named groups, with key equivalents at the right. Filtering flattens section boundaries. Submenus can contain views of their own. Common operations include favorite/reorder, configure, copy deeplink, disable and reset ranking. The same key reveals domain-specific operations like Join Meeting, Paste as Plain Text or Show in Finder. [Action Panel](https://manual.raycast.com/action-panel)

**Learning path:** find Clipboard History by name → favorite it → assign `ch` → give it a global hotkey. These are alternatives, not prerequisites. Unlike an alias, a global hotkey bypasses Root Search. Shortcuts settings centralize bindings and conflict management. Modifier-only, side-specific, double-tap and function-key bindings broaden the available space. [Hyper Key](https://manual.raycast.com/hyper-key) repurposes a spare key such as Caps Lock. Secure Input and other remappers can interfere. Optional Emacs/Vim navigation, pagination keys and input-source switching accommodate different keyboard habits.

**Pointer and feedback:** the design is keyboard-first, not keyboard-exclusive. Theme options support right-click, widgets support dragging, and recorder keycaps can be clicked to change side. The [engineering team](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast) deliberately avoids web-style pointing hands and most hover highlights. Don't conflate hover with the current keyboard selection. The [extension guidance](https://developers.raycast.com/information/best-practices) favors early rendering, loading indicators and useful cached content when a network request fails. Use inline form validation for a bad field, a toast for recoverable status, a HUD for transient feedback outside the main window, and a deliberate confirmation for consequential actions. These are available patterns, not guarantees about every extension. v2.18 added up to two actions to extension HUDs and fixed a premature “No Results” flash in lists and grids. [Feedback API](https://developers.raycast.com/api-reference/feedback) · [Changelog](https://www.raycast.com/changelog)

## 05 Built-in feature atlas

### Find and control the computer

| Feature | What it adds beyond launching |
|---|---|
| [Applications](https://manual.raycast.com/applications) | Bring a running app forward, open, hide, quit, restart, reveal on disk, copy paths or uninstall where supported. Search scopes, deeper discovery, hotkey behavior and per-app preferences affect results. |
| [Auto Quit](https://manual.raycast.com/auto-quit) | Set inactivity durations per app. Delays quitting under conditions such as ongoing playback or recording. Windows has a separate policy for apps that close to the tray. |
| [Windows and menus](https://manual.raycast.com/navigation) | Switch Windows finds the actual window rather than just the app. Search Menu Bar Items turns an active Mac application's nested menus into searchable commands and respects disabled items. |
| [Window Management](https://manual.raycast.com/window-management) | Halves, thirds, quarters, maximize, dimensions, center, restore, fullscreen, displays, Mac Spaces and grid overlay. Configure gaps and build exact-size positions or save a multi-window layout. Custom management is a paid distinction. |
| [System Commands](https://manual.raycast.com/system-commands) | Lock, sleep, power, displays, appearance, volume, media transport, storage, notifications, app and connectivity controls. Includes platform-specific functions such as Volume Mixer and controls for Quit All Apps. |
| [Run](https://manual.raycast.com/run) and [Games](https://manual.raycast.com/games) | Windows: browse tools, paths, shell URIs, Control Panel and past Run entries. Find installed games, pause shortcut handling in Game Mode, optionally switch HDR during play. |
| [System settings and contacts](https://manual.raycast.com/search-bar) | Find individual settings panes or Windows catalog entries. With permission, search Apple Contacts, copy details or create a person with labeled fields and validation. |

### Capture, transform and return content

| Feature | Workflows and fine details |
|---|---|
| [Clipboard History](https://manual.raycast.com/clipboard-history) | Search text, rich formats, links, emails, colors, images and files. Multi-file copies stay grouped. Edit, name, pin, copy, paste, choose representation, extract text or QR data, share, send to chat, convert to snippet or bulk-delete by time. Paste Sequentially walks backward through copies with a reset timeout. Choose retention, excluded apps, recognition settings and copy vs paste as primary. |
| [Screenshots](https://manual.raycast.com/screenshots) | Browse screenshots and recordings, preview and reuse them. Local OCR enables queries like `text:invoice`; combine `name:`, `date:yesterday` and text. Paste Latest Screenshot skips browsing. This is retrieval, not evidence of a complete capture editor. |
| [Emoji & Symbols](https://manual.raycast.com/emoji-symbols) | Emoji, flags and Unicode symbols by name, category, custom keyword or descriptive AI result. Pins, frequency, skin tones, inline autocomplete, copy Unicode and paste without closing support repeat use. |
| [Snippets](https://manual.raycast.com/snippets) | Search and paste reusable text or expand it in another app by typing a keyword. Manage tags, expansion rules, shared entries, JSON imports and dynamic fields. A snippet keyword acts in the destination app; a command alias acts in Raycast. |
| [Quicklinks](https://manual.raycast.com/quicklinks) | Give a URL, file, folder or app path a name. Start from the library or autofill, choose an opener, add tags and arguments. A single parameterized search link can replace dozens of saved URLs. |
| [Dynamic Placeholders](https://manual.raycast.com/dynamic-placeholders) | Reuse clipboard history, selection, dates, time zone/locale formatting, UUIDs, arguments, browser tabs and other snippets where supported. `{cursor}` marks the insertion point in a snippet. `{argument}` asks for input. Placeholders vary by host; nested snippet references are limited. |
| [Notes](https://manual.raycast.com/notes) | A floating writing surface with Markdown-style shortcuts, headings, lists, tasks, code, images, collapsible sections, pins, search, recovery, AI and optional sync. Better suited to sustained editing than a transient result row. |
| [Translate](https://manual.raycast.com/translate) | Translate as you type or import selected text; choose language defaults, configure custom translation commands, copy, paste back or continue in AI Chat. |

**Example: a support reply.** Find an earlier reply in Clipboard History → Save as Snippet → replace the date with `{date}` and leave `{cursor}` at the personal detail → give it a distinctive expansion keyword. The first use recovers something lost. The second turns it into a saved tool. No AI or extension is necessary.

### Decisions, time and attention

- **[Calculator](https://manual.raycast.com/calculator):** expressions are syntax-highlighted and paired with an answer. Try `52% of 900`, `10ft in m` or `100 usd in gbp`. Also handles date arithmetic, time zones, crypto, weather, flights, travel time and stocks. Color detection can preview, convert, mix, adjust opacity and check contrast, including modern color spaces and platform code representations. Region, currency, location and decimal settings matter. Live data is different from offline arithmetic.
- **[Calendar](https://manual.raycast.com/calendar):** upcoming events in context, agenda, creation, conference links, join/auto-join, menu-bar access and an AI integration. Joining a meeting directly is a better default action than forcing the user through the event editor.
- **[Focus](https://manual.raycast.com/focus):** set a goal, choose duration, block distracting apps/sites or allow only selected ones, save categories, edit, break and finish. The session can persist as a floating bar or retreat to the menu bar/taskbar. Browser integration and permissions affect blocking.
- **[Companion](https://manual.raycast.com/browser-extension):** pair supported Chromium browsers, Firefox or Safari. Bring page content, tabs, bookmarks and history into queries. Browser control goes further than reading: it can navigate, click and type. Support differs by browser and restricted page.
- **[Wrapped](https://manual.raycast.com/wrapped):** an annual, eligibility- and region-dependent retrospective rather than a permanent search mode.

## 06 AI: different entry points for different jobs

| Surface | When to use it | Where the result goes |
|---|---|---|
| [Quick AI](https://manual.raycast.com/ai/quick-ai) | Ask from root with Tab or configure as fallback | Streams in the launcher. Return can paste back by default; copy is configurable. Hand a longer exchange to Chat. |
| [AI Chat](https://manual.raycast.com/ai/ai-chat) | Longer research or work with context | Separate conversation window, history, attachments, model switching, search, follow-ups, message editing, branches, notifications and archiving. Earlier turns can be summarized near the context limit. |
| [AI Commands](https://manual.raycast.com/ai/ai-commands) | Repeat a transformation, such as correcting selected prose | A named prompt with a model, placeholders and command access; Quick Fix shortens common editing flows. |
| [Dictation](https://manual.raycast.com/ai/dictation) | Speak into the current app or a note | Hotkey or hold-to-talk; clean up filler and punctuation, recognize languages, use vocabulary and app/site-specific styles. History and custom instructions support correction. |
| [Automations](https://manual.raycast.com/ai/automations) | Schedule a recurring prompt rather than invoking it manually | One-time, hourly or daily schedules can create a chat or continue a chosen one. Check device availability, permissions and credit consumption. |

**What the AI knows:** [Profile and Memory](https://manual.raycast.com/ai/personalization) separate facts you supply from information learned across interactions. [Presets](https://manual.raycast.com/ai/presets) package reusable configurations. [Skills](https://manual.raycast.com/ai/skills) supply instructions or specialized knowledge. [Projects](https://manual.raycast.com/ai/projects) group chats with shared context, instructions and working directories. [Screen Awareness](https://manual.raycast.com/ai/screen-awareness) can include selected text, focused-window content and an image of the window behind Raycast. That can expose more than a selected sentence.

**What it can do:** [AI Extensions](https://manual.raycast.com/ai/ai-extensions) expose tools from installed integrations, discoverable automatically or by `@` mention; `@manual` is a useful low-stakes example. [MCP](https://manual.raycast.com/ai/model-context-protocol) connects additional tool servers. A skill describes how to do a task; a tool actually interacts with data or software. Permission modes include Ask, Auto and Always Allow, with conversation overrides. Ask still permits read-only or explicitly allowed operations. Treat tool access separately from permission to send a prompt.

**Who supplies the model:** Raycast-managed inference, [your API key](https://manual.raycast.com/ai/bring-your-own-key), [eligible Claude or ChatGPT subscriptions](https://manual.raycast.com/ai/bring-your-own-subscription), [custom providers](https://manual.raycast.com/ai/custom-providers), [extension models](https://manual.raycast.com/ai/extension-models), and [Ollama](https://manual.raycast.com/ai/local-models) have different setup, privacy and billing rules. A local conversation does not spend Raycast inference credits, but a server-side tool such as image generation can still make a separate remote request.

**Product boundary:** [Raycast Agents](https://manual.raycast.com/agents) is a separate Mac download announced with [2.18](https://www.raycast.com/changelog), for longer-running work including coding in isolated worktrees, review, shared projects, browser/computer use and remote access. The launcher can install it. Do not count its entire interface as part of Root Search or confuse it with built-in AI Chat.

## 07 Extensions, automation and architecture

### Choose the smallest mechanism that fits

| Need | Mechanism |
|---|---|
| Open a saved destination with variable text | Quicklink with an argument |
| Insert a repeatable text pattern | Snippet with placeholders |
| Trigger an existing Raycast command externally | Copy its [deeplink](https://developers.raycast.com/information/lifecycle/deeplinks); the recipient needs the relevant command installed |
| Run local logic without building a view | [Script Command](https://manual.raycast.com/script-commands): metadata plus an executable script, available interpreter and correct OS permissions; usable with a hotkey or as fallback |
| Browse live external data and perform actions | [Store extension](https://manual.raycast.com/extensions) or custom command with a view |
| Keep status nearby without opening a command | [Menu bar command](https://developers.raycast.com/api-reference/menu-bar-commands) or [widget](https://developers.raycast.com/widgets/getting-started) where supported |
| Give a model access to a service | AI extension tool or MCP server, with permissions |

The [Store](https://www.raycast.com/store) distributes extensions with one or more commands. Examples on [Raycast's site](https://www.raycast.com) include Linear and Jira for issues, GitHub for development workflows, Notion and Todoist for capture, Slack for presence and search, Spotify for playback, TinyPNG for image compression and GIPHY for visual search. Availability, authentication, payment to third parties and OS support vary. Installing a service integration does not make the entire service available offline.

**Extension UI contract.** Developers use React and TypeScript with `@raycast/api` and a [manifest](https://developers.raycast.com/information/manifest), rather than drawing an arbitrary miniature website. [List](https://developers.raycast.com/api-reference/user-interface/list) supports sections, accessories, filters and detail; [Grid](https://developers.raycast.com/api-reference/user-interface/grid) emphasizes imagery; [Detail](https://developers.raycast.com/api-reference/user-interface/detail) supports rich information and metadata; [Form](https://developers.raycast.com/api-reference/user-interface/form) collects structured input. [Navigation](https://developers.raycast.com/api-reference/user-interface/navigation) moves between views. [ActionPanel](https://developers.raycast.com/api-reference/user-interface/action-panel) supplies the verbs. Shared icons, colors, loading and empty states, shortcuts, feedback and preferences give independently authored results a common vocabulary. No-view commands can do work directly. Storage, OAuth, clipboard, environment, caching and background refresh extend the basic view model.

**Example extension design:** search issues in a scoped List → show state and assignee as accessories → preview the selected issue → Return opens it → Actions offers Copy URL and Assign → a Form collects a new issue. If the network fails, distinguish an unavailable service from a valid empty search. The common API reduces learning, but extension authors still determine response time, wording, verification and action order.

### Why v2 feels fast, according to its engineers

The [May 2026 technical article](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast) is the source for this section, not a reconstruction from appearance. v1 used Swift/AppKit for the Mac shell and custom controls. v2 uses **native shells plus shared web UI**, not Electron. The Swift shell hosts WKWebView on Mac; C# hosts WebView2 on Windows. React/TypeScript handles shared UI, Node runs shared backend work, and Rust handles performance-sensitive components including file indexing and shared data infrastructure. The extension API's “native UI” language describes a host-rendered contract, not proof that each v2 row is an AppKit control.

| Perceived detail | Reported implementation choice |
|---|---|
| No empty band when Compact expands | Keep the Mac web view at expanded dimensions behind the smaller visible window |
| Avoid a flash of old results | Coordinate presentation with the next completed drawing update; manage occlusion throttling |
| Keep content drawing during resize | Use implicit Core Animation rather than the window resize path that suspended WebKit drawing |
| Avoid a laggy first emoji grid | Prewarm the emoji font rather than repeatedly falling through the font chain |
| Popovers can cross the edge | Native popover and tooltip windows rather than clipping everything to a web viewport |
| No white startup rectangle on Windows | Coordinate WebView2 initialization, custom chrome and acrylic backgrounds |

**Trade-off:** the team reported roughly 200–300 MB after some v1 usage versus 350–450 MB in a comparable v2 beta scenario. These are vendor estimates from May, not December measurements, cold-start figures or a guarantee. A warm hidden launcher can avoid visible work while still using resources. No reliable millisecond timings, animation curves or frame-rate guarantees follow from still screenshots.

## 08 Platforms, accounts and privacy

| Platform | Boundary |
|---|---|
| macOS | Reference screenshots. Integrations such as Apple Contacts, menu bar search, Spaces and Apple Shortcuts depend on OS facilities. Accessibility, Automation, file, calendar, microphone or screen permissions may apply by feature. |
| [Windows](https://www.raycast.com/windows) | Windows 10+ according to the product page. Shared v2 model with Windows key invocation, Control Panel, Run, game discovery, tray/taskbar and Windows-specific control options. Check extension compatibility rather than assuming parity. |
| [iPhone and iPad](https://manual.raycast.com/ios) | AI, Dictation, Notes, Snippets, Quicklinks, Calculator, keyboard, share extension, widgets, controls and Shortcuts. A mobile companion rather than desktop-wide window or file control. |
| [Linux](https://www.raycast.com/faq) | The FAQ says there are no current plans for a Linux client. The interaction model is portable; the platform integrations are not. |

**Settings beyond appearance:** launch at login; menu bar/tray visibility; monitor containing the pointer, active window or primary display; regional defaults; input source; history; search strictness and sources; fallback order; shortcuts; individual extension switches; advanced connection, import and export settings. Settings search reaches individual commands and preferences, not just sidebar sections. [Settings](https://manual.raycast.com/settings)

### What stays local, what travels

- **Clipboard:** choose retention and disabled apps. The manual lists up to three months before the Pro-only six-month, one-year and unlimited choices. Exclude sensitive apps and consider link-preview fetching. On-device OCR and a deliberate Send to AI Chat have different data paths.
- **[Cloud Sync](https://manual.raycast.com/cloud-sync):** paid, marked beta in the manual. Choose categories such as Notes, Quicklinks, Snippets, chats, themes and layouts. Clipboard History, scripts themselves, credentials, search history, screenshots and some machine-specific settings aren't synced. Encryption in transit and at rest does not by itself establish end-to-end encryption.
- **[Backup](https://manual.raycast.com/import-export):** encrypted `.rayconfig` exports **can include Clipboard History** even though sync excludes it. Also covers settings, extension inventory, snippets, chats and more. Dedicated snippet and Quicklink JSON exports are not encrypted. Scheduled export is paid. Sync propagates changes; keep a distinct backup for recovery.
- **[Extensions](https://developers.raycast.com/information/security):** public source and review make inspection possible. The developer security page describes filesystem access and Node capabilities, not a guarantee of strict isolation. Check author, source, requested permissions, destination services and updates. OS access granted to the parent app matters.
- **[AI privacy](https://manual.raycast.com/ai/raycast-ai-privacy-security):** provider and model retention terms differ. Raycast describes exceptions for user-supplied providers. Review attachments, screen context, memory, synced chats and tool permissions separately. Don't equate disabling memory with never transmitting a prompt.

### Pricing snapshot

USD list prices from [Billing](https://manual.raycast.com/billing), [AI Credits](https://manual.raycast.com/ai/ai-credits) and [Pricing](https://www.raycast.com/pricing). Annual column is the whole year, not a monthly rate. Excludes trials and transitional bonuses.

| Individual | Monthly | Annual | Standard monthly Raycast AI credits |
|---|---:|---:|---:|
| Free | $0 | $0 | None |
| Pro | $10 | $96 | 500 |
| Pro+ | $20 | $192 | 3,000 |
| Max | $50 | $480 | 7,500 |

Free includes the launcher, public extensions and developer tools, basic window management, clipboard, calculator, snippets, emoji, Quicklinks, five Notes and a one-time 2,000-word Dictation allowance. Paid plans add Raycast AI, ongoing Dictation, Translate, unlimited Notes and clipboard retention, custom themes, custom window management and sync. Pro+ and Max include top-tier models. Credits depend on usage, not a fixed message count. Standard monthly credits roll over one extra cycle; top-ups have separate terms.

**[Teams](https://manual.raycast.com/teams/shared-features):** private distribution and shared snippets, links, commands, presets, skills and dictation styles. Teams Free lists up to five commands and 30 snippets and Quicklinks. Paid Pro/Pro+/Max tiers list $15/$25/$65 monthly or $144/$240/$624 annually per member. Credits are per member, not pooled. **[Enterprise](https://manual.raycast.com/enterprise)** adds identity, provisioning, deployment, network and policy controls, including SAML, SCIM, MDM, extension restrictions, AI provider policies and data controls.

## 09 Design conclusions and what to test

**Design interpretation, in priority order:**

1. **Keep the primary action predictable.** A user must be able to enter a query and press Return quickly. If late file or network results unexpectedly take selection, the most valuable shortcut becomes unsafe. Test selection stability, not just search speed.
2. **Preserve the destination.** A picker that pastes to the wrong field fails even if search is flawless. Keep track of the previously focused app, show the target where useful, and offer Copy when paste is unavailable.
3. **Let search lead to shortcuts.** Actions, aliases and global hotkeys are different speeds for the same operation. Showing the actual shortcut where the user discovers the command makes the interface teach itself.
4. **Match the surface to the question.** A list answers “which name?”, a grid “which image?”, a split pane “is this the right file?”, a form “what details are missing?” and an action menu “what can I do now?” Keep the shared controls stable when the middle changes.
5. **Treat motion as continuity.** Compact expansion, selection movement and nested views should preserve location. The strongest engineering evidence concerns preventing blank or stale frames, not decorative animation. Keep a reduced-motion path and ensure the final state is clear without movement.
6. **Keep personalization reversible.** Learning improves convenience but can make ranking feel arbitrary. Explicit aliases, favorites, reset ranking, disable command and source controls give the user ways to correct it.

### Verification checklist for an installed build

These are open questions, not reported defects. The static evidence cannot establish screen-reader behavior, actual contrast on changing wallpaper, measured responsiveness or precise focus restoration.

| Exercise | What to record |
|---|---|
| Summon cold, warm and while indexing; immediately type and press Return | Time to first usable frame, lost keys, stale rows, wrong launches; compare median and slow cases |
| Type an ambiguous prefix, assign an alias, repeat and reset | Rank before/after, alias precedence, history versus favorites, selection when late results arrive |
| Open Actions → Configure → Set Hotkey; cancel one layer at a time | Which selection, query and keyboard focus survive; conflict and non-US layout handling |
| Paste an emoji, a rich clipboard item and a Quick AI reply into two apps | Destination integrity, format, denied permission fallback and copy alternative |
| Compare dark/light wallpaper, increased interface size, reduced transparency/motion and high contrast | Text, shortcut and focus visibility; truncation of long paths; whether selection relies on color alone |
| Navigate with VoiceOver or Narrator and keyboard only | Search label, result count, selected item/position, grid names, filter state, action changes, loading and error announcements |
| Disconnect the network, revoke file access, disable a provider, interrupt an extension | Distinguish no hits, loading, stale data, offline and permission errors; look for actionable recovery |
| Test multiple monitors, changed scale, IME composition and an app in fullscreen | Placement, cursor and input-source restoration, clipping, unwanted shortcut interception |

**Bottom line:** if you remove the blur, the launcher still works because the search, selection, actions and return path fit together. If you keep the blur and remove that consistency, the resemblance is mostly cosmetic.

## 10 Source directory

Screenshots © Raycast, from [New in Raycast v2](https://manual.raycast.com/new-in-v2). The following directory links all 117 entries in the [manual sitemap](https://manual.raycast.com/sitemap.xml) at collection time. These are navigation links, not a claim that every policy, extension or device was independently tested. Inline references identify additional engineering, product and API sources.

### Launcher and account

[Raycast Manual](https://manual.raycast.com) · [Account Management](https://manual.raycast.com/account-management) · [Billing](https://manual.raycast.com/billing) · [Action Panel](https://manual.raycast.com/action-panel) · [Command Aliases & Hotkeys](https://manual.raycast.com/command-aliases-and-hotkeys) · [Import & Export](https://manual.raycast.com/import-export) · [Keyboard Shortcuts](https://manual.raycast.com/keyboard-shortcuts) · [New in Raycast v2](https://manual.raycast.com/new-in-v2) · [Quickstart](https://manual.raycast.com/quickstart) · [Search Bar](https://manual.raycast.com/search-bar) · [Settings](https://manual.raycast.com/settings)

### Built-ins and advanced tools

[Applications](https://manual.raycast.com/applications) · [Calculator](https://manual.raycast.com/calculator) · [Calendar](https://manual.raycast.com/calendar) · [Clipboard History](https://manual.raycast.com/clipboard-history) · [Emoji & Symbols](https://manual.raycast.com/emoji-symbols) · [Extensions](https://manual.raycast.com/extensions) · [File Search](https://manual.raycast.com/file-search) · [Focus](https://manual.raycast.com/focus) · [Navigation](https://manual.raycast.com/navigation) · [Notes](https://manual.raycast.com/notes) · [Quicklinks](https://manual.raycast.com/quicklinks) · [Screenshots](https://manual.raycast.com/screenshots) · [Snippets](https://manual.raycast.com/snippets) · [Translate](https://manual.raycast.com/translate) · [Window Management](https://manual.raycast.com/window-management) · [Auto Quit](https://manual.raycast.com/auto-quit) · [Browser Extension](https://manual.raycast.com/browser-extension) · [Cloud Sync](https://manual.raycast.com/cloud-sync) · [Dynamic Placeholders](https://manual.raycast.com/dynamic-placeholders) · [Games](https://manual.raycast.com/games) · [Hyper Key](https://manual.raycast.com/hyper-key) · [Run](https://manual.raycast.com/run) · [Script Commands](https://manual.raycast.com/script-commands) · [System Commands](https://manual.raycast.com/system-commands) · [Themes](https://manual.raycast.com/themes) · [Widgets](https://manual.raycast.com/widgets) · [Wrapped 2026](https://manual.raycast.com/wrapped)

### AI

[AI](https://manual.raycast.com/ai) · [AI Chat](https://manual.raycast.com/ai/ai-chat) · [AI Commands](https://manual.raycast.com/ai/ai-commands) · [AI Credits](https://manual.raycast.com/ai/ai-credits) · [AI Extensions](https://manual.raycast.com/ai/ai-extensions) · [Automations](https://manual.raycast.com/ai/automations) · [Bring Your Own Key](https://manual.raycast.com/ai/bring-your-own-key) · [Bring Your Own Subscription](https://manual.raycast.com/ai/bring-your-own-subscription) · [Custom Providers](https://manual.raycast.com/ai/custom-providers) · [Dictation](https://manual.raycast.com/ai/dictation) · [Extension Models](https://manual.raycast.com/ai/extension-models) · [Local Models](https://manual.raycast.com/ai/local-models) · [Model Context Protocol](https://manual.raycast.com/ai/model-context-protocol) · [Personalization](https://manual.raycast.com/ai/personalization) · [Presets](https://manual.raycast.com/ai/presets) · [Projects](https://manual.raycast.com/ai/projects) · [Quick AI](https://manual.raycast.com/ai/quick-ai) · [Raycast AI Privacy & Security](https://manual.raycast.com/ai/raycast-ai-privacy-security) · [Screen Awareness](https://manual.raycast.com/ai/screen-awareness) · [Skills](https://manual.raycast.com/ai/skills)

### iOS and support

[iOS](https://manual.raycast.com/ios) · [Community Guidelines](https://manual.raycast.com/community-guidelines) · [Contact Support](https://manual.raycast.com/contact-support) · [Extensions Guidelines](https://manual.raycast.com/extensions-guidelines) · [Troubleshooting](https://manual.raycast.com/troubleshooting) · [Apple Shortcuts](https://manual.raycast.com/ios/apple-shortcuts) · [Keyboard](https://manual.raycast.com/ios/keyboard) · [Share Extension](https://manual.raycast.com/ios/share-extension) · [Widgets & Controls](https://manual.raycast.com/ios/widgets-and-controls)

### Teams and enterprise

[External Agents Configuration](https://manual.raycast.com/enterprise/external-agents) · [Raycast for Enterprise](https://manual.raycast.com/enterprise) · [MCP Servers](https://manual.raycast.com/enterprise/mcp-servers) · [MDM Deployment](https://manual.raycast.com/enterprise/mdm-deployment) · [Quickstart with Enterprise](https://manual.raycast.com/enterprise/quickstart-with-enterprise) · [Security & Compliance](https://manual.raycast.com/enterprise/security-and-compliance) · [API Keys](https://manual.raycast.com/teams/api-keys) · [Raycast Teams](https://manual.raycast.com/teams) · [Roles & Permissions](https://manual.raycast.com/teams/roles-and-permissions) · [Shared Features](https://manual.raycast.com/teams/shared-features) · [Clipboard History Control](https://manual.raycast.com/enterprise/clipboard-history-control) · [Cloud Sync Control](https://manual.raycast.com/enterprise/cloud-sync-control) · [Invitations Control](https://manual.raycast.com/enterprise/invitations-control) · [IP Allow-List](https://manual.raycast.com/enterprise/ip-allow-list) · [Two-Factor Authentication (2FA) Enforcement](https://manual.raycast.com/enterprise/two-factor-authentication) · [AI Memory Control](https://manual.raycast.com/enterprise/ai-memory-control) · [Organization-Wide AI Toggle](https://manual.raycast.com/enterprise/ai-toggle) · [Browser Extension Control](https://manual.raycast.com/enterprise/browser-extension-control) · [Custom API Keys (BYOK)](https://manual.raycast.com/enterprise/byok) · [Custom Provider Configuration](https://manual.raycast.com/enterprise/custom-provider) · [Dictation Control](https://manual.raycast.com/enterprise/dictation-control) · [Local AI Subscriptions Enforcement](https://manual.raycast.com/enterprise/local-subscriptions-enforcement) · [AI Provider Allow-List](https://manual.raycast.com/enterprise/provider-allow-list) · [Raycast MCP Server Control](https://manual.raycast.com/enterprise/raycast-mcp-server-control) · [Screen Awareness Control](https://manual.raycast.com/enterprise/screen-awareness-control) · [Domain Capture](https://manual.raycast.com/enterprise/domain-capture) · [MDM Sign-In Enforcement](https://manual.raycast.com/enterprise/mdm-sign-in-enforcement) · [SAML Single Sign-On (SSO)](https://manual.raycast.com/enterprise/saml-sso) · [SCIM Provisioning](https://manual.raycast.com/enterprise/scim) · [Built-in Extensions Control](https://manual.raycast.com/enterprise/built-in-extensions-control) · [Extensions Allow-List](https://manual.raycast.com/enterprise/extensions-allow-list) · [Preset Extensions](https://manual.raycast.com/enterprise/preset-extensions) · [Private Extension Publishing](https://manual.raycast.com/enterprise/private-extension-publishing)

### Separate Agents app

[Raycast Agents Manual](https://manual.raycast.com/agents) · [Models & Subscriptions](https://manual.raycast.com/agents/models-and-subscriptions) · [Permissions](https://manual.raycast.com/agents/permissions) · [Personalization](https://manual.raycast.com/agents/personalization) · [Quickstart](https://manual.raycast.com/agents/quickstart) · [Threads](https://manual.raycast.com/agents/threads) · [Automations](https://manual.raycast.com/agents/automations) · [Coding](https://manual.raycast.com/agents/coding) · [Projects](https://manual.raycast.com/agents/projects) · [Skills](https://manual.raycast.com/agents/skills) · [Keyboard Shortcuts](https://manual.raycast.com/agents/keyboard-shortcuts) · [Settings](https://manual.raycast.com/agents/settings) · [Troubleshooting](https://manual.raycast.com/agents/troubleshooting) · [Browser & Computer Use](https://manual.raycast.com/agents/browser-and-computer-use) · [MCP Connectors](https://manual.raycast.com/agents/connectors) · [Remote Access](https://manual.raycast.com/agents/remote-access) · [Screen Awareness](https://manual.raycast.com/agents/screen-awareness)
