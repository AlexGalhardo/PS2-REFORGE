# EPIC-021: In-game menu (F1 overlay)

## Summary

- Detailed plan, written on 2026-11-28 after a source survey (section 6.1). Nothing in this file is implemented.
- Goal: a menu that belongs to this project and opens with F1 (or a gamepad chord) while a built game runs: performance readout, graphics, audio, controls and system sections, in the manner of the in-game menus of other open-source recompilation and port projects. The runtime of the engine fork already has an in-game quick menu (F1 or Select then Start; resume, save, load, picture look, scale, 2D sharpening, fullscreen, key rebinding, drawn by the CPU into a panel). This epic **extends that menu**; it does not add a second one or a UI library (D-4, D-23).
- Two halves with different readiness. The **launcher half** (settings keys, an effective-settings snapshot written before launch, a validated event channel that brings changes back, CLI round trip, a fake-engine contract) needs no real engine and is startable. The **runtime half** (the quick menu inside the game window, extended) lives in the engine fork and is BLOCKED on B-1 (the owner creates the fork, EPIC-016); the fork's current state was surveyed on 2026-11-28 (section 6.1a).
- Honest scope of "modern optimisations": internal resolution scale, spatial upscaling (FSR 1 class), frame cap, vsync, frame pacing, window modes and filters are realistic. DLSS, XeSS, FSR 2 and FSR 3 are not: they need per-frame motion vectors and depth that a PS2 renderer does not have, and the DLSS SDK licence forbids use that makes the SDK subject to an open-source licence (whether that applies depends on how the runtime is licensed and distributed, D-9; the technical reason alone is sufficient). A real "minimum FPS" cannot be forced; it is delivered as a dynamic resolution target and a warning (section 6.2).
- Twenty tasks in the block `TASK-370` to `TASK-389`: fifteen startable (`TASK-370` to `TASK-384`) and five BLOCKED runtime tasks (`TASK-385` to `TASK-389`); no identifier is left reserved.
- Keys, the event channel, the snapshot file and an SDD-030 change are proposals in section 6.4; they shall be added to `docs/sdds/000-shared-definitions.md` and `docs/sdds/030-engine-adapter.md` before `TASK-370`.
- The runtime's output is untrusted (a guest can print any text), so the event channel is authenticated: stdout only, a reserved prefix and a per-run random token (D-3). Only per-game settings can be changed from the runtime (D-17).
- Note of 2026-11-28: the launcher half of this plan is unchanged by EPIC-026. `TASK-385` to `TASK-389` may move to `engine/` after Delivery 1 of EPIC-026, if this plan and its scope are updated first.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-021` |
| Name | In-game menu (F1 overlay) |
| Phase | 2 Universal Launcher MVP (launcher half), 5 Modern Runtime (runtime half) |
| Milestone | After M2 (planned `v0.5.0`, planning label); runtime half has no milestone until B-1 is resolved |
| Priority | P2 |
| Size | L (launcher half M, runtime half M to L) |
| Owner role | Senior, Rust systems (launcher half); Senior, runtime and C++ (runtime half) |
| Status | `TODO` (launcher half waits for the section 6.4 additions; runtime half `BLOCKED` on B-1) |
| Depends on | `EPIC-009` (settings store and registry, integrated), `EPIC-004` (engine adapter, integrated), `EPIC-005` (CLI, integrated), `EPIC-007` (core, jobs, integrated); runtime half: `EPIC-016` (fork, B-1); linked, not blocking: `EPIC-013` (controls), `EPIC-018` (accessibility), `EPIC-008` (GUI settings screens) |
| Crates touched | `crates/reforgeon-core/`, `crates/reforgeon-engine/` (request field and fake engine), `crates/reforgeon-cli/` (tests only); runtime half: the engine fork repository |
| Branch | `epic/021-in-game-menu` from the active release branch |
| Target release | planned `v0.5.0` for the launcher half; runtime half not assigned |
| Wave | To be set by the orchestrator |
| Task identifier block | `TASK-370` to `TASK-389` (all twenty used). The roadmap hands `TASK-210` upward in blocks of 20 to epics 008, 012, 013 and 015 to 020 (eight blocks, `TASK-210` to `TASK-369`); this block is the next one after them |

## 2. Objective

After the launcher half, every setting the menu shows has a registered key with type, range, default and scope; `reforgeon config set video.fps_limit 120` and its per-game form validate and round trip; before a run the core writes a versioned snapshot of the effective values for the runtime to read; the runtime can send setting changes back as JSON Lines events that the core validates (type, range, key, rate and size) and persists to the global or per-game file, with the core as the only writer; and a fake engine proves the whole handshake including hostile input. After the runtime half (BLOCKED), pressing F1 in a running game opens the menu, pauses the game by default, and every section changes its setting live or says that a restart is needed.

## 3. Value

Players of recompiled PS2 games expect what other recompilation projects ship: a menu in the game window for frame rate, resolution, window mode and volume, without leaving the game (survey, section 6.1). It also moves requirement `FR-RUN-004` (settings reach the engine) from three keys to a coherent set and gives the GUI settings screens of EPIC-008 and EPIC-018 one registry to render. The launcher half is useful even before the fork exists: the keys and the contract are the part most likely to be gotten wrong late.

## 4. Requirements covered

### 4.1 Closed or partly closed by this epic

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-RUN-004` (remainder) | The effective values reach the runtime through the snapshot (launcher half); applying them is the runtime half | ADR-0002, ADR-0008 | SDD-030, SDD-040 |
| `FR-SET-001` to `FR-SET-004` (new keys) | New keys follow the registry, validation, precedence and per-game rules unchanged | none | SDD-000 |
| `FR-RUN-009` (partly) | The menu can show the frame-time figures that the run record already stores; no new record field | ADR-0004 | SDD-030 |
| `NFR-PRIV-001` | No telemetry, no network access from the overlay (section 10) | ADR-0004 | SDD-030 |
| `NFR-A11Y-001` to `NFR-A11Y-004` (overlay part) | Scale, contrast, reduced motion, keyboard and gamepad navigation (section 6.7) | none | none |

### 4.2 Proposed new requirements (for `docs/prds/`, added by the orchestrator)

| Proposed id | Text |
| --- | --- |
| `FR-RUN-011` | The runtime shall open an in-game menu on a configurable key (default F1) and a configurable gamepad chord, and shall close it on the same input or on cancel. |
| `FR-RUN-012` | The in-game menu shall show a performance readout (frame rate, frame time graph) and shall change frame cap, vsync, window mode, internal resolution scale, aspect ratio, upscaling filter, texture filtering, anti-aliasing and volume, each setting live or marked as needing a restart. |
| `FR-RUN-013` | Setting changes made in the menu shall be persisted by the launcher core through the same registry and validation as `config set`, never by the runtime writing settings files. |
| `FR-RUN-014` | The runtime shall make no network connection and send no telemetry from the menu or the performance readout. |

### 4.3 Left to other epics or blocked

| Requirement or item | Owner or reason |
| --- | --- |
| GUI settings screens that show the same keys outside the game | EPIC-008, EPIC-018, after the GUI design gate (B-2) |
| Controller mapping and device choice (`FR-INPUT-004`) | EPIC-013; the menu links to it and shows the mapping only (section 6.3) |
| Save and load of machine state from the menu | The runtime already has quick save and load (F5, F8, `--save-state`, `--load-state`) and the quick menu already offers them. This epic shows them only under the condition of D-13; where the state files live and how the core accounts for them is a separate item (O-5) |
| Frame interpolation to a higher rate than the game logic (RT64-style) | Not scheduled: needs per-game scene knowledge (section 6.2) |

## 5. Scope and out of scope

### 5.1 In scope

- Registry keys `overlay.*`, `video.*` and `audio.*` and their validation (`TASK-370` to `TASK-375`).
- The effective-settings snapshot with its per-run token (`TASK-376`), the request field and the fake engine (`TASK-377`).
- The authenticated event channel: parser, coalescing handler and the wiring into `run` (`TASK-378` to `TASK-380`).
- CLI round trip, end-to-end handshake, hostile-input and flood tests (`TASK-381` to `TASK-384`).
- BLOCKED runtime work: toolkit decision, F1 shell with System and Controls, Performance, Graphics, Audio and the accessibility pass (`TASK-385` to `TASK-389`).

### 5.2 Out of scope

- DLSS, XeSS, FSR 2 and FSR 3 (section 6.2); neither the SDKs nor any binary of them is added.
- Frame generation and interpolation of any kind.
- Save states, rewind, fast-forward and a cheat or mod browser inside the menu (EPIC-010, 011, 012 own them).
- A menu that edits `settings.toml` directly from the runtime; the core is the only writer.
- GUI settings screens and the launcher's visual implementation (EPIC-008, EPIC-018).
- Per-game graphics fixes ("hacks") and any per-game logic: universal code only.
- Telemetry, crash upload, online lookup (forbidden by `NFR-PRIV-001`).

### 5.3 File scope

- `crates/reforgeon-core/src/settings.rs` (keys and validation), new `src/runtime_settings.rs` (snapshot and token) and `src/overlay_events.rs` (parser, coalescer, handler), `src/run.rs` (write the snapshot, attach the handler), `src/lib.rs` (declare and re-export only), `tests/settings_overlay_*.rs`, `tests/support/`.
- `crates/reforgeon-engine/src/types.rs` (`RunRequest` gains one field, `settings_snapshot`), `src/native.rs` (the run command line is built there; the run supervision uses `LogOverflow::Truncate`), `src/process.rs` (a stdout-only tap that sees each line before the log budget, D-16), `tests/support/fake_engine.rs` (new fake behaviours), `tests/overlay_*.rs`.
- `crates/reforgeon-cli/tests/` only (round trip and end-to-end); no handler change is expected because `config` is generic over the registry. A handler change is a stop condition.
- Runtime tasks (`TASK-385` to `TASK-389`) edit the engine fork repository, which is outside this repository; they are BLOCKED and have no file scope here. They are expected to touch the fork's `host/quickmenu.hpp`, `host/quickmenu.cpp` and `host/window.cpp` (the menu logic), and `runtime/src/gs/gpu/overlay.hpp` only if the present path needs a change (section 6.1a); the exact scope is set when the fork pin is recorded.
- Shared files: the root `Cargo.toml` is never edited. No dependency is added to this repository (`std`, `serde_json`, `toml` already used). `Cargo.lock` must not change; if it does, stop.
- Everything else is read-only, including `docs/`, `crates/reforgeon-disc/`, `crates/reforgeon-analysis/`.

## 6. Design

### 6.1 Survey of how other projects do it (accessed 2026-11-28)

Evidence class: **documented** (the project's own README or licence file) or **not verified** (recalled, not re-read on that date). Only documentation and licence text were read; no source code of any GPL project was read or reused (ADR-0001).

| Project | What it does | Source |
| --- | --- | --- |
| Zelda64Recomp (N64Recomp) | In-game config menu with gameplay, graphics, input and audio settings, usable with mouse, controller and keyboard; frame rate chosen with a slider in that menu (via RT64); menus built with RmlUi (MIT) with lunasvg and FreeType; warns that external frame limiters can stutter | `https://raw.githubusercontent.com/Zelda64Recomp/Zelda64Recomp/dev/README.md` |
| N64ModernRuntime | The shared runtime library of those ports; the menu is in the game project, not the runtime library | `https://raw.githubusercontent.com/N64Recomp/N64ModernRuntime/main/README.md` |
| RT64 | Renderer with arbitrary-aspect widescreen and interpolation to 60 FPS or more, stated as limited game support | `https://raw.githubusercontent.com/rt64/rt64/main/README.md` |
| 2 Ship 2 Harkinian | Key table: F1 toggles the menubar, F11 fullscreen; graphics API selectable in a Settings menu (DirectX 11, OpenGL, Metal), restart required | `https://raw.githubusercontent.com/HarbourMasters/2ship2harkinian/develop/README.md` |
| Ship of Harkinian | Key table: ESC toggles the menu, F11 fullscreen; same backend choice and restart note; built on libultraship | `https://raw.githubusercontent.com/HarbourMasters/Shipwright/develop/README.md` |
| libultraship | MIT; lists Dear ImGui (MIT) as its UI, SDL3 for windowing and input, Fast3D for display lists | `https://raw.githubusercontent.com/Kenix3/libultraship/main/README.md` |
| Perfect Dark port | 60 FPS support and experimental high frame rate up to 240 FPS, with a stated need to use vsync or `Video.FramerateLimit` above about 165 FPS because the game logic misbehaves | `https://raw.githubusercontent.com/fgsfdsfgs/perfect_dark/port/README.md` |
| sm64ex | Options menu with settings and button remapping, inside the game's own UI style | `https://raw.githubusercontent.com/sm64pc/sm64ex/nightly/README.md` |
| MangoHud | Overlay vocabulary worth matching: FPS only mode, frame-time graph, opacity, `fps_limit` with `early` or `late` limiter method, reset-metrics key; MIT | `https://raw.githubusercontent.com/flightlessmango/MangoHud/master/README.md`, licence at the same path `LICENSE` |
| PCSX2 and RPCS3 | Both are GPL emulators with an on-screen display and performance overlay (not verified in detail; only the repository READMEs and licence statements were read). They are behaviour references only, never code sources | `https://raw.githubusercontent.com/PCSX2/pcsx2/master/README.md`, `https://raw.githubusercontent.com/RPCS3/rpcs3/master/README.md` |
| Dear ImGui | MIT licence | `https://raw.githubusercontent.com/ocornut/imgui/master/LICENSE.txt` |
| RmlUi | MIT licence (copyright of RmlUi Team and contributors) | `https://raw.githubusercontent.com/mikke89/RmlUi/master/LICENSE.txt` |
| AMD FidelityFX FSR 1 | Repository licence file is the MIT permission text | `https://raw.githubusercontent.com/GPUOpen-Effects/FidelityFX-FSR/master/license.txt` |
| NVIDIA RTX SDKs licence (covers the DLSS SDK) | Grants use and distribution of SDK portions in object code inside an application with "material additional functionality"; clause 4(e) forbids any use that would make the SDK subject to an open-source licence, with copyleft examples; clause 2(c) requires distributing the SDK under terms at least as protective as this licence | `https://raw.githubusercontent.com/NVIDIA/DLSS/main/LICENSE.txt` |
| Intel XeSS SDK | Binary-only SDK under the "Intel Simplified Software License (October 2022)": redistribution of the unmodified binary with notices; no reverse engineering or modification; SR needs SM 6.4 hardware | `https://raw.githubusercontent.com/intel/xess/main/README.md`, `https://raw.githubusercontent.com/intel/xess/main/LICENSE.txt` |

What the survey shows: the common pattern is a key toggles an immediate-mode or retained-mode UI drawn by the game's own renderer on top of the final image; graphics-backend and some graphics changes need a restart; settings are stored in the application's own configuration; the menu is separate from the launcher. The same projects also show where the pattern needs care: a frame-rate cap above the game logic's rate is not free (Perfect Dark), and external limiters conflict with internal pacing (Zelda64Recomp).

### 6.1a The runtime's existing quick menu (surveyed 2026-11-28)

Source: the fork (`ps2-reforge-engine`, commit `955a125`), read by the reviewer on 2026-11-28; the host files are the engine's own and MIT. Evidence class: **read in source**, not run. Line numbers are approximate.

| Fact | Where | Consequence for this epic |
| --- | --- | --- |
| A quick menu already exists. Opening: F1, an optional extra key from `keys.ini` (none by default), or Select held first and then Start (or the Guide button) on a controller. Items: resume, save, load, picture look, scale, 2D sharpening, fullscreen, key rebinding, quit | `host/window.cpp` (`open_menu`, `close_menu`, `menu_command`, `menu_event`, `menu_paint`), `host/quickmenu.hpp/.cpp` | The hotkey and chord of D-5 are not new inputs: the keys `overlay.hotkey` and `overlay.gamepad_chord` configure what exists |
| The panel is drawn by the CPU into an RGBA buffer with a built-in 5 x 8 pixel font (printable ASCII 32 to 126, drawn for the project, no font file), each font pixel `s` x `s` window pixels, `s` chosen so that the menu fills about 80 percent of the window | `host/quickmenu.cpp` | No UI library is vendored. Design fidelity is limited by this renderer (D-23) |
| The panel reaches the screen only in the WebGPU present pass (`set_overlay(rgba, w, h, x, y)` and `present_again()`), so frames and save states never contain it; an SDL fallback draws it with a texture (`draw_menu_sdl`) | `runtime/src/gs/gpu/overlay.hpp`, `host/window.cpp` | Screenshots and any frame-based evidence stay free of the menu. Two paths must be kept equal |
| While the menu is open the emulation thread waits at the end of its frame (`on_vblank`), the game stands still and is silent, the controller ports get nothing, and after closing a port gets nothing until its buttons are all released (`g_block_input`) | `host/window.cpp` | D-6 and section 6.6 are largely answered by existing behaviour; O-4 becomes a confirmation on a real run, not a design question |
| Diagnostics are text lines of the form `[tag] ...` on stderr (and some on stdout) | `host/window.cpp` | The event channel coexists with them: the column-0 reserved prefix and the per-run token (D-3) are what tell an event from a diagnostic. No `[tag]` line starts with `@@` (to be checked again when the fork pin is recorded) |
| Settings the menu changes today are written by the runtime to its own `keys.ini` (look, scale for the next start, 2D sharpening, key bindings). `PS2_SCALE` and `PS2_SHARP_2D` set before the start lock the value, and the menu then does not count `keys.ini` | `host/window.cpp` (`g_scale_locked`, `g_sharp_locked`, the `keys.ini` writer) | Conflicts with "the core is the only writer" (D-2) and with the launcher passing `PS2_SCALE` (SDD-030): D-24 |
| Flags `--fullscreen`, `--save-state`, `--load-state`; environment `PS2_SCALE`, `PS2_SHARP_2D`, `PS2_GPU_BACKEND`. Audio goes through an SDL `audio_callback` | `host/window.cpp` | Fullscreen, scale and sharpening already map to switches; audio volume needs a new gain stage in the callback (not present) |

### 6.2 Decisions

| Id | Question | Decision |
| --- | --- | --- |
| D-1 | Where does the menu live? | In the runtime, inside the game window, drawn by the engine fork's renderer after the scene and the upscaling pass. The launcher never draws into the game. The launcher owns the keys, validation and persistence (`FR-RUN-013`) |
| D-2 | Who writes settings files? | Only the core. The runtime reads a snapshot and sends events. This keeps one atomic writer, one validator and no path to `games/<GameId>/` from the runtime beyond reading its snapshot. Only per-game scope can be changed from the runtime (D-17) |
| D-3 | Hand-off mechanism, and why it is authenticated | Before launch the core writes `games/<GameId>/runtime-settings.json` (versioned, effective values with their source, and a per-run random token) and passes its path through one typed request field. The runtime sends changes back as lines on its standard output. This is a **new use** of the output channel: SDD-030 section 9.3 parses stdout as events for build stage detection only, and for `run` today the output only streams to `logs/run-<JobId>.log` (`supervise` hands both streams to `on_line`, which `native.rs` uses for the run only to feed the log and the sink). Because the same streams carry guest and engine text, a guest can print any line, including one that looks like an event. Rules: (1) events are accepted **only from stdout**, never stderr; (2) a valid line is `@@reforge-overlay <json>` with the reserved prefix at column 0; (3) the JSON carries the `token` of the snapshot of this run, compared in constant time; a missing or wrong token, a missing prefix, or a line from stderr changes nothing and is only counted; (4) the token is 128 random bits from the operating system's random source through `std` or an already allowed crate (the exact source is decided and recorded in `TASK-376`; no new dependency), is never logged and is valid for one run; the snapshot file that holds it is created and removed as in D-21. The token is readable by the runtime by design (it is in the file the runtime reads): it stops accidental and in-guest-text forgery, not a fully compromised runtime, which the trust model already treats as able to do anything the process can (section 10). The SDD-030 change is a proposal in section 6.4 (new subsection for run output) |
| D-4 | UI technology inside the runtime | **Extend the existing CPU-drawn quick menu** (section 6.1a); do not vendor Dear ImGui or RmlUi. Reasons: the menu, its input handling, pause and present path already exist and work with the engine's two present paths; a second UI stack would duplicate them and add a dependency and build cost to the fork. A vendored library is reconsidered only when `TASK-385` shows, with measurements, that a needed control or the owner-chosen layouts cannot be built on the existing panel renderer within the budgets of section 6.8 (for example a text scale or character set the 5 x 8 font cannot give, D-23). If that happens, Dear ImGui (MIT, immediate mode) is the first candidate and RmlUi (MIT, heavier build) the second; either would enter through the fork's build and be listed in `THIRD_PARTY_NOTICES.md`. Own widget code beyond the existing panel is not added (O-1; orchestrator decision, pending owner confirmation) |
| D-5 | Hotkey and chord | The runtime already opens its menu with **F1** and with **Select held first, then Start** (or the Guide button), and it already delays Select toward the game by 300 ms (or sends it as a short tap on release) so that the chord does not reach the game. These stay the defaults: `overlay.hotkey` default `F1` and `overlay.gamepad_chord` default `select+start` (this replaces the earlier proposal `select+r3`, which was a guess). `overlay.hotkey` configures the **extra** key that `keys.ini` already offers in addition to F1 (F1 itself stays reserved so that the menu can always be opened); an empty chord disables the chord. The key and chord names reach the runtime through the snapshot (D-24). The cost of the existing chord is that a game that reads Select alone loses a 300 ms window of Select; `TASK-386` measures this and the default is confirmed with the owner (O-3). While the menu is open all keyboard and gamepad input goes to the menu |
| D-6 | Pausing | Default: opening the menu pauses the guest at the next frame boundary (`overlay.pause_on_open` = true). A full pause means the guest clock stops: audio output, timers, the IOP, DMA and the vertical-blank source all stop together; pausing only the renderer is not a pause and is not offered. The runtime already does this at the end of the frame (`on_vblank` waits while the menu is open, the game is silent and the controller ports get nothing, section 6.1a); `TASK-386` confirms on a real run that the IOP, DMA and timers also stand still and that no audio is queued. If a case is found where the runtime cannot do it, the key stays but the menu says the game keeps running and audio is muted while open (O-4). Paused time is excluded from frame-time figures and from the run time used in compatibility observations: the run record keeps wall time and also records `paused_ms` (a proposal for SDD-030, with the runtime reporting it through the `overlay.closed` event), so that a level observation never counts menu time as gameplay |
| D-7 | Frame rate: maximum | Open question O-10 first: how the fork couples the guest vertical blank to presentation (the guest runs on a fixed timer and the renderer presents when it can, or presentation drives the guest) is not known. The key is therefore constrained until measured. `video.fps_limit` semantics: `0` means **match the title rate** (the rate the guest produces frames at: 25, 30, 50 or 60 depending on the title, since many titles run 25 or 30 Hz logic), not unlimited; a value between the title rate and the display rate caps presentation, which changes anything only if the fork presents more often than the guest renders; a value below the title rate is **not applied** by the runtime until the fork is measured (the menu says "below the title rate, ignored"), because slowing presentation below the guest rate would drop frames or slow the game depending on the coupling; the core cannot refuse it because it does not know the title rate at set time. The title rate is only known at run time, so the core checks the key against the fixed range 0 or 20 to 360 and the runtime applies the rest (clamping to the display rate when vsync is on, and to the title rate from below), reporting what it applied. The setting is applied only when the runtime confirms the capability in `overlay.capabilities`; otherwise the menu shows "not supported by this build". It does not change the speed of the game. Frame interpolation is out of scope |
| D-8 | Frame rate: minimum, and dynamic resolution | A hard minimum is impossible. `video.fps_floor` (0 = off) is a target for dynamic internal resolution: when the measured rate stays under the floor, the runtime lowers its internal scale in steps and raises it when there is headroom, and shows a low-rate warning. The scale the runtime picks is **runtime state only**: it is never emitted as an event, never persisted and never written over the stored `run.scale`. `run.scale` reaches the engine as `PS2_SCALE` at launch (SDD-030); whether it can change live is **unconfirmed**, so the menu marks a `run.scale` change "applies next launch" until the runtime reports the capability. Dynamic resolution may need a fractional internal scale that the integer `run.scale` cannot express; proposal: a key `video.min_scale` (percent of the launch scale, 50 to 100, default 50) bounding how far the runtime may lower it (O-11) |
| D-9 | Upscaling | Offered: internal resolution scale (existing `run.scale`, 1 to 8; engine confirmation of 4 to 8 is still open as in EPIC-009 O-5) and a spatial upscale pass of the FSR 1 class, which needs no motion vectors (the AMD repository licence file is the MIT text). The pass applies only when the internal scale is 1 (the menu warns that it is skipped or redundant above 1) and runs **after deinterlacing** of the GS output, because it samples a progressive image. The project would write its own shader pass from the published description or use the MIT reference shaders with notice, decided in `TASK-388` after the licence of the exact files is read. Not offered: DLSS, XeSS, FSR 2 and FSR 3. The technical reason is sufficient alone: they are temporal and need per-frame motion vectors, depth and sub-pixel jitter that a PS2 renderer, which receives GS drawing commands, does not have, and DLSS and XeSS are also tied to vendor hardware levels. Licensing is a second, conditional point: the NVIDIA licence clause 4(e) forbids use that makes the SDK subject to an open-source licence. The project's own crates are `MIT OR Apache-2.0` and the desktop application is GPL-3.0 (ADR-0001); the engine fork is MIT and runs as a separate process (ADR-0002); whether the **distributed runtime** could carry a proprietary SDK depends on how that runtime is licensed and distributed, which is not decided here (O-6). Synthesising motion vectors per game would be per-game logic and is out of scope |
| D-10 | Window mode | `video.window_mode` enum `windowed`, `borderless`, `fullscreen`. Existing `run.fullscreen` (boolean, not applied) stays valid: `true` means `fullscreen`, and when both are set `video.window_mode` wins and `config list` shows the source. `run.backend` and `run.fullscreen` keep their `run.*` names although the menu shows them under Graphics. A migration note is recorded; no value is rewritten (O-7) |
| D-11 | Texture filtering and anti-aliasing | `video.texture_filter` (`native`, `bilinear`), `video.anisotropy` (1, 2, 4, 8, 16), `video.msaa` (off, 2, 4, 8) and `video.fxaa` (bool) are registered; **MSAA, anisotropy and FXAA are capability-gated**: they are applied only when the runtime reports support in `overlay.capabilities`, otherwise the menu greys them out and the stored value has no effect. The core accepts the key either way. Forcing filtering on a PS2 title can break effects that rely on point sampling, so the default is `native` and a per-game override is the escape hatch |
| D-12 | Audio keys | `audio.volume` (master, 0 to 100) and `audio.mute_when_unfocused` are registered. Separate music and effects volume are NOT registered: PS2 titles mix their own streams in the game's IOP and SPU2 software, the recompiled runtime sees one stereo mix, and no evidence exists of separable buses (ADR-0008 item 7 lists sound accuracy as not established). `audio.latency_ms` and `audio.output_device` are registered as "Proposed", applied only when the runtime exposes them; `FR-GH-009` (audio latency offset for rhythm titles, EPIC-020) shares `audio.latency_ms` rather than adding a second key |
| D-13 | Save and load state | The runtime already has quick save (F5) and quick load (F8) and menu items for them, so the earlier not-in-the-first-menu decision no longer holds. The System section shows **Save state** and **Load state** only when the runtime reports the capability in `overlay.capabilities` (the `live` list includes `state`) **and** the state files are written under `games/GameId/` (so that they are user data under the core's rules: never in diagnostic bundles, never uploaded, as SDD-040 treats saves). Otherwise they are shown disabled with the reason: not supported by this build, as `docs/design/f1-menu.md` already draws them. Where the fork writes state files today, how many slots, and whether a state is tied to the build id (a state from another build must be refused) are not known and are recorded as O-5; the core-side accounting (listing, size, deletion with the game) is a separate task outside this epic. The System section otherwise holds Resume, Reset this game to defaults and Quit to launcher (closes the game the way `FR-RUN-006` does: ask, then end) |
| D-14 | Per-game scope | Each change in the menu carries a scope choice, "this game" (default) or "all games", mapped to `settings.toml` in the game directory or `config.toml`. Keys that are global-only are not offered per game, as `RF-CFG-004` already enforces |
| D-15 | Launcher visual consistency | The overlay reuses the tokens and the chosen launcher direction of `docs/design/launcher-models.md` (recommendation: model B "Shelf" as the default launcher with model A "Arena" as the full-screen TV mode, on shared tokens): same colour roles, type scale and focus ring, large-target layout in TV mode, key-hint line plus gamepad prompts. The overlay does not import launcher code; it consumes the exported token values through a small data file generated by the design tooling (`TASK-385` decides the format). A dark panel with 80 percent opacity by default so the game stays visible behind it, with `high-contrast` forcing opaque. The owner chose the menu layout on 2026-11-28 (`docs/design/f1-menu.md`): design 1 (side panel over the paused game) is the default and design 2 (full overlay, model A sizes) is used automatically in TV mode or when the gamepad chord opens the menu; both share one section model, so `TASK-386` to `TASK-389` build one menu with two layouts, drawn by the CPU panel renderer within the limits of D-23. |
| D-16 | Log budget, routing and bounds of prefixed lines | The `run` supervision uses `LogOverflow::Truncate` (`native.rs`): once the log budget is reached, `supervise` stops calling `on_line` for every later line (`process.rs`: `on_line` runs only when the log write succeeds), and `Truncate` never ends the run. Events would stop with the log, and prefixed lines that skip the log would escape every byte budget. The overlay tap in `process.rs` therefore sits **before** the log write and has its own counters. Rules: (1) A stdout line that starts with the reserved prefix is taken by the tap and never reaches the job log sink in `native.rs` (the `job.log` events): a valid line there would leak the token to GUI consumers, so the sink is fed only by non-prefixed lines. (2) The tap keeps a separate counter of prefixed lines and bytes: a rate cap of 1,000 prefixed lines per second and a hard cap of 1 MiB (1,048,576 bytes) of prefixed lines per run. A line is read through the existing bounded line reader, and a line over 4,096 bytes is cut and counted without parsing. (3) After either cap, prefixed lines are no longer parsed for the rest of the run (over the rate: for the rest of that second; over the byte cap: for the rest of the run, so events stop and `run.overlay_dropped` says `byte-cap`). The stream is still drained so the game never blocks on a full pipe, and nothing is stored per line, so reader memory stays bounded. The run is never ended by this. (4) A **rejected** prefixed line (wrong or missing token, invalid JSON, over rate, over the byte cap; a prefixed line on stderr is not an overlay line at all and follows the normal log path) is written to the run log in a truncated form: at most 256 bytes, with the exact token and any run of 32 or more hexadecimal characters replaced by `<redacted>`, and only the first 20 per run; further rejected lines are counted only, so a guest cannot hide diagnostics behind the prefix (they appear in the log, up to the cap) nor flood the log with them. (5) A line that passed token validation is never written anywhere. (6) `TASK-380` adds a test that fills the log budget first and checks that a later valid event is still applied; `TASK-378` and `TASK-384` test the rules above. If the tap cannot be added within the file scope, the fallback is to document that events stop after truncation and to stop and report |
| D-17 | Scope of changes from the runtime | Only per-game scope is accepted from the runtime. Global-scope keys (`overlay.hotkey`, `overlay.gamepad_chord`, `overlay.scale`, `audio.output_device` and every other global-only key) change only from the launcher, the CLI or the GUI; an event for one is dropped and counted. An "all games" choice in the menu is shown as a hint to use the launcher, not as a write. This limits what a forged or buggy event can change and keeps cross-game state out of the runtime path. The `scope` field of the event is therefore always `game` |
| D-18 | Failures while applying | The handler never stops the game. A settings-lock timeout, an I/O error on write or a validation error drops the event and increments a counter; the run continues, and the counters are reported once at the end of the run (D-19). There is no acknowledgement in this contract, so the menu cannot show that a value was rejected, and the in-menu value can differ from the stored one until the next run. An acknowledgement would need a second channel (the runtime's standard input) and is not cheap; it is left out and recorded as O-12 |
| D-19 | Where the once-per-run warning goes | SDD-000 has no warning event for a run. Proposal: a run event `run.overlay_dropped` with `{ build_id, dropped, reasons }` emitted once at the end of the run, and the same counts in the run record. If a new event is declined, the counts go into the stored warnings of the report. Never one event per dropped line |
| D-20 | Open GUI and changed settings | After each coalescer flush the core emits a `config.changed` notification for the keys it persisted, so an open settings screen of EPIC-008 can refresh. The event name is a proposal for SDD-000 section 7 and is used only when the GUI exists; the CLI ignores it |
| D-21 | The token file | `runtime-settings.json` is created exclusively under a temporary name in the game directory and renamed into place. On Unix it is created with `std::os::unix::fs::OpenOptionsExt::mode(0o600)` at creation, not narrowed by a chmod afterwards (safe `std`, no `unsafe`); the rename keeps the mode. The data directory is already created with mode `0700` on Unix and is user-private by default on Windows (SDD-040 section 4.1), so on Windows the file inherits that access control list; the plan relies on this and the installer epic must preserve it. The file is **deleted when the run ends**, whatever the result (success, failure, cancellation), and an orphan from a crash is removed by the start-up recovery of SDD-040 section 9.5 (stale temporary and run files); if deletion fails, the token is overwritten with zeros first. It is excluded from the `doctor` diagnostic bundle (bundles are built from an allow-list of fields, SDD-040 section 12, so it is excluded by construction and a test in `TASK-376` asserts it) and from any export or copy of a game directory. The token protects against other local users only as far as the file mode allows, and not against another process of the same user, which can read it like the runtime does |
| D-22 | What a menu change means | A change made in the menu always creates a **per-game override** (D-17): later changes to the global value no longer affect that game. The menu says so at the point of change, shows the **source** of each value (`default`, `global`, `game`, as in `config list`) next to it, and points to "Reset this game to defaults", which maps to `config unset` of the keys of the section. Overlay options that are global-only (`overlay.scale`, `overlay.opacity`, `overlay.reduced_motion`, `overlay.high_contrast`, `overlay.hud_position`, `overlay.hotkey`, `overlay.gamepad_chord`, `audio.output_device`, `audio.mute_when_unfocused`) are shown read-only with the hint "change in the launcher" (D-17) |
| D-23 | Drawing the owner-chosen layouts on the CPU panel | Feasible with named limits, to be measured in `TASK-385`. (1) **Font and size**: the 5 x 8 font scales only by whole numbers, so text heights are 8, 16, 24 ... px; the 44 to 56 px rows of design 1 and the 64 to 72 px rows of design 2 are reachable by padding, and the 1280 x 720 check needs `s` of at least 2 for legibility. `overlay.scale` (50 to 300 percent) therefore maps to the nearest whole `s` from a base fitted to the window height; values that would give `s` below 1 are clamped and the menu says so. (2) **Character set**: the font covers printable ASCII only, so accented letters (for example in Portuguese) and non-Latin scripts cannot be drawn and `ui.language` text would degrade; EPIC-018 needs an extended atlas (at least Latin-1 and Latin Extended-A) before the menu is localised. Design fidelity beyond ASCII may need a larger font atlas, drawn for the project (no font file, no licence to carry) or a vetted open font under the rule of ADR-0001 (O-14). (3) **Contrast**: the panel is blended in software over the last frame, so the scrim and text colours of the design (WCAG AA over pure white and pure black with no blur counted) can be reproduced exactly; high-contrast mode forces an opaque panel. (4) **Blur**: the blurred full-screen backdrop of design 2 is not planned on the CPU; the substitute is a dimming scrim and, if measured affordable, a blur of a quarter-size copy; the deviation from the design is recorded. (5) **Memory and time**: a full-window RGBA panel is 8 MiB at 1920 x 1080 and about 33 MiB at 3840 x 2160, so the panel is drawn at no more than 1920 x 1080 and scaled by the present pass, and is redrawn only when something changes (the existing `g_menu_redraw`); the always-on HUD (`overlay.hud`) is a small separate panel so that it does not repaint the large one every frame (whether `set_overlay` can show a panel while the game runs is unverified and is part of `TASK-385`). (6) **Shapes**: the panel renderer has no anti-aliased vector shapes; rounded corners, shadows and glyph icons of the design are approximated or dropped. (7) **Two present paths**: every panel change is checked on both the WebGPU path (`set_overlay`) and the SDL fallback |
| D-24 | Who persists what, given the runtime's own `keys.ini` | The runtime writes `keys.ini` itself today (look, next-start scale, 2D sharpening, key bindings), which breaks D-2, and the launcher passes `PS2_SCALE` (SDD-030 section 10), which makes the menu treat scale as locked. Decision: `keys.ini` stays the runtime's own file **for key bindings and the picture look only**, which have no registry key in this epic (their mapping is EPIC-013). Every setting that has a registry key (scale, 2D sharpening if registered, fullscreen, volume and the rest of section 6.4) is **not** written to `keys.ini` when the runtime was started by the launcher with a snapshot (the request field of `TASK-377`): it is sent as an event (D-3) and persisted by the core. A run without the snapshot (the engine started by hand) keeps today's behaviour unchanged. The values the launcher passes by environment (`PS2_SCALE`) are the effective values of the snapshot, so a scale chosen in the menu shows applies-next-launch until the runtime reports that it can change it live (D-8). The runtime reads the registry values from the snapshot at start; the mapping of each key to an existing switch (`PS2_SCALE`, `PS2_SHARP_2D`, `--fullscreen`) or to a new one is fixed in `TASK-386` and recorded in SDD-030 (O-2, O-13) |

### 6.3 Menu sections

| Section | Content | Applies |
| --- | --- | --- |
| Performance | FPS counter (off, FPS only, compact, full), frame-time graph with the last 240 frames, 1 percent low, `video.fps_limit`, `video.vsync`, `video.frame_pacing` (`auto`, `late`, `early`, as the MangoHud wording), `video.fps_floor` with `video.dynamic_resolution` | Live |
| Graphics | `video.window_mode`, `video.resolution` (window size), `run.scale`, `video.aspect` (`auto`, `4:3`, `16:9`, `stretch`; widescreen uses the engine's existing option and works only for titles that support it), `video.upscale` (`none`, `bilinear`, `fsr1`) and `video.sharpness`, `video.texture_filter`, `video.anisotropy`, `video.msaa`, `video.fxaa`, graphics backend (`run.backend`, restart) | Live except window size in fullscreen, backend, MSAA change (restart) |
| Audio | `audio.volume`, `audio.mute_when_unfocused`, latency and output device when exposed | Live |
| Controls | Shows the active device and profile; a link "Open mapping" that, in the launcher, opens the EPIC-013 mapping screen; no mapping logic here. `overlay.hotkey` and `overlay.gamepad_chord`; key rebinding stays the runtime's own existing page (D-24) | Live |
| System | Resume, save and load state when supported (D-13), quit to launcher, the overlay options shown read-only with the hint "change in the launcher" because they are global (D-17, D-22), the per-game `overlay.enabled`, `overlay.pause_on_open` and `overlay.hud` as changeable, the source of each value, "Reset this game to defaults" (maps to `config unset` of the keys of the section) | Live |

### 6.4 Proposed additions to the shared definitions (before `TASK-370`)

The orchestrator adds these to `docs/sdds/000-shared-definitions.md` section 9.1 (keys), section 7 (events `run.overlay_dropped` and `config.changed`) and to `docs/sdds/030-engine-adapter.md` (request field, a new subsection on run output). All of them precede `TASK-370`. There are 29 keys (10 `overlay.*`, 15 `video.*`, 4 `audio.*`). They are proposals: ranges are starting points that the runtime half can only tighten after a test on the fork. No new error code is registered: `RF-CFG-001`, `RF-CFG-002` and `RF-CFG-004` are reused.

| Key | Type | Default | Scope | Meaning |
| --- | --- | --- | --- | --- |
| `overlay.enabled` | boolean | `true` | global and per game | The in-game menu can be opened |
| `overlay.hotkey` | string, a key name from a fixed list (`F1` to `F12`, `Tab`, `Backquote`) | `"F1"` | global | Keyboard key that opens and closes the menu |
| `overlay.gamepad_chord` | string, up to three button names joined by `+`, or `""` | `"select+start"` | global | Gamepad chord that opens the menu (the first button is held, then the last is pressed); empty disables it |
| `overlay.pause_on_open` | boolean | `true` | global and per game | Pause the guest while the menu is open (when the runtime can) |
| `overlay.hud` | enum `off`, `fps`, `compact`, `full` | `"off"` | global and per game | Always-on performance readout |
| `overlay.hud_position` | enum `top-left`, `top-right`, `bottom-left`, `bottom-right` | `"top-left"` | global | Readout corner |
| `overlay.scale` | integer, 50 to 300 (percent) | `100` | global | Menu and readout size |
| `overlay.opacity` | integer, 30 to 100 (percent) | `80` | global | Panel opacity |
| `overlay.reduced_motion` | boolean | `false` | global | No animated transitions or smoothing in the graph |
| `overlay.high_contrast` | boolean | `false` | global | Opaque panel, strong borders and focus ring |
| `video.window_mode` | enum `windowed`, `borderless`, `fullscreen` | `"windowed"` | global and per game | Window mode; wins over `run.fullscreen` when set (D-10) |
| `video.resolution` | string `WxH`, 640x480 to 7680x4320 | `"1280x720"` | global and per game | Window size in windowed mode |
| `video.aspect` | enum `auto`, `4:3`, `16:9`, `stretch` | `"auto"` | global and per game | Output aspect handling |
| `video.vsync` | boolean | `true` | global and per game | Vertical sync |
| `video.fps_limit` | integer, 0 or 20 to 360 | `0` | global and per game | Presentation cap; `0` matches the title rate; below the title rate it is not applied; applied only when the runtime confirms the capability (D-7) |
| `video.frame_pacing` | enum `auto`, `late`, `early` | `"auto"` | global and per game | When the limiter waits relative to presenting |
| `video.fps_floor` | integer, 0 or 15 to 120 | `0` | global and per game | Target for dynamic resolution; 0 is off (D-8) |
| `video.dynamic_resolution` | boolean | `false` | global and per game | Allow the runtime to lower its internal scale to hold `video.fps_floor`; the scale it picks is never stored (D-8) |
| `video.min_scale` | integer, 50 to 100 (percent) | `50` | global and per game | Lowest internal scale dynamic resolution may use, as a percent of the launch scale (D-8, O-11) |
| `video.upscale` | enum `none`, `bilinear`, `fsr1` | `"none"` | global and per game | Final-image upscale pass (D-9) |
| `video.sharpness` | integer, 0 to 100 | `50` | global and per game | Sharpening amount of the upscale pass |
| `video.texture_filter` | enum `native`, `bilinear` | `"native"` | global and per game | Texture filtering override |
| `video.anisotropy` | enum `1`, `2`, `4`, `8`, `16` (strings) | `"1"` | global and per game | Anisotropic filtering; capability-gated (D-11) |
| `video.msaa` | enum `off`, `2`, `4`, `8` (strings) | `"off"` | global and per game | Multisample anti-aliasing; capability-gated; restart (D-11) |
| `video.fxaa` | boolean | `false` | global and per game | Post-process anti-aliasing; capability-gated (D-11) |
| `audio.volume` | integer, 0 to 100 | `100` | global and per game | Master volume |
| `audio.mute_when_unfocused` | boolean | `true` | global | Silence the game when its window loses focus |
| `audio.latency_ms` | integer, 0 to 500 | `0` | global and per game | Output latency offset; `0` is runtime default; applied only when the runtime exposes it |
| `audio.output_device` | string, up to 128 characters, no control characters | `""` | global | Device name; empty is the system default |

Event lines. A line is an event only if it comes from the runtime's **standard output**, starts at column 0 with the reserved prefix `@@reforge-overlay` plus one space and is followed by one JSON object of at most 4,096 bytes in total. Every object carries the `token` of the snapshot of this run. A line from standard error, a line without the prefix, a line with a missing or wrong token, or a line that is not valid JSON changes nothing and is only counted. `scope` is always `game` (D-17).

```text
@@reforge-overlay {"token":"<128-bit hex>","event":"overlay.setting_changed","key":"video.fps_limit","value":60,"scope":"game"}
@@reforge-overlay {"token":"<128-bit hex>","event":"overlay.capabilities","unsupported":{"video.msaa":["8"],"video.fxaa":true},"live":["video.fps_limit"]}
@@reforge-overlay {"token":"<128-bit hex>","event":"overlay.opened"}
@@reforge-overlay {"token":"<128-bit hex>","event":"overlay.closed","paused_ms":12000}
```

Core-side events (proposals for SDD-000 section 7): `run.overlay_dropped` `{ build_id, dropped, reasons }`, once at the end of the run (D-19), and `config.changed` `{ keys }` after a coalescer flush (D-20). The run record gains `paused_ms` (D-6).

Coalescing (replaces a per-second drop rule). The handler keeps one pending value per key, the last one received; it flushes the pending set to the settings store at most about four times per second (every 250 ms) and also on `overlay.closed` and on process exit, so the last value of a burst is always the one persisted. A flood cap applies only to the number of distinct pending keys (64 per run): events for further distinct keys are dropped and counted; repeated events for a key already pending are never dropped, they replace its value. Prefixed lines are bounded by their own counters, 1,000 per second and 1 MiB per run, with rejected lines logged redacted and limited to 20 per run (D-16); a line over 4,096 bytes is cut and counted without being parsed.

Snapshot file `games/<GameId>/runtime-settings.json`, created by the core before each run with mode `0600` on Unix and the data directory's access rules on Windows, deleted when the run ends, excluded from bundles and exports, never logged (D-21):

```json
{ "schema": 1, "game": "SLUS-00000", "token": "<128-bit hex>", "values": { "video.fps_limit": { "value": 0, "source": "default" } } }
```

Request field proposal (SDD-030): `settings_snapshot`, an absolute path inside the data directory, passed as a typed field. The runtime flag or variable name that carries it is decided with the fork (O-2).

SDD-030 change proposal (new subsection "Run output", after section 9.3): "For `run`, standard output and standard error stream to `logs/run-<JobId>.log` and carry guest and engine text, which is untrusted. The only structured lines are the overlay events above: standard output only, reserved prefix, per-run token. They are routed before the log budget; an accepted line is written nowhere, and a rejected line is written to the log only in the redacted, truncated and capped form of D-16. Standard error is never parsed." The stage parser of section 9.3 is unchanged and applies to builds only.

### 6.5 Boundary between launcher and runtime

| Concern | Launcher (core, CLI, GUI) | Runtime (engine fork) |
| --- | --- | --- |
| Key registry, ranges, defaults, scope | Owns | Reads the snapshot; clamps defensively |
| Persistence | Only writer | Never writes settings |
| Effective values and sources | Resolves; writes snapshot | Displays; shows source label from the snapshot |
| Applying | Not applicable | Applies live or marks "restart required" |
| UI drawing in game | None | Draws the overlay |
| Capabilities (what the renderer supports) | Accepts any registered value | Emits `overlay.capabilities`; the menu greys out |
| Restart-required changes | Persists the value; the next run applies it | Shows "applies next launch" |
| GUI settings screens | EPIC-008 and EPIC-018 render the same registry | Not involved |

### 6.6 Input focus and pausing

- While the menu is closed, only the hotkey and the chord are inspected (Select is delayed toward the game by 300 ms for that purpose, D-5); no other input is consumed. While open, keyboard, mouse and gamepad input go to the menu and none reaches the game (the runtime's `g_block_input`).
- On opening, the controller ports get nothing, and after closing a port gets nothing until its buttons are all released, so the Cross or Enter that chose "Resume" never reaches the game (existing behaviour, section 6.1a). `TASK-386` checks that no button sticks on either side.
- The cursor is shown while open in windowed mode and restored on close; in fullscreen the menu is fully usable without a mouse.
- A controller connected or disconnected while the menu is open does not lose the focus (`FR-INPUT-005` wording reused).
- The menu never captures the OS-level window controls (Alt+F4 still closes the window).

### 6.7 Accessibility

`NFR-A11Y-001` to `NFR-A11Y-004` apply to the overlay: full keyboard and gamepad navigation with a visible focus ring and no focus trap (cancel or the hotkey always closes); text scale 50 to 300 percent (`overlay.scale`); no information by colour alone (graphs have labels and values); a high-contrast mode (`overlay.high_contrast`); reduced motion (`overlay.reduced_motion`, also on when the launcher's reduced-motion preference is set); every control has a text label that screen-reader integration from EPIC-018 can later expose (a native accessibility tree inside a game renderer is not promised; recorded as a limit, O-8). Language follows `ui.language`.

### 6.8 Performance budget of the overlay

Budgets, to be measured on the fork with the reference machine of the test set: menu closed and HUD off, at most 0.05 ms per frame (hotkey poll only); HUD `compact`, at most 0.3 ms per frame of CPU and no per-frame heap allocation (fixed ring buffer for the frame times); menu open, at most 1.0 ms per frame; frame-time graph window 240 frames; the panel costs one texture upload and one extra present per change (not per frame while it is static), and at most 50 added draw calls on the WebGPU path; the panel buffer is at most 1920 x 1080 RGBA (8 MiB, D-23) and resident memory added by the overlay at most 32 MiB. The figures are targets, not measurements; `TASK-387` and `TASK-385` (which also measures the repaint time of the existing panel at the design sizes) record the measured values with the machine class and engine reference, and a budget can be changed only with a recorded reason.

### 6.9 Modules (launcher half)

- `settings.rs`: the key table gains the section 6.4 keys; `registry()` and the drift test of EPIC-009 pick them up; cross-key rules (for example `video.fps_floor` above a non-zero `video.fps_limit` is `RF-CFG-002`) are checked at set time.
- `runtime_settings.rs`: `RuntimeSnapshot` built from the resolved values, serialised once, written atomically. No game content, no paths other than the data-directory-relative game id.
- `overlay_events.rs`: the bounded line parser (prefix, token, size), the coalescer (one pending value per key, flush about every 250 ms and on close or exit, 64 distinct keys, 1,000 parsed lines per second) and the handler. An unknown event, an unknown key, a global-only key (D-17), an invalid value, a lock timeout or an I/O error drops the event and counts it; none of them ever stops the game (D-18). Counts are reported once per run (D-19).
- `run.rs`: writes the snapshot, sets the request field, attaches the handler to the standard output tap and flushes the coalescer at close and exit. The tap itself is in `process.rs` (D-16).

## 7. Public contracts

Planned, crate `reforgeon-core` unless stated:

```rust
// module runtime_settings
pub const SNAPSHOT_SCHEMA: u32 = 1;
pub struct RuntimeSnapshot { pub schema: u32, pub game: GameId, pub token: OverlayToken, pub values: Vec<SnapshotValue> }
pub struct SnapshotValue { pub key: String, pub value: serde_json::Value, pub source: Source }
pub struct OverlayToken(/* 128 random bits, never Debug-printed or logged */);
impl Core {
    pub fn write_runtime_snapshot(&self, game: &GameId) -> Result<(PathBuf, OverlayToken), CoreError>; // under the data directory
}

// module overlay_events
pub enum OverlayEvent { SettingChanged { key: String, value: serde_json::Value }, Capabilities(...), Opened, Closed { paused_ms: u64 } }
pub const LINE_PREFIX: &str = "@@reforge-overlay"; // followed by one space and the JSON object
pub const MAX_LINE_BYTES: usize = 4096;
pub const MAX_DISTINCT_KEYS: usize = 64;
pub const MAX_LINES_PER_SECOND: u32 = 1000;
pub const FLUSH_INTERVAL_MS: u64 = 250;
pub fn parse_overlay_line(stream: LogStream, line: &str, token: &OverlayToken) -> Result<OverlayEvent, OverlayLineError>; // stdout only
pub struct Coalescer { /* last value per key */ }
impl Coalescer {
    pub fn push(&mut self, event: OverlayEvent) -> PushResult;      // Accepted, Replaced, DroppedKeyCap
    pub fn pending_bytes(&self) -> usize;
    pub fn flush(&mut self, core: &Core, game: &GameId) -> FlushReport; // per key: applied, rejected, io error; never panics, never stops the run
}
```

Crate `reforgeon-engine`: `RunRequest` (in `types.rs`) gains `settings_snapshot: Option<PathBuf>` (typed, never a shell string); `native.rs` adds it to the run command line; `process.rs` gains a stdout-only tap that receives prefixed lines before the log write. The fake engine gains `overlay-ok`, `overlay-hostile` and `overlay-flood` (section 9). A later epic may use only what is listed here. The exact signatures are fixed by the tests of `TASK-376` to `TASK-380`; a signature change after that is a contract change reported to the orchestrator.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command. Commit trailer `Refs: EPIC-021 TASK-NNN`. Commands run from the repository root.

### 8.1 Tasks to execute (launcher half; after the section 6.4 additions)

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-370` | Add the 10 `overlay.*` keys (`enabled`, `hotkey`, `gamepad_chord`, `pause_on_open`, `hud`, `hud_position`, `scale`, `opacity`, `reduced_motion`, `high_contrast`) with types, ranges, defaults and scope to the key table, with registry unit tests per key | `crates/reforgeon-core/src/settings.rs` | `cargo test -p reforgeon-core settings_overlay_keys` | Every key valid at the bounds, rejected one outside, per-game refusal for global-only keys |
| `TASK-371` | Add the video keys, part one (6 keys): `window_mode`, `resolution`, `aspect`, `vsync`, `fps_limit`, `frame_pacing` | `crates/reforgeon-core/src/settings.rs` | `cargo test -p reforgeon-core settings_video_keys_basic` | Same matrix; `video.resolution` rejects malformed strings and out-of-range sizes; `fps_limit` accepts 0 and 20 to 360 only |
| `TASK-372` | Add the video keys, part two (9 keys): `fps_floor`, `dynamic_resolution`, `min_scale`, `upscale`, `sharpness`, `texture_filter`, `anisotropy`, `msaa`, `fxaa` | `crates/reforgeon-core/src/settings.rs` | `cargo test -p reforgeon-core settings_video_keys_quality` | Same matrix; enum keys that hold numbers (`anisotropy`, `msaa`) accept only the string form |
| `TASK-373` | Add the 4 `audio.*` keys (`volume`, `mute_when_unfocused`, `latency_ms`, `output_device`) | `crates/reforgeon-core/src/settings.rs` | `cargo test -p reforgeon-core settings_audio_keys` | Bounds and device-name rules tested (control characters, length 129) |
| `TASK-374` | Extend the EPIC-009 drift test so that SDD-000 section 9.1 equals `registry()` for the 29 new keys (10 + 15 + 4) | `crates/reforgeon-core/tests/settings_registry_drift.rs` | `cargo test -p reforgeon-core --test settings_registry_drift` | Passes; fails when a key is removed from either side; the test asserts the count of 29 new keys |
| `TASK-375` | Cross-key validation at set time (`fps_floor` against a non-zero `fps_limit`; `dynamic_resolution` needs `fps_floor`; `video.window_mode` against `run.fullscreen` precedence reported in `config list`) | `crates/reforgeon-core/src/settings.rs` | `cargo test -p reforgeon-core settings_cross_key` | Each rule has an accept and a reject case; sources reported |
| `TASK-376` | Build and write the runtime snapshot with a fresh 128-bit token per run (`RuntimeSnapshot`, `OverlayToken`, `Core::write_runtime_snapshot`, `Core::remove_runtime_snapshot`); create it with mode `0600` at creation on Unix and under the data directory's access rules on Windows; record the random source used; delete the file when the run ends and in start-up recovery (D-21) | `crates/reforgeon-core/src/runtime_settings.rs`, `src/lib.rs` | `cargo test -p reforgeon-core runtime_snapshot` | Golden JSON for a fixed settings set with a fixed test token; two runs give different tokens; on Unix (`cfg(unix)`) the file mode is `0600` from creation; the file is gone after a successful, a failed and a cancelled run, and a stale file is removed by recovery; the token never appears in `Debug` output (redacted) or logs; the `doctor` bundle contains neither the file nor the token; no path of the user's disc inside |
| `TASK-377` | Add the `settings_snapshot` request field (`types.rs`, `native.rs`) and the fake-engine behaviour `overlay-ok` (reads the snapshot and prints prefixed events with the token on stdout) | `crates/reforgeon-engine/src/types.rs`, `src/native.rs`, `tests/support/fake_engine.rs`, `tests/overlay_request.rs` | `cargo test -p reforgeon-engine --test overlay_request` | The path reaches the child as a typed argument, nothing from the user's environment is forwarded, snapshot content and token are read back by the fake |
| `TASK-378` | Add the stdout-only tap in `process.rs` (before the log write) with its own counters, the bounded parser `parse_overlay_line` (prefix, token compared in constant time, size, JSON, stream), the redacted logging of the first 20 rejected prefixed lines and the rule that prefixed lines never reach the `job.log` sink (D-16) | `crates/reforgeon-engine/src/process.rs`, `src/native.rs` (sink routing), `crates/reforgeon-core/src/overlay_events.rs` | `cargo test -p reforgeon-core overlay_parse` and `cargo test -p reforgeon-engine --test overlay_tap` | Valid line parses; the same line on stderr, without the prefix, with a wrong or missing token, over 4,096 bytes, non-UTF-8, unknown event or wrong types is an error, never a panic; a property test over random bytes; an accepted line is written nowhere (not the run log, not the sink); a rejected line appears in the run log cut to 256 bytes with the token and 32-or-more-hex runs replaced, only the first 20; no `job.log` event ever contains a prefixed line |
| `TASK-379` | Add the `Coalescer` and `Core` handler: last value per key, flush every 250 ms and on demand, per-game scope only (D-17), validation through the settings store, lock timeout and I/O error drop and count (D-18) | `crates/reforgeon-core/src/overlay_events.rs` | `cargo test -p reforgeon-core overlay_apply` | The last value of a burst for a key is persisted; a global-only key, an invalid value and an unknown key are rejected with the registered code and the file unchanged; a held settings lock makes the event dropped and counted, the call returns and nothing panics |
| `TASK-380` | Wire the handler into `run`: write the snapshot, set the request field, attach the tap, flush on `overlay.closed` and at exit, emit `run.overlay_dropped` once, and keep delivering events after the run log budget is exhausted (D-16) | `crates/reforgeon-core/src/run.rs` | `cargo test -p reforgeon-core --test run_overlay` | A run with the fake engine applies a valid event; a run whose log budget is filled first still applies a later valid event; the drop counts are reported once; the run result is unchanged |
| `TASK-381` | CLI round trip of the new keys, global and per game, `config list` grouping and `unset` | `crates/reforgeon-cli/tests/settings_overlay_roundtrip.rs` | `cargo test -p reforgeon-cli --test settings_overlay_roundtrip` | Set, get, list with sources, unset, errors with exit codes |
| `TASK-382` | End-to-end run with the fake engine through the real dispatcher: snapshot written, `overlay-ok` events applied, `config get` shows the change after the run | `crates/reforgeon-cli/tests/overlay_handshake.rs` | `cargo test -p reforgeon-cli --test overlay_handshake` | The change by the fake engine is persisted per game; the user's disc image is byte-identical; the run exits 0 |
| `TASK-383` | Hostile fake-engine behaviours (`overlay-hostile`): forged line on stderr, forged line on stdout without the prefix, wrong token, missing token, oversized line, a key that tries a path (`../config`), a global-only key, type confusion (a string where a number is expected, a number where an enum string is expected such as `video.msaa` `4` against `"4"`, a boolean for a string) | `crates/reforgeon-engine/tests/support/fake_engine.rs`, `crates/reforgeon-cli/tests/overlay_hostile.rs` | `cargo test -p reforgeon-cli --test overlay_hostile` | No settings file changes for any of the cases; counts reported once; the run result is unchanged |
| `TASK-384` | Flood and cap behaviour (`overlay-flood`, `overlay-flood-long`): a burst of changes to one key persists the last value; 200 distinct keys keep at most 64 pending and drop the excess; a long flood of 5,000 prefixed lines per second for 20 seconds (100,000 lines of 200 bytes, about 20 MB) keeps the reader, the log and the CPU bounded | `crates/reforgeon-engine/tests/support/fake_engine.rs`, `crates/reforgeon-cli/tests/overlay_flood.rs` | `cargo test -p reforgeon-cli --test overlay_flood` (the long case is `long_prefixed_flood`) | Last value of a burst persisted; `Coalescer::pending_bytes()` never exceeds 262,144 bytes; in the long flood `TapStats` show parsed lines at most 20,000 and parsed bytes at most 1,048,576, the tap's retained memory at most 4,096 + 262,144 bytes, rejected lines logged exactly 20 with at most 256 bytes each (the run log grows by at most 5,120 bytes from them), `run.overlay_dropped` reports `byte-cap`, CPU time of the tap at most 2 seconds over the same fake printing the same bytes unprefixed, at most 4 flushes per second plus the closing flush; the run result is unchanged and the guest never blocks |

### 8.2 Tasks BLOCKED until B-1 (runtime half, engine fork repository)

These are written as tasks so that numbering is stable. No senior starts them until the owner creates the fork and the orchestrator records the fork pin. Verification commands are placeholders to be replaced by the fork's own build and test commands at that time.

| Task | Objective | Condition |
| --- | --- | --- |
| `TASK-385` | Assess the existing quick menu against the owner-chosen layouts (D-4, D-23): measure repaint time and memory of the panel at 1280 x 720 and 1920 x 1080, check text sizes, scale mapping, character set, whether a panel can be shown while the game runs, and the two present paths; record the decision as an ADR (extend the CPU panel; a vendored library only on measured need); choose the token data format of D-15 | B-1; fork builds locally |
| `TASK-386` | Extend the quick menu shell: map `overlay.hotkey`, `overlay.gamepad_chord` and the other `overlay.*` keys onto the existing F1 and Select-then-Start opening (measure the Select delay of D-5), confirm the input block and release rules (section 6.6) and the full pause (D-6) on a real run, stop writing registry settings to `keys.ini` when started with a snapshot (D-24), snapshot and token read, prefixed event emission on stdout, System (with save and load under the condition of D-13) and Controls sections | `TASK-385` |
| `TASK-387` | Performance section: FPS counter, frame-time graph, frame limiter, vsync, pacing (after the coupling question O-10 is answered by measurement), dynamic resolution; measure the budget of section 6.8 | `TASK-386` |
| `TASK-388` | Graphics section: window modes, resolution, `run.scale` (live change only if confirmed), aspect, the FSR 1 class pass at scale 1 after deinterlacing once the exact licence of the files used is read, filters, MSAA and FXAA where the renderer supports them (capabilities reported) | `TASK-386` |
| `TASK-389` | Audio section (volume, unfocused mute, latency and device when exposed) and the accessibility pass: scale, high contrast, reduced motion, keyboard-only and gamepad-only navigation; record the result | `TASK-386` |

All twenty identifiers of the block are used.

## 9. Test strategy

- **Without the real engine** (the whole launcher half): unit tests of keys, ranges and cross-key rules; the drift test against SDD-000; golden snapshot; parser tests including a property test over random byte lines; the settings handler against an in-memory store and a temporary data directory; CLI round trip; end-to-end handshake through the real dispatcher with the fake engine.
- **Fake engine contract**: `overlay-ok` reads the snapshot and prints valid prefixed events with the token on stdout; `overlay-hostile` prints the forgeries and malformed lines listed in `TASK-383` (stderr, missing prefix, wrong or missing token, oversized, invalid UTF-8, path-like key, global-only key, type confusion); `overlay-flood` prints the bursts of `TASK-384`. The expectation for hostile input is that nothing changes on disk and the game process result is unaffected. `TASK-380` also fills the run log budget first and checks that a later valid event is still applied.
- **Data**: all synthetic, built in test code; no disc data, no retail content, no screenshots of games.
- **Runtime half**: unit tests inside the fork; a manual checklist on the maintainers' machine (open, navigate with keyboard only, with gamepad only, change each setting, close, confirm no stuck input), recorded as aggregates. Visual and timing behaviour cannot be proven by this repository's CI and is not claimed.
- Not covered: the real renderer, real audio devices, real gamepads, the frame budget; each stays "not verified" until the runtime half runs on a real machine.

## 10. Security

- Trust boundary: the runtime is an external process, and its standard output and standard error carry guest and engine text, so both are untrusted. Events are accepted only from standard output, only with the reserved prefix and the per-run token (constant-time comparison), and the token is never logged; a guest that prints a look-alike line cannot change a setting. A fully compromised runtime that reads the snapshot can forge events; the damage is limited to per-game settings that pass validation (D-17, D-2), which are the settings the user's own menu could change. Caps: 4,096 bytes per line, 1,000 prefixed lines per second and 1 MiB of prefixed lines per run (after which they are not parsed and the stream is still drained), 64 distinct pending keys per run, a flush at most every 250 ms, at most 20 rejected prefixed lines logged (redacted, 256 bytes each), one report per run for dropped events. Prefixed lines never reach the job log sink, so the token cannot leak to a GUI consumer through `job.log`; an accepted line is written nowhere.
- The token file: created `0600` on Unix at creation, under the data directory's rules on Windows (assumed user-private), deleted when the run ends, excluded from diagnostic bundles and exports, redacted in `Debug` output. The token protects against other local users only as far as the file mode allows, and not against another process of the same user (D-21). Tests: `TASK-376`.
- A key from the runtime is looked up only in the registry; a key is never used to build a path. The snapshot path is a typed field built by the core under the data directory; the runtime receives no other writable path from this feature.
- The runtime never receives the user's disc path through this feature; the snapshot holds no path and no game content.
- Privacy: no network, no telemetry, no identifier leaves the machine (`NFR-PRIV-001`); the overlay does not log frame-time figures anywhere except into the local run record that already exists. Nothing logged contains a user name or a path.
- `overlay.output_device` is a text value that is displayed and passed to the audio API only by the runtime; the core stores it as given after the control-character check and length cap.
- A setting that would put the window or the process in an unusable state (zero-size window, frame cap of 0 with vsync off on a headless machine) is bounded by the ranges above; the runtime also clamps.
- Tests: `TASK-378`, `TASK-379`, `TASK-383`, `TASK-384`.

## 11. Performance

The overlay budget is section 6.8, to be measured in `TASK-387` with the command defined there on the fork. For this repository: the tap parses at most 1,000 prefixed lines per second and 1 MiB per run (D-16), and the handler coalesces to at most four settings writes per second plus one on close, each a small atomic file write; the snapshot is under 8 KiB; `run` start-up gains one small file write. "No budget at this stage" applies to the launcher half beyond these bounds. Memory is bounded by the caps of section 10.

## 12. Cross-platform

- Windows 11 x86-64 is the only platform with planned acceptance evidence (as the roadmap). Linux and macOS ARM64 are not claimed: the F11 and F1 keys, borderless fullscreen, vsync and output device enumeration behave differently, and `run.backend` `metal` exists only on macOS.
- The snapshot and settings files use `\n` on all platforms and paths relative to the data directory; atomic replacement uses the rename that the existing settings writer already uses.
- Key names (`F1`, `Backquote`) are logical names; the runtime maps them to scan codes, which matters for non-US layouts.
- The macOS Metal backend and Wayland are not covered by any test in this epic.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | Every new key is in the registry and in SDD-000 | `cargo test -p reforgeon-core --test settings_registry_drift` | Passes |
| AC-5 | Round trip for the new keys through the CLI | `cargo test -p reforgeon-cli --test settings_overlay_roundtrip` | Passes |
| AC-6 | Handshake with the fake engine persists a valid change | `cargo test -p reforgeon-cli --test overlay_handshake` | Passes; the disc image is unchanged |
| AC-7 | Hostile events change nothing | `cargo test -p reforgeon-cli --test overlay_hostile` | Passes |
| AC-8 | No dependency added | `git diff --stat` against the branch point for `Cargo.toml` and `Cargo.lock` | No change |
| AC-9 | No `unsafe` | search for `unsafe` in `crates/` | No match |
| AC-10 | No game data, local path or telemetry in the diff | inspection | None (hand-off statement) |
| AC-11 | Runtime half (BLOCKED, not part of the launcher acceptance) | manual checklist of section 9 on the fork | Recorded as aggregates when B-1 is resolved |

## 14. Required evidence

Command outputs with test counts before and after, the list of new keys compared with the SDD-000 table, the fake-engine hostile case list and results, the statement that no dependency changed (`Cargo.lock` untouched), and for the runtime half only: measured overlay figures with the machine class, engine reference and date. Metadata only.

## 15. Definition of done

- Every task of 8.1 committed separately, in order, each green on its own.
- Every acceptance criterion AC-1 to AC-10 run again at the final commit and passing; AC-11 stated as not run when the fork does not exist.
- No file outside the file scope changed.
- Public contracts of section 7 exist with exactly the listed names.
- Hand-off written, with the SDD-000, SDD-030, PRD and CHANGELOG proposals; no background process left running.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The fork has no pause or no way to draw on top of the final image | Medium | The menu runs the game behind it, or the overlay cannot be drawn | The menu states the behaviour; D-6 fallback; stop and report in `TASK-383` |
| Users expect DLSS or a hard minimum FPS | High | Disappointment, issue noise | Section 1 summary and registry text say what each does; menu labels |
| FSR 1 reference shader licence differs from the repository-level file | Low | Cannot ship the pass | Read the exact file licences in `TASK-388`; own implementation from the published description |
| Snapshot or event contract differs from what the fork can do | Medium | Rework of `TASK-376` to `TASK-380` | Contract kept small; O-2 confirmed with the fork before the runtime half; versioned schema |
| The fork couples guest and presentation in a way that makes a frame cap slow the game or drop frames | Medium | Wrong behaviour, bug reports | O-10; range limited and capability-gated until measured (D-7); `0` matches the title rate |
| Settings written by the runtime and the launcher GUI at the same time | Low | Lost write | Core is the only writer under the settings lock (D-2) |
| Guest text forges an event | Medium | A setting changes without the user acting | Stdout only, reserved prefix, per-run token, per-game scope only (D-3, D-17); `TASK-383` |
| Hostile runtime floods events | Low | CPU use, log noise | Coalescing and caps in section 6.4 and 10, `TASK-384` |
| Events stop after the run log budget is exhausted | Medium | A late change is lost | Tap before the log write (D-16); `TASK-380` test |
| The settings lock is held or the disk is full when an event is applied | Low | A change is silently not stored | Drop and count, never stop the game; reported once (D-18, D-19); no acknowledgement (O-12) |
| Per-game forced filtering breaks a title | Medium | Visual bugs | Default `native`; per-game override; compatibility report records the setting |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) when:

- A premise is false: a cited file, function, key or contract does not match the repository (for example `Core::run_options` has changed shape).
- A change outside the file scope, a dependency outside the allow-list, or `unsafe` would be needed.
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped or weakened.
- The real engine, the fork, a network access or game data would be needed.
- The section 6.4 additions are not yet in the shared definitions (the epic does not start).
- Any change to `docs/sdds/` or the design documents is needed (proposals only).

## 18. Rollback

The branch is discarded before integration, or the integrated commits are reverted in reverse order. Unsafe to revert after release: a user's `config.toml` or `settings.toml` containing the new keys would be rejected by an older version (unknown keys are `RF-CFG-001`, EPIC-009 D-9). Mitigation: the keys are added in one release and not removed afterwards; the snapshot file is regenerated on each run and can be deleted at any time.

## 19. Parallelisation

- The launcher half edits `reforgeon-core` (settings, run), `reforgeon-engine` (request, fake engine) and CLI tests; it conflicts with any epic editing `settings.rs` at the same time (EPIC-010, 011, 013 add keys there). The orchestrator integrates one key-adding epic at a time and rebases the drift test.
- EPIC-013 (input) and EPIC-018 (accessibility) can run alongside after `TASK-374`; they consume `overlay.hotkey`, `overlay.gamepad_chord` and the accessibility keys.
- The runtime half waits for B-1 and EPIC-016; nothing waits for it.
- The orchestrator integrates first: the shared-definitions additions of section 6.4.

## 20. Hand-off for review

The reviewer receives this epic, its acceptance criteria, the public contracts, the diff against the branch point and the final commit. The hand-off lists: the commits with the verification result of each; each acceptance criterion as pass or fail; dependency changes (none expected, `Cargo.lock` note); deviations with reasons; the list of open questions below; and what was not verified (the whole runtime half).

Open questions for the owner:

- **O-1**: Confirm that the menu extends the existing CPU-drawn quick menu and that no UI library is vendored unless `TASK-385` measures a need (D-4).
- **O-2**: The name of the flag or variable that carries the snapshot path, and whether the fork prefers stdin or a socket for events; to be set with the fork.
- **O-3**: Confirm the existing chord `select+start` as the default and accept the 300 ms Select delay toward the game that it implies.
- **O-4**: Confirm on a real run that the existing pause at the end of the frame also stops audio, timers, the IOP and DMA (D-6).
- **O-5**: Where the fork writes state files, how many slots, whether a state is bound to the build id, and who accounts for them in the core (D-13); until answered the System entries stay conditional.
- **O-6**: Accept the recorded negative decision on DLSS, XeSS, FSR 2 and FSR 3, or open a legal review of the NVIDIA licence (clause 4(e)) against the licensing of the distributed runtime.
- **O-7**: Keep `run.fullscreen` as an alias of `video.window_mode` or deprecate it.
- **O-8**: Accept that a native screen-reader tree inside the game window is not promised.
- **O-9**: Whether a minimum FPS should exist at all (D-8) given that it is only a dynamic-resolution target.
- **O-10**: How the fork couples the guest vertical blank to presentation; the answer decides what `video.fps_limit` can do (D-7).
- **O-11**: Whether dynamic resolution needs a fractional internal scale and the key `video.min_scale` (D-8).
- **O-12**: Whether a rejected value needs an acknowledgement to the menu, which would need a second channel (D-18).
- **O-13**: Whether the runtime may keep writing `keys.ini` for registry settings when started by the launcher, or must stop (D-24; the plan assumes it must stop).
- **O-14**: Whether the localised menu needs an extended font atlas in this epic or in EPIC-018 (D-23).
