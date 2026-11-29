# EPIC-029: First playable PlayStation 2 title on Windows (milestone M-A)

## Summary

- Delivers milestone M-A of [ADR-0015](../adrs/0015-universal-platform-direction.md): one PlayStation 2 title, built by the launcher through the simple flow and played by the maintainer with a controller for 15 minutes with correct picture and sound, on Windows.
- The control title is God of War II, which reached level C4 in spike S1 with the engine run by hand. Nothing has yet been built and played through the launcher.
- The epic closes the gaps between "the engine can build it" and "a person plays it from the launcher": the engine default, the run options that are stored but not passed, a real controller, sound, a repeatable smoke run for the test set, and the evidence that turns C4 into C6.
- Defects found in the engine are fixed in the engine (the fork, or `engine/` after EPIC-026), never worked around in the launcher.
- The last task is a play session by the maintainer. Without it the milestone is not reached, whatever the automated checks say.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-029` |
| Name | First playable PlayStation 2 title on Windows |
| Phase | M-A |
| Milestone | M-A |
| Priority | P0 |
| Size | L |
| Owner role | Runtime and hardware; Rust systems for the core and CLI tasks |
| Status | `TODO` |
| Depends on | 028; 025 (simple build flow): `TASK-471` for `TASK-570`, the whole epic for `TASK-578` onward; 016 (engine pin, done); 026 deliveries 0 and 1 only if an engine fix is needed |
| Crates touched | `reforgeon-core`, `reforgeon-engine`, `reforgeon-cli`, `reforgeon-app` (narrow), the engine source for fixes |
| Branch | `epic/029-first-playable-ps2` |
| Target release | the release that follows EPIC-025 |
| Wave | after 028; parallel with 030 |
| Task identifier block | `TASK-570` to `TASK-589` |

## 2. Objective

A compatibility report for the control title whose highest evidenced level is C6, produced from a build made by the launcher's simple flow on Windows, with the maintainer's play session recorded as the evidence for C5 and C6.

## 3. Value

It is the product promise, kept once. Every later milestone (other systems, Android, a second console) assumes it.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-VISION-004` (a title at C6) | `TASK-585`, `TASK-586` | `ADR-0015` | `SDD-000` section 5 |
| `FR-VISION-009` (no terminal needed) | With EPIC-025: `TASK-585` uses the launcher only | `ADR-0015` | `SDD-040` |
| `SDD-030` open question O-10 (run options not passed) | `TASK-572` | `ADR-0002` | `SDD-030` |
| `FR-VISION-008` (performance figures with a reference measurement) | `TASK-583`, optional for the milestone | none | `docs/testing/benchmark-protocol.md` |

## 5. Scope and out of scope

### 5.1 In scope

- A default engine commit in the core so that a clean install needs no setting.
- Passing the stored run options (back-end, full screen, internal scale) to the runner.
- A scripted smoke run of the six test titles, metadata only, run on the maintainer's machine.
- Controller input in the built game with a real controller; sound output check.
- Triage and fixes of what stops the control title before or during gameplay.
- The evidence path from a play session to a C6 report, from the launcher.

### 5.2 Out of scope

- The other five test titles reaching C6 (recorded, not required). Guitar Hero III stays with the deferred EPIC-015.
- Linux and macOS (EPIC-032, EPIC-033).
- The in-game menu (EPIC-021), patches applied to the game, mods.
- Performance work beyond one measurement.
- Any per-game logic in universal code.

### 5.3 File scope

- `crates/reforgeon-core/src/` (engine service, run job, settings resolution, report), `crates/reforgeon-engine/src/` (run request, launcher command line), `crates/reforgeon-cli/` and `crates/reforgeon-app/` only where a new core accessor needs a caller.
- `tools/smoke/` (new) for the smoke script.
- The engine source, in its own repository or `engine/`, through tasks that name the commit they start from.

## 6. Design

1. **Engine default.** `PinSet::builtin()` has one pin; the core uses its commit when `engine.commit` is unset. An explicit setting still must match a pin.
2. **Run options.** The run request already carries back-end and full screen. The adapter passes them the way the engine's runner accepts them (flag or environment variable; the first task confirms which against the pinned engine source). A value the runner does not accept is refused before the process starts, with a stable error code.
3. **Smoke script.** A script outside the crates drives `reforgeon` for each title the maintainer has: identify, add, build, run for a fixed time, report. The command line has no frame limit (`--frames` is rejected), so the limit is a time limit; see `docs/testing/smoke-run.md`, section 6. It writes one metadata record per title (level reached, first failing stage, durations, exit status). It never prints paths, hashes or file names from a disc.
4. **Defects.** Each defect that blocks the control title gets a `BUG-NNN` record, a reproduction that uses synthetic data where possible, and a fix in the engine with a recorded result. A defect that needs game-specific handling is recorded as a compatibility issue, not patched around.
5. **Evidence.** The play session follows a checklist (boot, menu, start a level, control response, sound, 15 minutes without a crash). The result is attested through the existing report evidence path and names the engine reference.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `engine.commit` setting | Optional; default is the built-in pin's commit |
| Run request to the engine | Back-end and full screen are passed; contract version unchanged if the fields already exist, otherwise bumped by the task with the shared definitions updated first |
| `tools/smoke/run_test_set` | New script; output format documented in `docs/testing/` |

## 8. Tasks

Commit trailer: `Refs: EPIC-029 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-570` | **Same work as `TASK-471` of EPIC-025, done there once (in `settings.rs`).** Here: after `TASK-471` is integrated, run its test and record the result; write no code | none | `cargo test -p reforgeon-core --test engine_default` | With no setting, the engine is the built-in pin; with a wrong setting, `RF-ENGINE-008` |
| `TASK-571` | Confirm how the pinned runner accepts back-end, full screen and scale; record it | `docs/engine/runner-options.md` | markdownlint | A table of option, mechanism and source file of the pinned commit |
| `TASK-572` | Pass back-end and full screen to the runner; remove the `not_applied` flags | `crates/reforgeon-engine/src/launcher.rs`, `types.rs`, `crates/reforgeon-core/src/settings.rs` | `cargo test -p reforgeon-engine run_options` and `cargo test -p reforgeon-core settings` | The fake engine receives the options; an unsupported value is refused with its code |
| `TASK-573` | Smoke script for the test set, metadata only | `tools/smoke/`, `docs/testing/smoke-run.md` | `python -I -m unittest discover -s tools/smoke/tests` | Tests pass with the fake engine; the output contains no path or hash |
| `TASK-574` | Manual: run the smoke script on the six titles; record levels | `docs/compatibility/matrix.md` and the title pages | `reforgeon report <GameId>` per title | A row per title with level, engine reference and first failure |
| `TASK-575` | Triage the control title: list what stops gameplay through the launcher | `docs/development/bugs/` | none | One `BUG-NNN` per defect, each with a reproduction |
| `TASK-576` | Fix the blocking defects in the engine, one commit per defect | engine source | the reproduction of each bug | Each reproduction passes; the pin record is updated |
| `TASK-577` | New engine pin after the fixes, with the audit ADR-0003 requires | `crates/reforgeon-engine/src/builtin_pin.toml`, `docs/engine/pin-record.md` | `cargo test -p reforgeon-engine pin` and a real `reforgeon engine prepare` and `verify` | Both pass on Windows |
| `TASK-578` | Controller in the built game: record how the pinned runner finds standard controllers, and use its fixed button map for now (maintainer, 2026-11-29). Passing the launcher's input profile needs a change in the engine, and is later work with its own decision | `crates/reforgeon-engine/src/` run path, `docs/engine/runner-options.md` | `cargo test -p reforgeon-engine input_profile` | The document says that the runner has a fixed button map and takes no mapping from the launcher; tests show that the run command has no input option and that the user's controller variables do not reach the runner. Nothing claims that a real controller works: that is the manual check in `TASK-585` |
| `TASK-579` | Sound: the run job reports whether the runner opened an audio device, through a new engine event (maintainer, 2026-11-29). SDD-030 and SDD-000 define the event before any code sends it | `crates/reforgeon-engine/src/audio.rs`, the run path of the adapter, core run job, SDD-030, SDD-000 | `cargo test -p reforgeon-engine audio_event` | An event from a fake runner line; no event means "unknown", never "ok"; no text says that the sound works |
| `TASK-580` | Evidence from the launcher: record a play-session attestation without a terminal | `crates/reforgeon-core/src/report/`, `crates/reforgeon-app/` detail screen | `cargo test -p reforgeon-core attest` and `cargo test -p reforgeon-app attest` | The report shows C5 and C6 with the attestation and the engine reference |
| `TASK-581` | The compatibility page of the control title is generated from the stored report | `docs/compatibility/god-of-war-ii.md`, generator | the documentation check for levels without a report | Passes |
| `TASK-582` | Play-session checklist | `docs/testing/play-session-checklist.md` | markdownlint | Covers boot, menu, level start, control, sound, 15 minutes, exit |
| `TASK-583` | Optional: one frame-time measurement against the reference emulator on the same scene | `docs/testing/` benchmark record | the benchmark protocol | A record with both measurements, or "not measured" stated |
| `TASK-584` | Clean-machine check: a fresh Windows profile, the release archive, no settings | checklist in `docs/release/` | manual | Engine prepared and the title built with no terminal |
| `TASK-585` | **Manual, maintainer:** build the control title with the simple flow and play 15 minutes with a controller | none | the checklist of `TASK-582` | Every line passes |
| `TASK-586` | Record M-A: report, matrix row, roadmap status | `docs/compatibility/`, `docs/plans/00-roadmap.md` | `reforgeon report <GameId>` | Highest evidenced level C6, engine reference named, fallback share stated or "not measured" |

`TASK-587` to `TASK-589` are reserved for defects found in `TASK-585`.

## 9. Test strategy

- Unit and integration tests with the fake engine for every launcher-side change.
- Engine fixes carry their own reproduction; a synthetic program is preferred to a retail title.
- The milestone itself is a manual test with a checklist. It is not replaced by an automated run.

## 10. Security

- Run options are validated against a closed set before the process starts; nothing from a setting reaches a command line unvalidated.
- The smoke script never uploads and never prints disc content, paths or hashes.
- Engine changes follow the pin audit.

## 11. Performance

No budget for the milestone. `TASK-583` records one measurement so that later work has a baseline. Nothing is promised.

## 12. Cross-platform

Windows 11 x64 with a mid-range discrete GPU is the only target of this epic. Launcher-side tests run on Linux in CI. No statement is made about other systems.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0 |
| AC-4 | A clean install needs no engine setting | `cargo test -p reforgeon-core engine_default` | Pass |
| AC-5 | Run options reach the runner | `cargo test -p reforgeon-engine run_options` | Pass |
| AC-6 | The real engine prepares and verifies with the final pin | `reforgeon engine prepare` then `reforgeon engine verify` | Both exit 0 on Windows |
| AC-7 | The control title is at C6 with evidence | `reforgeon report <GameId>` | Level C6, attestation present, engine reference named |
| AC-8 | The maintainer played it from the launcher | `TASK-585` checklist | Signed off |

## 14. Required evidence

The report file's metadata, the checklist, the list of `BUG-NNN` records with their fix commits, the pin record, and the smoke-run table. No image, sound or disc data.

## 15. Definition of done

All tasks except the optional `TASK-583` are committed; AC-1 to AC-8 pass; the matrix and the roadmap show M-A reached with the date and the engine reference.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The control title has a defect in gameplay that the engine cannot fix cheaply | Medium | High | Triage first (`TASK-575`); if blocked, another test title that reaches gameplay may become the control title, recorded as a change |
| The engine needs fixes before EPIC-026 imports it | Medium | Medium | Fix in the fork; the import takes the fixed commit |
| Sound or control problems only a person notices | High | Medium | The checklist; reserved tasks for findings |
| The simple flow (EPIC-025) is late | Medium | High | Tasks `571` to `577` do not depend on it; `570` only needs `TASK-471`, the first core task |

## 17. Stop conditions

Stop and report when: a fix would need per-game logic in the launcher; the runner does not accept an option and adding it needs an engine design change; real game data would have to enter a test or a prompt; three reasoned attempts at a defect fail.

## 18. Rollback

Launcher-side commits revert independently. A new engine pin is rolled back by restoring the previous pin; both pins stay in the pin set until the next release.

## 19. Parallelisation

`TASK-571` to `TASK-573` run in parallel with EPIC-025 only if their files are disjoint from its core tasks; the orchestrator sequences shared files (`settings.rs`, the shared definitions). EPIC-030 runs in parallel. Engine fixes run in parallel with launcher tasks.

## 20. Hand-off for review

Runtime review for the engine fixes and the run path; QA review for the smoke script and the evidence path. The reviewer receives this epic, the diff and the final commit. The maintainer's sign-off of `TASK-585` is attached by the orchestrator.
