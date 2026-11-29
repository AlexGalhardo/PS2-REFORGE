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
