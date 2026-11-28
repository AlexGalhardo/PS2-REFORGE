# EPIC-034: Android export for PlayStation 2

## Summary

- Lets the desktop launcher build a PlayStation 2 title for Android and export a signed package for the user's own phone, as [ADR-0018](../adrs/0018-android-is-a-build-target.md) decides. Milestone M-E of ADR-0015.
- **Delivery 0 is a measured go or no-go**, done by hand before any pipeline code: cross-build the engine runtime and the control title's generated code for ARM64 Android, run it on the maintainer's phone, and measure speed and the share of interpreted code. The research rates this console and target pair as the hardest in the matrix.
- A no-go is a valid result. It is recorded, the pipeline deliveries stop, and Android starts with PlayStation Portable instead (EPIC-039), reusing the packaging parts.
- On Android nothing is compiled or generated on the device: the runtime is a library inside the package, and code the analysis did not find runs in the interpreter.
- The project never distributes a built package.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-034` |
| Name | Android export for PlayStation 2 |
| Phase | M-E |
| Milestone | M-E |
| Priority | P1 |
| Size | L, uncertain |
| Owner role | Platform and infrastructure (pipeline); runtime (engine on ARM64 Android) |
| Status | `TODO` |
| Depends on | M-C (EPIC-032, EPIC-033); EPIC-031 delivery 2 (target and export); EPIC-026 delivery 1 (engine in the repository) |
| Crates touched | `reforgeon-engine`, `reforgeon-core`, `reforgeon-cli`, `reforgeon-app` (narrow), `engine/`, a new `platforms/android/` directory |
| Branch | `spike/034-android-go-no-go` (delivery 0), `epic/034-android-export` (deliveries 1 and 2) |
| Target release | not assigned |
| Wave | after M-D |
| Task identifier block | `TASK-680` to `TASK-709` |

## 2. Objective

Delivery 0: a written go or no-go with measurements. Deliveries 1 and 2, only after a go: from the launcher on a desktop host, the user picks the Android target, gets a signed package, installs it on a phone, copies the disc image, and plays the control title; a report at level C6 exists for that guest and target pair.

## 3. Value

Android is the target that most distinguishes the product. It is also where a wrong bet costs most, which is why measurement comes first.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0018 decisions 1 to 9 | Deliveries 0 to 2 | `ADR-0018` | `SDD-030` (export) |
| ADR-0015 section 4 ("supported") | `TASK-704`, `TASK-705` | `ADR-0015` | none |
| ADR-0005 (pinned toolchain) for the NDK and packaging tools | `TASK-690`, `TASK-691` | `ADR-0005` | `SDD-030` |

## 5. Scope and out of scope

### 5.1 In scope

- Delivery 0: a manual cross-build and the measurement record.
- Delivery 1: the engine runtime on ARM64 Android (window, input, audio, graphics back-end, file access, no run-time compilation), as a shared library with an activity entry point.
- Delivery 2: the export pipeline in the launcher: pinned NDK and packaging tools, cross-compilation of generated code, package assembly, 16 KB alignment, local signing key, install through the debug bridge, disc placement instructions, the export target in the command line and the launcher.

### 5.2 Out of scope

- Any ABI other than `arm64-v8a`.
- Touch controls beyond a minimal overlay that makes the game startable without a controller.
- Store distribution; a launcher for Android.
- In-memory code generation on the device.
- Other consoles (EPIC-039).

### 5.3 File scope

`engine/` (platform layer and build files), `platforms/android/` (activity shell, manifest template, packaging recipe), `crates/reforgeon-engine/src/` (target, toolchain tables, export step), `crates/reforgeon-core/src/` (export job), narrow callers in the command line and the launcher, `docs/`.

## 6. Design

### 6.1 Delivery 0: go or no-go

1. On a desktop host, build the control title with the existing engine, with exploration runs enabled, so that the translated code set is as complete as the desktop path can make it.
2. Cross-compile the runtime and that generated code with the NDK by hand, with run-time compilation disabled. Use the shortest path to a running program: the windowing library's own Android project template is acceptable for the spike.
3. On the maintainer's phone, run a fixed scene of the control title for 60 seconds: the first controllable gameplay section.
4. Measure: average and 1 percent low frame rate as a share of full speed; the share of executed main-CPU instructions that ran in the interpreter; peak memory; whether the picture is correct by eye; the device, system version, GPU and driver.

Proposed criterion (the maintainer confirms it before the spike starts):

| Result | Condition | Consequence |
| --- | --- | --- |
| Go | 90 percent of full speed or more on average, picture correct | Deliveries 1 and 2 start |
| Conditional | Between 50 and 90 percent | One optimisation round of at most five working days on the measured bottleneck, then measure again; the second result is final |
| No-go | Below 50 percent, or the picture is wrong for a reason in the renderer design | Record it; stop; Android starts with EPIC-039; a renderer ADR may be proposed |

The spike has a time limit of ten working days including the optional optimisation round.

### 6.2 Deliveries 1 and 2

- **Package layout** as ADR-0018 decision 3: activity shell, runtime and game code as libraries, no disc inside.
- **Disc location:** app-specific external storage; the first screen of the installed game says where to put the file and checks that it is the right disc by its identity, not by its name.
- **Toolchain:** NDK and packaging tools are tables in the pin under a target key, downloaded on the first Android build with their own consent, verified by SHA-256.
- **Signing:** a key generated on the host on first export, stored in the data directory with restrictive permissions, never exported by the launcher.
- **Export job:** a job like a build, ending with an artefact record (path, size, hash, target, engine reference). `run` is refused for it; `install` is a separate, optional action that needs a connected device.
- **Capabilities:** the PlayStation 2 engine declares Android as a target with "no run-time compilation".

## 7. Public contracts

| Contract | Change |
| --- | --- |
| Target `android-arm64` | Registered in `SDD-000`; served by the PlayStation 2 engine after delivery 1 |
| Pin | Toolchain tables keyed by target for the NDK and packaging tools |
| Export artefact record | New stored file with `schema_version` |
| Command line | `build --target android-arm64`; `export install <artefact>` |
| Signing key location | A path under the data directory, documented; excluded from diagnostic bundles |

## 8. Tasks

Commit trailer: `Refs: EPIC-034 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-680` | Spike plan: scene, measurements, tools, criterion; maintainer confirms the criterion | `docs/research/spike-android-ps2.md` | markdownlint | Approved plan with the criterion table |
| `TASK-681` | Read the engine for what blocks Android: run-time compilation call sites, file access, windowing, audio, the graphics library's Android build | `docs/research/spike-android-ps2.md` | markdownlint | A list with engine files; no code change |
| `TASK-682` | Hand cross-build of the runtime for `arm64-v8a` with run-time compilation disabled | spike branch only | the NDK build command recorded in the spike document | A shared library is produced |
| `TASK-683` | Hand cross-build of the control title's generated code and a minimal activity; install on the phone | spike branch only; nothing from a game is committed | the install command recorded | The program starts on the device |
| `TASK-684` | Add counters: executed instructions translated versus interpreted, behind a build flag | `engine/` runtime | the engine's unit test for the counter | Counts add up on a synthetic program |
| `TASK-685` | **Manual, maintainer with the orchestrator:** run the scene and measure | none | the plan's checklist | Numbers recorded, metadata only |
| `TASK-686` | Optional optimisation round on the measured bottleneck (at most five working days) | spike branch | re-measure | Second set of numbers |
| `TASK-687` | Go or no-go record and roadmap update | `docs/research/spike-android-ps2.md`, `docs/plans/00-roadmap.md`, ADR-0018 conditions | markdownlint | A decision with the evidence; on no-go the epic ends here as DONE (no-go) |
| `TASK-688` | Delivery 1: platform layer of the runtime for Android (activity entry, life cycle, storage access, input, audio) | `engine/` | the engine's Android build in CI | Builds for `arm64-v8a` |
| `TASK-689` | Delivery 1: run-time compilation removed from this target at build time; interpreter fallback verified | `engine/` | the engine's test on the synthetic program with unknown code | The program completes through the interpreter |
| `TASK-690` | Delivery 2: toolchain tables for the Android target (NDK, packaging, signing tools) with hashes | `crates/reforgeon-engine/src/builtin_pin.toml`, `pin.rs` | `cargo test -p reforgeon-engine pin_android` | Entries parse; separate consent text has sizes |
| `TASK-691` | Delivery 2: download and verify the target toolchain on first use | `crates/reforgeon-engine/src/prepare_engine.rs` | `cargo test -p reforgeon-engine prepare_target_toolchain` | Fake source; verified, cached, offline second run |
| `TASK-692` | Delivery 2: cross-compile step in the engine adapter | `crates/reforgeon-engine/src/` | `cargo test -p reforgeon-engine cross_build` | Fake compiler receives the target flags |
| `TASK-693` | Delivery 2: activity shell and manifest template | `platforms/android/` | the packaging recipe on a synthetic library | A package is produced |
| `TASK-694` | Delivery 2: package assembly and alignment check | `crates/reforgeon-engine/src/package_android.rs` | `cargo test -p reforgeon-engine package_android` | The check fails on a library not aligned for 16 KB pages |
| `TASK-695` | Delivery 2: local signing key creation and package signing | `crates/reforgeon-core/src/signing.rs` | `cargo test -p reforgeon-core signing_key` | Key created once, permissions restricted, never in a bundle or log |
| `TASK-696` | Delivery 2: export job and artefact record | `crates/reforgeon-core/src/export.rs` | `cargo test -p reforgeon-core export_job` | Record written; `run` refused with its code |
| `TASK-697` | Delivery 2: `build --target android-arm64` and `export install` | `crates/reforgeon-cli/` | `cargo test -p reforgeon-cli export` | JSON output carries the artefact record |
| `TASK-698` | Delivery 2: launcher target picker enabled for Android; export result screen with the own-use notice and the disc instructions | `crates/reforgeon-app/` | `cargo test -p reforgeon-app export` | Screens match the EPIC-030 specification |
| `TASK-699` | Delivery 2: first screen of the installed game: where to put the disc; identity check | `platforms/android/`, `engine/` | the engine's Android test with a synthetic disc | Wrong or missing disc gives a plain message |
| `TASK-700` | Delivery 2: minimal touch overlay; controller is the supported input | `engine/` | manual check listed in `TASK-704` | A game can be started without a controller |
| `TASK-701` | CI: build the synthetic program's package on a Linux runner and run the package checks | `.github/workflows/ci.yml` | the job | Green; no game data |
| `TASK-702` | Release-content rule: no package, key or generated code in any artefact | `tools/release/` | `python -I -m unittest discover -s tools/release/tests` | Pass |
| `TASK-703` | Documentation: requirements, steps, limits, own-use rule | `docs/release/android.md`, site page source | markdownlint | No claim of support before `TASK-705` |
| `TASK-704` | **Manual, maintainer:** export the control title from the launcher, install, copy the disc, play 15 minutes | none | `docs/testing/play-session-checklist.md` with the Android additions | Every line passes |
| `TASK-705` | Record M-E: report for the guest and target pair, matrix, roadmap | documents | `reforgeon report <GameId>` | C6 with target `android-arm64`, device and driver named |

`TASK-706` to `TASK-709` are spare.

## 9. Test strategy

Delivery 0 is a measurement, not a test suite. Deliveries 1 and 2 use fake compilers, fake packagers and the synthetic program in CI; the package checks (alignment, contents, signature) run on real output of the synthetic program. The milestone is a manual session on a real device.

## 10. Security

- The package contains no code that is not built from the pinned engine and the user's generated code, and it requests only the permissions the runtime needs; the manifest is checked by a test.
- The signing key is local data: restrictive permissions, never logged, never in a diagnostic bundle, never uploaded.
- The debug bridge is called by an absolute path inside the pinned tools, with a validated artefact path.
- The export screen states the own-use rule; no sharing action exists.

## 11. Performance

Delivery 0 defines the bar. After a go, every report for this target states frame rate, fallback share, device and driver. No promise beyond the measured device.

## 12. Cross-platform

Export works from Windows, Linux and macOS hosts; the toolchain tables carry a host dimension. CI proves Linux as a host; the maintainer proves Windows in `TASK-704`.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-0 | Delivery 0 ends with a recorded decision | `TASK-687` | Go or no-go with numbers |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0 |
| AC-4 | A package of the synthetic program is built and passes the checks in CI | the job of `TASK-701` | Green |
| AC-5 | The control title is at C6 for `android-arm64` | `reforgeon report <GameId>` | C6, device and driver named |
| AC-6 | The maintainer played it on the phone | `TASK-704` | Signed off |

After a no-go, only AC-0 applies and the epic is done.

## 14. Required evidence

The spike record (device, scene, numbers, decision), the package check output, the toolchain table with sizes, the report metadata and the checklist. No package, image or game data.

## 15. Definition of done

Either: no-go recorded and the roadmap updated. Or: all deliveries integrated and AC-1 to AC-6 pass.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The renderer is too slow on the phone | High | Critical for this epic | Delivery 0; no-go path |
| The interpreter share is high | Medium | High | Exploration runs on the desktop before export; the counter of `TASK-684` |
| The graphics library has no usable Android build | Medium | High | `TASK-681` checks before `TASK-682`; building it from source is part of the spike if needed |
| Packaging tools are large or awkward to pin | Medium | Medium | Measure sizes in `TASK-690`; a minimal packager without a full build system is preferred |
| A user shares a package | Medium | High | Notice at export; no sharing feature; documents |

## 17. Stop conditions

Stop and report when: the spike exceeds its time limit; the device needs root; in-memory code generation would be required; a component cannot be pinned by hash; game data would have to be committed or uploaded for a test.

## 18. Rollback

Delivery 0 lives on a spike branch that is not integrated. Deliveries 1 and 2 add a target: removing its toolchain tables and the capability returns every host to "target not served" with its code.

## 19. Parallelisation

Delivery 0 needs one runtime engineer and the maintainer, and can overlap the end of M-D. Delivery 1 (engine source) and delivery 2 (crates) run in parallel after a go. EPIC-035 and EPIC-036 (new crates) may run beside this epic.

## 20. Hand-off for review

Performance review for delivery 0's method and numbers; runtime review for delivery 1; security and release review for delivery 2. The go or no-go decision is the maintainer's.
