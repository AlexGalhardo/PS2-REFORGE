# Launcher reference study

Consulted on 2026-11-28. Text sources only: no screenshots, logos or cover art were downloaded or reused. Each finding is marked **read** (the page was opened and the statement is on it), **snippet** (only a search-result summary was available) or **inference** (our reading, not a source statement). This is design input for the GUI design gate, not a decision.

## Summary

- Twelve products were studied; ten have at least one source that was opened and read (Playnite, LaunchBox and Big Box, RetroArch Ozone, PCSX2, Ship of Harkinian, Zelda 64: Recompiled, ES-DE, Pegasus, GOG Galaxy 2.0, Heroic). Steam Big Picture and RPCS3 rest on encyclopaedia and snippet-level sources.
- Five patterns recur: a desktop mode plus a controller or TV mode; filter, list and detail arranged as columns; grid, list and details views of one library; a fixed confirm/back button grammar with on-screen prompts; and compatibility expressed as a word, not only a colour.
- The two recompilation front ends closest to this project (Zelda 64: Recompiled, Ship of Harkinian) ask for the user's own copy on first run, but document nothing about build progress or compatibility. That is the gap this launcher fills.
- Accessibility is barely documented anywhere. Ship of Harkinian's text-to-speech toggle is the only documented feature, so our own requirements (NFR-A11Y-001 to 005, FR-INPUT-001 to 006) carry the weight.
- Twelve principles for the launcher follow at the end; the three models in `launcher-models.md` are scored against them.

## Products

### 1. Steam Big Picture (Steam Deck interface, 2023)

- A "10-foot user interface" for televisions that works "with a gamepad or with a keyboard and mouse" (read, Wikipedia).
- Since its February 2023 release the mode "mimics the Steam Deck interface" and is "easily navigable with either a controller or mouse" (read, Wikipedia).
- A single controller button opens a global menu of destinations (Store, Library, Downloads) in place of the old tab system (snippet, Windows Central).
- Borrow: one global menu button that always reaches every destination; downloads as a destination in their own right.
- Avoid: keeping a legacy mode alive in parallel (`-oldbigpicture`, snippet). Two UIs split users and testing (inference).
- Sources: <https://en.wikipedia.org/wiki/Steam_(service)> (read); <https://www.windowscentral.com/gaming/pc-gaming/valve-is-finally-replacing-big-picture-mode-on-desktops-with-the-steam-deck-ui> (snippet).

### 2. Playnite (desktop and fullscreen modes)

- Two modes: Desktop for keyboard and mouse (more configurable) and Fullscreen for controllers. The controller works only in Fullscreen. F11 switches modes (read, manual).
- The Fullscreen layout has three areas: a top bar with filter presets and settings (bumpers switch presets), a filter panel and the library (read).
- A fixed button (A by default) opens the details view. Button mapping cannot be customised until Playnite 11 (read).
- Desktop and Fullscreen have separate themes, installed as add-ons (read).
- Borrow: filter presets that the bumpers cycle through; a button grammar that stays fixed across screens.
- Avoid: limiting the controller to one mode, and controller buttons that cannot be remapped.
- Sources: <https://api.playnite.link/docs/manual/gettingStarted/playniteFullscreenMode.html>; <https://github.com/JosefNemec/Playnite>.

### 3. LaunchBox and Big Box

- Big Box is the TV, arcade-cabinet and handheld interface, built for gamepads and arcade controls (read, product page).
- The library has grid, list and details views, with badges, image types and custom fields (read).
- Fields are editable per game, and user edits are protected from database updates (read).
- Themes come from the community. Full-screen Big Box is a paid feature (read).
- Borrow: switchable grid, list and details views of one library; user edits (here, display name and local cover) that are never overwritten.
- Avoid: putting the controller experience behind a paywall (inference about how users perceive it).
- Source: <https://www.launchbox-app.com/about/big-box>.

### 4. RetroArch (Ozone; XMB not opened)

- Ozone places categories and playlists in a left column, the content to the right, and sometimes a third column (read; an official guide and a mirror disagree on details).
- "Collapse the Sidebar" hides the labels. A accepts, B goes back, the D-pad scrolls; on the keyboard S or `/` opens search and F1 the quick menu (read).
- Thumbnails sit in a right side panel, and a secondary thumbnail is available. Several colour themes exist (read).
- No accessibility options are documented in the guide (read: absence).
- Borrow: `/` for search; a collapsible left column; a fixed accept/back grammar.
- Avoid: accessibility that is not documented, which leaves users guessing (gap, not a proven defect).
- Source: <https://docs.libretro.com/guides/ozone>.

### 5. PCSX2 (Qt interface)

- The Qt interface has a cover grid (View > Game Grid) and a traditional list, a dark mode and a toolbar (snippet, PC Gamer).
- The README cites a public compatibility list of more than 2,500 titles (read). No big-picture mode or in-list compatibility column was confirmed.
- Borrow: the cover grid as the default view of a disc library, with the list one toggle away.
- Avoid: copying anything here without checking it in the application, since the UI details are unconfirmed.
- Sources: <https://github.com/PCSX2/pcsx2> (read); <https://pcsx2.net/docs/> (read, no UI detail); <https://www.pcgamer.com/uk/ps2-emulator-pcsx2-gets-a-user-friendly-ui-at-last/> (snippet).

### 6. RPCS3

- Public compatibility categories: Playable, Ingame, Intro, Loadable, Nothing (snippet, Notebookcheck). Wikipedia confirms the "playable" class and about 80 percent of titles in it (read).
- The official compatibility page refused automated access (HTTP 403), so the list colours were not verified.
- Borrow: a small, ordered vocabulary of compatibility words that users learn once. Our C0 to C9 ladder plays the same role with evidence attached.
- Avoid: keeping compatibility on a website outside the launcher, which forces the user to leave the app (inference).
- Sources: <https://en.wikipedia.org/wiki/RPCS3> (read); <https://www.notebookcheck.net/RPCS3-PlayStation-3-emulator-can-now-boot-every-PS3-game.574488.0.html> (snippet).

### 7. Ship of Harkinian (2Ship2Harkinian not opened)

- On first run it asks for the user's legitimate ROM (Linux) or generates its asset archive automatically (macOS) (read).
- Escape opens the menu, F5 to F7 handle save states and F11 toggles full screen. F9 toggles text-to-speech, the only documented accessibility feature (read).
- Borrow: a first run that asks for the user's own copy and says what will happen to it.
- Avoid: keyboard-only shortcuts for core actions; controller mapping is documented in a separate file (read).
- Source: <https://github.com/HarbourMasters/Shipwright>.

### 8. Zelda 64: Recompiled (RmlUi launcher)

- The closest analogue to this project: it recompiles from "your copy" of the game (read).
- RmlUi is used for "menus and launcher". "The menus can all be used with mouse, controller, or keyboard" (read).
- A mods menu ("Install Mods", toggles) sits beside the settings. A portable mode works through `portable.txt` (read).
- Borrow: one UI fully usable with mouse, controller and keyboard; the first run framed as "provide your copy".
- Avoid: the README says nothing about build status, compatibility or progress. Our launcher has to design those itself (inference about the gap).
- Source: <https://github.com/Mr-Wiseguy/Zelda64Recomp>.

### 9. ES-DE (EmulationStation Desktop Edition)

- Full controller support, deeply customisable themes with an in-app theme downloader, and a built-in scraper for images, video and manuals (read).
- It has a System view and a Gamelist view (read; described only through screenshots).
- Accessibility is not mentioned (read: absence).
- Borrow: theme packages that change art and layout but not behaviour.
- Avoid: a scraper that downloads art. This project must not download cover art (FR-LIB-008).
- Source: <https://es-de.org/>.

### 10. Pegasus Frontend

- Themes can change any element and include animation, 3D scenes and shaders. It reads EmulationStation metadata (read).
- Controller use, collections and accessibility are not covered on the official page (read: absence).
- Borrow: keeping themes (art, layout) separate from logic, which is the token approach used here.
- Avoid: total theme freedom with no legibility guard-rails such as contrast or focus (inference).
- Source: <https://pegasus-frontend.org/>.

### 11. GOG Galaxy 2.0

- "Organize your games across platforms into one functional and beautiful library", with statistics and editable metadata per game (read, marketing page).
- Views are driven by filters, sorting and tags (read). Controller and accessibility are not covered.
- Borrow: filters and tags as the backbone of the library, with game state and compatibility as first-class filters here.
- Avoid: drawing UI conclusions from marketing copy (a limitation of the source).
- Source: <https://www.gog.com/galaxy>.

### 12. Heroic Games Launcher

- An Electron, React and TypeScript launcher for Linux, Windows and macOS, serving the Epic, GOG and Amazon stores (read).
- It has user-defined categories, a download queue, customisable themes, and on Linux shows ProtonDB and Steam Deck compatibility in the app (read).
- Controller support and library views are not documented in the README (read: absence).
- Borrow: a visible job queue (downloads there, builds here) and compatibility information inside the app.
- Avoid: running games through a compatibility layer without explaining it. Our equivalent is the run-time fallback: a game reached only through a fallback is never shown as C3 or above (shared definitions, section 5).
- Source: <https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher>.

## Cross-cutting patterns

1. Desktop mode plus a controller or TV mode (Playnite, LaunchBox, Steam, Ozone). Restricting the controller to one mode is a recurring mistake.
2. Filters, list and detail as columns (Playnite Fullscreen, Ozone). The layout works well with a D-pad because each column is one focus group.
3. Grid, list and details views of the same library (LaunchBox, PCSX2): the grid helps recognition, the list helps comparison.
4. A fixed button grammar with on-screen prompts (Playnite's A for details, Ozone's A and B). Remapping is expected.
5. Compatibility as words (RPCS3). Colour alone fails users with colour-vision deficiency and fails NFR-A11Y-002.

## Principles for this launcher

| # | Principle | Grounded in | Project requirement |
| --- | --- | --- | --- |
| P1 | **The user's own discs, nothing else.** No shipped or downloaded art. Covers are neutral generated placeholders or a local image the user chooses. First run says this plainly. | ES-DE and LaunchBox scrapers (avoid); Zelda 64: Recompiled and Ship of Harkinian first run (borrow) | FR-LIB-008, FR-LIB-011, FR-IMPORT-003 |
| P2 | **Compatibility is text first.** Every level shows its code (C0 to C9), its name and a group glyph; colour is the third cue. The detail view shows the evidence behind each level. | RPCS3 vocabulary; pattern 5 | FR-COMPAT-010, NFR-A11Y-002 |
| P3 | **One UI, three inputs.** Every screen works with keyboard, gamepad and mouse in the same mode. Device-specific modes are a presentation choice, not a capability split. | Zelda 64: Recompiled (borrow); Playnite controller-only fullscreen (avoid) | FR-INPUT-001, FR-INPUT-002 |
| P4 | **Visible, predictable focus.** A focus ring of at least 3:1 contrast with an offset gap, never trapped. Back or Escape always closes the topmost layer. | Ozone and Playnite button grammar | FR-INPUT-001, FR-INPUT-003 |
| P5 | **Prompts follow the device.** Button and key hints switch when the last input device changes, without moving focus. | Steam, Playnite | FR-INPUT-005, FR-INPUT-006 |
| P6 | **Jobs are first class and never block.** Build, analyse, report and engine prepare jobs run in a queue that stays visible (tray, status line or tab), show the six stages, and can be cancelled or sent to the background. | Heroic download queue, Steam downloads | FR-RECOMP-009, FR-RUN-003 |
| P7 | **Honest system status, always on screen.** Engine prepared or not, pinned reference, offline mode and running jobs are visible from every screen. | Inference from the offline and engine contract | FR-VISION-009, `--offline`, `engine status` |
| P8 | **Consent before network.** The only download (pinned toolchain) is explained, listed artifact by artifact with SHA-256 results, and starts only after the user agrees. Offline mode is one switch away. | Project requirement; Heroic queue for the presentation | FR-LIB-011, NFR-PRIV |
| P9 | **Grid for recognition, list for comparison.** One library, two densities, a single toggle (G or a view switch) that keeps the focused game. | LaunchBox, PCSX2 | FR-LIB-006 |
| P10 | **Filters as presets.** State and compatibility filters are one press away (bumpers or chips), with counts. | Playnite presets | FR-LIB-006 |
| P11 | **Themes are tokens, not free-for-all.** Every theme ships light or dark plus high contrast. Contrast is checked by script, and reduced motion zeroes every duration. | Pegasus (avoid unbounded themes), Ozone colour themes | NFR-A11Y-002, NFR-A11Y-004, `ui.theme` |
| P12 | **Scales from handheld to TV.** Layouts hold at 1280 by 720 and at 200 percent text without clipping, by reflowing columns rather than shrinking type. | Steam Deck interface lineage | NFR-A11Y-003 |

## Not verified

- Steam Big Picture details beyond the encyclopaedia text (the help page returned only site chrome).
- RPCS3 list colours and in-app compatibility column (official page HTTP 403).
- PCSX2 Qt big-picture mode (none found) and its grid behaviour.
- RetroArch XMB (guide not opened). 2Ship2Harkinian launcher (not opened).

## In-game menu (F1)

Consulted on 2026-11-28 for EPIC-021 (the settings menu opened with F1 during play). The same marking applies: **read**, **snippet**, **inference**. No screenshots were used.

### Products

- **Ship of Harkinian and 2Ship2Harkinian (ImGui).**
  - F1 toggles a menu bar (read, 2Ship2Harkinian README), and the Shipwright README lists a menu toggle key (read).
  - The menus include Settings, Enhancements and Controller (snippet). An option, "Menubar Controller Navigation", lets the D-pad move and A select, and a tooltip warns that game input is disabled while the menu bar is visible (snippet, source mirror).
  - Some settings, such as the graphics backend, need a restart (snippet).
  - Borrow: gamepad navigation of the menu, with an explicit statement that game input is captured.
  - Avoid: mixing restart-only options with live ones without marking them.
  - Sources: <https://github.com/HarbourMasters/2ship2harkinian>, <https://github.com/HarbourMasters/Shipwright> (read).
- **Zelda 64: Recompiled (RmlUi).**
  - The menus work "with mouse, controller, or keyboard" (read).
  - A derived project documents an F1 overlay with General, Graphics, Controls and Audio tabs. Graphics changes are staged until Apply, Discard reverts them, and closing with pending changes asks first (read, fork README; that the official project shares this is an inference).
  - Borrow: tabs by topic; Apply and Discard for changes that are costly to apply.
  - Avoid: hotkeys that behave differently with the menu open and closed.
  - Sources: <https://github.com/Zelda64Recomp/Zelda64Recomp>, <https://github.com/fliperama86/cvlod_recomp/blob/master/README.md> (read).
- **sm64ex and Render96.**
  - An Options menu inside the pause menu includes button remapping. A cheats menu is reached with a command-line flag or by pressing L three times (read, sm64ex README).
  - The Render96 README covers only installation (read).
  - Borrow: settings reached from pause.
  - Avoid: hidden gestures nobody can discover.
  - Sources: <https://github.com/sm64pc/sm64ex>, <https://github.com/Render96/Render96ex>.
- **Perfect Dark port.**
  - The frame rate is controlled by VSync or `Video.FramerateLimit`, there is an uncapped-tickrate option, and controls are rebindable in `pd.ini`. Menu and overlay are not described (read).
  - Borrow: show the config key name for power users.
  - Avoid: essential settings available only in a file.
  - Source: <https://github.com/fgsfdsfgs/perfect_dark>.
- **PCSX2.** The OSD and performance overlay options could not be confirmed. The docs pages opened do not describe them, and the wiki refused automated access (HTTP 403). Sources: <https://pcsx2.net/docs/>, <https://pcsx2.net/docs/configuration/general>.
- **RPCS3.**
  - The performance overlay has detail levels and a frame-time graph, settings are per game, and a toggle hotkey has been requested (snippet, issue tracker).
  - A handheld-oriented UI turns the overlay on through Start + Select (snippet).
  - Sources: <https://github.com/RPCS3/rpcs3/issues/9153>, <https://www.pcgamer.com/hardware/handheld-gaming-pcs/playstation-3-emulator-gets-shiny-new-ui-for-handheld-pcs-like-the-steam-deck> (snippets).
- **Dolphin.**
  - On-Screen Display statistics (speed, FPS and VPS, frame time, graph) sit behind one "Show Statistics" switch, and their position is not configurable (snippets, bug tracker).
  - Borrow: show FPS next to VPS, so emulation speed is separated from dropped frames.
  - Sources: <https://bugs.dolphin-emu.org/issues/13335>, <https://bugs.dolphin-emu.org/issues/13951> (snippets).
- **MangoHud.**
  - Options include `fps`, `frame_timing`, `dynamic_frame_timing` (graph scales to min and max), `position` (eight positions, default top-left), `offset_x/y`, `fps_limit` (a list, 0 means unlimited), `background_alpha`, `alpha`, `font_size`, `font_scale` and `hud_compact`.
  - Hotkeys are `toggle_hud` Shift_R+F12, `toggle_fps_limit` Shift_L+F1, `toggle_hud_position` Shift_R+F11 and `reset_fps_metrics` (read).
  - Borrow: corner positions, an FPS-cap list with an explicit "unlimited", background opacity and font scale as settings.
  - Avoid: modifier + F-key chords that can collide with game input (inference).
  - Source: <https://github.com/flightlessmango/MangoHud>.
- **Steam overlay performance monitor.**
  - Set to Off or a corner. Detail levels range from FPS only to a panel with CPU, GPU, VRAM, temperature and generated frames, with contrast, saturation and background-opacity options. Big Picture has its own overlay-level control, top-left by default (snippets; the support page refused access).
  - Borrow: progressive detail levels.
  - Avoid: two places to configure the same overlay.
  - Sources: <https://www.tomshardware.com/pc-components/gpus/how-to-use-steams-in-game-performance-monitor-to-display-real-fps-with-dlss-or-fsr-frame-generation-active>, <https://www.neowin.net/news/steam-overlays-fps-counter-gets-major-upgrade-to-show-cpu-and-vram-usage-temps-and-more/> (snippets).

### Patterns

1. A dedicated key opens the menu (F1 or Escape), separate from overlay hotkeys. A gamepad chord (Back, or Start + Select) does the same on controllers.
2. The HUD sits in a preset corner, top-left by default, with background opacity and scale as settings.
3. Detail levels are progressive: FPS, then frame time and graph, then hardware sensors.
4. The frame-time graph scales to recent min and max, and spikes stand out. FPS and VPS together separate speed from drops.
5. While the menu is open, game input is captured and the user is told so. Costly changes (backend, resolution) are staged or marked "applies after reload". No opened source states whether the game pauses on open; for a recompiled single-player game we treat pause as the default (inference).

### Principles for the F1 menu

| # | Principle | Grounded in |
| --- | --- | --- |
| F1-P1 | One key, one chord, always: F1 and a gamepad chord the game does not use, both shown in a first-launch hint | Pattern 1; Ship of Harkinian |
| F1-P2 | Opening pauses the game and captures all input; closing restores both. The state is always labelled "Paused" | Pattern 5; Ship of Harkinian tooltip |
| F1-P3 | Legible over any frame: an opaque-enough panel and a scrim, with a measured worst case over white and black pixels | MangoHud and Steam background opacity |
| F1-P4 | Live where cheap, marked where costly: HUD and volume apply at once; internal resolution says "applies after a short reload" | Zelda 64: Recompiled staging; Ship of Harkinian restart options |
| F1-P5 | Unavailable options stay visible, disabled, with the reason (DLSS without an RTX GPU, save states without engine support) | Inference from discoverability |
| F1-P6 | Progressive HUD: FPS, then frame time and graph, then full, in four corners | MangoHud, Steam, RPCS3 |
