# PS2 static recompilers and recompilation on other consoles

Consulted 2026-11-28. Nothing described here was executed, built or cloned by this project; all statements come from repository metadata, READMEs, documentation and source files read at the commits listed.

## Summary

1. Generic PS2 recompilers appeared in Oct-Nov 2026: `exoteric33/ps2-native-recomp` (MIT, most mature by evidence), `ran-j/PS2Recomp` (GPL-3.0, 3.9k stars, per-game manual work), `luisbraganca/ps2n` (GPL-3.0, coupled to PCSX2), `plaught-armor/ps-recomp` (GPL-3.0, Odin), `snuri00/ps2-web-recomp` (MIT, origin of the exoteric33 line). High confidence on existence, licence and architecture (verified fact); medium-low on how many games actually run (developer claims plus third-party issue reports; not independently reproduced).
2. Ranking by evidence: exoteric33 > ran-j ~ ps2n > ps-recomp > snuri00 (superseded by its descendant) >> AnyPS2 (homebrew only, no licence). The ranking is an inference from verified facts, not a measurement.
3. Every serious generic recompiler needs a fallback for code not seen at build time (interpreter and/or runtime re-translation) and a BIOS-less HLE kernel; "AOT only, stop on miss" (ran-j default) works only with heavy per-game configuration (verified fact).
4. exoteric33 needs a C++ compiler on the end user's PC, also at play time (verified from README and source).
5. Most projects still load the game's IRX modules and run them on an R3000 interpreter (IOP LLE); HLE of the IOP is the default only in ps-recomp and AnyPS2.
6. Nobody has a "recompiled" GS: approaches are WGSL compute (slower than PCSX2 by the author's own measurement), CPU software, Vulkan, PCSX2's own GS, and paraLLEl-GS (LGPL-3.0).
7. The PS2Recomp port ecosystem contains PCSX2 (GPL-3.0+) files verbatim; only exoteric33/snuri00 present a permissive provenance story (developer claim plus grep; not a legal audit).
8. PS2 has no libultra equivalent (inference, medium-high confidence): HLE has to sit at EE syscalls, SIF RPC/IRX and hardware registers (GS/DMA/VIF/VU1), plus per-game symbol work at Sony-library boundaries. A three-tier model (AOT, overlay compiled on first sight, interpreter) is the closest precedent (PSXRecomp).

## Evidence classes

| Tag | Class |
| --- | --- |
| **[VF]** | verified fact (seen at the primary source) |
| **[DC]** | developer claim (README, docs, comments) |
| **[INF]** | inference |
| **[HYP]** | hypothesis |

"The README says X" is a developer claim about X. No project statement that a game "runs" was verified by execution.

## Primary-source re-check (2026-11-28)

These items were re-checked at the primary source; they are verified facts about what the repository or README says. Whether the games actually run remains a developer claim.

- `exoteric33/ps2-native-recomp` @ `955a125621` (2026-11-27): MIT (GitHub licence API and LICENSE file). README: public since 2026-10-28; "God of War II has been played from start to end" (tester named in the table); God of War "from power-on through the menus and the opening film into the first fight on the ship"; 61 other games "play as far as testers got"; 35 games "out of the box, with zero game-specific code"; "It is not faster than PCSX2 yet: on the same laptop PCSX2 is faster in every scene I measured"; no BIOS ("There is no BIOS. The system services a game calls ... are rebuilt in C++"); IOP drivers "come from the game's disc and really run, on an interpreter"; code not seen at build time is copied out of memory, translated, compiled by "a real C++ compiler" into a small library and loaded while the game waits ("So a C++ compiler must be on the PC; the app brings its own"); on Windows built with llvm-mingw "because ... llvm-mingw is a plain zip that the app can download by itself"; timing is "one cycle per instruction ... Transfers, vector programs and drawing take no game time at all"; VU1 programs are recorded in test runs, translated to SIMD C++, recognised by fingerprint, with interpreter plus background compile for unknown ones; graphics via wgpu-native compute programs in the GS's own memory layout; "I wrote much of the code with the help of an AI coding assistant (Claude Code)"; MPEG VLC tables adapted from Play! (BSD 2-clause).
- `snuri00/ps2-web-recomp` @ `d8a0a45227` (2026-11-12): MIT; created 2026-10-08.
- `ran-j/PS2Recomp` @ `ccc1655f4f` (2026-11-24): GPL-3.0; README title "(Experimental)"; workflow is a Ghidra-exported TOML/CSV function map plus per-game `stubs`/`skip`/instruction patches; "C++20 compiler (currently tested mainly with MSVC)"; issue #438 "RFC: support multiple recompiled images in one executable" open (created 2026-11-10). Repository created 2025-04-12, 3918 stars, 230 open issues.
- `luisbraganca/ps2n` @ `bbe4e561e7` (2026-11-27): GPL-3.0; README: translated code "takes the place of PCSX2's recompilers"; "You provide your own game and your own BIOS dump"; "A preview. It has been tried with eight games"; reports 0.93-1.00x of stock PCSX2 run time (developer claim: essentially no speed-up over PCSX2's own dynarecs); builds inside PCSX2's CMake project against PCSX2 v2.9.198. Created 2026-11-11, 2 stars, single author.
- `plaught-armor/ps-recomp`: GPL-3.0, Odin, "Static recompilation framework for PS1 and PS2 games", created 2026-10-25, 2 stars. `nicolas-fer/AnyPS2`: no licence, 0 stars, last push 2026-10-12. `yuias/PS2e`: MIT, Rust PS2 emulator, 1 star, single author.
- `Arntzen-Software/parallel-gs`: LGPL-3.0 (GitHub licence API), pushed 2026-10-05, 180 stars; `Themaister/parallel-gs` returns 404.
- PCSX2 master @ `c8e5f5692753` (2026-11-27), latest stable v2.8.2 (2026-09-04); `pcsx2/PINE.cpp` defines exactly: MsgRead8/16/32/64, MsgWrite8/16/32/64, MsgVersion, MsgSaveState, MsgLoadState, MsgTitle, MsgID, MsgUUID, MsgGameVersion, MsgStatus (no register access, breakpoints or stepping).

## Part 1 - PS2 static recompilers

### 1.1 Inventory

All verified facts via `gh api`, 2026-11-28; SHAs are default-branch HEAD at consultation.

| Repo | Licence | HEAD / date | Stars / open issues | Commits / authors | Language | State |
| --- | --- | --- | --- | --- | --- | --- |
| [ran-j/PS2Recomp](https://github.com/ran-j/PS2Recomp) | GPL-3.0 | `ccc1655f4f` / 2026-11-24 | 3918 / 230 (incl. PRs) | 171 since 2025-04-12; ~20 contributors | C++ | active |
| [exoteric33/ps2-native-recomp](https://github.com/exoteric33/ps2-native-recomp) | MIT | `955a125621` / 2026-11-27 | 248 / 34 | 319 in 31 days; first commit "Import ps2-native-recomp" 2026-10-28 | C++, Python, WGSL | very active |
| [snuri00/ps2-web-recomp](https://github.com/snuri00/ps2-web-recomp) | MIT | `d8a0a45227` / 2026-11-12 | 1489 / 2 | 275 in 22 days | C++ | active until 11-12 |
| [luisbraganca/ps2n](https://github.com/luisbraganca/ps2n) | GPL-3.0 | `bbe4e561e7` / 2026-11-27 | 2 / 0 | 73 in 17 days, single author | C++ | active; v0.4 pre-release |
| [plaught-armor/ps-recomp](https://github.com/plaught-armor/ps-recomp) | GPL-3.0 | `7dbff20aa0` / 2026-11-23 | 2 / 0 | 856 in 26 days | Odin, C, JS | active |
| nicolas-fer/AnyPS2 | none | `92f3951d2d` / 2026-10-12 | 0 / 0 | 114 in 6 days | C++/C/Asm | stale |

History shape (counts verified, reading inferred): only ran-j has a 19-month history with 20+ contributors; the others are single-maintainer bursts of 10-33 commits/day, several with agent-instruction files (CLAUDE.md/AGENTS.md) or an AI co-author in the history, so AI-assisted development is likely (inference). That does not by itself invalidate them: exoteric33 has 111 issue/PR items from many external testers with disc-specific logs.

Seen only in search listings and not verified: `AstraRecomp`, `ps2-port-engine`, `Zmbor`, `DivinePort`; other Rust emulators (`RustEE`, `ps2rs`, `pups2`) negligible. Discovery reached saturation (repeated searches returned the same set).

### 1.2 Comparison matrix

Files verified; behaviour is developer claim unless noted.

| Aspect | exoteric33 / snuri00 | ran-j | ps-recomp | ps2n | AnyPS2 |
| --- | --- | --- | --- | --- | --- |
| Input | ISO/CHD/BIN-CUE, boot ELF | ELF + TOML (+ Ghidra CSV) | disc image | disc + BIOS dump | ELF |
| Output | C++ in 16 KiB units; Wasm optional | C++ | Odin or machine code | C++ plugged into PCSX2 | C++ |
| Compiler on end-user PC | yes (also at play time) | yes (CMake, C++20) | only to build `play` | bundled | yes |
| Indirect jump / miss | lookup, then interpreter or live translate | lookup, log and unwind; no EE interpreter | learned code + interpreter | PCSX2-style interpreter | recompile with RAM dumps |
| Overlays / SMC | per-image captures, word checks, retranslation | unsupported (#438) | learned code | interpreter | manual dumps |
| VU1 | AOT + interpreter + background compile | interpreter | interpreter + compiled | AOT + interpreter | synchronous interpreter |
| GS | WGSL compute; slower than PCSX2 | CPU software | Vulkan | PCSX2's | CPU software |
| IOP | LLE interpreter, libs rebuilt | LLE interpreter + 3 HLE services | HLE default, LLE opt-in | PCSX2 + AOT | HLE |
| BIOS | none | none | none | dump required | none |
| Per-game work | none claimed (35 games) | required | small | none claimed | n/a |

### 1.3 Findings per project

#### exoteric33/ps2-native-recomp @ `955a125621` (MIT)

- Pipeline (VF, README and tree): disc -> boot ELF -> `recomp/` (`elf.cpp`, `analysis.cpp`, `codegen.cpp`) -> C++ in 16 KiB units -> clang/llvm-mingw (the app downloads a toolchain of about 312 MB on first use) -> `ps2run`. Windows/Linux, macOS maintained by a contributor, Emscripten/Wasm inherited from snuri00.
- Code not seen at build time (VF, `runtime/src/ee_live.cpp`, `live_build.cpp`): translated and compiled at play time; the Wasm build has no compiler and states unknown code still stops the game. User pain is DC from issues: black screen for minutes at first start (#147), multi-second freezes in new areas, Killzone "compiling thousands of VU programs" (#112).
- Discovery: follows calls/jumps, then heuristics (address constants, jump tables, function-start patterns validated by decoding to a return), then up to 8 headless test runs that record jumps into untranslated addresses (README). `jr/jalr` go through `runtime/src/dispatch.cpp`; a miss runs the interpreter or live-translates (VF, pattern confirmed in the sibling snuri00 `dispatch.cpp`).
- SMC/overlays (README): each translated piece keeps a few original instruction words and is used only while memory matches.
- R5900 (VF files): 128-bit registers, MMI, non-IEEE FPU in integer arithmetic, COP2/VU0 macro compiled; VU0 micro recorded and compiled (doc marked "draft", differential mode `PS2_VU0_VERIFY`).
- VU1 / GS / IOP / kernel: see the primary-source re-check and matrix. Additionally (VF files): own SPU2 (2 cores x 24 voices), own IPU/MPEG-2 with Play! VLC tables (`NOTICE`), memory card as a PCSX2-compatible `.ps2` file; syscalls rebuilt in C++ (`runtime/src/kernel.cpp`).
- Per-game work (DC): none for 35 games; GT4 needs "one build step that unpacks its program"; MGS3 uses stage templates. PCSX2 `.pnach` patches can be applied before translation (`scripts/pnach.py` downloads them on the user's machine; not redistributed).
- Provenance: MIT. Grep of runtime/recomp/host for PCSX2/Dobie/GPL found only comments; `scripts/mcformat.py` states "public documentation and permissive sources only; no GPL code was read or used"; `NOTICE` for Play! (BSD-2); Aaron Giles/MAMEdev BSD notice in the CHD container code. Limits: grep only, no similarity analysis; knowledge of PCSX2 behaviour cannot be excluded (inference).
- Quality: CI (Linux + macOS builds and disc-less tests; Windows built manually by the author), about 106 test files, "54 of 55 programs of ps2autotests print exactly what a console prints" (DC). Declared limitations (DC): no memory protection or fault handling, 1 cycle/instruction, DMA/VU/GS take no game time.
- Issue tracker (VF): 111 items, 33 open, with real failures listed (#16 crash at New Game, #14, #15, #59 IOP startup failures, #90, #91).

#### snuri00/ps2-web-recomp @ `d8a0a45227` (MIT)

- Origin of the exoteric33 line (its README: "Built on ps2-web-recomp by Samir Nuri (MIT)"). Targets browsers (C++ -> Wasm + WebGPU) and native.
- Interpreter fallback on miss (VF, `dispatch.cpp`: "Code the translation lacks runs in the interpreter instead of halting: always"). Claims (DC): GT4 and God of War II playable, "about a dozen games tried". Issues (VF, 18): failures per game (Sly 3 no 3D world, SotC crash, PES6 and GTA SA black screens) fixed generically.
- Tests: 10 files plus `scripts/regress.sh` (cycle count and frame digests); no CI workflow in the tree. MIT, credits Play!, grep shows no GPL headers.

#### ran-j/PS2Recomp @ `ccc1655f4f` (GPL-3.0)

- Modules (VF): `ps2xAnalyzer` (ELF scan to TOML; Ghidra export script is the "preferred" path for retail), `ps2xRecomp` (decoder and C++ emitters, MMI/VU0 macro translators), `ps2xRuntime` (memory, scheduler, syscalls, GS CPU backend, VU1 interpreter, IPU, audio), `ps2xIOP` (R3000A interpreter, virtual IOP kernel; runs original IRX; HLE only for MCSERV/LIBSD/DBCMAN when recognised), `ps2xStudio`, `ps2xTest`.
- Indirect jumps (VF): `emitRegisterJump` emits a `switch` over resolved local targets, else `runtime->lookupFunction()`; on miss the default policy logs once and unwinds, `Stop` for CI; no EE interpreter in the tree. Virtual-method entries must be added to the TOML by hand (DC).
- Overlays/multi-image unsupported (#438 open).
- Open correctness issues (titles, VF): #439 VU0 R-register ops unimplemented, #434 PSLLH/PSRLH, #397 PADDUH/PSUBUH/PABS*, #389 BC0T/BC0TL, #309 VSQI/VSQD swapped, #262, #260/#370 delay-slot bugs, #393 vf0 write order; GS: #424, #425, #362, #365, #422; scheduler: #441, #423. Inference: the translator is not yet exact; the project is mid-hardening.
- Per-game work required (VF): game override modules, TOML stubs, a documented iteration loop; #351 "MoH Vanguard bring-up: 18.9k functions recompiled with 0 undecoded instructions" is open.
- Releases v0.0..v0.4 (2026-02-22..2026-04-05); README "Experimental"; CI runs `ps2x_tests`. Press coverage (Jan 2026, secondary sources) calls it experimental.
- Provenance: GPL-3.0; comments reference "Dobie decodes" and "PCSX2 reference"; `ps2_vif1_interpreter.cpp` says "Based on Blackline Interactive implementation" (licence of that source not found). Third-party: ELFIO, toml11, fmt, raylib, imgui, ffmpeg-msvc-prebuilt (LGPL).

##### Derived ports (licence and counts verified; status is developer claim)

Per-game findings belong in `game-compatibility.md`; listed here as evidence of maturity and provenance.

| Repo | Licence | Observation |
| --- | --- | --- |
| z3xox/BT3-Recomp | GPL-3.0 | 142 stars; last commit 2026-10-01; "Playable ... close to 30 fps cap"; FMVs skipped; optional paraLLEl-GS |
| Vnnc1/gow-native-pc | GPL-3.0 | 288 stars; "playable, not 100%"; needs a runtime bundle of third-party patches |
| KIexster/god-of-war-recomp | GPL-3.0 | 241 stars; README states it includes PCSX2's EE interpreter and VU ops (`ee_ref/`, `vu_pcsx2/`) |
| A game-specific God of War port (PS2Recomp fork) | default branch: no LICENSE; one branch: GPL | files carrying a PCSX2 header observed (SPDX "PCSX2 Dev Team GPL-3.0+") |
| Two game-specific God of War ports by another author | MIT declared | downloads a prebuilt "engine package" stated to be "not covered by the MIT licence" |

#### plaught-armor/ps-recomp @ `7dbff20aa0` (Odin, GPL-3.0)

- PS1 and PS2 (VF). Discovers functions, emits Odin source and/or x86-64/arm64 machine code; `play <disc>` converts the boot ELF on first run and caches it; "When the conversion fails, the game runs in the interpreter" (DC). "Learned code" is recorded at runtime for the next start; `cpu/fallback.odin` counts instructions handed to the interpreter (VF). IOP HLE by default, LLE opt-in (`PS_IRX=1`). VU interpreter plus compiled micro programs; Vulkan GS; no BIOS.
- `games.md` lists titles with states (DC); no third-party issue evidence (3 issues). CI exists but is switched off; about 151 test-related files.
- Provenance (VF, comments): cites PCSX2 sources and "PS2Recomp's ps2_runtime_macros.h (GPLv3)" as behaviour references; consistent in a GPL project, and a signal of PCSX2-derived semantics for a permissive one (inference).

#### luisbraganca/ps2n @ `bbe4e561e7` (GPL-3.0)

- Design (VF, README and `docs/execution-model.md`): PCSX2 v2.9.198 as a submodule (never edited; patches applied to copies at build) whose EE/IOP/VU1 recompilers are replaced by statically compiled C++. Needs the user's BIOS dump; ships its own compiler. Interpreter for anything not in a compiled image; reference rule "a run with compiled code must be the same run as without (`-static off`)"; cycle counting identical to PCSX2's recompiler.
- Claims (DC): 8 games tried; 0.93-1.00x of stock PCSX2 time; 556 tests compared against stock PCSX2 and console recordings.
- Inference: shows exact AOT of EE/VU/IOP can be validated per run against PCSX2; costs are GPL, BIOS and coupling to PCSX2. Not a "works out of the box" claim.

#### nicolas-fer/AnyPS2 @ `92f3951d2d` (no licence)

- README (DC, Portuguese): phases 1-6 done for homebrew; "GT4 boots ... starts a race, slow with texture defects"; "Commercial games not yet playable ... IOP does not execute code yet". Overlays/runtime code must be dumped from RAM and recompiled. Software GS about 19 Mpix/s ("enough for homebrew, not commercial games"). No LICENSE (VF), commits authored "Claude", about 162 test files, `tools/gsplay` replays PCSX2 GS dumps on its own software GS.

### 1.4 Provenance and licence observations

Observations with their limits; not legal advice (see `licensing.md`).

| # | Observation | Class | Limit |
| --- | --- | --- | --- |
| a | PS2Recomp port ecosystem contains PCSX2 files verbatim (`ee_ref/`, `vu_pcsx2/`) | VF | fine in a GPL project; incompatible with permissive/closed (INF) |
| b | The default branch of one game-specific fork has no licence file, although the fork is of GPL code | VF | legal effect not assessed |
| c | Two game-specific ports declare MIT and download a prebuilt engine described as "not covered by MIT" | VF | licence of that package not determined; any implication is inference, not legal advice |
| d | AnyPS2 has no licence | VF | no reuse rights granted (INF) |
| e | ran-j VIF interpreter "Based on Blackline Interactive implementation"; comments cite Dobie decoding | VF (comments) | source licence not found; copying not verified |
| f | exoteric33/snuri00 state no GPL code was read or used in some files and credit Play! | DC; consistent with grep (VF) | not an audit; PCSX2-behaviour knowledge not excluded (INF) |

### 1.5 Ranking by real maturity

| Pos. | Project | Evidence | Confidence |
| --- | --- | --- | --- |
| 1 | exoteric33 | complete BIOS-less pipeline, IOP LLE, compiled VU1, own compute GS, CI, about 106 tests, many external tester reports (including failures); slower than PCSX2 and needs a compiler on the PC | medium |
| 2= | ran-j | largest community and history, port ecosystem; per-game work, no EE fallback, many open correctness issues | medium |
| 2= | ps2n | narrow (8 games), rigorous against PCSX2 (claimed 556 tests); no speed gain; GPL and BIOS | medium-low |
| 4 | ps-recomp | interesting hybrid (own emitter, learned code); single author, CI off, no third-party reports | low |
| 5 | snuri00 | origin, superseded | medium |
| 6 | AnyPS2 | homebrew only, no licence, stale | medium |

Ordering is inference from verified facts; maturity was not measured by execution.

### 1.6 Key claims

- **Claim:** exoteric33 reports games running (God of War II start to end; 35 "out of the box"; 61 others "as far as testers got").
  - **Class:** developer claim (the README says so; re-checked).
  - **Confidence:** medium-low.
  - **Source:** <https://github.com/exoteric33/ps2-native-recomp> README @ `955a125621`, 2026-11-28.
  - **Evidence:** "What runs" table with testers and issues; issues #1-#149 include real third-party failure reports. The God of War II tester has no matching issue among the 111 items listed.
  - **Limits:** nothing was executed; tester reports are free text.
- **Claim:** exoteric33 needs a C++ compiler on the user's PC at play time.
  - **Class:** verified fact about README and source.
  - **Confidence:** high.
  - **Source:** README; `runtime/src/ee_live.cpp`, `live_build.cpp` @ `955a125621`.
  - **Limits:** actual waiting time not measured.
- **Claim:** ran-j has no EE interpreter fallback.
  - **Class:** verified fact (file absence plus `emitRegisterJump` code).
  - **Confidence:** medium-high.
  - **Source:** <https://github.com/ran-j/PS2Recomp> @ `ccc1655f4f`.
  - **Limits:** absence inferred from the file tree.
- **Claim:** ps2n runs at 0.93-1.00x of stock PCSX2 time.
  - **Class:** developer claim.
  - **Confidence:** low.
  - **Source:** README @ `bbe4e561e7`.
  - **Limits:** not reproduced; 8-game sample.

## Part 2 - Recompilation and preservation on other consoles

Metadata verified via `gh api` on 2026-11-28; licence "NOASSERTION" means GitHub could not classify it (licence text not read).

### 2.1 Repository status

| Repo | Licence | Last push | Notes |
| --- | --- | --- | --- |
| N64Recomp/N64Recomp | MIT | 2026-11-03 | `598ce2080004` |
| N64Recomp/N64ModernRuntime | GPL-3.0 | 2026-11-03 | `e4342ae030a9`; ultramodern + librecomp |
| N64Recomp/RecompFrontend | GPL-3.0 | 2026-10-16 | recompinput, recompui |
| Zelda64Recomp/Zelda64Recomp | GPL-3.0 | 2026-09-25 | v1.0.0 2024-05-10 |
| rt64/rt64 | MIT | 2026-11-05 | `d9817c68ffd7` |
| hedge-dev/XenonRecomp | MIT | 2025-08-04 | `ddd128bcca99`; no runtime provided |
| hedge-dev/XenosRecomp | MIT | 2026-11-14 | shader to HLSL |
| hedge-dev/UnleashedRecomp | GPL-3.0 | 2026-11-18 | v1.0.0 2025-03-01 |
| open-goal/jak-project | ISC | 2026-11-24 | `4172dfe7ab66` |
| RPCS3/rpcs3 | GPL-2.0 | 2026-11-25 | |
| xenia-project/xenia | NOASSERTION | 2026-02-18 | xenia-canary pushed 2026-11-28 |
| dolphin-emu/dolphin | NOASSERTION | 2026-11-25 | |
| hrydgard/ppsspp | NOASSERTION | 2026-11-27 | |
| lifting-bits/remill | Apache-2.0 | 2026-11-10 | |
| lifting-bits/mcsema | AGPL-3.0 | 2022-04-26 | archived |
| revng/revng | GPL-2.0 | 2026-11-27 | |
| aengelke/instrew | LGPL-2.1 | 2026-09-10 | |
| qemu/qemu | NOASSERTION (GPL-2.0-or-later per file) | 2026-11-26 | `9751c6235807` |
| RetroPortingToolKit/psxrecomp | NOASSERTION | 2026-11-27 | `72b67fa9da8` |

### 2.2 N64Recomp family

- **Translation model** (VF, README @ `598ce2080004`, high confidence): a symbol list plus the binary are translated into one C function per MIPS function, literally; `jal` becomes a call, delay slots are handled by duplication, `jr` becomes a `switch` when a jump table is recognised. Limit: the README warns modern mips-gcc output "may trip up the recompiler".
- **Metadata** (VF, README): function boundaries and names currently must come from an ELF, i.e. from a disassembly or decompilation project; a custom format is "planned". The README may lag the code.
- **Overlays** (VF): `LOOKUP_FUNC(ctx->r25)(rdram, ctx)` for `jalr`, `RELOC_HI16/LO16` macros, and a section table kept by the runtime. Lesson (INF): PS2 needs an equivalent for runtime-loaded code (overlays, IRX), and stripped retail ELFs often lack relocation data.
- **Self-modifying code:** not addressed in the README; directories `LiveRecomp`, `OfflineModRecomp`, `RecompModTool`, `RSPRecomp` exist (names VF, purpose INF).
- **HLE boundary = libultra** (VF): ultramodern reimplements threads, controllers, audio, message queues, timers, RSP task handling and VI timing; librecomp adds overlays, PI DMA and saves; RT64 consumes graphics microcode tasks at a high level; RSP code can also be recompiled (RSPRecomp, "no support for recompiling RSP overlays").
- **Patches/mods** (VF): single-file mode lets patched functions override originals; TOML hook syntax planned; mod system in Zelda64Recomp.
- **Effort per game** (INF, low-medium confidence): no figure documented. Dates (VF): Zelda64Recomp repository created 2023-10-23, v1.0.0 2024-05-10; UnleashedRecomp created 2024-09-30, v1.0.0 2025-03-01. Private development time is unknown, and the N64 titles already had decomp projects (INF).
- **Contribution policy:** the N64Recomp, Zelda64Recomp and UnleashedRecomp documents state a ban on AI-generated contributions (VF).

### 2.3 Xbox 360 (XenonRecomp, XenosRecomp, UnleashedRecomp)

- XenonRecomp translates PPC to C++ with CPU state passed to each function; big-endian handled by byte-swapped loads/stores; VMX registers reversed; denormal flush state tracked per instruction; MMIO (e.g. XMA) unimplemented; exceptions unsupported (VF, README @ `ddd128bcca99`).
- Indirect calls use a "perfect hash table"; jump tables are found by searching `mtctr r0` then `bctr` patterns and written to TOML ("no fully generic solution"); boundaries come from `.pdata` plus branch-link scanning, with manual overrides. ABI assumptions let registers become locals (about 20 MB less executable, several ms per frame in Unleashed).
- Lesson (INF): tool plus per-game TOML plus analysis pass; manual work moves to jump tables, boundaries and runtime. The R5900 has no `.pdata`, so boundaries must come from symbols or Ghidra.
- XenosRecomp: "Users are expected to modify the recompiler ... Do not expect it to work out of the box" (VF). Lesson (INF): shader/microcode recompilation (VU1, GS) is per-game work; ship a generic core and expect per-game modules.

### 2.4 open-goal/jak-project

- Decompiles GOAL (a Lisp, over 98% of the game) and recompiles it with its own x86-64 compiler, so it only fits Naughty Dog's compiler output; not applicable to arbitrary R5900 binaries (VF, README @ `4172dfe7ab66`).
- Runtime lessons (VF): C kernel with a GOAL linker; Sony library reimplemented in `game/sce`; the IOP driver OVERLORD kept "as close as possible to the actual game"; 989SND sound library; OpenGL renderer implementing the game's specific renderers rather than a generic GS. Inference: running or rewriting the game's own IOP driver is viable; replacing the GS at a high level needs per-game knowledge.
- The repository has an `AI_POLICY.md` (no AI-authored commits merged, disclosure required); relevant if upstream contributions are ever planned (INF).

### 2.5 PS2 decompilation projects

| Project | Licence | Last push | State |
| --- | --- | --- | --- |
| TheOnlyZac/sly1 | CC0-1.0 | 2026-10-26 | WIP |
| OpenRAC/rac1-decomp | GPL-3.0 | 2026-11-15 | WIP |
| ssxdecomp | none | 2026-10-27 | WIP |
| ethteck/kh1 | none | 2026-08-17 | exists, state not read |
| Fantaskink/SOTC | MIT | 2026-03-02 | exists, state not read |
| RossyDoubleUnderscore/ICO-decomp | CC0-1.0 | 2026-01-08 | 1:1 matching target |
| jacobleeharris/tmhc | none | 2026-08-30 | exists |
| Ketbome/gh3-decomp | AGPL-3.0 | 2026-10-25 | 28.78% code matched (6,150 of 9,002 functions) |
| open-goal Jak 1-3 | ISC | active | Jak 1 polished, Jak 2 beta, Jak 3 in progress (DC) |

Not found: active decomp repositories for Silent Hill 2/3, MGS2 or Okami (search not exhaustive). Trade-off (INF): matching decomp yields readable source and source-level mods but costs thousands of function-hours per game and needs the original compiler (ee-gcc 2.95.3 / SN Systems per the gh3-decomp README); static recompilation yields a running port faster with little understanding, but poor readability.

### 2.6 PS1 and other recompilers

- **RetroPortingToolKit/psxrecomp** (PS1; docs read @ `72b67fa9da8`, VF): three tiers in priority order: (1) static AOT of the disc EXE and BIOS, (2) native overlay compiled the first time it is seen and cached, (3) a small interpreter as correctness safety net. The analyzer is "static only" and "tolerant, not fabricating", with a coverage-gap report (e.g. 132 indirect transfers without a proven target set; 40.1% of the image belongs to no code function). A conformance lane runs `JaCzekanski/ps1-tests` (MIT) pinned by commit: `gte-test-all` 1,150 of 1,150 passed after the oracle exposed GTE bugs (DC); `cpu-cop` was blocked because the strict AOT compiler replaced functions containing invalid COP instructions with fatal stubs. Lesson (INF): hybrid AOT plus overlay JIT plus interpreter, and a pinned-test-ROM conformance lane. The README says a prototype was built with Claude Code; licence unclassified.
- `plaught-armor/bof4-recomp` (PS1, GPL-3.0): "no emulator core and no BIOS image"; Linux only tested (DC). `mstan/MegaManX4Recomp` (MIT) and others exist.
- `noahbaxter/GHClassic` (GPL-3.0): Guitar Hero II (PS2) recompilation on a fork of PS2Recomp; function names matched from debug builds of earlier titles (DC); the author discloses AI use.

### 2.7 Emulators and literature (lower confidence)

- RPCS3, Xenia, Dolphin, PPSSPP: existence and licences verified by API only. The following is general knowledge, not re-read (INF): RPCS3 compiles PPU/SPU with LLVM and caches modules; Dolphin has a JIT and the FIFO player with FifoCI (BSD-2-Clause, VF); PPSSPP is an HLE emulator with no BIOS required (VF, README) and per-module HLE disabling (VF, changelog line), which supports the idea that HLE of a Sony kernel works when game-shipped modules can be loaded.
- Static binary translation literature (UQBT, McSema, remill, rev.ng, BinRec, Instrew): only repository status verified; consensus on code discovery, indirect branches, data-in-code and hybrid AOT plus fallback is inference.
- GameCube/Wii toolkits exist (small and early); no Dreamcast static recompiler found.

### 2.8 Problem, solution, applicability to PS2

| Problem | How console X solved it | Applicability to PS2 |
| --- | --- | --- |
| Function boundaries and names | N64Recomp: ELF from decomp/disasm; Xenon: `.pdata` + scan + TOML; PSXRecomp: static analyzer with gap report | R5900 ELFs have no pdata; symbols from Ghidra or debug builds plus a gap report. Hard, per game |
| Indirect jumps / jump tables | N64Recomp: `switch` from jump-table pattern; Xenon: `mtctr`/`bctr` pattern to TOML | Same approach for `jr`; rules per toolchain (ee-gcc vs SN) |
| Indirect calls / vtables | `LOOKUP_FUNC`; hash table of recompiled functions | Runtime function table keyed by guest address; fallback on miss |
| Overlays / runtime-loaded code | Relocation macros and section table (N64); capture-and-compile plus interpreter (PSX) | ELF overlays and IRX; needs an interpreter or JIT tier |
| Self-modifying / unknown code | Not handled statically; interpreter (PSX) | Required safety tier; keep an R5900 interpreter also as the translator's test oracle |
| OS boundary | libultra reimplementation | No equivalent: syscalls, SIF RPC, IRX, hardware registers |
| Co-processor code | RSP microcode: few, HLE in RT64 or recompiled | VU1 microcode per game: interpreter/recompiler with exact flag timing |
| GPU | RT64, XenosRecomp shaders, per-game renderer (jak) | Fixed GS pipeline but memory aliasing/readback tricks (DC) |
| Mods/patches | Weak symbols, single-file mode, mid-asm hooks, mod UI | Linker-level patching works for generated C/Rust |
| Verification | PSX: pinned test-ROM lane with oracle; others rely on playtests | ps2autotests, QEMU R5900 tests, PCSX2 oracle (see `testing.md`) |
| Floating point | Xenon: per-instruction denormal handling | R5900 FPU: no inf/denormals, non-IEEE rounding (DC); bit-exactness needs soft-float semantics |

### 2.9 Does the PS2 have a libultra equivalent?

No, not one-to-one (inference supported by the facts and claims below; medium-high confidence).

1. EE kernel: documented syscall table; PS2Recomp routes `SYSCALL` through `runtime->handleSyscall` (VF, README). This is the nearest "libultra core", but it is a syscall ABI, not a link-time library.
2. SIF RPC to the IOP: services (CDVD, pad, memory card, sound, file I/O) are addressed by RPC IDs; games also ship their own IRX (Jak's OVERLORD, VF). ps2-web-recomp runs the game's IRX on an emulated IOP (DC); PS2Recomp has `ps2xIOP` (VF).
3. Sony libraries are statically linked into each game ELF, usually stripped; recognition needs signatures or a Ghidra export, and "Addresses are not portable across different games/regions/builds" (VF, PS2Recomp README). SDK versions differ per game.
4. Microcode: the GS is fixed-function (like the RDP), but VU1 programs are uploaded by each game (DC): the RSP-microcode analogue, unbounded and per game.

Implication (INF): PS2 HLE is syscalls plus SIF/IOP services plus hardware-level GS/DMA/VIF/VU emulation in a shared runtime, with per-game symbol work at Sony-library boundaries. Reuse across games is real but weaker than with libultra.

## Open inconsistencies

- exoteric33 game counts: one source note cites "55 games work as far as tested" and a table of about 60; the re-checked README says 61 other games plus God of War II and God of War, and 35 "out of the box". Counts not reconciled (all developer claims).
- paraLLEl-GS licence: one note says "LGPL-3.0+", another and the licence API say "LGPL-3.0"; the "+" variant is unconfirmed. HEAD commit date 2026-10-03 versus push date 2026-10-05 not reconciled.
- exoteric33 relationship to snuri00: described as a descendant with a "snapshot import" first commit, while the README says "public since 2026-10-28" and "Built on ps2-web-recomp". Whether it is a formal GitHub fork was not verified.
- ran-j open issues: 230 per the API (includes PRs) versus 56 open in the last 100 listed.

## Not verified

- That any listed game actually runs in any recompiler (nothing executed); the God of War II start-to-end claim has no linked issue.
- Real performance, frame rates and correctness against hardware; the "54 of 55 ps2autotests" and "556 tests" claims.
- Legal status of: exoteric33/snuri00 provenance claims (grep only), the prebuilt engine package used by two game-specific ports, the origin of the Blackline Interactive VIF code.
- Repositories seen only in search listings; whether PCSX2/Dobie comment references in PS2Recomp mean copied code.
- Internals of RPCS3, Xenia, Dolphin, PPSSPP; static-translation literature; PS2 syscall count and Sony library versions; person-hours of N64 ports; licence text of psxrecomp, xenia, dolphin, ppsspp; whether N64Recomp's `LiveRecomp` is a dynamic recompiler; any video or screenshot evidence.
