# REFORGEON launcher, version 2 of model B (Shelf)

Status: proposal for the maintainer's review (EPIC-030 `TASK-600`). Nothing here is implemented in Slint, and no screen is final until the maintainer approves it. All game names, identifiers and covers are generic placeholders. No game art, console logo or trademark appears in any file.

## Summary

- One proposal that evolves model B, the model the maintainer chose. It is not a new visual direction: the tokens, the type, the sidebar-and-content shell and 16 of the components stay.
- The flow a non-technical person completes without reading: choose or drop the disc image, choose the folder, Build, then open the folder or start the game. No setting sits in the flow.
- The console is detected and shown as a plain text badge. The build target is a quiet choice with "This computer" preselected and Android listed as not available yet.
- Everything technical (compatibility levels, evidence, engine reference, stage list, log, identifiers) sits behind one "Details" control.
- This file holds the audit of the current launcher (below). The screens, focus order, copy and the specification for Slint are added by the later tasks of the epic.
- Process and tools: `README.md` in this folder. Tokens: `design-system-b.md` and `tokens/b/`.

## 1. Audit of the current launcher (`TASK-590`)

Source: `crates/reforge-app/ui/` on `release/v0.7.0`, read only. The simple flow is the one of `docs/plans/025-simple-build-flow.md` (section 6.7) and the decisions of `docs/plans/025-decisions.md`. Verdicts:

- **Keep**: used as it is.
- **Change**: stays, with a different arrangement, text or content.
- **Move**: stays, but moves behind "Details" (decision D-8) and leaves the first path.
- **Remove**: leaves the launcher.
- **New**: does not exist today.

### 1.1 Screens

| Current screen | What it shows today | Verdict | Reason and new place |
| --- | --- | --- | --- |
| Sidebar (`screens/shell.slint`) | Drawn mark and text name, Library, Jobs, Engine, Settings, state, compatibility-group and region filters, theme toggle | Change | The approved logo replaces the drawn mark. Entries become Home, Library, Settings, Details. Filters leave the sidebar and the library toolbar takes a console filter. The theme toggle stays. Offline mode is a start option (`--offline`) and shows as a status line |
| Tray (`screens/shell.slint`) | Job text, progress, "Show job" | Keep | Stays on every screen while a build runs. Text uses the plain stage words and elapsed time, never a percentage that is not measured |
| Library (`screens/library.slint`) | Grid and list, search, sort, state and compatibility-group and region filters, "Add disc", level badge on each tile | Change | Console badge and a plain status word replace the level badge. Region and compatibility filters move to Details. A console filter is added. Empty and loading states are designed |
| Game detail (`screens/detail.slint`) | Title, level and state tags, Play, Stop, Analyse, Game settings, Remove, six section tabs, evidence ladder, last build, identity | Change | The main part keeps the title, console badge, status, "Start the game" (decision D-9: never "Play"), "Build again" and "Open folder". Tabs, evidence ladder, last build, identity, Analyse and the per-game settings link move behind "Details" |
| Jobs (`screens/jobs.slint`) | Job list, stages, log, copy, cancel | Move | Under "Details". The live build view of the flow replaces it for the job the user just started |
| Engine (`screens/engine.slint`) | Engine state, reference, tools, network, the download toggle and a notice that the consent dialog does not exist | Move | Under "Details". The toggle leaves (decision D-6): the consent dialog is the control |
| Settings (`screens/settings.slint`) | A generic form generated from the registry, scope switch, per-key reset, About | Change | Reduced to Appearance and Updates, plus About (plan section 6.8). The per-game settings screen is not touched (decision D-7) |
| Import dialog (`screens/dialogs.slint`) | Typed path, Check, Add to library | Remove | The drop zone and the file chooser replace it. A typed path stays inside the chooser |
| Remove dialog | Confirmation, safe action first | Keep | Same structure, plain text |
| Close dialog | Running jobs on close | Keep | Same structure, plain text |
| Banner and toast (`app.slint`) | Banner line, toast with the notice | Change | One Notice component (information, warning, error, success) carries text, a glyph and actions, so colour is never the only cue |
| Home | Does not exist | New | First screen: drop zone, folder, Build, status, Details |
| Choose-folder state, Finished, Failed, Cancelled, Stop confirmation | Do not exist | New | States of Home (plan section 6.7) |
| Download consent and engine preparation | Do not exist | New | Dialog and a preparation state (plan section 6.6) |
| Key-file prompt | Does not exist | New | ADR-0016: the project cannot provide the file |
| Target picker | Does not exist | New | ADR-0018: "This computer" and "Android" (not available yet) |
| Gallery (`gallery.slint`, example) | Every component and state | Change | Updated in delivery 2 for the new and changed components |

### 1.2 Components

| Current component | Verdict | Change |
| --- | --- | --- |
| Button | Keep | A large size is added for the one primary action of a screen |
| ButtonPrompt | Keep | None |
| Card | Keep | Used for Details content |
| CBadge (compatibility level) | Move | Used only behind "Details". It leaves the tile and the list row |
| Dialog | Keep | Content is a slot filled by the consent dialog, the stop confirmation and the key-file prompt |
| FactList | Keep | Used behind "Details" |
| FocusRing | Keep | None |
| GameTile | Change | Console badge and a plain status word instead of the level badge; the identifier leaves the tile |
| IconButton | Keep | None |
| ListRow | Change | Same as the tile; state and level columns become console and status |
| LogView | Move | Behind "Details" |
| NavItem | Keep | None |
| ProgressBar | Keep | An unmeasured wait uses the indeterminate kind and never shows a percentage |
| SearchField | Keep | None |
| StageList | Change | Six steps in plain words with the elapsed time of each; names are the ones of plan section 6.7 |
| Tab | Keep | Used for the sections behind "Details" |
| Tag | Keep | The label is the plain status word. The canonical state name stays in the accessible description and in Details |
| Toast | Keep | Notices of the flow use Notice instead |
| Toggle | Keep | Used by the Updates setting |
| Drop zone | New | Choose or drop the disc image: default, hover, focus, drag over, wrong type, disabled |
| Path field | New | The folder row: empty, filled, hover, focus, error, disabled |
| Console badge | New | Neutral text badge with a neutral glyph: the console is detected, never asked |
| Target option | New | One row of the target picker: selected, default, hover, focus, not available yet |
| Notice | New | Information, warning, error and success, with actions; the key-file prompt is a warning Notice |
| Disclosure | New | The one "Details" control: collapsed or expanded |
| Step row | New | One of the six build steps: done, running, waiting, failed |
| Slider and Select (design system only) | Keep | Not in the Slint application today and not used by any screen of this version |

### 1.3 What the audit decided

- The change is an arrangement and a vocabulary, not a new look: colours, type, spacing, radii and motion are those of design system B.
- The compatibility level, the evidence ladder, the engine reference, the stage list and the log are not removed. They are reachable from one "Details" control on the game page and from the Details entry of the sidebar.
- The brand asset is monochrome (see the tokens section), so no brand colour is invented.

## 2. Screens and exports

The screens are built by `docs/design/tools/build_launcher_v2.py` from design system B version 2 and exported to PNG in the local-only folder `development/launcher-ui/launcher-b2/`. The folders are `light` and `dark` (every screen at 1920 by 1080), `high-contrast` (three screens) and `small-1280x720` (every screen, light). A file is named `<id> <title> (<mode>).png`, and the small ones `<id> <title> (light, 1280x720).png`. The FigCraft file is `launcher-b2.figcraft` in the parent folder.

| Id | Screen | What it shows | Main components |
| --- | --- | --- | --- |
| F01 | First run | Welcome sentence, the three steps with everything empty, Build disabled with its reason | DropZone, PathField, ButtonLarge, Disclosure |
| F02 | Drag over | A file is above the window | DropZone (DragOver) |
| F03 | Checking the disc | The disc is being identified, with a Stop action | Card, ProgressBar (indeterminate), Button |
| F04 | Disc found, choose a folder | Console detected and shown, folder still empty | ConsoleBadge, PathField |
| F05 | Ready to build | Disc and folder chosen, Build focused | ButtonLarge (Focus) |
| F06 | File cannot be used | A file that is not a disc image was chosen | Notice (error) |
| F07 | Game cannot be built | The main program could not be read | Notice (error), Button |
| F08 | Not enough free space | The drive cannot hold the build | Notice (warning), Button |
| F09 | Building | The step in plain words, time so far, six steps | StepRow, ProgressBar (indeterminate) |
| F10 | Building, long | The same after more than an hour | StepRow |
| F11 | Stop the build | Confirmation dialog, focus on the safe action | Dialog panel |
| F12 | Stopped | The build was cancelled, nothing was added | Notice (information), ButtonLarge |
| F13 | Build failed | A plain sentence, three actions, Details open | Notice (error), Disclosure, StepRow |
| F14 | Build finished | Where it is, size, time, the limits, three actions | Notice (success), ButtonLarge |
| F15 | Offline | The build tools cannot be downloaded | Dialog panel, Tag |
| F16 | Target picker | "Build for" opened in place: This computer selected, Android not available yet | TargetOption |
| F17 | Not available on this computer | The system cannot build; the choose controls are disabled | Notice (information), DropZone (Disabled) |
| F18 | Saving to your folder | The last phase, with byte progress | ProgressBar (determinate) |
| L01 | Library grid | 18 placeholder games from two guests, a build running in the tray | GameTile, ConsoleBadge, Tag, Tab, SearchField |
| L02 | Library list | The same games as rows | ListRow |
| L03 | Library empty | No games yet | ButtonLarge |
| L04 | Library loading | Placeholder shapes and a sentence, no spinner | none new |
| L05 | Game page | Start the game, Build again, Open folder, one Details control | ButtonLarge, ConsoleBadge, Disclosure |
| L06 | Game page with Details | Sections, compatibility levels, identity, tools | Tab, CBadge, Card |
| E01 | Download needed | Consent, asked once, with size and origin | Dialog panel, Disclosure |
| E02 | Download needed, file list | The list of files, with name, size and host | Dialog panel |
| E03 | Getting ready | First-time preparation with byte progress | ProgressBar (determinate) |
| E04 | Key file needed | The prompt for a disc that needs a key file | Dialog panel |
| E05 | Key file not found yet | The same prompt after Check again found nothing | Notice (warning) |
| S01 | Settings | Appearance, Updates, About | Tab, Toggle, Card |
| S02 | Details, builds | The builds of this session with steps and log | StepRow, Tag |
| S03 | Details, build tools | The state of the build tools | Card |

The high-contrast check holds F05 (the focus ring and the primary action), F09 (progress and steps) and L01 (the densest screen).

### 2.1 Where each state of the plan is drawn

The states of `docs/plans/025-simple-build-flow.md` section 6.7 that reuse a component without needing their own screen:

| State of the plan | Where |
| --- | --- |
| Dragging over, wrong type | F02, and DropZone (WrongType) on the components page |
| Several files dropped | A Notice (information) in step 1, text in the copy deck |
| Disc recognised, already imported, moved image, same serial and other image | Step 1: the found panel of F04, or a Notice in the same place (F06 shows the position) |
| Invalid file, not a disc of a supported console, damaged image | F06, with the text of the plan |
| Unsupported disc | F07 |
| Folder refused (missing, not local, name taken, drive cannot hold, not writable, too long) | PathField (Error) with the sentence under the field; text in the copy deck |
| Folder synced online | A Notice (information) under the folder row |
| A picker is open | The drop zone and the folder button are disabled and the sentence "Choose in the window that opened." replaces the sub line |
| Low disk space | F08 |
| Download needed, downloads turned off, offline | E01, E02 and F15 |
| Build tools not recognised | A Notice (error) at the top of Home |
| Not available on this system | F17 |
| Preparing, reading, checking the game, building, saving | E03, the checking card of F03, F09 and F10, F18 |
| Stop confirmation, cancelled, failed, finished | F11, F12, F13, F14 |
| Details | The Disclosure on Home and on the game page; F13, L06, S02 and S03 show what is inside |

## 3. Navigation and input

```text
Home ──(Build)──▶ building ──▶ finished ──(Open folder / Start the game / Build another)
  │                  │  └─(Stop)─▶ stop dialog ─▶ stopped ──(Build again)
  │                  └────────────▶ failed ──(Try again / Details)
  ├─ drop zone ──▶ file chooser (native dialog, or the built-in browser)
  ├─ Change (Build for) ──▶ target list, in place
  ├─ first Build on a new computer ──▶ download needed ──▶ getting ready
  └─ a disc that needs a key file ──▶ key-file prompt

Sidebar: Home · Library ──▶ game page ──▶ Details (one control) · Settings · Details
```

- Four destinations: Home, Library, Settings, Details. Details holds the builds and the build tools (decision D-8). Back (Escape, gamepad B) goes up one level and never leaves the application. On a destination it does nothing.
- Layers are the download dialog, the stop confirmation, the key-file prompt and the file chooser. Back closes the top layer first and returns the focus to the control that opened it.
- The game console is detected from the disc. No screen asks for it. The "Build for" row is the only target choice.

### 3.1 Input

The actions are those of EPIC-013 (`crates/reforge-app/src/input/action.rs`). The gamepad column names the buttons by position.

| Action | Keyboard | Gamepad | Where it matters |
| --- | --- | --- | --- |
| Move | Arrow keys | D-pad, left stick | Everywhere |
| Next or previous control | Tab, Shift+Tab | not used (the D-pad does it) | Everywhere |
| Accept | Enter, Space | A (south) | Drop zone, buttons, Disclosure, rows |
| Back | Escape | B (east) | Closes the top layer, goes up one level |
| Build | F5, Ctrl+Enter on Home | X (west) | Home, when Build is enabled |
| Search | `/`, Ctrl+F | Y (north) | Library |
| Grid or list | G | View button | Library |
| Next region | F6 | not used | Sidebar, content, tray |
| Next or previous section | Ctrl+Tab, Ctrl+Shift+Tab | LB, RB | Sidebar destinations |
| Page up or down | Page Up, Page Down | LT, RT | Library, lists |

A disabled Build stays focusable and its accessible description says why it is disabled (plan section 6.9).

## 4. Focus order (`TASK-597`)

Tab and the D-pad visit the controls in the order below. The order is the same at 1920 by 1080 and at 1280 by 720, because both layouts are one column; only the library grid changes its number of columns. The ring is the `Focus/ring` style (2 px ring, 2 px gap) in every mode, yellow in high contrast. "Initial" is the control that has the focus when the screen opens.

### 4.1 Home and the flow

| Screens | Initial | Order | Back | Notes |
| --- | --- | --- | --- | --- |
| F01, F02, F06 | The drop zone | Sidebar items, drop zone, Choose folder, Change, Build (disabled, still reachable), Details | Nothing | F02 is a drag, not a focus state |
| F17 | Details | Sidebar items, Change, Build (disabled, still reachable), Details | Nothing | The drop zone and Choose folder are disabled and skipped |
| F03 | Stop | Sidebar items, Stop, Choose folder, Change, Build, Details | Stops the check (same as Stop) | Choose folder and Change stay usable while the disc is checked |
| F04, F08 | Choose folder | Sidebar items, Choose another disc, Choose folder, the notice actions (F08: Choose another folder, Check again), Change, Build (disabled), Details | Nothing | |
| F05, F16 | Build | Sidebar items, Choose another disc, Choose folder, Change, (F16: This computer; Android is skipped), Build, Details | On F16 closes the target list and returns to Change | Android is disabled, so Tab and the D-pad skip it and its reason is in its accessible description |
| F07 | Choose another disc (in the notice) | Sidebar items, Choose another disc (disc panel), Choose another disc (notice), Choose folder, Change, Build, Details | Nothing | |
| F09, F10, F18 | Stop | Sidebar items, Stop | Opens the stop confirmation | The step list is read-only and is announced, not focused. Details is not shown while building |
| F11 | Keep building | Stop, Keep building (the dialog traps nothing: Back closes it) | Closes the dialog; focus returns to Stop | Initial focus is the safe action |
| F12 | Build again | Sidebar items, Choose another disc, Choose folder, Change, Build again, Details | Nothing | |
| F13 | Try again | Sidebar items, Try again, Details (button), Copy details, the Details control | Collapses Details if open | The log is read-only text inside Details and scrolls with the arrow keys once focused |
| F14 | Open folder | Sidebar items, Open folder, Start the game, Build another, the Details control | Nothing | |
| F15 | OK | OK only | Closes (same as OK) | Layer; focus returns to Build |

### 4.2 Dialogs of the setup

| Screens | Initial | Order | Back | Notes |
| --- | --- | --- | --- | --- |
| E01 | Download and build | Not now, What will be downloaded, Download and build | Not now (no request is made) | Tab wraps inside the dialog and never leaves it. Focus returns to Build |
| E02 | Download and build | Not now, What will be downloaded (expanded), the file list (scrolls), Download and build | Not now | The file list takes the focus with Tab and scrolls with the arrow keys |
| E03 | Stop | Sidebar items, Stop | Stops after the confirmation of the plan (files already downloaded are kept) | |
| E04, E05 | Check again | Cancel, Open the keys folder, Check again | Cancel | Focus returns to Build or to Choose another disc, whichever opened it |

### 4.3 Library, game page, settings and Details

| Screens | Initial | Order | Back | Notes |
| --- | --- | --- | --- | --- |
| L01 | The last focused tile (the first when none) | Sidebar items, search, sort, grid, list, Build a game, console tabs, tiles in reading order, Show in the tray | Nothing | The arrows move over the tiles; Left at the first column goes to the sidebar. Page up and down move a screen. The tray is one tab stop |
| L02 | The last focused row | As L01, with rows instead of tiles | Nothing | Up and Down move over rows; View or G switches back to the grid and keeps the focused game |
| L03 | Build a game | Sidebar items, search (disabled, skipped), Build a game | Nothing | |
| L04 | The sidebar item Library | Sidebar items, Build a game | Nothing | The placeholder shapes are not focusable. The sentence is announced once |
| L05 | Start the game | Back to Library, Start the game, Build again, Open folder, Details, Remove from library | Back to Library | |
| L06 | Start the game | As L05, then the section tabs, the compatibility card (read-only, skipped), Analyse, Game settings | Collapses Details, then goes to the Library | Left and Right switch section tabs |
| S01 | The theme control | Sidebar items, theme control (one stop, Left and Right choose), automatic updates, Licences | Nothing | |
| S02, S03 | The section tab | Sidebar items, Builds, Build tools, then the list or the cards | Nothing | On Builds: the job list (Up and Down), Copy details, Stop |

The compatibility levels, evidence and identity inside Details are read-only and are not tab stops; screen readers read them as a list (plan section 6.9 for the live region rule).

## 5. The 1280 by 720 check (`TASK-597`)

Every screen was exported at 1280 by 720 in light mode and looked at (`small-1280x720/`). The sidebar keeps its 248 px, the reading column keeps `size/flow-width` (760 px) and fits in the 1032 px that remain. What changes:

| Screen | Change at 1280 by 720 |
| --- | --- |
| Home screens | The gaps between the steps shrink from `space/6` to `space/3`, the line under the title is hidden (the numbered steps say the same), the drop zone is 48 px lower than `size/drop-zone-height`, and the found panel puts the console badge on the line of the sentence. Every Home state then fits, including the two with a notice (F06, F08) and the one with the target list open (F16). The longest state (F13 with Details open) shows the error code and the last two log lines only; the step list stays reachable from Details of the sidebar |
| F09, F10, F11 | The game line under the title is hidden, because the step list needs the height |
| L01 | Four tiles per row instead of seven; the view scrolls, so the last visible row is cut by the viewport, not by a layout fault |
| L02 | Nine rows; the list scrolls |
| L06 | The "Last build" card is hidden and the page scrolls; the compatibility card narrows and keeps one line per level |
| Toolbar | The search field narrows from 280 to 220 px |
| Text size | Unchanged. Type does not shrink. At 200 percent text the columns reflow instead (not tested, EPIC-018) |

## 6. Copy deck (`TASK-598`)

Every string of the flow, in plain English, one table per group of screens. The text comes from `docs/design/tools/copy_b2.py`, from which the screens are drawn and this deck is written (`python -I docs/design/tools/gen_copy_deck.py`; with `--check` it fails when this file differs from the source).

- The key is the stable name the localisation epic (EPIC-018) will use. Portuguese is left to that epic: it adds a column here and a catalogue in the application. Nothing here is translated.
- A word in braces is filled by the application.
- Rules the check enforces on the main path (every group except "Behind Details"): no error code, no compatibility level, no word about evidence, engine or stage, and no sentence that says a game plays. "Build tools" is the plain name of what the plan calls the engine and the toolchain.
- The failure catalogue of `docs/plans/025-simple-build-flow.md` section 6.7 (one plain sentence per error code) is unchanged and stays there. This deck covers what the screens draw and the states that reuse a drawn component.
- The folder `Documents\Built games` and the game names are samples of the drawn screens, not strings of the application.

<!-- copy-deck:start -->

### 6.1 Shell

Screens: every screen.

| Key | English text |
| --- | --- |
| `nav.home` | Home |
| `nav.library` | Library |
| `nav.settings` | Settings |
| `nav.details` | Details |
| `status.tools_ready` | Build tools ready |
| `status.tools_missing` | Build tools not downloaded yet |
| `status.offline` | Offline |

### 6.2 Home and the three steps

Screens: F01 to F18.

| Key | English text |
| --- | --- |
| `home.welcome` | Welcome to REFORGEON |
| `home.welcome_text` | Build a game from a disc you own, on this computer. REFORGEON never downloads games and never changes your disc image. |
| `home.title` | Build a game from your disc |
| `home.lead` | Three steps: choose your disc, choose a folder, press Build. |
| `step.disc` | Choose your game disc |
| `step.folder` | Choose where to save the game |
| `step.build` | Build |
| `folder.chosen` | Documents\Built games |
| `target.label` | Build for |
| `target.value` | This computer |
| `target.change` | Change |
| `build.button` | Build |
| `build.reason` | Choose a disc and a folder to continue. |
| `build.reason_folder` | Choose a folder to continue. |
| `build.ready` | Ready to build. |

### 6.3 Drop zone

Screens: F01, F02, F06, F17.

| Key | English text |
| --- | --- |
| `zone.title` | Drop your disc image here |
| `zone.sub` | or click to choose one |
| `zone.hint` | A disc image is a file copy of a game disc, usually ending in .iso or .chd. Use only discs you own. |
| `zone.over` | Drop the file to use it. |
| `zone.wrong` | This is not a disc image. |
| `zone.wrong_sub` | Drop a .iso or .chd file. |

### 6.4 Checking and recognised

Screens: F03, F04, F05.

| Key | English text |
| --- | --- |
| `check.title` | Checking the disc... |
| `check.file` | game-disc.iso |
| `check.stop` | Stop |
| `found.title` | Found a {console} game. |
| `found.facts` | Size: 4.2 GB. |
| `found.name` | Game Title 03 |
| `found.change` | Choose another disc |
| `check.game` | Checking the game... |
| `read.title` | Reading your disc... |

### 6.5 Notices of the flow

Screens: F06, F07, F08, F17 and step 1 or 2.

| Key | English text |
| --- | --- |
| `unavailable.title` | Building is not available on this computer |
| `unavailable.text` | Building games has only been tested on Windows 11 with an Intel or AMD processor, and it is not available on this computer. |
| `invalid.title` | This file cannot be used |
| `invalid.text` | REFORGEON reads .iso and .chd disc images. Choose a different file. |
| `unsupported.title` | This game cannot be built |
| `unsupported.text` | REFORGEON could not read this game's main program. The disc image may be damaged, or this game is not supported yet. Nothing was changed. |
| `unsupported.action` | Choose another disc |
| `space.title` | Not enough free space |
| `space.text` | This needs at least 9.5 GB on drive D:, and 3.1 GB is free. Free some space or choose another folder. |
| `space.action_folder` | Choose another folder |
| `space.action_again` | Check again |
| `several.text` | Only one disc can be built at a time. The first file was used. |
| `already.title` | This disc is already in your library |
| `already.text` | Using it as it is. |
| `already.built` | You already built this game. Building again saves a new copy. |
| `relocated.text` | This disc was found in a new place. Your library now uses this file. |
| `samegame.title` | A different image of this game is already in your library |
| `samegame.text` | Choose that image, or remove the old one in the Library first. |
| `picker.open` | Choose in the window that opened. |
| `folder.notfound` | That folder does not exist. Choose another folder. |
| `folder.notlocal` | Choose a folder on a drive of this computer. Network and device paths are not supported. |
| `folder.synced_title` | This folder is synced online |
| `folder.synced_text` | The saved game would be uploaded to your OneDrive. You can choose another folder. |
| `folder.taken` | Another program created a folder with the same name at the same moment. Nothing was replaced. Try again. |
| `folder.drive` | This drive cannot hold files this large. Choose a drive formatted as NTFS or exFAT. Nothing was added. |
| `folder.notwritable` | REFORGEON cannot save in that folder. Choose a folder you can write to, such as Documents. |
| `folder.toolong` | That folder path is too long. Choose a shorter one, such as a folder near the top of a drive. |
| `tools.off` | Downloads are turned off in your settings. |
| `tools.unknown` | This version of REFORGEON does not know the build tools it is set to use. Update REFORGEON and try again. |

### 6.6 Building and saving

Screens: F09, F10, F11, F18.

| Key | English text |
| --- | --- |
| `saving.title` | Saving to your folder... |
| `saving.line` | Saving: {done} of {total} |
| `saving.note` | Do not remove the drive. |
| `building.title` | Building the game |
| `building.step` | Step {n} of 6: {name} |
| `building.elapsed` | Time so far: {time} |
| `building.note` | This can take a long time. Keep this window open. |
| `building.stop` | Stop |
| `step.1` | Reading the disc files |
| `step.2` | Finding the game's main program |
| `step.3` | Converting the game's program |
| `step.4` | Searching for more program parts |
| `step.5` | Converting more program parts |
| `step.6` | Building the program |
| `stop.title` | Stop the build? |
| `stop.text` | The work done so far is discarded. Downloaded build tools are kept. |
| `stop.keep` | Keep building |
| `stop.stop` | Stop |

### 6.7 How it ends

Screens: F12, F13, F14.

| Key | English text |
| --- | --- |
| `finished.nostart` | No start file was made, because the data folder of REFORGEON has a name this version cannot use safely. Start the game from REFORGEON. |
| `finished.leftover` | A temporary folder named {name} from an earlier stopped build is in this folder. It is safe to delete it. |
| `finished.run_failed` | The game stopped with an error. Open Details to see what was reported. |
| `cancelled.leftover` | A temporary folder named {name} could not be removed. It is safe to delete it. |
| `cancelled.title` | Stopped |
| `cancelled.text` | Nothing was added to your folder. |
| `cancelled.action` | Build again |
| `failed.title` | The build did not finish |
| `failed.text` | The build stopped with an error. This disc may not be supported yet. Open Details to see what the build tools reported. |
| `failed.retry` | Try again |
| `failed.details` | Details |
| `failed.copy` | Copy details |
| `finished.title` | The build finished |
| `finished.text` | The build tools reported no errors. Whether the game starts and plays correctly has not been checked. If it does not start, open Details. |
| `finished.saved` | Saved in |
| `finished.size` | Size |
| `finished.time` | Time |
| `finished.limits` | This folder works only on this computer, and only while REFORGEON and its data are still installed here. It is made from your own disc and is for your use only: please do not share it. Saves made from this folder are kept apart from the saves REFORGEON keeps. |
| `finished.open` | Open folder |
| `finished.start` | Start the game |
| `finished.start_note` | Start the game starts it from REFORGEON, with the saves REFORGEON keeps. |
| `finished.another` | Build another |

### 6.8 Behind Details

Screens: F13, L06, S02, S03.

| Key | English text |
| --- | --- |
| `details.label` | Details |
| `details.code` | Error code |
| `details.title` | Details |
| `details.tab.builds` | Builds |
| `details.tab.tools` | Build tools |
| `details.tools_state` | Ready |
| `details.tools_ref` | Reference 3f2a9c1 |

### 6.9 Offline, download and preparing

Screens: F15, E01, E02, E03.

| Key | English text |
| --- | --- |
| `consent.once` | Download this time and build |
| `offline.title` | Build tools cannot be downloaded |
| `offline.text` | REFORGEON was started in offline mode, so it cannot download its build tools. Start it again without the offline option. |
| `offline.ok` | OK |
| `consent.title` | Download needed |
| `consent.text` | REFORGEON needs to download its build tools before it can build a game. This happens once. |
| `consent.size` | Download size: 361 MB. Disk space used afterwards: about 2.2 GB. |
| `consent.hosts` | Files come from `github.com`, `www.python.org` and `frippery.org`; GitHub files come from GitHub's own download servers. Each file is checked before it is used. Those servers can see your internet address, like any download. Nothing about you or your games is sent. |
| `consent.list` | What will be downloaded |
| `consent.go` | Download and build |
| `consent.no` | Not now |
| `prepare.title` | Getting ready (first time only) |
| `prepare.line` | Downloading build tools: {done} of {total} files, {size_done} of {size_total} |
| `prepare.next` | Then: unpacking build tools, checking build tools |
| `prepare.note` | You can stop at any time. Files already downloaded are kept. |
| `prepare.stop` | Stop |

### 6.10 Target picker

Screens: F16.

| Key | English text |
| --- | --- |
| `target.title` | Build for |
| `target.computer` | This computer |
| `target.computer_detail` | Build here and play on this computer |
| `target.android` | Android |
| `target.android_detail` | Not available yet |

### 6.11 Key file

Screens: E04, E05.

| Key | English text |
| --- | --- |
| `key.ok_title` | Key file found |
| `key.title` | A key file is needed for this disc |
| `key.text` | PlayStation Portable discs are protected. To build this game, REFORGEON needs a key file that you provide. The project cannot provide this file and does not say where to get it. |
| `key.place` | Put the file in the REFORGEON keys folder, then press Check again. |
| `key.private` | Your key file stays on this computer. REFORGEON never uploads it and never writes it to a log. |
| `key.open` | Open the keys folder |
| `key.again` | Check again |
| `key.cancel` | Cancel |
| `key.missing_title` | The key file was not found yet |
| `key.missing_text` | Put the file in the keys folder, then press Check again. |

### 6.12 Library

Screens: L01 to L04.

| Key | English text |
| --- | --- |
| `library.title` | Library |
| `library.count` | {n} games |
| `library.search` | Search by name |
| `library.sort` | Sort: Name |
| `library.add` | Build a game |
| `library.all` | All consoles |
| `library.grid` | Grid |
| `library.list` | List |
| `library.empty_title` | Your library is empty |
| `library.empty_text` | Games you build appear here. |
| `library.loading` | Loading your library... |
| `library.col_title` | Title |
| `library.col_console` | Console |
| `library.col_status` | Status |
| `library.col_played` | Last played |
| `tray.text` | Building Game Title 03. Step 3 of 6: Converting the game's program. Time so far: 4:12 |
| `tray.show` | Show |
| `status.built` | Built |
| `status.imported` | Not built yet |
| `status.building` | Building |
| `status.failed` | Build failed |
| `status.checking` | Checking |
| `status.unsupported` | Not supported yet |
| `status.update` | Update available |

### 6.13 Game page

Screens: L05, L06.

| Key | English text |
| --- | --- |
| `game.back` | Library |
| `game.start` | Start the game |
| `game.again` | Build again |
| `game.folder` | Open folder |
| `game.remove` | Remove from library |
| `game.note` | Start the game starts it from REFORGEON, with the saves REFORGEON keeps. Whether it plays correctly has not been checked. |
| `game.last` | Last build |
| `game.last_text` | Built on 2026-11-26. Size: 412 MB. Time: 6 min 12 s. |
| `game.tab.overview` | Overview |
| `game.tab.builds` | Builds |
| `game.tab.saves` | Saves |
| `game.tab.patches` | Patches |
| `game.tab.mods` | Mods |
| `game.tab.reports` | Reports |
| `game.analyse` | Analyse |
| `game.settings` | Game settings |

### 6.14 Settings

Screens: S01.

| Key | English text |
| --- | --- |
| `settings.title` | Settings |
| `settings.appearance` | Appearance |
| `settings.theme` | Theme |
| `settings.theme_text` | System follows the light or dark setting of this computer. |
| `settings.theme_system` | System |
| `settings.theme_light` | Light |
| `settings.theme_dark` | Dark |
| `settings.theme_contrast` | High contrast |
| `settings.updates` | Updates |
| `settings.auto` | Check for updates automatically |
| `settings.auto_text` | Off by default. REFORGEON never installs anything without asking. |
| `settings.about` | About |
| `settings.version` | REFORGEON 0.7.0 |
| `settings.licence` | REFORGEON is free software under the GNU General Public License version 3. |
| `settings.licences` | Licences |

<!-- copy-deck:end -->
