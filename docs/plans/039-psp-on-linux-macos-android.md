# EPIC-039: PlayStation Portable on Linux, macOS and Android

## Summary

- Takes the PlayStation Portable engine from "one title playable on Windows" (milestone M-F) to Linux, macOS and Android, each proven by a real test on the maintainer's machine or phone. Milestone M-G of [ADR-0015](../adrs/0015-universal-platform-direction.md).
- The runtime was written portable on purpose (`wgpu`, SDL3, no host assumption outside one mapping module), so the desktop work is toolchain tables, packaging of the two C libraries and testing, not a port.
- Android reuses the export pipeline of EPIC-034 when that epic delivered it. If EPIC-034 ended in a no-go for PlayStation 2, this epic builds the pipeline parts it needs (delivery 2 of EPIC-034) for this console instead.
- On Android the fallback for code the analysis missed is the interpreter, as [ADR-0018](../adrs/0018-android-is-a-build-target.md) requires; nothing is compiled on the device.
- "Supported" is written per target only after its real test.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-039` |
| Name | PlayStation Portable on Linux, macOS and Android |
| Phase | M-G |
| Milestone | M-G |
| Priority | P2 |
| Size | L (three deliveries) |
| Owner role | Platform and infrastructure; runtime for target defects |
| Status | `TODO` |
| Depends on | 038 (M-F); 032 and 033 (host-neutral preparation, signing findings); 034 (export pipeline, or its no-go record) |
| Crates touched | `reforgeon-psp-engine` (toolchain tables, targets), `reforgeon-host-sdl`, `reforgeon-host-ffmpeg` (per-target builds), `reforgeon-psp-runtime` (mapping module, life cycle), `platforms/android/`, `tools/release/`, workflows |
| Branch | `epic/039-psp-linux`, `epic/039-psp-macos`, `epic/039-psp-android` |
| Target release | not assigned |
| Wave | after M-F; the three deliveries in parallel |
| Task identifier block | `TASK-820` to `TASK-839` |

## 2. Objective

For the control title of this console: a report at level C6 on Linux x86-64, on macOS ARM64, and for the target `android-arm64` exported from a desktop host, each with the maintainer's play session as evidence.

## 3. Value

It completes the matrix the maintainer asked for with the two planned consoles, and it is the most likely first Android result, because phone hardware has headroom for this console.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0015 milestone M-G | `TASK-826`, `TASK-831`, `TASK-838` | `ADR-0015` | none |
| ADR-0018 decisions for a second console | Delivery 3 | `ADR-0018` | `SDD-030` |
| ADR-0017: one pin table per C library with a hash per target | `TASK-820`, `TASK-827`, `TASK-832` | `ADR-0017` | `SDD-080`, `SDD-090` |

## 5. Scope and out of scope

### 5.1 In scope

- Per target: toolchain tables, the SDL3 and FFmpeg builds or pinned binaries, the runner build, capability declaration, CI on the synthetic and test programs, the real test, documentation.
- macOS: the signing behaviour for a locally built runner, reusing the findings of EPIC-033.
- Android: the runtime as a library with an activity entry point, storage access to the disc image and the key file, controller and a minimal touch overlay, audio through the host crate, 16 KB page alignment, export from the launcher.

### 5.2 Out of scope

- Linux ARM64, Intel Macs, Android ABIs other than `arm64-v8a`.
- A launcher for Android; store distribution.
- New compatibility work for titles other than the control title.

### 5.3 File scope

As listed in section 1. No change to the PlayStation 2 engine or its adapter.

## 6. Design

1. **Desktop targets** follow EPIC-032 and EPIC-033: toolchain tables per host, clean refusal where a table is missing, the same events and manifests.
2. **C libraries per target.** Each FFI crate's pin table gains an entry per target with origin, version, hash and build flags. The FFmpeg component check runs for every target.
3. **Memory mapping.** The runtime's mapping module is tested with 16 KB pages on macOS and Android hardware, not only in the simulated test.
4. **Android layout.** As ADR-0018: activity shell, runtime, host libraries and game code as shared libraries in the package; the disc image and the key file in app-specific storage. The decrypted module never leaves the desktop build directory: decryption happens during the build on the host, so the package needs no key at all. The first screen of the installed game asks only for the disc.
5. **Fallback share.** Before export, the launcher states the coverage of the analysis. On the device, the interpreter share is counted and shown in the report.
6. **Go or no-go.** A short measurement on the phone with the control title comes before the pipeline work of this console, with the same criterion table as EPIC-034. It is expected to pass; it still has to be measured.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| Capabilities of the PlayStation Portable engine | Adds Linux and macOS as hosts and targets, and `android-arm64` as a target without run-time compilation |
| Pin tables of the adapter and of the two FFI crates | Entries per target |
| Export artefact record | Reused from EPIC-034, or created here if that epic ended in a no-go |

## 8. Tasks

Commit trailer: `Refs: EPIC-039 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-820` | Linux: toolchain and C library tables | adapter and FFI crates' pins | `cargo test -p reforgeon-psp-engine pin_linux` | Entries parse; hashes present |
| `TASK-821` | Linux: prepare, build and run paths; probes | `crates/reforgeon-psp-engine/src/` | `cargo test -p reforgeon-psp-engine linux` | Conformance suite passes on a Linux runner |
| `TASK-822` | Linux: CI builds and runs the test programs headless | `ci.yml` | the job | Green |
| `TASK-823` | Linux: defects, one `BUG-NNN` and fix each | sources | each reproduction | Pass |
| `TASK-824` | Linux: documentation and release checks | `docs/release/platforms.md`, `tools/release/` | markdownlint and release tests | Clean |
| `TASK-825` | Linux: local smoke with the real toolchain and a test program | `docs/engine/` smoke record | `reforgeon engine prepare`, `build`, `run` | Exit 0 |
| `TASK-826` | **Manual, maintainer:** play the control title 15 minutes on Linux; record the report and the matrix row | documents | the play-session checklist | C6 with the Linux engine reference |
| `TASK-827` | macOS: toolchain and C library tables; vendor tools detection reused | pins | `cargo test -p reforgeon-psp-engine pin_macos` | Entries parse |
| `TASK-828` | macOS: prepare, build, run; signing behaviour per EPIC-033's record | `crates/reforgeon-psp-engine/src/` | `cargo test -p reforgeon-psp-engine macos` | Conformance suite passes on the Apple Silicon runner |
| `TASK-829` | macOS: memory mapping test with real 16 KB pages; renderer feature list on Metal | runtime and graphics tests | the CI job on the Apple Silicon runner | Green |
| `TASK-830` | macOS: defects, documentation, smoke | sources, `docs/release/macos.md` | reproductions; markdownlint | Clean |
| `TASK-831` | **Manual, maintainer:** play the control title 15 minutes on the Mac; record | documents | the checklist | C6 with the macOS engine reference |
| `TASK-832` | Android: C library builds for `arm64-v8a` with hashes; alignment check | FFI crates' pins and build recipes | `cargo test -p reforgeon-host-sdl pin_android` and the FFmpeg equivalent | Entries parse; libraries aligned for 16 KB pages |
| `TASK-833` | Android: runtime as a library with activity entry, life cycle (pause, resume, surface loss), storage access | runtime, runner, `platforms/android/` | the Android build of the test programs in CI | Builds; package checks pass |
| `TASK-834` | Android: measurement on the phone with the control title, built by hand; go or no-go | `docs/research/spike-android-psp.md` | the criterion table of EPIC-034 | A recorded decision |
| `TASK-835` | Android: adapter cross-build, package assembly and signing through the shared export pipeline | `crates/reforgeon-psp-engine/src/`, shared pipeline code | `cargo test -p reforgeon-psp-engine export_android` | A package of a test program is produced in CI |
| `TASK-836` | Android: controller mapping, minimal touch overlay, audio latency check | host crate, runner | manual lines in the checklist | A game can be started and played with a controller |
| `TASK-837` | Android: documentation, the own-use notice at export, release-content rule | `docs/release/android.md`, launcher export screen, `tools/release/` | markdownlint and release tests | Clean |
| `TASK-838` | **Manual, maintainer:** export the control title, install, copy the disc, play 15 minutes on the phone; record M-G | documents | the checklist with the Android additions | C6 for `android-arm64` with device and driver named |

`TASK-839` is spare.

## 9. Test strategy

The engine conformance suite and the test programs run in CI on each desktop system. Package checks run on real output of the test programs. Each target's milestone is a manual play session.

## 10. Security

Same rules as EPIC-032 to EPIC-034 for downloads, extraction, signing keys and packages. On Android the package holds no key and no decrypted module beyond the compiled game code; the disc stays outside the package.

## 11. Performance

Each target records frame time, interpreter share, device and driver for the control title. Android has the go or no-go of `TASK-834`.

## 12. Cross-platform

This epic is the cross-platform work. No change may alter Windows behaviour: the Windows conformance and test-program results keep their counts.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes on the three desktop systems | `cargo test --workspace` | Exit code 0 |
| AC-4 | Conformance suite per host | `cargo test -p reforgeon-psp-engine conformance` | Pass on Windows, Linux and macOS runners |
| AC-5 | Android package of a test program passes the checks | the CI job | Green |
| AC-6 | C6 on Linux, macOS and `android-arm64` | `reforgeon report <GameId>` per target | Three reports with evidence |
| AC-7 | The maintainer played on each | `TASK-826`, `TASK-831`, `TASK-838` | Signed off |

A delivery whose target fails its real test or its go or no-go is recorded as such; the other deliveries still count, and M-G is reached only with all three.

## 14. Required evidence

Per target: toolchain table, smoke record, CI job, report metadata, checklist, device and driver.

## 15. Definition of done

Each delivery: its tasks done and its part of AC-1 to AC-7 passing. The epic: all three, or a recorded no-go for Android with the roadmap updated.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| A C library has no reproducible build for a target | Medium | Medium | Pinned prebuilt binary with a verified hash and licence review as the fallback |
| Phone GPU driver bugs | Medium | Medium | Software renderer as a diagnostic path; record device and driver |
| The Android life cycle exposes assumptions in the runtime | High | Medium | `TASK-833` with explicit pause, resume and surface-loss tests |
| The shared pipeline of EPIC-034 does not exist (no-go) | Medium | Medium | This epic takes over the needed pipeline tasks, re-estimated at that point |

## 17. Stop conditions

Stop and report when: a target needs root or a system-wide install; a library cannot be pinned; in-memory code generation would be required on Android; the Windows results change.

## 18. Rollback

Per target: remove its tables and capability; the engine returns to "not available on this host" or "target not served".

## 19. Parallelisation

The three deliveries touch different table entries and mostly different files and run in parallel; the shared files (the adapter's pin file, the mapping module) are sequenced by the orchestrator.

## 20. Hand-off for review

Runtime review per delivery; security review for the Android package and key handling; release review for tooling and CI. One approved commit per delivery.
