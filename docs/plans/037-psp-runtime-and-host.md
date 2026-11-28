# EPIC-037: PlayStation Portable runtime: system services and host layer

## Summary

- Builds the console runtime of [ADR-0016](../adrs/0016-psp-runtime-and-user-keys.md) up to the point where a recompiled program boots, runs its threads, reads its files, reads the controller and presents frames from a software-filled frame buffer. Hardware-accelerated graphics and audio decoding are EPIC-038.
- The runtime implements the console's system at a high level: each library call a game imports is a Rust function. No firmware is used or needed.
- It adds the host layer for the new runtime: a window, a controller and an audio device through SDL3 in one FFI crate ([ADR-0017](../adrs/0017-c-code-in-the-new-runtime.md)).
- It adds the engine adapter for this console behind contract version 2, so the launcher builds and runs a PlayStation Portable title the same way as a PlayStation 2 title.
- It extends the differential harness to compare behaviour with PPSSPP run as a separate program.
- First own runtime code in this repository. The exit of this epic is the project's own test programs running correctly, not a commercial title.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-037` |
| Name | PlayStation Portable runtime: system services and host layer |
| Phase | M-F |
| Milestone | M-F |
| Priority | P2 |
| Size | L (three deliveries) |
| Owner role | Runtime and hardware; platform for the FFI crate and toolchain |
| Status | `TODO` |
| Depends on | 031 (contract version 2), 035, 036; ADR-0006 Proposed part accepted before the FFI crate merges |
| Crates touched | New: `reforgeon-psp-runtime`, `reforgeon-host-sdl` (FFI), `reforgeon-psp-runner` (binary), `reforgeon-psp-engine` (adapter); `reforgeon-oracle`; `reforgeon-core` registration |
| Branch | one per delivery: `epic/037-psp-kernel`, `epic/037-psp-host`, `epic/037-psp-engine` |
| Target release | not assigned |
| Wave | after 036 delivery 2 |
| Task identifier block | `TASK-760` to `TASK-789` |

## 2. Objective

`reforgeon build` and `reforgeon run` work for the project's own PlayStation Portable test programs on Windows: the build recompiles the program with the kit and links it with the runtime; the run opens a window, shows the program's frame buffer, reacts to a controller, and its observable behaviour matches PPSSPP on the same programs.

## 3. Value

It proves the layered architecture end to end with a second console before any commercial title is attempted, and it measures which system calls real titles need.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0016 section 1 (own runtime) | Deliveries 1 to 3 | `ADR-0016` | new `SDD-080` |
| ADR-0017 (SDL3 through one FFI crate) | `TASK-770` to `TASK-774` | `ADR-0017`, `ADR-0006` | `SDD-080` |
| ADR-0015 contract version 2 for a second engine | `TASK-778` to `TASK-782` | `ADR-0015` | `SDD-030` |
| Test strategy: differential testing against an oracle | `TASK-783`, `TASK-784` | `ADR-0016` | `docs/testing/strategy.md` |

## 5. Scope and out of scope

### 5.1 In scope

- Delivery 1 (kernel): guest memory with the console's map and mirrors; the runtime side of the emitted code's interface; module loading and import binding by identifier; threads, scheduling and the synchronisation objects; memory allocation; time; standard output; a virtual file system over the disc image and a per-game save directory; controller state; the display frame buffer; the minimal save and message dialogs games call at start-up.
- Delivery 2 (host): the SDL3 FFI crate; window and frame presentation; controller mapping; audio device opened and fed silence or raw samples; the runner binary; clean shutdown.
- Delivery 3 (engine): toolchain tables for building the runner and generated code; the adapter implementing contract version 2 with structured events; registration in the core; the oracle extension and the differential suite; the import-usage report.

### 5.2 Out of scope

- The graphics command processor and renderer, audio mixing and codecs, video playback (EPIC-038).
- Networking, ad hoc play, the camera, the microphone, the on-screen keyboard beyond a stub that returns "cancelled".
- Save states.
- Linux, macOS and Android (EPIC-039), though no code may assume Windows.

### 5.3 File scope

The four new crates; `crates/reforgeon-oracle/` (new target only); registration lines in `crates/reforgeon-core/` and the binaries; `docs/sdds/080-psp-runtime.md`; pin tables in the new adapter crate.

## 6. Design

1. **High-level system.** A table maps each import identifier to a Rust function with a typed signature. An import with no implementation is bound to a stub that logs the identifier once and returns the console's "not implemented" result; the build's report lists such imports, so missing work is measured, never hidden.
2. **Threads.** Guest threads are scheduled cooperatively by the runtime on one host thread per game at first: one guest thread runs at a time and yields at system calls and at counted intervals. This is deterministic, which the differential tests need. Real host threads are a later, measured option.
3. **Memory.** One reserved host region with the console's mirrors mapped so that emitted code translates an address with a mask and an offset. Page size differences between hosts are handled in the mapping code, with a test at 4 KB and 16 KB granularity.
4. **Unsafe.** Mapping memory, calling emitted C and calling SDL need `unsafe`. It is confined to named modules of the runtime crate and to the FFI crate, under the accepted ADR-0006 rules: safety comments, small safe wrappers, tests, specialist review. The launcher, the core and the kit stay free of it.
5. **Files.** The disc is read through the container API; paths are resolved case-insensitively as the console does and can never leave the disc or the game's save directory.
6. **Runner.** A binary linked from the runtime, the host crate and the compiled game code. It speaks the structured event protocol on standard output and takes the disc path, the save directory and options as arguments, like the PlayStation 2 runner.
7. **Adapter.** Declares its guest, its hosts and targets (Windows only at the end of this epic), that it needs the pinned compiler, and its stages: decrypt, analyse, emit, compile, link.
8. **Oracle.** PPSSPP is started as a separate program in its headless mode on the same test program; the harness compares standard output and, where the emulator exposes it, memory at checkpoints. The first task of delivery 3 records which interface the pinned emulator release offers; nothing is assumed here.
9. **Sources.** Call semantics come from the open SDK, the open firmware reimplementation and observation of the oracle. GPL source is not read outside an approved pilot.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| Runtime side of the emitted-code interface of `SDD-070` | Implemented |
| `reforgeon_host_sdl` safe API (window, present, controller, audio device) | New |
| Runner command line and events | New, in `SDD-080`; uses the protocol of `SDD-030` |
| `EngineKind` value and capabilities for this console | Registered in `SDD-000` |
| `imports-report.json` (imports used, implemented, stubbed) | New stored file with `schema_version` |
| Oracle target for the second emulator | New in `reforgeon-oracle` |

## 8. Tasks

Commit trailer: `Refs: EPIC-037 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-760` | Design document: memory, threads, import table, files, runner, `unsafe` modules; ADR-0006 acceptance requested | `docs/sdds/080-psp-runtime.md`, `SDD-000` | markdownlint | Reviewed; the maintainer's acceptance of ADR-0006's Proposed part recorded |
| `TASK-761` | Test programs: a small set written with the open SDK in Rust, built by a documented, pinned toolchain, licensed by the project | `tests/psp-programs/` sources and build notes; binaries are build outputs, not committed unless their licence review allows | the documented build command | Programs for: boot and exit, threads and semaphores, file read, controller, frame buffer pattern, timer |
| `TASK-762` | Guest memory mapping with mirrors and host page-size handling | `crates/reforgeon-psp-runtime/src/memory/` | `cargo test -p reforgeon-psp-runtime memory` | Mirror reads and writes agree; 16 KB granularity test passes |
| `TASK-763` | Emitted-code interface: state, dispatch, fallback to the interpreter, system-call hook | `crates/reforgeon-psp-runtime/src/cpu/` | `cargo test -p reforgeon-psp-runtime dispatch` | A compiled synthetic function runs; a miss reaches the interpreter and is counted |
| `TASK-764` | Module loading and import binding with stubs and the imports report | `.../src/loader/` | `cargo test -p reforgeon-psp-runtime imports` | Unknown imports are stubbed and listed |
| `TASK-765` | Threads and scheduler | `.../src/kernel/thread.rs` | `cargo test -p reforgeon-psp-runtime threads` | Deterministic order on the thread test program |
| `TASK-766` | Semaphores, events, mutexes, message boxes, callbacks | `.../src/kernel/sync.rs` | `cargo test -p reforgeon-psp-runtime sync` | Table tests from the specification |
| `TASK-767` | Memory allocation, time, standard output, module and utility calls needed at start-up | `.../src/kernel/` | `cargo test -p reforgeon-psp-runtime sysmem` | The boot program runs to exit |
| `TASK-768` | Virtual file system over the disc and the save directory | `.../src/io/` | `cargo test -p reforgeon-psp-runtime vfs` | Reads match; traversal and escape attempts refused |
| `TASK-769` | Controller state and display frame buffer calls | `.../src/hle/ctrl.rs`, `display.rs` | `cargo test -p reforgeon-psp-runtime ctrl_display` | State injected in tests is read by the program; frame buffer bytes captured |
| `TASK-770` | Dependency record for SDL3: exact version, hashes per host, build flags, licence, notices | the request record; `THIRD_PARTY_NOTICES.md` | maintainer approval recorded | Approved |
| `TASK-771` | FFI crate: generated bindings and a safe API for window and presentation | `crates/reforgeon-host-sdl/` | `cargo test -p reforgeon-host-sdl` with the library's dummy video driver | Window opens headless; every `unsafe` block has a safety comment and a test |
| `TASK-772` | FFI crate: controllers, including hot-plug and a keyboard fallback | same | `cargo test -p reforgeon-host-sdl input` | Virtual controller events map to the console's buttons |
| `TASK-773` | FFI crate: audio device and a ring buffer fed by the runtime | same | `cargo test -p reforgeon-host-sdl audio` with the dummy audio driver | Samples consumed at the device rate; underrun counted |
| `TASK-774` | Workspace `unsafe` scan allows exactly the listed modules | `tools/` check, CI | the scan | Fails on `unsafe` anywhere else |
| `TASK-775` | Runner binary: arguments, events, main loop, pause and clean exit | `crates/reforgeon-psp-runner/` | `cargo test -p reforgeon-psp-runner` | The frame buffer program shows its pattern in a headless capture |
| `TASK-776` | Save directory layout and the minimal save and message dialogs | runtime `hle/utility.rs`, core save model | `cargo test -p reforgeon-psp-runtime utility` | A save written by the test program appears in the game's save directory |
| `TASK-777` | Frame pacing and timing source | runner and runtime | `cargo test -p reforgeon-psp-runner pacing` | 60 presents per second within tolerance on the headless clock |
| `TASK-778` | Toolchain tables for building the runner and generated code on Windows | `crates/reforgeon-psp-engine/src/` pin | `cargo test -p reforgeon-psp-engine pin` | Entries parse; reuse of the already pinned compiler where versions match |
| `TASK-779` | Adapter: prepare and verify | same | `cargo test -p reforgeon-psp-engine prepare` | Conformance suite of EPIC-031 passes for these operations |
| `TASK-780` | Adapter: build (decrypt, analyse, emit, compile, link) with declared stages and events | same | `cargo test -p reforgeon-psp-engine build` | Conformance suite passes; manifest written |
| `TASK-781` | Adapter: run, cancellation, limits | same | `cargo test -p reforgeon-psp-engine run` | Conformance suite passes |
| `TASK-782` | Register the engine and the console's save and input models; command line and launcher need no console-specific code | `crates/reforgeon-core/`, binaries | `cargo test --workspace psp_end_to_end` | Build and run of a test program through the core with the real adapter and a cached toolchain |
| `TASK-783` | Record the oracle emulator's automation interface at a pinned release; extend the oracle crate | `docs/testing/`, `crates/reforgeon-oracle/` | `cargo test -p reforgeon-oracle psp` | A fake of the interface passes; the real one is a local run |
| `TASK-784` | Differential suite on the test programs and, locally, on the unlicensed public test suite | `crates/reforgeon-oracle/tests/`, local instructions | local command documented in `docs/testing/` | A pass list and a fail list, recorded as metadata |
| `TASK-785` | **Manual, maintainer:** build an owned title; record the imports report and how far it boots | none | `reforgeon build`, `reforgeon run` | Counts of implemented and stubbed imports; first failure; no claim of compatibility |

`TASK-786` to `TASK-789` are reserved for the system calls that `TASK-785` shows are needed first.

## 9. Test strategy

Unit tests per service from the written specification; the project's own test programs as integration tests, run headless; differential runs against the oracle locally; property tests for the file system paths. CI never sees a commercial disc or the unlicensed test suite.

## 10. Security

The game process is a child process and the only place where `unsafe`, emitted code and SDL run. Guest memory access from system calls is bounds-checked against the guest map. File access cannot leave the disc and the save directory. The FFI crate validates everything that crosses the boundary and lets no panic cross it.

## 11. Performance

No budget in this epic. The interpreter share and frame time of the test programs are recorded as a baseline.

## 12. Cross-platform

Windows is the only target proven here. Linux builds and headless tests run in CI to keep the code portable. No host assumption (path separators, page size, endianness of the host is little on every target) outside the mapping module.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0 |
| AC-4 | `unsafe` only in the listed modules | the scan of `TASK-774` | Pass |
| AC-5 | The adapter passes the engine conformance suite | `cargo test -p reforgeon-psp-engine conformance` | Pass |
| AC-6 | Test programs build and run through the launcher's core | `cargo test --workspace psp_end_to_end` | Pass |
| AC-7 | Behaviour matches the oracle on the test programs | the local differential run | Every test program in the pass list |

## 14. Required evidence

Test counts; the `unsafe` module list; the conformance result; the differential pass and fail lists; the imports report of `TASK-785` as counts.

## 15. Definition of done

Three deliveries integrated; AC-1 to AC-7 pass; `SDD-080` matches the code; the list of imports to implement next is recorded for EPIC-038 and later work.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Cooperative threading breaks titles that rely on preemption timing | Medium | Medium | Counted yield points; measured before adding host threads |
| The oracle has no usable automation interface | Medium | Medium | `TASK-783` first; fall back to comparing program output |
| The test-program toolchain is awkward to pin | Medium | Low | Programs are small; a documented manual build is acceptable for fixtures |
| `unsafe` grows beyond the planned modules | Medium | High | The scan; specialist review of every block |
| System-call semantics written from memory of emulator code | Low | Critical | Sources cited; restricted reading; provenance review |

## 17. Stop conditions

Stop and report when: a call's behaviour cannot be established from permitted sources or the oracle; `unsafe` is needed outside the listed modules; firmware or keys would be needed by a test; the contract of EPIC-031 does not fit and needs a change.

## 18. Rollback

Unregister the engine: the console returns to "identified only". The new crates have no dependants in the PlayStation 2 path.

## 19. Parallelisation

Delivery 1 (runtime crate) and delivery 2 (FFI crate and runner) have disjoint files and run in parallel after `TASK-760`. Delivery 3 follows both. EPIC-038's renderer design can start during delivery 1.

## 20. Hand-off for review

Runtime review for every delivery; security review for the FFI crate, the file system and the `unsafe` modules; compiler review for the emitted-code interface. One approved commit per delivery.
