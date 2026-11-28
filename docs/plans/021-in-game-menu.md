# EPIC-021: In-game menu (F1 overlay)

## Summary

- Detailed plan, written on 2026-11-28 after a source survey (section 6.1). Nothing in this file is implemented.
- Goal: a menu that belongs to this project and opens with F1 (or a gamepad chord) while a built game runs: performance readout, graphics, audio, controls and system sections, in the manner of the in-game menus of other open-source recompilation and port projects.
- Two halves with different readiness. The **launcher half** (settings keys, an effective-settings snapshot written before launch, a validated event channel that brings changes back, CLI round trip, a fake-engine contract) needs no real engine and is startable. The **runtime half** (the overlay drawn inside the game window) lives in the engine fork and is BLOCKED on B-1 (the owner creates the fork, EPIC-016).
- Honest scope of "modern optimisations": internal resolution scale, spatial upscaling (FSR 1 class), frame cap, vsync, frame pacing, window modes and filters are realistic. DLSS, XeSS, FSR 2 and FSR 3 are not: they need per-frame motion vectors and depth that a PS2 renderer does not have, and the DLSS SDK licence forbids use that makes the SDK subject to an open-source licence (the application is GPL-3.0). A real "minimum FPS" cannot be forced; it is delivered as a dynamic resolution target and a warning (section 6.2).
- Nineteen tasks in the block `TASK-370` to `TASK-389`: twelve startable (`TASK-370` to `TASK-381`), seven BLOCKED runtime tasks (`TASK-382` to `TASK-388`), `TASK-389` reserved.
- New keys, one event and one snapshot file are proposals in section 6.4; they shall be added to `docs/sdds/000-shared-definitions.md` and `docs/sdds/030-engine-adapter.md` before `TASK-371`.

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
| Crates touched | `crates/reforge-core/`, `crates/reforge-engine/` (request field and fake engine), `crates/reforge-cli/` (tests only); runtime half: the engine fork repository |
| Branch | `epic/021-in-game-menu` from the active release branch |
| Target release | planned `v0.5.0` for the launcher half; runtime half not assigned |
| Wave | To be set by the orchestrator |
| Task identifier block | `TASK-370` to `TASK-389` (`TASK-370` to `TASK-388` used, `TASK-389` reserved). The roadmap hands `TASK-210` upward in blocks of 20 to epics 008, 012, 013 and 015 to 020 (eight blocks, `TASK-210` to `TASK-369`); this block is the next one after them |

## 2. Objective

After the launcher half, every setting the menu shows has a registered key with type, range, default and scope; `reforge config set video.fps_limit 120` and its per-game form validate and round trip; before a run the core writes a versioned snapshot of the effective values for the runtime to read; the runtime can send setting changes back as JSON Lines events that the core validates (type, range, key, rate and size) and persists to the global or per-game file, with the core as the only writer; and a fake engine proves the whole handshake including hostile input. After the runtime half (BLOCKED), pressing F1 in a running game opens the menu, pauses the game by default, and every section changes its setting live or says that a restart is needed.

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
| Save and load of machine state from the menu | Not scheduled: the engine has no confirmed state save (section 6.2, O-5) |
| Frame interpolation to a higher rate than the game logic (RT64-style) | Not scheduled: needs per-game scene knowledge (section 6.2) |

## 5. Scope and out of scope

### 5.1 In scope

- Registry keys `overlay.*`, `video.*` and `audio.*` and their validation (`TASK-370` to `TASK-374`).
- The effective-settings snapshot and its writer (`TASK-375`), the request field and the fake engine (`TASK-376`).
- The event channel from the runtime and its core-side handler, with caps (`TASK-377`, `TASK-378`).
- CLI round trip, end-to-end handshake and hostile-input tests (`TASK-379` to `TASK-381`).
- BLOCKED runtime work: toolkit integration, F1 shell, Performance, Graphics, Audio, Controls and System sections (`TASK-382` to `TASK-388`).

### 5.2 Out of scope

- DLSS, XeSS, FSR 2 and FSR 3 (section 6.2); neither the SDKs nor any binary of them is added.
- Frame generation and interpolation of any kind.
- Save states, rewind, fast-forward and a cheat or mod browser inside the menu (EPIC-010, 011, 012 own them).
- A menu that edits `settings.toml` directly from the runtime; the core is the only writer.
- GUI settings screens and the launcher's visual implementation (EPIC-008, EPIC-018).
- Per-game graphics fixes ("hacks") and any per-game logic: universal code only.
- Telemetry, crash upload, online lookup (forbidden by `NFR-PRIV-001`).

### 5.3 File scope

- `crates/reforge-core/src/settings.rs` (keys and validation), new `src/runtime_settings.rs` (snapshot) and `src/overlay_events.rs` (event handler), `src/run.rs` (write the snapshot, attach the handler), `src/lib.rs` (declare and re-export only), `tests/settings_overlay_*.rs`, `tests/support/`.
- `crates/reforge-engine/src/request.rs` or the module that defines the run request (one new field, `settings_snapshot`), `src/process.rs` only for forwarding the stdout lines, `tests/support/fake_engine.rs` (new fake behaviours), `tests/overlay_*.rs`.
- `crates/reforge-cli/tests/` only (round trip and end-to-end); no handler change is expected because `config` is generic over the registry. A handler change is a stop condition.
- Runtime tasks (`TASK-382` to `TASK-388`) edit the engine fork repository, which is outside this repository; they are BLOCKED and have no file scope here.
- Shared files: the root `Cargo.toml` is never edited. No dependency is added to this repository (`std`, `serde_json`, `toml` already used). `Cargo.lock` must not change; if it does, stop.
- Everything else is read-only, including `docs/`, `crates/reforge-disc/`, `crates/reforge-analysis/`.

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

### 6.2 Decisions

| Id | Question | Decision |
| --- | --- | --- |
| D-1 | Where does the menu live? | In the runtime, inside the game window, drawn by the engine fork's renderer after the scene and the upscaling pass. The launcher never draws into the game. The launcher owns the keys, validation and persistence (`FR-RUN-013`) |
| D-2 | Who writes settings files? | Only the core. The runtime reads a snapshot and sends events. This keeps one atomic writer, one validator and no path to `games/<GameId>/` from the runtime beyond reading its snapshot |
| D-3 | Hand-off mechanism | Before launch the core writes `games/<GameId>/runtime-settings.json` (versioned, effective values with their source) and passes its path through one typed request field; the runtime emits `overlay.setting_changed` as JSON Lines on its standard output. Rationale: SDD-030 already reads engine stdout as events and passes the disc and memory card by flag; no new channel kind (socket, pipe) is introduced. The flag or environment name is a proposal for SDD-030 and is confirmed against the fork when it exists (O-2) |
| D-4 | UI technology inside the runtime | Recommended: Dear ImGui (MIT) for the first delivery: proven for the F1-menu pattern in libultraship, small, has keyboard and gamepad navigation and backends for the graphics APIs the engine needs. Alternative: RmlUi (MIT), used by Zelda64Recomp, better for styled TV-mode layouts and larger-text accessibility at the cost of a heavier build (FreeType, an SVG library). Own widget code is rejected (accessibility and text rendering cost). Both are MIT and compatible with a GPL-3.0 application (ADR-0001); either enters through the fork's build, not through this repository's allow-list, and is listed in `THIRD_PARTY_NOTICES.md`. `TASK-382` records the choice after a size, build-time and gamepad-navigation comparison on the real fork; the recommendation changes only on evidence (O-1) |
| D-5 | Hotkey and chord | Default `F1`, configurable (`overlay.hotkey`); gamepad chord configurable (`overlay.gamepad_chord`), default proposed `select+r3` (low collision with game inputs; confirm with the owner, O-3). Both are consumed while the game is not paused only for the press that opens the menu; while the menu is open all keyboard and gamepad input goes to the menu |
| D-6 | Pausing | Default: opening the menu pauses the guest at the next frame boundary (`overlay.pause_on_open` = true). If the runtime cannot pause (not confirmed, O-4), the key stays but the menu says the game keeps running and audio is muted while open. Frame-time figures exclude paused time |
| D-7 | Frame rate: maximum | `video.fps_limit` (0 = unlimited) is a presentation cap, never above the display's rate when vsync is on. It does not change the speed of the game: the PS2 game logic is tied to the display field rate of the title (50 or 60 Hz), so the cap above that rate only matters with interpolation, which is out of scope. The menu labels it "presentation cap" and shows a note when the value exceeds the title rate |
| D-8 | Frame rate: minimum | A hard minimum is impossible (the game cannot be made faster by a setting). `video.fps_floor` (0 = off) is a target for **dynamic internal resolution**: when the measured rate stays under the floor, the runtime lowers `run.scale` in steps (never below 1) and raises it when there is headroom; it also shows a low-rate warning in the HUD. The key meaning is stated in its registry text so that nobody expects more |
| D-9 | Upscaling | Offered: internal resolution scale (existing `run.scale`, 1 to 8, engine confirmation of 4 to 8 still open as in EPIC-009 O-5) and a spatial upscale pass of the FSR 1 class. FSR 1 is a single-frame spatial pass (EASU and RCAS), needs no motion vectors, and the AMD licence file is MIT. The project would write its own shader pass from the published algorithm description or use the MIT-licensed reference shaders with notice; this is decided in `TASK-386` after the licence of the exact files used is read. Not offered: DLSS (SDK licence clause 4(e) conflicts with a GPL-3.0 application; also needs motion vectors, depth and per-frame jitter; vendor GPU only), XeSS (binary-only licence, no modification, same motion vector need), FSR 2 and FSR 3 (temporal, need motion vectors and depth). The PS2 renderer receives GS drawing commands without per-object motion vectors; a per-game hook to synthesise them is per-game logic and out of scope. This is a recorded negative decision, revisited only if the owner opens a legal review of the DLSS licence (O-6) |
| D-10 | Window mode | `video.window_mode` enum `windowed`, `borderless`, `fullscreen`. Existing `run.fullscreen` (boolean, not applied) stays valid: `true` means `fullscreen`, and when both are set `video.window_mode` wins and `config list` shows the source. A migration note is recorded; no value is rewritten (O-7) |
| D-11 | Texture filtering and anti-aliasing | `video.texture_filter` (`native`, `bilinear`), `video.anisotropy` (1, 2, 4, 8, 16), `video.msaa` (off, 2, 4, 8) and `video.fxaa` (bool) are registered; each carries a "feasible" flag in the registry text and the runtime reports unsupported values back as an event so the menu greys them out (the core accepts the key either way). Forcing filtering on a PS2 title can break effects that rely on point sampling, so the default is `native` and per-game override is the escape hatch |
| D-12 | Audio keys | `audio.volume` (master, 0 to 100) and `audio.mute_when_unfocused` are registered. Separate music and effects volume are NOT registered: PS2 titles mix their own streams in the game's IOP and SPU2 software, the recompiled runtime sees one stereo mix, and no evidence exists of separable buses (ADR-0008 item 7 lists sound accuracy as not established). `audio.latency_ms` and `audio.output_device` are registered as "Proposed", applied only when the runtime exposes them; `FR-GH-009` (audio latency offset for rhythm titles, EPIC-020) shares `audio.latency_ms` rather than adding a second key |
| D-13 | Save and load state | Not in the first menu. The engine contract has no state save (O-5). The System section holds only "Resume", "Reset keybinds to defaults", "Quit to launcher" (closes the game the way `FR-RUN-006` does: ask, then end) |
| D-14 | Per-game scope | Each change in the menu carries a scope choice, "this game" (default) or "all games", mapped to `settings.toml` in the game directory or `config.toml`. Keys that are global-only are not offered per game, as `RF-CFG-004` already enforces |
| D-15 | Launcher visual consistency | The overlay reuses the tokens and the chosen launcher direction of `docs/design/launcher-models.md` (recommendation: model B "Shelf" as the default launcher with model A "Arena" as the full-screen TV mode, on shared tokens): same colour roles, type scale and focus ring, large-target layout in TV mode, key-hint line plus gamepad prompts. The overlay does not import launcher code; it consumes the exported token values through a small data file generated by the design tooling (`TASK-382` decides the format). A dark panel with 80 percent opacity by default so the game stays visible behind it, with `high-contrast` forcing opaque |

### 6.3 Menu sections

| Section | Content | Applies |
| --- | --- | --- |
| Performance | FPS counter (off, FPS only, compact, full), frame-time graph with the last 240 frames, 1 percent low, `video.fps_limit`, `video.vsync`, `video.frame_pacing` (`auto`, `late`, `early`, as the MangoHud wording), `video.fps_floor` with `video.dynamic_resolution` | Live |
| Graphics | `video.window_mode`, `video.resolution` (window size), `run.scale`, `video.aspect` (`auto`, `4:3`, `16:9`, `stretch`; widescreen uses the engine's existing option and works only for titles that support it), `video.upscale` (`none`, `bilinear`, `fsr1`) and `video.sharpness`, `video.texture_filter`, `video.anisotropy`, `video.msaa`, `video.fxaa`, graphics backend (`run.backend`, restart) | Live except window size in fullscreen, backend, MSAA change (restart) |
| Audio | `audio.volume`, `audio.mute_when_unfocused`, latency and output device when exposed | Live |
| Controls | Shows the active device and profile; a link "Open mapping" that, in the launcher, opens the EPIC-013 mapping screen; no mapping logic here. `overlay.hotkey` and `overlay.gamepad_chord` rebinding | Live |
| System | Resume, quit to launcher, overlay options (`overlay.scale`, `overlay.opacity`, `overlay.reduced_motion`, `overlay.high_contrast`, `overlay.hud_position`), "Reset this game to defaults" (maps to `config unset` of the keys of the section) | Live |

### 6.4 Proposed additions to the shared definitions (before `TASK-371`)

The orchestrator adds these to `docs/sdds/000-shared-definitions.md` section 9.1 (keys), section 7 (event) and `docs/sdds/030-engine-adapter.md` (request). They are proposals: ranges are starting points that the runtime half can only tighten after a test on the fork. No new error code is registered: `RF-CFG-001`, `RF-CFG-002` and `RF-CFG-004` are reused.

| Key | Type | Default | Scope | Meaning |
| --- | --- | --- | --- | --- |
| `overlay.enabled` | boolean | `true` | global and per game | The in-game menu can be opened |
| `overlay.hotkey` | string, a key name from a fixed list (`F1` to `F12`, `Tab`, `Backquote`) | `"F1"` | global | Keyboard key that opens and closes the menu |
| `overlay.gamepad_chord` | string, up to three button names joined by `+`, or `""` | `"select+r3"` | global | Gamepad chord that opens the menu; empty disables it |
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
| `video.fps_limit` | integer, 0 or 20 to 1000 | `0` | global and per game | Presentation cap; 0 is unlimited (D-7) |
| `video.frame_pacing` | enum `auto`, `late`, `early` | `"auto"` | global and per game | When the limiter waits relative to presenting |
| `video.fps_floor` | integer, 0 or 15 to 120 | `0` | global and per game | Target for dynamic resolution; 0 is off (D-8) |
| `video.dynamic_resolution` | boolean | `false` | global and per game | Allow the runtime to lower `run.scale` to hold `video.fps_floor` |
| `video.upscale` | enum `none`, `bilinear`, `fsr1` | `"none"` | global and per game | Final-image upscale pass (D-9) |
| `video.sharpness` | integer, 0 to 100 | `50` | global and per game | Sharpening amount of the upscale pass |
| `video.texture_filter` | enum `native`, `bilinear` | `"native"` | global and per game | Texture filtering override |
| `video.anisotropy` | enum `1`, `2`, `4`, `8`, `16` (string) | `"1"` | global and per game | Anisotropic filtering |
| `video.msaa` | enum `off`, `2`, `4`, `8` (string) | `"off"` | global and per game | Multisample anti-aliasing; restart |
| `video.fxaa` | boolean | `false` | global and per game | Post-process anti-aliasing |
| `audio.volume` | integer, 0 to 100 | `100` | global and per game | Master volume |
| `audio.mute_when_unfocused` | boolean | `true` | global | Silence the game when its window loses focus |
| `audio.latency_ms` | integer, 0 to 500 | `0` | global and per game | Output latency offset; `0` is runtime default; applied only when the runtime exposes it |
| `audio.output_device` | string, up to 128 characters, no control characters | `""` | global | Device name; empty is the system default |

Event (JSON Lines on the runtime's standard output, one object per line, up to 4,096 bytes):

```json
{ "event": "overlay.setting_changed", "key": "video.fps_limit", "value": 120, "scope": "game" }
{ "event": "overlay.capabilities", "unsupported": { "video.msaa": ["8"], "video.fxaa": true } }
{ "event": "overlay.opened" }
{ "event": "overlay.closed" }
```

Snapshot file `games/<GameId>/runtime-settings.json`, written by the core atomically before each run, mode readable by the user only where the platform supports it, replaced on the next run:

```json
{ "schema": 1, "game": "SLUS-00000", "values": { "video.fps_limit": { "value": 0, "source": "default" } } }
```

Request field proposal (SDD-030): `settings_snapshot`, an absolute path inside the data directory, passed as a typed field. The runtime flag or variable name that carries it is decided with the fork (O-2).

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

- While the menu is closed, only the hotkey and the chord are inspected; no other input is consumed. While open, keyboard, mouse and gamepad input go to the menu and none reaches the game.
- On opening, held game buttons are released toward the game (a synthetic release), and on closing, input state is re-read, so no button sticks.
- The cursor is shown while open in windowed mode and restored on close; in fullscreen the menu is fully usable without a mouse.
- A controller connected or disconnected while the menu is open does not lose the focus (`FR-INPUT-005` wording reused).
- The menu never captures the OS-level window controls (Alt+F4 still closes the window).

### 6.7 Accessibility

`NFR-A11Y-001` to `NFR-A11Y-004` apply to the overlay: full keyboard and gamepad navigation with a visible focus ring and no focus trap (cancel or the hotkey always closes); text scale 50 to 300 percent (`overlay.scale`); no information by colour alone (graphs have labels and values); a high-contrast mode (`overlay.high_contrast`); reduced motion (`overlay.reduced_motion`, also on when the launcher's reduced-motion preference is set); every control has a text label that screen-reader integration from EPIC-018 can later expose (a native accessibility tree inside a game renderer is not promised; recorded as a limit, O-8). Language follows `ui.language`.

### 6.8 Performance budget of the overlay

Budgets, to be measured on the fork with the reference machine of the test set: menu closed and HUD off, at most 0.05 ms per frame (hotkey poll only); HUD `compact`, at most 0.3 ms per frame of CPU and no per-frame heap allocation (fixed ring buffer for the frame times); menu open, at most 1.0 ms per frame; frame-time graph window 240 frames; draw calls added by the overlay at most 50; resident memory added by the overlay at most 32 MiB. The figures are targets, not measurements; `TASK-385` and `TASK-382` record the measured values with the machine class and engine reference, and a budget can be changed only with a recorded reason.

### 6.9 Modules (launcher half)

- `settings.rs`: the key table gains the section 6.4 keys; `registry()` and the drift test of EPIC-009 pick them up; cross-key rules (for example `video.fps_floor` above a non-zero `video.fps_limit` is `RF-CFG-002`) are checked at set time.
- `runtime_settings.rs`: `RuntimeSnapshot` built from the resolved values, serialised once, written atomically. No game content, no paths other than the data-directory-relative game id.
- `overlay_events.rs`: a bounded line parser and handler. A line over 4,096 bytes, an unknown event, an unknown or global-only key for the scope, an invalid value or a rate above 20 events per second is dropped, counted and reported once per run as a warning event; it never stops the game.
- `run.rs`: writes the snapshot, sets the request field, attaches the handler to the engine event stream.

## 7. Public contracts

Planned, crate `reforge-core` unless stated:

```rust
// module runtime_settings
pub const SNAPSHOT_SCHEMA: u32 = 1;
pub struct RuntimeSnapshot { pub schema: u32, pub game: GameId, pub values: Vec<SnapshotValue> }
pub struct SnapshotValue { pub key: String, pub value: serde_json::Value, pub source: Source }
impl Core {
    pub fn write_runtime_snapshot(&self, game: &GameId) -> Result<PathBuf, CoreError>; // under the data directory
}

// module overlay_events
pub enum OverlayEvent { SettingChanged { key: String, value: serde_json::Value, scope: Scope }, Capabilities(...), Opened, Closed }
pub const MAX_LINE_BYTES: usize = 4096;
pub const MAX_EVENTS_PER_SECOND: u32 = 20;
pub fn parse_overlay_line(line: &str) -> Result<OverlayEvent, OverlayLineError>;
impl Core {
    pub fn apply_overlay_event(&self, game: &GameId, event: OverlayEvent) -> Result<(), CoreError>; // RF-CFG-001, -002, -004
}
```

Crate `reforge-engine`: one field `settings_snapshot: Option<PathBuf>` on the run request (typed, never a shell string). The fake engine gains the behaviours `overlay-ok`, `overlay-hostile` and `overlay-flood` (section 9). A later epic may use only what is listed here. The exact signatures are fixed by the tests of `TASK-375` to `TASK-378`; a signature change after that is a contract change reported to the orchestrator.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command. Commit trailer `Refs: EPIC-021 TASK-NNN`. Commands run from the repository root.

### 8.1 Tasks to execute (launcher half; after the section 6.4 additions)

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-370` | Add the `overlay.*` keys with types, ranges, defaults and scope to the key table, with registry unit tests per key | `crates/reforge-core/src/settings.rs` | `cargo test -p reforge-core settings_overlay_keys` | Every key valid at the bounds, rejected one outside, per-game refusal for global-only keys |
| `TASK-371` | Add the `video.*` keys (window mode, resolution, aspect, vsync, fps limit, pacing, floor, dynamic resolution, upscale, sharpness, texture filter, anisotropy, msaa, fxaa) | `crates/reforge-core/src/settings.rs` | `cargo test -p reforge-core settings_video_keys` | Same matrix; `video.resolution` rejects malformed strings and out-of-range sizes |
| `TASK-372` | Add the `audio.*` keys | `crates/reforge-core/src/settings.rs` | `cargo test -p reforge-core settings_audio_keys` | Bounds and device-name rules tested (control characters, length 129) |
| `TASK-373` | Extend the EPIC-009 drift test so that SDD-000 section 9.1 equals `registry()` for the new keys | `crates/reforge-core/tests/settings_registry_drift.rs` | `cargo test -p reforge-core --test settings_registry_drift` | Passes; fails when a key is removed from either side |
| `TASK-374` | Cross-key validation at set time (`fps_floor` against `fps_limit`; `dynamic_resolution` needs `fps_floor`; `video.window_mode` against `run.fullscreen` precedence reported in `config list`) | `crates/reforge-core/src/settings.rs` | `cargo test -p reforge-core settings_cross_key` | Each rule has an accept and a reject case; sources reported |
| `TASK-375` | Build and atomically write the runtime snapshot (`RuntimeSnapshot`, `Core::write_runtime_snapshot`) | `crates/reforge-core/src/runtime_settings.rs`, `src/lib.rs` | `cargo test -p reforge-core runtime_snapshot` | Golden JSON for a fixed settings set; crash-safe replace; file under the data directory; no path of the user's disc inside |
| `TASK-376` | Add the `settings_snapshot` request field and fake-engine behaviour `overlay-ok` (reads the snapshot and prints the events of section 6.4) | `crates/reforge-engine/src/`, `crates/reforge-engine/tests/support/fake_engine.rs`, `crates/reforge-engine/tests/overlay_request.rs` | `cargo test -p reforge-engine --test overlay_request` | The path reaches the child as a typed argument, nothing from the user's environment is forwarded, snapshot content is read back |
| `TASK-377` | Add the bounded line parser `parse_overlay_line` | `crates/reforge-core/src/overlay_events.rs` | `cargo test -p reforge-core overlay_parse` | Valid lines parse; over-long, non-UTF-8, unknown event, wrong types are errors, never panics; a property test over random bytes |
| `TASK-378` | Add `Core::apply_overlay_event`: validate through the settings store, persist to the right file by scope, rate limit | `crates/reforge-core/src/overlay_events.rs`, `src/run.rs` | `cargo test -p reforge-core overlay_apply` | Valid change persisted and visible through `config get`; invalid value, global-only key at game scope, unknown key rejected with the registered code and the file unchanged; flood limited to 20 per second |
| `TASK-379` | CLI round trip of the new keys, global and per game, `config list` grouping and `unset` | `crates/reforge-cli/tests/settings_overlay_roundtrip.rs` | `cargo test -p reforge-cli --test settings_overlay_roundtrip` | Set, get, list with sources, unset, errors with exit codes |
| `TASK-380` | End-to-end run with the fake engine: snapshot written, `overlay-ok` events applied, `config get` shows the change after the run | `crates/reforge-cli/tests/overlay_handshake.rs` | `cargo test -p reforge-cli --test overlay_handshake` | Setting changed by the fake engine is persisted; the user's disc image is byte-identical; the run exits 0 |
| `TASK-381` | Hostile fake engine behaviours (`overlay-hostile`, `overlay-flood`): oversized line, escape of the data directory in a key, value type confusion, flood | `crates/reforge-engine/tests/support/fake_engine.rs`, `crates/reforge-cli/tests/overlay_hostile.rs` | `cargo test -p reforge-cli --test overlay_hostile` | No settings change from invalid events, at most one warning per run, the run result is unchanged, memory use bounded |

### 8.2 Tasks BLOCKED until B-1 (runtime half, engine fork repository)

These are written as tasks so that numbering is stable. No senior starts them until the owner creates the fork and the orchestrator records the fork pin. Verification commands are placeholders to be replaced by the fork's own build and test commands at that time.

| Task | Objective | Condition |
| --- | --- | --- |
| `TASK-382` | Decide the UI toolkit (D-4) with a measured comparison on the fork (build time, binary size, gamepad navigation, text scaling) and record it as an ADR; choose the token data format of D-15 | B-1; fork builds locally |
| `TASK-383` | Overlay shell: F1 and chord toggle, input capture and release rules (section 6.6), pause on open, snapshot read, event emission | `TASK-382` |
| `TASK-384` | System and Controls sections | `TASK-383` |
| `TASK-385` | Performance section: FPS counter, frame-time graph, frame limiter, vsync, pacing, dynamic resolution; measure the budget of section 6.8 | `TASK-383` |
| `TASK-386` | Graphics section: window modes, resolution, `run.scale`, aspect, upscale pass of the FSR 1 class after the exact licence of the files used is read, filters, MSAA and FXAA where the renderer supports them | `TASK-383` |
| `TASK-387` | Audio section: volume, unfocused mute, latency and device when the runtime exposes them | `TASK-383` |
| `TASK-388` | Accessibility pass: scale, high contrast, reduced motion, navigation with keyboard only and gamepad only; record the result | `TASK-384` to `TASK-387` |

`TASK-389` is reserved.

## 9. Test strategy

- **Without the real engine** (the whole launcher half): unit tests of keys, ranges and cross-key rules; the drift test against SDD-000; golden snapshot; parser tests including a property test over random byte lines; the settings handler against an in-memory store and a temporary data directory; CLI round trip; end-to-end handshake through the real dispatcher with the fake engine.
- **Fake engine contract**: `overlay-ok` reads the snapshot and prints valid events; `overlay-hostile` prints an oversized line, invalid UTF-8, a key `../config`, a string where a number is expected, a global-only key at game scope; `overlay-flood` prints a few thousand events in one second. The expectation for hostile input is that nothing changes on disk and the game process result is unaffected.
- **Data**: all synthetic, built in test code; no disc data, no retail content, no screenshots of games.
- **Runtime half**: unit tests inside the fork; a manual checklist on the maintainers' machine (open, navigate with keyboard only, with gamepad only, change each setting, close, confirm no stuck input), recorded as aggregates. Visual and timing behaviour cannot be proven by this repository's CI and is not claimed.
- Not covered: the real renderer, real audio devices, real gamepads, the frame budget; each stays "not verified" until the runtime half runs on a real machine.

## 10. Security

- Trust boundary: the runtime is an external process and its output is untrusted input, exactly like the engine's other output. Caps: 4,096 bytes per line, 20 events per second, 64 distinct keys per run, one warning per run for dropped lines.
- A key from the runtime is looked up only in the registry; a key is never used to build a path. The snapshot path is a typed field built by the core under the data directory; the runtime receives no other writable path from this feature.
- The runtime never receives the user's disc path through this feature; the snapshot holds no path and no game content.
- Privacy: no network, no telemetry, no identifier leaves the machine (`NFR-PRIV-001`); the overlay does not log frame-time figures anywhere except into the local run record that already exists. Nothing logged contains a user name or a path.
- `overlay.output_device` is a text value that is displayed and passed to the audio API only by the runtime; the core stores it as given after the control-character check and length cap.
- A setting that would put the window or the process in an unusable state (zero-size window, frame cap of 0 with vsync off on a headless machine) is bounded by the ranges above; the runtime also clamps.
- Tests: `TASK-377`, `TASK-378`, `TASK-381`.

## 11. Performance

The overlay budget is section 6.8, to be measured in `TASK-385` with the command defined there on the fork. For this repository: the handler processes at most 20 events per second, each a bounded parse and one small atomic file write; the snapshot is under 8 KiB; `run` start-up gains one small file write. "No budget at this stage" applies to the launcher half beyond these bounds. Memory is bounded by the caps of section 10.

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
| AC-4 | Every new key is in the registry and in SDD-000 | `cargo test -p reforge-core --test settings_registry_drift` | Passes |
| AC-5 | Round trip for the new keys through the CLI | `cargo test -p reforge-cli --test settings_overlay_roundtrip` | Passes |
| AC-6 | Handshake with the fake engine persists a valid change | `cargo test -p reforge-cli --test overlay_handshake` | Passes; the disc image is unchanged |
| AC-7 | Hostile events change nothing | `cargo test -p reforge-cli --test overlay_hostile` | Passes |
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
| FSR 1 reference shader licence differs from the repository-level file | Low | Cannot ship the pass | Read the exact file licences in `TASK-386`; own implementation from the published description |
| Snapshot or event contract differs from what the fork can do | Medium | Rework of `TASK-375` to `TASK-378` | Contract kept small; O-2 confirmed with the fork before the runtime half; versioned schema |
| Frame cap above the game logic rate confuses users | Medium | Bug reports | D-7 note in the menu; cap range up to 1000 only with the note |
| Settings written by the runtime and the launcher GUI at the same time | Low | Lost write | Core is the only writer under the settings lock (D-2) |
| Hostile runtime floods events | Low | CPU use, log noise | Caps in section 10, tests in `TASK-381` |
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

- The launcher half edits `reforge-core` (settings, run), `reforge-engine` (request, fake engine) and CLI tests; it conflicts with any epic editing `settings.rs` at the same time (EPIC-010, 011, 013 add keys there). The orchestrator integrates one key-adding epic at a time and rebases the drift test.
- EPIC-013 (input) and EPIC-018 (accessibility) can run alongside after `TASK-373`; they consume `overlay.hotkey`, `overlay.gamepad_chord` and the accessibility keys.
- The runtime half waits for B-1 and EPIC-016; nothing waits for it.
- The orchestrator integrates first: the shared-definitions additions of section 6.4.

## 20. Hand-off for review

The reviewer receives this epic, its acceptance criteria, the public contracts, the diff against the branch point and the final commit. The hand-off lists: the commits with the verification result of each; each acceptance criterion as pass or fail; dependency changes (none expected, `Cargo.lock` note); deviations with reasons; the list of open questions below; and what was not verified (the whole runtime half).

Open questions for the owner:

- **O-1**: Dear ImGui (recommended) or RmlUi for the overlay in the fork (D-4).
- **O-2**: The name of the flag or variable that carries the snapshot path, and whether the fork prefers stdin or a socket for events; to be set with the fork.
- **O-3**: Default gamepad chord (`select+r3` proposed).
- **O-4**: Whether the runtime can pause the guest at a frame boundary.
- **O-5**: Whether the engine will ever offer machine state save and load (if yes, a separate epic and a System entry).
- **O-6**: Accept the recorded negative decision on DLSS, XeSS, FSR 2 and FSR 3, or open a legal review of the NVIDIA licence (clause 4(e)) with the GPL-3.0 application.
- **O-7**: Keep `run.fullscreen` as an alias of `video.window_mode` or deprecate it.
- **O-8**: Accept that a native screen-reader tree inside the game window is not promised.
- **O-9**: Whether a minimum FPS should exist at all (D-8) given that it is only a dynamic-resolution target.
