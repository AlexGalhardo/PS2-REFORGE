# SDD-080: PlayStation Portable runtime and host layer (`reforgeon-psp-runtime`, `reforgeon-host-sdl`, `reforgeon-psp-runner`, `reforgeon-psp-engine`)

## Summary

- Status: Proposed (draft of `TASK-760`). Nothing in this document is implemented; every interface is planned. It is the design record of EPIC-037 and shall be reviewed before any code of the epic starts.
- The runtime is new Rust code that implements the console's system at a high level: every library call a game imports is a Rust function in a table. It runs as the game process, a child of the launcher on desktop systems and a library inside the package on Android (ADR-0015, ADR-0018). No firmware, key or BIOS is used or needed.
- **Sources.** No permitted primary source for the console's system calls, memory map, scheduling rules, file system or controller was read for this document (section 3). Those facts are **not specified** (NS). The design fixes everything that does not depend on them (structure, ownership, limits, errors, determinism, measurement) and marks every part that does as **BLOCKED** with the missing source. Nothing is filled from memory.
- The interface to emitted code is the one of [SDD-070](070-recompilation-kit.md) section 11. This document takes the decisions that SDD-070 hands to it (O-10 threads and stacks, callbacks, counted yields) and proposes them; it answers no other question of SDD-070.
- Memory is a list of checked regions, as SDD-070 requires. The plan's "one reserved region with a mask" is not used until a reviewed proof exists (Q-02). This keeps guest memory in safe Rust.
- `unsafe` is confined to two crates: the FFI crate for SDL3 (ADR-0017) and one boundary to generated C (Q-03). Everything else keeps `forbid(unsafe_code)`. The request that asks for the Proposed part of ADR-0006 is a separate document and is not an approval.
- The launcher, the command line and the core never depend on the runtime crates. The build reports its imports by running the runner in a no-window mode (section 8.4).
- Code that ran through the run-time fallback never counts as recompiled code. Every run reports `retired_emitted`, `retired_fallback` and their share (section 6.5).
- Behaviour for a call that does not exist yet is a stop with a stable code or a recorded stub that is listed in the report, never a silent success (section 8.3).
- Shared names are in [SDD-000](000-shared-definitions.md). Names this document needs and SDD-000 lacks are proposed in the additions record of `TASK-760`; each depends on the plans of EPIC-031 and EPIC-035 where it says so.

## 1. Purpose and scope

### 1.1 Purpose

Provide the runtime half of the second console: guest memory, the system services that games call, threads, files, controller state, the display frame buffer, the host window and audio device, a runner process, and the engine adapter that lets the launcher build and run a title the same way for both consoles ([EPIC-037](../plans/037-psp-runtime-and-host.md)). The exit of the epic is the project's own test programs running correctly. It is not a commercial title and it is not a compatibility claim.

### 1.2 In scope

- Delivery 1: guest memory, the runtime side of the emitted-code interface, module loading and import binding, threads and synchronisation objects, memory allocation, time, standard output, a virtual file system over the disc and a per-game save directory, controller state, the display frame buffer, the minimal save and message dialogs.
- Delivery 2: the SDL3 FFI crate (window, presentation, controller, audio device), the runner binary, clean shutdown.
- Delivery 3: toolchain pins, the adapter for contract version 2, registration, the oracle extension, the imports report.

### 1.3 Out of scope

- Graphics command processing, audio mixing and codecs, video (EPIC-038). This document fixes only the frame buffer and audio ring buffer they plug into.
- Networking, ad hoc play, camera, microphone, on-screen keyboard beyond a stub, save states, other host systems (EPIC-039).
- Interrupts as a guest-visible mechanism, DMA, cache effects, CPU timing, overlays, code loaded or changed while the program runs, and more than one emitted module per program (SDD-070 section 1.3; O-19, O-20). **Not covered** here either.
- Per-game logic of any kind.

## 2. Requirements covered

| Source | Obligation | Section |
| --- | --- | --- |
| ADR-0016 section 1 | Own runtime in Rust; high-level system; the game is a child process on desktop | 4, 11 |
| ADR-0016 section 2, ADR-0001, licensing rule | No port; sources are permitted ones; restricted reading | 3 |
| ADR-0017 | SDL3 in one FFI crate with its six rules; no other C or C++; generated C only for game code | 10, 15 |
| ADR-0006 | `unsafe` only in isolated, reviewed, tested modules; Proposed part must be accepted first | 15 and the request |
| ADR-0015 section 3, EPIC-031 | Contract version 2: guest, target, capabilities, declared stages, JSON Lines events, export | 12, 13 |
| ADR-0018 | Android: runtime as a library, no run-time compilation, 16 KB pages | 16 |
| `.agents/rules/runtime.md` | Game process untrusted; limits and cancellation; disc read-only; timing and deviations explicit | 7, 11, 14 |
| `.agents/rules/compiler.md` | Fallback share reported; unsupported constructs fail loudly | 6, 8 |
| `.agents/rules/security.md`, `rust.md` | Hostile input, limits, no panics on bad input, no silent failure, no plausible stubs | 8, 14 |
| EPIC-037 sections 5 to 13 | Tasks `TASK-761` to `TASK-785` | 18 |

## 3. Sources, classes and facts

### 3.1 Sources

Dates are the dates of reading. Terms are engineering notes, not legal advice.

| Id | Source | Terms | Read | Supports exactly |
| --- | --- | --- | --- | --- |
| S-01 | Project documents at commit `a5198d0`: EPIC-031, 035, 036, 037, 038; ADR-0001, 0002, 0004, 0006, 0013 to 0018; `.agents/rules/`; SDD-000, 030, 040, 070; `docs/references.md`; `docs/research/03-catalogo-de-referencias.md` | project | 2026-11-29 | Requirements, contracts, decisions, licence positions of references. No hardware fact |
| S-02 | SDD-070 section 4.3, facts F-01 to F-12 | project; their origin is a developer claim of a third-party MIT project, not re-read here | 2026-11-29 | Only the statements listed in section 3.3. Class DC or INF |
| S-03 | `overdrivenpotato/rust-psp`: file `LICENSE` and `README.md` at commit `0aeb0b54fff77497959fc62ac4e433d382dd11d9` (committed 2026-10-30), `https://raw.githubusercontent.com/overdrivenpotato/rust-psp/0aeb0b54fff77497959fc62ac4e433d382dd11d9/` | MIT text, plus a BSD-3-Clause notice for PSPSDK that the file says the project "uses as a reference" | 2026-11-29 | The licence of the SDK for the test programs, and its documented build requirements: a nightly Rust toolchain at or after a date given in the README, the `rust-src` component, the tool `cargo-psp`, output built by that tool. Nothing about hardware or system calls. Its source code was not read |
| S-04 | crates.io metadata for `psp` (0.3.14) and `cargo-psp` (0.2.10), `https://crates.io/api/v1/crates/<name>` | licence field `MIT` for both | 2026-11-29 | Versions and licence classification only |
| S-05 | The rustc book, "Platform Support", `https://doc.rust-lang.org/rustc/platform-support.html` | Rust project documentation, MIT or Apache-2.0 | 2026-11-29 | The target `mipsel-sony-psp` is listed under the heading "Tier 3". Nothing else |
| S-06 | GitHub repository metadata (`https://api.github.com/repos/<owner>/<name>`) for `pspdev/pspsdk`, `uofw/uofw`, `hrydgard/pspautotests`, `hrydgard/ppsspp` | n/a | 2026-11-29 | GitHub classifies the licence of all four as `NOASSERTION`. The catalogue records the licence files read on 2026-11-28. No source file was read |
| S-07 | ADR-0017 context and ADR-0018 context (SDL 3.4.20 under Zlib; SDL3 on Android from API level 21; Android rules on executable code and 16 KB pages) | project documents quoting official pages read on 2026-11-28 | 2026-11-29 (the ADRs) | Platform constraints for section 16. The official pages were not re-read |
| S-08 | `https://www.psdevwiki.com/psp/Main_Page` (community wiki) | unknown | 2026-11-29: HTTP 403 to a generic client | Nothing. Not read, and no other way to read it was tried |

Not read, by the rules of this task: the source of PSPSDK, uOFW, rust-psp, `pspautotests`, PPSSPP and any other emulator, SDK, homebrew or recompiler, including `sp00nznet/psprecomp` and its documents. The instruction-set manuals of SDD-070 S6 were not read either (SDD-070 O-01). No Sony documentation under permitted terms was found. Leaked material is excluded. Keys, firmware and BIOS were neither looked for nor read.

### 3.2 Classes

**DC** developer claim (by a project author, not checked here), **INF** inference, **HYP** hypothesis, **NS** not specified (no permitted source read supports it; never filled from memory), **D** decision of an accepted ADR or of the plan, **A** assumption of this document, **P** project policy (a limit that is not a hardware fact). Nothing in this document is a verified hardware fact. Confidence in DC and INF facts is low and they never make a table row or a call executable.

### 3.3 Facts used and decisions of the plans

Hardware statements used here are only these, with SDD-070's numbers and classes:

| Id | Statement | Class | Used in |
| --- | --- | --- | --- |
| SDD-070 F-01 | 32-bit MIPS core, floating-point unit, vector unit | DC | 6 |
| SDD-070 F-06 | No TLB; top address bits select fixed regions; regions have mirrors; main memory size is 32 or 64 MB and which model has which is NS | INF and DC | 5 |
| SDD-070 F-07 | A decrypted module is an ELF32 little-endian MIPS file, fixed or relocatable | DC | 8 |
| SDD-070 F-08 | The system boundary is a set of library calls identified by numbers | INF | 8 |
| SDD-070 F-10 | Guest memory is little-endian | INF | 5 |

| Id | Decision | Source |
| --- | --- | --- |
| D-01 | The runtime is Rust, written new; the system is implemented at a high level; no port without an ADR-0013 pilot, and none is approved | ADR-0016, EPIC-037 section 6.1 |
| D-02 | An import with no implementation is bound to a stub that logs the identifier once and is listed in the build's report | EPIC-037 section 6.1 |
| D-03 | Guest threads run cooperatively on one host thread per game, one at a time, yielding at system calls and at counted intervals | EPIC-037 section 6.2 |
| D-04 | The game is a child process on desktop and a library on Android; on Android there is no run-time compilation and the fallback is the interpreter | ADR-0015 section 2, ADR-0018 section 4 |
| D-05 | `unsafe` is confined to named modules, under the accepted ADR-0006 rules | EPIC-037 section 6.4, ADR-0017 |
| D-06 | The disc is read through the container API; paths resolve case-insensitively "as the console does"; they cannot leave the disc or the save directory | EPIC-037 section 6.5 |
| D-07 | The runner takes the disc path, the save directory and options as arguments and speaks the structured event protocol on standard output | EPIC-037 section 6.6 |
| D-08 | PPSSPP is a separate-process oracle; its source is not read outside an approved pilot | ADR-0016, EPIC-037 section 6.8 |
| D-09 | Fallback code never counts as recompiled code; the share is reported with every level record | `.agents/rules/compiler.md`, SDD-000 section 5 |

### 3.4 Assumptions

| Id | Assumption | Checked by |
| --- | --- | --- |
| A-01 | A list of checked regions is enough for version 1; no operating-system mirror mapping is needed | Q-02; `TASK-762` |
| A-02 | Region bytes held as `Cell<u8>` slices can be shared with the emitted C on one host thread without `unsafe` in the memory module | First test of `TASK-762`; Miri (Q-11) |
| A-03 | The host library requires its window and event calls on one thread | Official documentation, in `TASK-770` |
| A-04 | The project's own test programs do not depend on preemption timing | `TASK-761` design; the differential run |

### 3.5 Facts needed and not specified

Every row is **NS** with "no permitted source found" unless it names one. The last column says what is blocked.

| Area | Needed fact | Source status | Blocked |
| --- | --- | --- | --- |
| Memory | Numeric map, region sizes per model, mirror offsets, which regions are executable or writable, device registers | No permitted source found (SDD-070 O-09) | Region tables of `TASK-762`; real programs |
| Page and cache | Whether guests see page or cache granularity at all | No permitted source found | Nothing in version 1 (section 5.4) |
| Threads | Priority order, tie rule, time slice, wake order, states, start and exit rules, stack conventions, thread-local data | No permitted source found | `TASK-765` semantics tests |
| Synchronisation | Semantics of semaphores, event flags, mutexes, message boxes, callbacks, timers; wait results and time-outs | No permitted source found | `TASK-766` |
| Time | Clock units, resolution, wrap, sleep and delay semantics, vertical-blank timing | No permitted source found. The plan's "60 presents per second" is a plan figure (D), not a console fact | `TASK-767`, `TASK-777` accuracy |
| Imports | Library and number encoding in stubs, the return address after a stub, start convention, relocation rules | No permitted source found (SDD-070 O-07, O-08) | `TASK-764` loader binding |
| Call convention | Which registers carry arguments and results; 64-bit values; error result values and their numbers (including the "not implemented" result) | No permitted source found | Every handler in `hle/` |
| Files | Device names, path syntax, open flags, seek, directory listing order, error results | No permitted source found | `TASK-768` console part |
| Save data and dialogs | Save folder layout, utility and dialog call protocol and results | No permitted source found | `TASK-776` |
| Controller | Button set, bit positions, analogue range and neutral value, sampling API and its timing | No permitted source found | `TASK-769` |
| Display | Frame buffer address rules, pixel formats, strides, mode set and swap calls | No permitted source found | `TASK-769` |
| Audio device | The rate and sample format the guest-facing audio calls expect | No permitted source found (EPIC-038 owns mixing) | `TASK-773` rate only |

Candidate sources exist but are not cleared for this task: the BSD-3-Clause and MIT-style references that ADR-0016 section 2 lists for interface and behaviour facts, the instruction manuals of SDD-070 S6, and observation of the oracle. Q-01 asks the maintainer which of them may be read and how each fact is recorded. The record format is the one of SDD-070 section 4.4: one source key per fact, in `docs/references.md`, with title, edition or full 40-character commit, host, date, licence position and the facts it supports.

## 4. Design overview

```text
launcher side (no dependency on anything below the line)
  reforgeon-app, reforgeon-cli --> reforgeon-core --> reforgeon-engine (trait, contract v2)
                                        |
                                        +--> reforgeon-psp-engine (adapter; registered by the binaries)
                                               uses reforgeon-recomp (kit), reforgeon-disc
                                               starts the runner as a child process
  ------------------------------------------------------------------------------------------
game process
  reforgeon-psp-runner (binary + library for Android)
        |-- reforgeon-psp-runtime (kernel, io, hle, loader, time; forbid unsafe)
        |        |-- reforgeon-interp (state, fallback interpreter), reforgeon-disc (container API)
        |        `-- boundary to generated C (Q-03: crate reforgeon-psp-cabi, or a module)
        `-- reforgeon-host-sdl (window, controller, audio; the only SDL user)
  generated C (built from the title, linked by the pinned clang, never in the repository)
```

| Crate | Role | Workspace dependencies | `unsafe` |
| --- | --- | --- | --- |
| `reforgeon-psp-runtime` | Guest memory, loader, kernel services, file system, HLE table, time, imports report | `reforgeon-interp`, `reforgeon-disc`, the boundary crate | forbidden (if Q-03 is accepted as proposed) |
| `reforgeon-psp-cabi` (proposed by Q-03; otherwise a module of the runtime) | `repr(C)` mirror of `rf_cpu`, declarations of the generated functions, the three exported hooks, panic containment | none | denied, narrow allowance |
| `reforgeon-host-sdl` | Safe API for window, presentation, controller, audio ring buffer; generated bindings | none | denied, narrow allowance |
| `reforgeon-psp-runner` | Arguments, events, main loop, pacing, shutdown | runtime, host-sdl | forbidden |
| `reforgeon-psp-engine` | Adapter for contract version 2; toolchain pins | `reforgeon-engine`, `reforgeon-recomp`, `reforgeon-disc` | forbidden |

Rules:

1. **Layering.** `reforgeon-app`, `reforgeon-cli`, `reforgeon-core` and `reforgeon-psp-engine` never depend, directly or through another crate, on the runtime, the boundary crate, the host crate or the runner, and never link SDL. A test reads the dependency graph of these four crates and fails on any of them (`TASK-782`). The runtime crates never depend on `reforgeon-core` and never see a key: `reforgeon-psp-crypto` is not in their graph, and the same test checks it.
2. The runtime and the runner are `MIT OR Apache-2.0` like the other crates (ADR-0001). The runner does not link Slint.
3. The kit crates (`reforgeon-mips`, `reforgeon-interp`, `reforgeon-recomp`) stay free of `unsafe` and know nothing of this document; the runtime depends on `reforgeon-interp` for the guest state and the fallback, and never on `reforgeon-recomp`.
4. Every crate keeps the lint table of the workspace except the two that need `unsafe`, which have their own tables (ADR-0017 rule 4).
5. **One guest per process.** A runner process runs one title once. There is no shared mutable state between processes.

## 5. Guest memory

### 5.1 Model (A-01)

Guest memory is a list of at most 64 regions (the interface limit of SDD-070 section 12). A region has a guest base, a size, permissions, backing bytes and a bitmap of translated words. A **mirror** is another region over the same backing bytes and the same bitmap. Mirrors are descriptors, not copies and not operating-system mappings. The emitted code's helpers use the region list (SDD-070 section 10.5), so an access to a mirror address is a normal access, and a **miss in the dispatch table for a mirror address runs the interpreter**, as SDD-070 section 10.4 requires.

The numeric tables (regions, sizes, mirrors, permissions per console model) are data, selected by a `MemoryModel` value. Their content is NS (O-09, section 3.5): until a permitted source exists, the runtime has no table and the runner refuses to start with `RF-PSPRT-003`. Tests use tables they define themselves, with synthetic addresses.

### 5.2 Backing and access

- Backing bytes are allocated with a fallible reservation, zero-filled, and counted against the total guest-memory limit (section 14). A failed allocation is `RF-PSPRT-003`, not an abort.
- The runtime reads and writes guest memory only through `GuestMemory` methods: `read(addr, out)`, `write(addr, data)`, `check(addr, len, access)`, `slice_len_checked(addr, len, cap)`. Each takes the guest address as `u32`, keeps the end of a range as a 64-bit value so that a range ending at 2^32 does not wrap, and checks that the whole access lies inside one region with the right permission (SDD-070 section 7.1).
- Every write by the runtime (a file read into guest memory, a loader step, an audio or display copy back) calls the code-overlap check first (`rf_code_overlaps`, SDD-070 section 10.6) and refuses the write with `RF-PSPRT-005` when it touches translated code. A host thread, SDL callback or device is never allowed to write guest memory: the audio callback reads only its ring buffer.
- Assumption A-02 (to be confirmed by the first test of `TASK-762` and by Miri): region bytes are held in `Cell<u8>` slices. A shared reference to them is safe to use in Rust while the emitted C holds a raw pointer from `Cell::as_ptr`, because the C side is the only other user and runs on the same host thread. This avoids `UnsafeCell` and keeps the module free of `unsafe`. If the test shows a cost or a language problem, the module stays a safe module and Q-03 is reopened.

### 5.3 Why not a reserved region with a mask

EPIC-037 section 6.3 plans one reserved host region with the mirrors mapped so that code translates an address with a mask and an offset. SDD-070 section 10.5 says a mask alone turns an invalid address into a valid one and asks for a reviewed proof of equal results, including mirrors, region ends and code writes, and device registers are not memory. The plan sets no performance budget for this epic (section 11 of the plan: baseline only). Q-02 asks which to use. This document designs the region list, which needs no operating-system call and no `unsafe`. If the maintainer chooses the mapping, `memory::os` becomes a third `unsafe` module and its own request.

### 5.4 Host page size

Version 1 makes no page-granular host call, so the host page size cannot change a result. The acceptance of `TASK-762` ("16 KB granularity test passes") is kept as a seam: `RegionAlloc` can round every allocation and every alignment up to a stated granularity. The test runs the same synthetic program at 4 KB and 16 KB and requires identical results, identical translated-word maps and identical overlap decisions. On Android the 16 KB rule concerns the alignment of the shared libraries (ADR-0018), which is the packager's and the linker's business (EPIC-039), not this module's.

### 5.5 Allocation by the guest

The console's memory-allocation calls (partitions, block types, alignment, free, query) are NS. The design is one allocator type over a guest region range: first-fit over an ordered map of free ranges, alignment as a parameter, every size and address checked, a block limit, and a result type that the handler turns into the console's result value once that value has a source. Tests use synthetic partitions.

## 6. Interface with emitted code

### 6.1 Ownership

- The runtime owns one `rf_cpu` per guest thread (section 7). Guest fields, `pc`, `budget`, stop fields, running flag and depth are per thread. The region list, the translated-word bitmaps and the code map are shared and are never mutated by two threads at once, because one host thread runs guest code at a time (SDD-070 section 10.8, "Concurrency").
- Rust holds the mirror of `rf_cpu` as a `repr(C)` struct in the boundary module. At start-up the runtime compares size, alignment and the offset of every field with the layout descriptor of the build (SDD-070 sections 3.1 and 11.1), checks `rf_interface_v1`, the interface version and the load base, and refuses to start with `RF-PSPRT-002` on any difference.
- Region pointers in `rf_cpu` come from the region list and stay valid for the life of the process. The runtime never frees a region while a run is active.

### 6.2 Dispatch and the boundary API

The boundary exposes a safe API; the runtime sees nothing else:

```text
// planned pseudocode, not code
struct Emitted { /* linked generated program */ }
fn Emitted::run(&self, cpu: &mut CpuHandle, pc: u32, budget: u32, hooks: &mut dyn Hooks) -> StopKind
fn Emitted::code_overlaps(&self, cpu: &CpuHandle, addr: u32, len: u32) -> bool
trait Hooks {
    fn miss(&mut self, cpu: &mut CpuHandle) -> u32;
    fn syscall(&mut self, cpu: &mut CpuHandle, code: u32) -> u32;
    fn import(&mut self, cpu: &mut CpuHandle, index: u32) -> u32;
}
```

- `run` passes the `hooks` object through the opaque host pointer of `rf_cpu`. The three exported hooks of SDD-070 section 11.1 convert the pointer back, validate every argument they get (index below the import count, a non-null host pointer, the running flag), call the trait method, and return its address. A panic is caught in the hook, becomes the stop `RUNTIME` with a reason code for "internal error", and **poisons** the hooks: every later hook call returns a stop at once, and the run ends with `RF-PSPRT-004`. No panic crosses generated frames (SDD-070 section 10.4).
- A nested `run` on the same `CpuHandle` is refused by the generated code (SDD-070 section 10.4). A nested `run` on **another** `CpuHandle` from inside a hook is allowed for guest callbacks (section 7.5) and is only reachable through the `&mut` that the hook receives, so the borrow checker prevents overlapping use of the hooks object.

### 6.3 The fallback (miss hook)

The runtime copies every guest field of `rf_cpu` into the `GuestState` of `reforgeon-interp`, calls `run_block` with the smaller of the remaining budget and the fallback limit (1,024), copies every guest field back (also after a stop), subtracts the retired instructions from `budget`, adds them to `retired_fallback`, counts one miss, and converts the result exactly as SDD-070 section 10.4 says. The copy is generated from the layout descriptor, not written field by field, and a test writes a different value into each field, passes it through both copies and compares them, so that a new field cannot be left out. A fault is a stop with the same name and is not delivered to the guest (the exception model is NS, O-03).

### 6.4 System calls and imports

- `rf_hook_syscall(c, code)` receives the raw code field and the resume address in `c->pc`. How the console encodes calls is NS (O-08). The runtime has one function, shared by the hook and by the fallback's system-call result, that looks the code up and returns the resume address (SDD-070 section 10.4). Until O-08 is closed, every code is an unknown call (section 8.3).
- `rf_hook_import(c, index)` looks the index up in the import table of the build (section 8). The layout descriptor gives, for each index, the library index and the number. The result address is the next address; how a stub returns is NS (O-07), so the handler sets the return address through the call-convention type of section 8.2 once that convention has a source.

### 6.5 Fallback share: how it is measured and reported

- Counters are the three 64-bit counters of `rf_cpu`: `retired_emitted`, `retired_fallback` and `misses`, kept per guest thread and summed by the runtime. Import calls are counted separately (`import_calls`) and are in neither retired counter. Time spent in handlers is not counted.
- **Share** `fallback_fraction = retired_fallback / (retired_emitted + retired_fallback)`; "not measured" (`null`) when both are zero. This is the definition of SDD-070 section 10.4.
- The runner reports the counters in `run.stats` (at most once a second) and in `run.summary` (once, at the end), with the total of retired instructions, so a 0 per cent share over a few instructions cannot pass for a result. The core copies the final values into `fallback_fraction` of the report and into the build or run record (section 12.4).
- A run whose `retired_emitted` is 0 and whose `retired_fallback` is above 0 is reported as a run that used only the fallback. It never counts toward C3 or above for recompilation purposes, and the report says "interpreter" in `fallback_kind` (an addition to SDD-000, section 12.4).
- The share depends on the input, so a report never carries it without the run it came from. The build's static coverage (`coverage.json`, SDD-070 section 9.3) is reported beside it and is a different number: bytes found by discovery, not instructions executed.
- Differential and conformance tests never accept a result that came from fallback code as proof that emitted code works: tests of the emitted path assert `retired_emitted > 0` and a stated minimum of the share they expect from emitted code (`TASK-763`).

## 7. Threads, scheduling and time

### 7.1 Decision for O-10 (proposed)

SDD-070 O-10 asks whether each guest thread has its own host stack or whether execution returns to `rf_run` before a switch. This document proposes the second design, **D2**:

- Each guest thread has its own `rf_cpu`. All threads run on one host thread, one at a time. A thread stops running only by a stop that returns through every generated frame to `rf_run`: `BUDGET` (counted interval) or `YIELD` and `RUNTIME` (set by a hook). Frames hold no guest state (SDD-070 section 10.3), so resuming at the returned address is exact.
- A hook never blocks the host thread. A call that must wait records the wait in the thread, sets the stop, and returns the resume address. When the wait ends, the runtime writes the call's result into the thread's registers (through the call-convention type, section 8.2) and the scheduler may run the thread again.
- No fibres, no assembly, no host thread per guest thread, and no `unsafe` beyond the boundary. The schedule is a function of the program, the input and the build, which the differential tests need.

The other design (a host stack per guest thread, switching inside a hook) is not designed here. It would need one OS thread or a stack-switching primitive per guest thread, and the scheduler would still serialise them.

### 7.2 Scheduler

`Scheduler` holds the threads in creation order, a ready queue, a timer queue and a wait list per object. One loop picks the next thread through a `SchedPolicy` value, runs it with `Emitted::run` and a budget of `QUANTUM` (a project constant at least `RF_MIN_BUDGET`, fixed by `TASK-765`), and handles the stop:

| Stop | Action |
| --- | --- |
| `BUDGET` | Count a counted interval, service host events (window, cancellation, pacing), ask the policy whether to switch, resume at the returned address |
| `YIELD` | Put the thread back according to the policy, pick the next |
| `RUNTIME` with a resumable reason | Resume at the returned address |
| `MEMORY`, `CODE_WRITE`, `INVALID`, `UNRECOGNISED`, `UNSPECIFIED` | End the run with the matching code (`RF-PSPRT-004` to `RF-PSPRT-006`); the guest sees nothing |
| `INTERNAL` | End the run with `RF-PSPRT-004` |
| No thread runnable and no timer pending | End the run with `RF-PSPRT-008` (deadlock). The runtime never hangs |

The **policy** (priority order, tie rule, whether a counted interval may switch to a thread of equal priority, wake order, time slice) is NS. The mechanism is complete. `SchedPolicy` has one implementation until a source exists: **cooperative only**, which switches at blocking and yielding calls and never because of a counted interval. This keeps the schedule independent of the build's coverage, because where a `BUDGET` stop falls depends on block boundaries (SDD-070 section 10.2). A counted-interval switch is added only after a source says the console does it, and then the schedule depends on the build; results of builds with different coverage are never merged anyway (SDD-000 section 2.3). This answers the question that SDD-070 O-10 puts to this document ("may schedules depend on coverage"): **not in version 1**.

Risk: a title that busy-waits for a flag set by another thread never finishes under a cooperative-only policy. The plan accepts this risk (EPIC-037 section 16). The runner then stops with `RF-PSPRT-008` when one thread uses `IDLE_SPIN_LIMIT` consecutive counted intervals with no call-out while another thread is ready or sleeping. `IDLE_SPIN_LIMIT` is a policy constant (P) set by `TASK-765`. Such a stop is a finding about the title, not a hang.

### 7.3 What a guest thread owns

An `rf_cpu`; a stack region inside guest memory (size and placement are NS; the allocator of section 5.5 provides it); an entry address; a state (ready, running, waiting on an object, sleeping until a time, dormant, dead; the console's own state names and transitions are NS); an optional pending call to complete; and a list of registered callbacks. Thread ids are an index and a generation, so a stale id is rejected. Limits are in section 14.

### 7.4 Synchronisation objects

Semaphores, event flags, mutexes, message boxes and timers are Rust types in `kernel/sync.rs` with an explicit wait list per object and a stable id. Their guest-visible semantics are NS, so `TASK-766` can implement only the mechanisms (wait lists, counters, deletion while threads wait, id reuse protection) and tests that use synthetic calls. The "table tests from the specification" of the task wait for Q-01.

### 7.5 Callbacks

A callback is run by the scheduler on a **callback context**: a copy of the target thread's guest state with a return address that points to a runtime trampoline address. Entering the trampoline is a dispatch miss that the miss hook recognises and uses to restore the saved context. A callback runs through a nested `Emitted::run` on its own `CpuHandle` only when a hook starts it; a callback is never allowed to block in version 1 (a blocking call from a callback context ends the run with `RF-PSPRT-007`). When the console delivers callbacks, and to which thread, is NS.

### 7.6 Time

- A `Clock` trait gives a monotonic tick count and a sleep-until. There are two implementations: the **host clock** (`Instant`, used when a window is shown) and the **virtual clock** (used by tests and with `--deterministic`). The virtual clock advances by a fixed project constant for each retired instruction and import call, and jumps to the earliest wake time when every thread sleeps. The constant is policy (P), not a hardware figure.
- The tick unit, the resolution and the console's own time calls are NS (section 3.5). `Ticks` is an opaque newtype until a source gives the unit.
- Presentation is paced by the runner with the plan's figure of 60 presents per second (D). The pacing test of `TASK-777` runs on the virtual clock and checks the tolerance the task states. Whether the console's real rate differs is NS and is not claimed.

## 8. Modules, imports and system calls

### 8.1 Loading

- **Load image.** The build writes a **load image** for the runtime: a small versioned binary with the load base, the entry address, and the segments after relocation (guest address, size in memory, permissions, bytes). It is produced by the adapter from the kit's `LoadedModule`, written under the build directory, and is game data (never shared, never in a bundle). The runtime reads it with the same bounded checks as the kit's loader: every offset, size, count and sum checked, no overlap, ranges ending at 2^32 kept as 64-bit, totals under the section 14 limits. Q-05 asks who owns the format. This document proposes that this document owns it and the adapter implements the writer.
- **Layout file.** `layout.json` (`schema_version` 1) is the serialised `LayoutDescriptor` of SDD-070 (interface version, base, fields, import list). It holds module addresses, so it stays under `builds/` like the load image.
- The runtime maps the segments into the regions of the memory model at the recorded base, or refuses to start (`RF-PSPRT-002`). It never relocates again and never loads a second module in version 1: a call that asks to load a module is an unknown call (section 8.3) and the report says why (O-19; Q-07).

### 8.2 Call convention and typed handlers

Which registers carry arguments and results, how 64-bit values travel and what a stub does on return are NS (section 3.5). The design isolates them in one type, `CallAbi`, with `arg(n)`, `arg64(n)`, `set_result(v)` and `return_address()`. Handlers are written against typed values:

```text
// planned pseudocode, not code
struct ImportEntry {
    library: &'static str, number: u32, name: &'static str,   // name is for reports only
    source: SourceKey,                                        // key into docs/references.md
    handler: fn(&mut Kernel, &mut CallCtx) -> CallOutcome,
}
enum CallOutcome { Return(u64), Wait(WaitReason), Stop(RunStop) }
```

- A guest pointer is a `GuestPtr<T>` that `resolve` checks against the region list and the permission, with an explicit length cap per call. A handler never builds a host slice from a guest address any other way.
- **An entry exists only when it has a source key** (the rule of SDD-070 section 4.4, item 4, applied to calls). A call without a source is not in the table and binds to the stub. Duplicate keys, a missing source and an entry whose source key is not in `docs/references.md` fail a test.
- The table is built from `const` arrays, one per module under `hle/`, merged into one sorted slice at start-up and looked up by binary search on `(library, number)`. Names that come from the module are untrusted bytes: they are compared as bytes, kept bounded, printed only after sanitising to `[A-Za-z0-9_.-]` (anything else as `\xNN`), and never used in a file name or a command.

### 8.3 Calls that do not exist yet

Three cases, none of which returns a value that looks like success:

| Case | Behaviour |
| --- | --- |
| Import with no table entry (the stub) | Counted. First hit per `(library, number)` emits one `run.import_stub` event (library name sanitised, number, index; no address). Then the **stub policy** applies: `stop` (default) ends the run with `RF-PSPRT-007` and a `detail` that names the library and number; `record` (not available until Q-08) returns the console's "not implemented" result and continues |
| Table entry whose handler is missing a part (a flag or mode not implemented) | The handler returns `CallOutcome::Stop` with `RF-PSPRT-007` and the part's name. It never returns an approximate result |
| Dynamic call of a system-call code or a module-load call | The same as the first row; the code or the call is named in the event |

The plan says the stub "returns the console's 'not implemented' result". That value is NS, and a made-up value is a plausible stub, which `.agents/rules/rust.md` forbids. So the default is `stop`, and `record` waits for a source (Q-01) and a maintainer decision (Q-08). The **imports report** lists every import of the build regardless of the run, so missing work is measured without running the title.

### 8.4 Imports report

`imports-report.json` (`schema_version` 1, new stored file; see the additions record) is written by the adapter at the end of a successful build. The adapter does not link the runtime: it starts the runner with `--imports-report <layout.json>`, a mode that opens no window, runs no guest code and prints the report as one JSON document on standard output (Q-14). Fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `schema_version` | integer | 1 |
| `imports_total`, `imports_implemented`, `imports_stubbed` | integer | Counts over distinct `(library, number)` pairs |
| `libraries` | array | `{ name, imports: integer, implemented: integer, stubbed: integer }`, name sanitised |
| `imports` | array | `{ library, number, status: "implemented" or "stubbed" }`; no address, no stub address |
| `run_hits` | object or null | Filled by a run: `{ stub_hits: integer, distinct_stubs_hit: integer }`; null when no run |

The report has no game content, but it describes which interfaces a title uses, so it stays under `builds/` and in the core's report data like `coverage.json`. Whether per-import lists may be shown to agents follows O-14.

## 9. Files and saves

### 9.1 Virtual file system

`io::Vfs` maps guest paths to two mounts and nothing else:

| Mount | Backing | Access |
| --- | --- | --- |
| Disc | The private disc copy, opened through the container API of `reforgeon-disc` (EPIC-031 `TASK-612`) | Read only |
| Save | The directory given by `--save-dir` (the game's `saves/` directory) | Read and write, only below that directory |

The device names, the path syntax and the open, read, seek, list, create, remove and rename semantics of the console are NS. The mechanism is complete and tested without them:

- **Resolution.** A guest path is split into components. Each component is validated (non-empty, no `.` or `..`, no separator, no NUL, no control character, at most 255 bytes, at most 1,024 for the whole path) and, for the Save mount, also against the host's reserved names (device names, trailing dot or space, stream syntax). A failed check is a console error result (value NS) and a `RF-IO-004` entry in the log; nothing is opened.
- **Case.** Lookup compares with ASCII case folding against the entries that exist (D-06, "as the console does" is NS, so only ASCII folding is designed). Two entries that differ only by case make the lookup fail rather than choose one. New names are stored as given.
- **Links.** The Save mount follows no link: each existing component is checked with `symlink_metadata`, and a symbolic link, junction or other reparse point fails the lookup. The check and the open are separate steps, so a link created between them by another process is not caught. The game cannot create links (the VFS has no such call), and the directory belongs to the user, so this residual risk is accepted and written in the review notes.
- **Handles.** Guest file and directory handles are indices with a generation. At most 64 files and 16 directories are open (P). Closing at exit is part of clean shutdown.
- **Writes.** Writes go only to the Save mount, at most 64 MiB per file and 256 MiB in total (P; the same caps as the backup manifest of SDD-000 section 11.9, so a save that exists can be backed up). A write beyond a cap fails the call and logs `RF-IO-003`-style text without the path.
- **Reads into guest memory** are chunked (64 KiB), check the code-overlap rule per chunk, and test the cancellation flag between chunks.
- The directory listing order of the console is NS; the VFS sorts by name and `TASK-768` records the choice as a deviation until a source exists.

### 9.2 Saves

The save directory is `games/<TitleId>/saves/` (the layout of EPIC-031; the pair console and identifier replaces `GameId`). The save model is described by the console to the core (EPIC-031 `TASK-617`): for this console, one folder per save. The core backs the directory up before a run when `saves.auto_backup` is set, and refuses its operations while a run is active (SDD-040 section 8.1). The runner never lists, copies or deletes outside `--save-dir`. SDD-000 section 11.9 describes backups of plain files with plain names, and a folder per save does not fit it. That is a change for EPIC-031 `TASK-617`, listed in section 20, and not decided here.

### 9.3 Dialogs and utilities

The minimal save and message dialogs that games call at start-up (EPIC-037 section 5.1) have an NS protocol and NS results. The design is a `UtilityHost` trait with one method per dialog kind that returns an outcome of the type `CallOutcome`. No window or text from the guest is shown: the host crate has no dialog API, and a title string shown in a window would be untrusted text in a host surface. Until Q-01 gives the protocol, a dialog call is an unknown call (section 8.3). The on-screen keyboard is out of scope, and the plan's "stub that returns cancelled" is the same NS result (section 20).

## 10. Host layer

### 10.1 Display

The runtime keeps a `DisplayState` (frame buffer guest address, stride, pixel format, set by the console's display calls: NS). The runner asks it each frame for a `FrameView` (a checked slice of guest memory, stride, format) and hands it to a `Presenter`. The software presenter converts to the host surface format and calls `reforgeon-host-sdl`. The frame buffer is read, never written, by the host; a frame view whose address range is not inside a region shows the previous frame and counts `bad_frame_views`. EPIC-038 replaces the presenter body and keeps the trait.

### 10.2 Controller

`InputSource` gives a snapshot per sample: a bit set of **host-neutral** logical buttons and two axes in a signed fixed range. Logical buttons are the standard layout names of the SDL gamepad model (official SDL3 documentation; to be recorded in `TASK-770`), with a keyboard fallback, and hot-plug events. One table converts a snapshot into the console's pad structure. That table, the structure and the sampling timing are NS (section 3.5). Tests inject snapshots; the runner never reads the keyboard or a controller by any path other than `reforgeon-host-sdl`.

### 10.3 Audio device

`reforgeon-host-sdl` opens an output stream and gives the runtime the producer end of a ring buffer of samples; the device callback owns the consumer end. The ring buffer is safe Rust with atomics, has a fixed size, never blocks the callback, counts underruns and overruns, and fills silence on underrun. The callback touches nothing else. In deterministic mode the guest-visible audio state follows the virtual clock, not the device. The rate and format are those that EPIC-038's mixer chooses; until then the runtime writes silence at a configured rate (`TASK-773`).

### 10.4 Window and shutdown

The window, the event pump and presentation run on the thread that created them (the main thread of the runner), as the host library requires (to be confirmed from its official documentation in `TASK-770`). The scheduler runs on the same thread between frames: a frame is `N` counted intervals of guest work and then one event pump and one present. A window-close event, a quit event or the cancellation flag ends the run cleanly (section 11.3). The headless mode uses the library's dummy video and audio drivers (the plan's test setup) and a null presenter, so CI needs no display.

## 11. Runner and process boundary

### 11.1 Command line

All paths are absolute and inside the data directory; the adapter builds the argument list, never a shell string (SDD-030 section 8.1).

| Argument | Meaning |
| --- | --- |
| `--layout <file>`, `--load-image <file>` | Build outputs (section 8.1) |
| `--disc <file>` | The private disc copy (never the user's original, SDD-030 section 6) |
| `--save-dir <dir>` | The game's save directory |
| `--window`, `--fullscreen`, `--headless` | Presentation mode. `--headless` uses the dummy drivers and a null presenter |
| `--deterministic` | Virtual clock, scripted input only, no wall-clock read |
| `--input-script <file>` | Scripted controller snapshots by frame number, bounded in size and length, for headless runs |
| `--max-frames <n>`, `--max-retired <n>` | Stop with exit code 4 when reached (tests) |
| `--stub-policy stop` | The only value until Q-08 |
| `--imports-report <layout>` | The no-window mode of section 8.4; takes no other argument |

An unknown argument or a repeated one is a usage error (exit code 2, printed as `RF-CFG-004`). The runner reads no environment variable of the user; the adapter gives it the scrubbed environment of SDD-030 section 8.1.

### 11.2 Output and events

- **Standard output** carries only the JSON Lines events of contract version 2 (section 13). One line is at most 4 KiB. **Standard error** carries free text only, never parsed.
- **Guest output** (the console's debug and standard-output calls) goes to standard error with the prefix `guest:` and a space, control characters escaped, one line at most 512 bytes, at most 100 lines a second and 8 MiB a run (P); beyond that it is counted and dropped. Because the guest can never write to standard output, it cannot forge an event.
- Exit codes: 0 the guest exited normally; 1 the run stopped with an error (the code is in the last `run.stop` event); 2 usage error; 3 host layer unavailable (`RF-PSPRT-011`); 4 a configured limit was reached.

### 11.3 Cancellation and shutdown

The adapter ends the whole process tree on cancel or time-out (SDD-030 section 8.2). The runner also ends cleanly on a window close or quit event: stop scheduling, close all guest files, stop the audio stream, destroy the window, print `run.summary`, exit 0. A kill skips these steps. Files the guest writes are not written atomically (the guest decides what it writes), so a kill can leave a partial save file, as on a power cut. The core's backup before the run (section 9.2) is the protection.

### 11.4 What the process may touch

| Resource | Access |
| --- | --- |
| The private disc copy | Read only, through the container API with its caps |
| The save directory | Read and write below it |
| The build directory (`--layout`, `--load-image`) | Read only |
| Standard output and error | Write |
| The window, the controller and the audio device | Through `reforgeon-host-sdl` only |
| The network | Never. No socket is opened, and no networking call is implemented |
| Keys, firmware, BIOS | The process has none and its dependency graph has no crate for them |
| Other files and the user's original image | Never |

## 12. Engine adapter and contract version 2

### 12.1 Declaration

The adapter `reforgeon-psp-engine` declares (the exact types are those of EPIC-031 `TASK-621`; values are proposed):

| Item | Value |
| --- | --- |
| Engine kind | Proposed `psp-recomp` (additions record; depends on EPIC-031 naming) |
| Guests | The console value registered by EPIC-035 |
| Hosts and targets | Windows only at the end of this epic. Targets use the names of EPIC-031 `TASK-622`; none is defined here |
| Compiler needed on the host | Yes, the pinned clang (SDD-070 O-13) |
| Execution mode | Ahead of time with interpreter fallback; no run-time compilation |
| Run and export | Run on a host target. Export is for EPIC-039 |
| Reports fallback fraction | Yes (section 6.5) |
| Stages | `decrypt`, `analyze`, `emit`, `compile`, `link` (spelling to be fixed by EPIC-031 `TASK-620`) |

### 12.2 Operations

| Operation | Behaviour |
| --- | --- |
| `prepare` | Place and verify the pinned pieces: the runner and runtime libraries for the target, the host library, the compiler. Hashes are pinned in the adapter (`TASK-778`); nothing system-wide; offline refusal as in SDD-000 section 9.2. The link model is Q-04 |
| `verify` | Re-hash the same pieces; a drift is the code of SDD-030 section 12 |
| `build` | `decrypt` (Q-07), `analyze` and `emit` with the kit, write `coverage.json`, `layout.json` and the load image, `compile` the emitted C with the strict flags of SDD-070 section 10.8, `link` the runner, then the imports report (section 8.4). Each stage emits a start and an end event. The manifest records the engine reference, `coverage`, counts of imports and the `fallback_kind` rule below. A compiler failure fails the build; no function turns into fallback code without a refusal in the report (SDD-070 section 13) |
| `run` | Refuse an export artefact with its code. Start the runner with the arguments of section 11.1 under the process spec of SDD-030 section 8 (own working directory, scrubbed environment, null stdin, capped logs, tree-wide cancellation, wall-clock limit when the caller sets one) |
| Cancel | The shared flag, polled every 100 ms, ends the tree; the runner may also end by itself on a window close |

Errors: a runner that does not start is `RF-ENGINE-020`, a non-zero exit is `RF-ENGINE-021` with the runner's `RF-PSPRT-NNN` in `detail` (SDD-030 section 12), a limit hit is `RF-ENGINE-007`. The runner's codes never replace the adapter's.

### 12.3 What the launcher needs to know

Nothing console-specific. The command line and the launcher read the engine's declared stages, the save and input models from the console registry, and the fallback fields from the run record. `TASK-782` proves it by building and running a test program through the core with the real adapter, and by the dependency test of section 4.

### 12.4 Reporting of the fallback in records

- `build-manifest.json`: `fallback_kind` is `interpreter` for this engine, because the run-time fallback exists in every build, and `coverage` carries the static totals. `interpreter` is a new value (additions record), because the existing values `runtime-translation` and `emulator` do not describe it. It is not `emulator`: the interpreter is the project's own code.
- `compat-report.json`: `fallback_fraction` from the last run's `run.summary`. A level above C3 for recompilation purposes needs `retired_emitted > 0`, in addition to the rules of SDD-000 section 5.
- SDD-000 section 5 says C3 needs "all six stages `ok`". This engine declares five. The additions record asks EPIC-031 to word it as "all declared stages".

## 13. Errors, events, logs and determinism

### 13.1 Error codes (proposed area `PSPRT`)

| Code | Meaning | Exit |
| --- | --- | --- |
| `RF-PSPRT-001` | Invalid runner arguments or an unreadable build input | 22 |
| `RF-PSPRT-002` | Layout, interface version, base or load image mismatch | 22 |
| `RF-PSPRT-003` | Memory model missing or region setup refused (overlap, limit, allocation failed) | 22 |
| `RF-PSPRT-004` | Internal runtime error (a caught panic, a poisoned hook, an internal stop) | 22 |
| `RF-PSPRT-005` | A write to translated code (from the guest or from the runtime) | 22 |
| `RF-PSPRT-006` | The guest stopped on a memory fault, an invalid or unrecognised word, or a case SDD-070 leaves unspecified | 22 |
| `RF-PSPRT-007` | A call or a part of a call is not implemented (the stub policy `stop`) | 22 |
| `RF-PSPRT-008` | No runnable thread (deadlock) or the idle-spin limit | 22 |
| `RF-PSPRT-009` | A runtime limit of section 14 was exceeded | 22 |
| `RF-PSPRT-010` | A configured run limit (`--max-frames`, `--max-retired`) was reached. The runner exits with 4; a test that set the limit treats it as expected | 22 |
| `RF-PSPRT-011` | The host layer could not start (window, controller or audio device) | 22 |

The mapping to exit codes follows SDD-000 section 8.1. `RF-IO-*` codes are used as they are for file errors. Messages never contain disc contents or the user's absolute paths.

### 13.2 Events

The runner prints these events through the shared envelope of contract version 2 (EPIC-031 `TASK-620`; whether the version field is `v` or `schema_version` is open, section 20):

| Event | Fields |
| --- | --- |
| `run.ready` | `imports_total`, `imports_implemented`, `regions`, `threads_max` |
| `run.stats` | `frames`, `retired_emitted`, `retired_fallback`, `misses`, `import_calls`, `stub_hits`, `threads_live`, `underruns` (at most one a second) |
| `run.import_stub` | `library`, `number`, `index` (once per import; at most 4,096 events) |
| `run.stop` | `kind`, `code` (`RF-PSPRT-NNN`), `detail` (object; no address, no guest content) |
| `run.summary` | The counters of `run.stats` as final values, `fallback_fraction` or `null`, `frames`, `duration_ms` |

An address in a stop is written only to the private run log under the data directory, not to an event, until O-14 is decided.

### 13.3 Logs and privacy

Log lines may contain: codes, stop kinds, counts, durations, library names and numbers of imports (sanitised), and placeholders such as `<disc>` and `<save>`. They never contain: host absolute paths, guest memory bytes, names of files read from the disc, keys or decrypted data. Guest text appears only under the `guest:` prefix, escaped and capped (section 11.2), and the logs of a run are treated as sensitive like the engine's (SDD-030 section 9.5): kept under `logs/`, excluded from diagnostic bundles except a redacted tail. A test feeds a synthetic guest that prints generated "key-like" strings and checks that none reaches an event.

### 13.4 Determinism

With `--deterministic` and the same load image, layout, input script and runner build, two runs have identical events, identical frame hashes and identical counters. Sources of difference are removed: the schedule is a function of program and input (section 7.2), time is virtual, ordered maps replace hash maps, directory listings are sorted, there is no host random value, no host floating-point operation outside what SDD-070 section 6 defines, and the audio device cannot change guest-visible state. `run.stats` carries a `frame_hash` field in this mode: a SHA-256 of the frame view bytes, so a headless test can check a frame without writing an image.

## 14. Hostile input and limits

The inputs are: the disc (container API, files read by the guest), the load image and layout (written by our build but read as untrusted), emitted code (generated from hostile bytes by our generator, so a generator bug is possible), and every argument a guest passes to a call. All limits are **project policy** (P), not hardware facts; the constructor of `RuntimeLimits` refuses values above the maxima, and a measurement may change them here.

| Item | Default and maximum | When exceeded |
| --- | --- | --- |
| Regions | 64 (interface constant) | `RF-PSPRT-003` |
| Total guest memory | 1 GiB | `RF-PSPRT-003` |
| Load image size; segments | 64 MiB; 64 | `RF-PSPRT-002` |
| Guest threads alive; kernel objects alive | 256; 4,096 | The call fails with a console error result (NS) and `RF-PSPRT-009` is logged once |
| Open files; open directories | 64; 16 | same |
| Path length; component length | 1,024; 255 bytes | same, `RF-IO-004` logged |
| Save file; save directory total | 64 MiB; 256 MiB | same, `RF-IO-003` logged |
| One guest read, write or copy | 16 MiB per call, in 64 KiB chunks | the call fails |
| Nested emitted calls | 256 (`RF_MAX_DEPTH`) | return to `rf_run` (SDD-070) |
| Fallback block | 1,024 instructions | return the next address |
| Idle spin | `IDLE_SPIN_LIMIT` counted intervals | `RF-PSPRT-008` |
| Guest output | 512 bytes a line, 100 lines a second, 8 MiB a run | dropped and counted |
| Events | 4 KiB a line, `run.stats` once a second, 4,096 stub events | dropped and counted |
| Host stack of the scheduler thread | Computed from `RF_MAX_DEPTH` and the frame limit with a margin (value fixed in `TASK-763`) | n/a |

- Every guest address and length goes through `GuestPtr` or `GuestMemory`; sums and products use checked arithmetic; no `unwrap`, `expect`, unchecked index or panic on guest-controlled data (`.agents/rules/rust.md`). A hostile case has a test at each limit, at one above it, and with a lower configured value.
- The generated code is not trusted to be correct: a hook validates its arguments, and a guest memory access that bypassed a region check cannot happen through the Rust side because no Rust code takes a raw guest address.
- The operating system gives this process no memory limit (SDD-030 section 8.2 lists the gap), so the runner enforces its own allocation caps and treats allocation failure as an error.
- Cancellation is checked at every counted interval, between read chunks, and in every loop that a guest value bounds.

## 15. `unsafe` position

Planned modules, to be accepted by the maintainer before use (the request is a separate document):

| Module | Why | Smallest interface |
| --- | --- | --- |
| Boundary to generated C (Q-03) | Calling the generated functions, exporting three hooks, handing region pointers to C | `Emitted::run`, `Emitted::code_overlaps`, trait `Hooks`, `CpuHandle` |
| `reforgeon-host-sdl` | Calling the SDL3 C library | `HostInit`, `Window`, `InputSource`, `AudioOut` with a ring buffer |

Nothing else needs `unsafe`: guest memory is safe (section 5.2), the ring buffer is safe, the scheduler runs on one host thread, there is no dynamic loading (static link, Q-04), and no operating-system memory mapping (Q-02). If Q-02 or Q-04 is answered the other way, a module is added through a new request. ADR-0017's FFmpeg crate and SDD-030's Windows job-object module (O-12) are separate decisions and are not covered here.

## 16. Android and other hosts

| Topic | Design |
| --- | --- |
| Process | There is no child process (ADR-0018 and ADR-0015): the runner is a library entry point called by the package's activity. `main` is a thin wrapper. Limits and cancellation then come from the activity's life cycle |
| Code | No run-time compilation; the only fallback is the interpreter (this runtime has no other). Generated code is built on the desktop with the NDK and packaged as shared libraries aligned for 16 KB pages |
| Memory | Version 1 maps nothing at page granularity, so the page size does not matter to this crate; the test of section 5.4 keeps it so |
| Paths | The disc and the save directory are paths in app-specific storage given by the activity; no code assumes a Windows path, a separator or the current directory |
| Lifecycle | Pause stops scheduling and audio and keeps state; resume continues. A kill is as in section 11.3 |
| Host library | One SDL3 build per target with a pinned hash (ADR-0017); the same safe API on every target |
| Other desktop hosts | No assumption of host byte order other than little endian (SDD-070 section 10.8 refuses other hosts), page size, separator or path length outside the VFS validators. Linux headless tests run in CI to keep the code portable |

Nothing here claims Android or any other host works. A target is supported only after the real test of ADR-0015 section 4.

## 17. Test plan

Only synthetic data. No disc, key, firmware or game binary enters a test.

| Level | What | Built from |
| --- | --- | --- |
| Unit | Memory regions, mirrors, bitmap, overlap rule, granularity seam (`TASK-762`); path validation and confinement (`TASK-768`); scheduler and wait lists with synthetic calls (`TASK-765`, `TASK-766`); allocator; limits; clock and pacing (`TASK-777`); ring buffer | Rust test code with synthetic tables |
| Property | Hostile paths, hostile guest pointers and lengths, hostile load images and layouts, event line parser limits; never a panic, memory bounded | `proptest` (allow-list) |
| Boundary | Layout comparison, field copy with a different value per field, hook argument validation, panic inside a hook, stop propagation, nested run on another handle | Emitted C from the kit and the pinned clang in a child process, plus direct calls of the hooks with a fake `rf_cpu` (the part Miri can check) |
| Equivalence | A test that the same program gives the same state through emitted code, through the fallback and through both mixed | Kit `ModuleBuilder` programs; asserts `retired_emitted > 0` |
| Integration | The project's own test programs (`TASK-761`): boot and exit, threads and semaphores, file read, controller, frame buffer pattern, timer; run headless with `--deterministic` | Programs built with the open SDK (Q-09) |
| Differential | Same programs on the oracle, compare standard output and, if the oracle exposes it, memory at checkpoints (`TASK-783`, `TASK-784`) | Local only |
| Conformance | The engine conformance suite of EPIC-031 against the adapter | Fake engine root |
| Scan | No `unsafe` outside the listed modules; the dependency rules of section 4 | `TASK-774`, `TASK-782` |

Tests of calls whose semantics are NS cannot assert a result. They assert only the mechanism (a stop with `RF-PSPRT-007`, a bounded wait, a refused path). When a source is cleared, its table row and its test arrive in the same commit.

## 18. Traceability and tasks

### 18.1 Requirements to tasks

| Requirement (section 2) | Tasks |
| --- | --- |
| Own runtime, HLE table, stubs and report | `TASK-764`, `TASK-767`, `TASK-769`, `TASK-776` |
| Guest memory and page size | `TASK-762` |
| Interface with emitted code, fallback, system-call hook | `TASK-763` |
| Threads, synchronisation, time | `TASK-765`, `TASK-766`, `TASK-767`, `TASK-777` |
| Files and saves | `TASK-768`, `TASK-776` |
| SDL3 FFI crate, input, audio | `TASK-770` to `TASK-773` |
| `unsafe` confinement | `TASK-774` and the request |
| Runner | `TASK-775`, `TASK-777` |
| Contract version 2 and registration | `TASK-778` to `TASK-782` |
| Oracle and differential tests | `TASK-783`, `TASK-784` |
| Test programs | `TASK-761` |
| Manual run of an owned title | `TASK-785` (maintainer; not done by any agent) |

### 18.2 What can start with permitted sources today

A task starts only when this document is approved and the tasks and questions it waits for are closed. These parts need no NS fact:

| Task part | Files | Waits for |
| --- | --- | --- |
| `TASK-762` memory with parameterised tables, mirrors as descriptors, bitmap, granularity seam | `crates/reforgeon-psp-runtime/` (crate skeleton and `src/memory/`) | Approval of this document; Q-02 |
| `TASK-768` confinement, validation, limits and property tests of the Save mount | `.../src/io/` | Approval; the Disc mount waits for EPIC-031 `TASK-612` |
| `TASK-770` dependency record for SDL3 (no code) | the request record, `THIRD_PARTY_NOTICES.md` | Maintainer chooses the version; official SDL documentation |
| `TASK-774` the `unsafe` scan, with the module list as data (empty at first) | `tools/`, CI | The accepted list (the request) |
| `TASK-777` pacing logic on a virtual clock | runner and runtime | Approval; the runner skeleton of `TASK-775` |
| `TASK-761` request record for the test-program toolchain (no programs) | the request record | Q-09 |

### 18.3 What cannot start, and why

| Task | Reason |
| --- | --- |
| `TASK-761` programs | Q-09 (nightly toolchain, `cargo-psp`, `psp` crate are outside the dependency rules); expected values need the oracle |
| `TASK-763`, `TASK-764` | The kit does not exist yet (EPIC-036 deliveries); SDD-070 O-07, O-08, O-03; Q-03, Q-04, Q-05; ADR-0006 acceptance |
| `TASK-765`, `TASK-766` | The mechanism can start after `TASK-763`; the semantics tests wait for Q-01 (NS rules) |
| `TASK-767`, `TASK-769`, `TASK-776` | NS call convention, results, structures; Q-01, Q-08 |
| `TASK-768` console part | NS device names, path syntax, results; Q-01 |
| `TASK-771` to `TASK-773` | ADR-0006 acceptance, `TASK-770` approval, Q-10 (bindings), Q-11 |
| `TASK-775` | Event types of EPIC-031 `TASK-620` and `TASK-623`; the boundary (`TASK-763`) for a real run |
| `TASK-778` to `TASK-782` | EPIC-031 delivery 2, the kit, Q-04, Q-07, Q-14 |
| `TASK-783`, `TASK-784` | The oracle's interface must be read from its release documentation; restricted reading is not allowed to this task (Q-01 asks) |
| `TASK-785` | Manual task of the maintainer |

## 19. Open questions

### 19.1 Questions of SDD-070 that this document depends on (not answered here)

| Id | Part of this document that depends on it | State |
| --- | --- | --- |
| O-03 | `rf_cpu` guest fields, fault model, call results | **Blocked**: sections 6.1, 6.3 |
| O-07 | Import stubs, return address after a stub, relocation rules, start convention | **Blocked**: sections 6.4, 8.1, 8.2 |
| O-08 | System-call encoding | **Blocked**: section 6.4 |
| O-09 | Numeric memory map, mirrors, device registers | **Blocked**: section 5.1 |
| O-10 | Stacks and counted yields | Proposed in section 7 (this document decides, as SDD-070 says); needs review |
| O-11, O-14 | Slot faults; may addresses appear in events | **Blocked** for stop details (section 13.2) |
| O-13 | Pinned clang and flags | **Blocked**: section 12.2 `compile` |
| O-19, O-20 | More than one module; changed code | Not covered: version 1 refuses (sections 1.3, 8.1) |

### 19.2 New questions

| Id | Question | Options | Recommendation | Blocks |
| --- | --- | --- | --- | --- |
| Q-01 | Which sources may be read for the console's system-call facts (names, numbers, structures, call convention, result values, device names) and for behaviour? | A: the BSD-3-Clause SDK and the MIT-style firmware reimplementation of ADR-0016 section 2, per fact, at full commits, with provenance records. B: observation of the oracle with the project's own programs only. C: A for interface facts, B for behaviour | C, as ADR-0016 allows. No legal conclusion is given | `TASK-764` to `TASK-769`, `TASK-776`, the semantics tests of 765 and 766, `TASK-783` |
| Q-02 | Guest memory model: region list (checked helpers), or one reserved region with operating-system mirrors and a mask | A: region list. B: reserved region, with a reviewed proof as SDD-070 section 10.5 demands and a new `unsafe` module | A; B only if a measurement shows a need | `TASK-762` scope, `TASK-763` helpers |
| Q-03 | Where does the boundary to generated C live | A: a module of `reforgeon-psp-runtime` (matches the plan's file scope; the crate then uses `deny` with a narrow allowance). B: a new crate `reforgeon-psp-cabi` (matches `ffi.md`; the plan's file scope gains a crate) | B | `TASK-763`, `TASK-774`, the request |
| Q-04 | How the generated C and the Rust runtime become one program | A: the pinned clang links generated objects with prebuilt, pinned runtime libraries (SDD-070's `rf_interface_v1` link check assumes this). B: a prebuilt runner loads a generated library at run time (needs dynamic loading, more `unsafe`). C: build the runner with cargo on the user's machine (needs a Rust toolchain there) | A, after a link spike in `TASK-778` that shows the Rust runtime links with the pinned compiler's libraries on Windows | `TASK-778`, `TASK-780`, `TASK-781`, `TASK-763` tests |
| Q-05 | Who defines and writes the load image and `layout.json` | A: this document defines, the adapter writes from the kit's data. B: the kit defines and writes | A | `TASK-764`, `TASK-780` |
| Q-06 | Accept design D2 (own `rf_cpu` per thread, return to `rf_run` before a switch) and the cooperative-only policy with the idle-spin stop | A: yes. B: the host-stack-per-thread design | A | `TASK-763`, `TASK-765` |
| Q-07 | The `decrypt` stage and further modules: the key provider lives in the core and the runner holds no keys | A: core decrypts the boot module before the adapter's build (EPIC-035 `TASK-720`) and the stage is reported as done; every other module is refused in version 1. B: also decrypt every other module on the disc at build time (needs a multi-module kit, O-19). C: keys in the game process (rejected) | A now, B later | `TASK-780`, `TASK-785` for titles with several modules |
| Q-08 | The stub policy | A: `stop` only. B: add `record` that returns the console's "not implemented" value once a source gives it | A until Q-01 closes, then B behind the flag | `TASK-764`, `TASK-785` measurement quality |
| Q-09 | Approve the test-program toolchain: the SDK `psp` 0.3.14 and `cargo-psp` 0.2.10 (MIT per crates.io) and a nightly Rust with `rust-src`, in `tests/psp-programs/` with its own pin | A: approve as test-only tooling with exact pins and a hash record. B: no SDK; build programs only with the kit's assembler helpers (cannot run on the oracle without NS module facts) | A, plus kit-built programs for mechanism tests | `TASK-761`, `TASK-784` |
| Q-10 | Bindings for SDL3 must be "generated" (ADR-0017 rule 1) and `bindgen` is not on the allow-list | A: approve `bindgen` as a build dependency of `reforgeon-host-sdl` only. B: a one-off, recorded run of the tool, output checked in, regenerated only by a dedicated commit. C: small hand-written declarations with a check against the official header | B | `TASK-771` |
| Q-11 | Miri needs a nightly toolchain and is not adopted (`docs/testing/strategy.md`) | A: a separate pinned-nightly CI job for the Miri-checkable pieces. B: no Miri | A | the Miri criterion of ADR-0006 rule 3 |
| Q-12 | `fallback_kind` value for the interpreter, and C3 wording for engines with other stage counts | A: add `interpreter`; "all declared stages". B: reuse `runtime-translation` | A, decided by the owner of SDD-000 (EPIC-031) | section 12.4 only |
| Q-13 | Folder saves and the backup manifest of plain files | EPIC-031 `TASK-617` owns it; options there | Decide before `TASK-776` is accepted | `TASK-776` acceptance, core saves for this console |
| Q-14 | Where the imports report is produced | A: the runner's `--imports-report` mode run by the adapter. B: a shared data crate of import keys used by both sides | A, because it keeps the launcher free of runtime code | `TASK-764`, `TASK-780`, `TASK-782` |

## 20. Inconsistencies in the plans (reported, not resolved)

1. EPIC-037 section 6.3 (reserved region and mask) and SDD-070 section 10.5 (a mask alone is not enough; proof first). Section 5.3 and Q-02.
2. EPIC-037 section 6.4 and AC-4 allow `unsafe` in named modules of the runtime crate. ADR-0017 and `.agents/rules/ffi.md` say the FFI crate is the only place where `unsafe` may appear. ADR-0006's Proposed part names the crate `reforgeon-runtime` and `reforgeon-ir`, `reforgeon-translate`, not the crates of this plan. ADR-0017's status and the plan require the acceptance "before the FFI crate merges", but the boundary of `TASK-763` (delivery 1) needs `unsafe` earlier.
3. EPIC-037 section 6.9 names the open SDK and the firmware reimplementation as sources; the instructions of this task do not allow reading them. Q-01.
4. EPIC-037 section 6.7 gives five stages; SDD-000 section 5 (C3) says six. Section 12.4.
5. EPIC-037 section 6.6 says the runner speaks the structured event protocol "like the PlayStation 2 runner", but the PlayStation 2 runner prints unstructured text and only the in-game menu lines have a prefix (SDD-030 section 10.1). EPIC-031 section 6.3 says the event field is `v`; SDD-000 section 7.1 says `schema_version`.
6. The plan's stub "returns the console's 'not implemented' result" and the on-screen keyboard "returns cancelled" use result values that are NS. Sections 8.3 and 9.3.
7. EPIC-037 `TASK-761` asks for a pinned toolchain; the rust-psp README asks for a nightly toolchain and a tool from crates.io, while `.agents/rules/rust.md` pins a stable toolchain and `dependencies.md` closes the allow-list. Q-09.
8. EPIC-037 file scope lists four crates; Q-03 may add a fifth.
9. SDD-000 section 11.9 describes backups of plain files with plain names, and EPIC-031's example save model for this console is "a folder per save". Q-13.
10. EPIC-037 `TASK-763` and `TASK-764` need the kit's loader and emitter, which EPIC-036 delivers later. SDD-070 O-12 notes that `TASK-761` comes after the kit's jump-table work.

## Appendix A. Names proposed for SDD-000

They are in the additions record of `TASK-760`, each with the section where it goes and the plan it depends on. This document uses them as proposals: the crates `reforgeon-psp-runtime`, `reforgeon-host-sdl`, `reforgeon-psp-runner`, `reforgeon-psp-engine` (and `reforgeon-psp-cabi` if Q-03 chooses it); the error area `PSPRT` and codes 001 to 011; the events `run.ready`, `run.stats`, `run.import_stub`, `run.stop`, `run.summary`; the stored files `imports-report.json` and `layout.json`; the `fallback_kind` value `interpreter`.

## References

- [EPIC-037](../plans/037-psp-runtime-and-host.md), [EPIC-031](../plans/031-console-registry-and-engine-contract-v2.md), [EPIC-035](../plans/035-psp-disc-identity-and-decryption.md), [EPIC-036](../plans/036-mips-recompilation-kit.md), [EPIC-038](../plans/038-psp-graphics-and-audio.md)
- [ADR-0001](../adrs/0001-project-license.md), [ADR-0002](../adrs/0002-engine-as-external-process.md), [ADR-0004](../adrs/0004-game-data-and-ai-agents.md), [ADR-0006](../adrs/0006-unsafe-policy.md), [ADR-0013](../adrs/0013-gpl-licence-and-native-engine.md) to [ADR-0018](../adrs/0018-android-is-a-build-target.md)
- [SDD-000](000-shared-definitions.md), [SDD-030](030-engine-adapter.md), [SDD-040](040-core.md), [SDD-070](070-recompilation-kit.md)
- [`../references.md`](../references.md), [`../research/03-catalogo-de-referencias.md`](../research/03-catalogo-de-referencias.md)
