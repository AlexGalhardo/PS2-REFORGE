# PRD 030: Runtime and compatibility

## Summary

- Covers running a built game and the compatibility levels and reports.
- Levels C0 to C9 are fixed by the project decisions; C1 to C3 are derived from stored artefacts, C4 and above need evidence.
- Every level record carries the engine reference and the fraction of code from a run-time fallback; a fallback to an emulator is not a successful static recompilation.
- Reports are local, free of game content and never uploaded.
- This PRD holds 24 requirements (`FR-RUN-001` to `010`, `NFR-RUN-001`, `FR-COMPAT-001` to `013`).

## Compatibility levels

| Level | Meaning | Evidence |
| --- | --- | --- |
| C0 | Not tested | None |
| C1 | Disc identified | `identity.json` |
| C2 | Executable analysed | `analysis.json` |
| C3 | Recompilation completed | `build-manifest.json`, build log, list of fallbacks |
| C4 | Boots: first non-black frame, no abort | Frame statistics and log |
| C5 | Menus work | Input recording or tester record to the main menu |
| C6 | Gameplay started | Input recording or tester record to player control |
| C7 | Gameplay stable: 30 minutes without a crash | Duration and frame-time summary |
| C8 | Campaign completed | Final save and tester report |
| C9 | Full compatibility by documented per-game criteria | Criteria document |

## Current evidence

From spike S1 (a local result; see `docs/research/spike-s1.md`): God of War II reached level C4 with C6 likely but not confirmed; Justice League Heroes reached C4; Guitar Hero III reached C3 and stalls at start-up. The other three titles are at C1. These are research results, not product claims.

## Requirements

Each requirement is one testable statement. Milestones M1 to M5 and phases are defined in PRD 000; priorities are must, should or could. Epic identifiers are provisional and are fixed in the roadmap stage. Traceability to decisions, design documents and verification is in `traceability.md`.

| ID | Requirement | Milestone | Priority | Epics | Acceptance criterion |
| --- | --- | --- | --- | --- | --- |
| `FR-RUN-001` | The platform shall start a built game through `reforgeon run <GameId>` with the disc path, the memory-card path and the per-game options, and shall report the exit status of the game process. | M1 | must | EPIC-004, EPIC-005 | With the stand-in executable, `reforgeon run <GameId> --json` emits `run.started` and `run.exited` and returns exit code 0 when the process exits 0 and 22 when it exits non-zero. |
| `FR-RUN-002` | The platform shall run the active build by default and the build named by `--build <BuildId>` when given. | M1 | must | EPIC-005, EPIC-007 | With two fixture builds, `run` starts the active one and `run --build <other>` starts the other, as recorded in the `run.started` event. |
| `FR-RUN-003` | The platform shall refuse to start a game whose disc image is missing or whose hash differs from the one recorded for the build, and shall offer relocation. | M2 | should | EPIC-007, EPIC-008 | Moving or altering the fixture image makes `run` fail with an `RF-LIB-NNN` code and start no process. |
| `FR-RUN-004` | The platform shall apply `run.backend`, `run.scale` and `run.fullscreen` from the settings at launch, and shall fail with an explicit error, not silently fall back, when a requested backend does not exist on the platform. | M2 | must | EPIC-009, EPIC-004 | Setting `run.backend=metal` on Windows makes `run` fail with an `RF-CFG-NNN` code; the stand-in records the other three values as passed. |
| `FR-RUN-005` | The platform shall allow only one running instance of a game per data directory and shall set the state `running` while the process lives. | M1 | must | EPIC-007 | A second `run` of the same game while the first is alive fails with an `RF-LIB-NNN` code; the state is `running` during the first run. |
| `FR-RUN-006` | The platform shall let the user stop a running game, first by asking it to close and then by terminating the process tree. | M1 | should | EPIC-005, EPIC-008 | Stopping the stand-in executable ends the process tree and returns the game to its previous state. |
| `FR-RUN-007` | The platform shall detect an abnormal exit of the game, keep its log, return the game to its previous state and offer a local diagnostic bundle, without restarting the game automatically. | M1 | should | EPIC-005, EPIC-007 | A stand-in that crashes yields exit code 22, a retained log, and no second `run.started` event. |
| `FR-RUN-008` | The platform shall run the test-set titles without requiring the user to provide a BIOS image. | M1 | must | EPIC-004 | With no BIOS file anywhere in the data directory, a God of War II run reaches the first frame at the pinned engine commit, as recorded in the report. |
| `FR-RUN-009` | The platform shall record for each run a local run record with exit status, duration, frame-time summary and the fraction of executed code that came from a run-time fallback, and shall store `unavailable` when the engine does not report a value. | M1 | should | EPIC-004, EPIC-006 | A run with the stand-in writes a run record that validates against its schema; a value the stand-in omits is stored as `unavailable`, never as zero. |
| `FR-RUN-010` | The CLI shall provide a non-interactive run mode bounded by frame count or time, so that automated tests and compatibility checks can run a game without a person. | M1 | should | EPIC-005, EPIC-014 | A bounded run of the stand-in ends by itself with `run.exited` and exit code 0 within the requested bound. |
| `NFR-RUN-001` | The platform shall, at start-up, find and end engine and game processes left behind by an earlier unclean exit of the launcher. | M2 | should | EPIC-007, EPIC-004 | A test leaves a stand-in process from a killed launcher; the next start ends it and logs the event. |
| `FR-COMPAT-001` | The platform shall write a compatibility report per game with `reforgeon report <GameId>`, as `.json` and `.md` files in `games/<GameId>/reports/`, each with a `schema_version`. | M1 | must | EPIC-006, EPIC-005 | The command creates both files; the JSON validates against its schema and the Markdown passes the documentation lint. |
| `FR-COMPAT-002` | The platform shall define compatibility levels C0 to C9 as in the shared definitions, and every level record shall carry the level, its evidence reference, the engine reference and the fallback fraction. | M1 | must | EPIC-006 | The report schema rejects a level record that lacks any of the four fields, and accepts a complete one. |
| `FR-COMPAT-003` | The platform shall derive the levels C1 to C3 from stored artefacts (`identity.json`, `analysis.json`, `build-manifest.json`) and shall accept C4 and above only with a referenced evidence record. | M1 | must | EPIC-006 | For a fixture game with the three artefacts, the report shows C1 to C3 and no level above; adding a C4 level without evidence is rejected. |
| `FR-COMPAT-004` | The platform shall state in each report the highest evidenced level and, when one exists, the first failing level with its reason. | M1 | must | EPIC-006 | A fixture whose run stalls shows highest level C3, first failing level C4 and a reason string. |
| `FR-COMPAT-005` | The platform shall accept level C4 only on the evidence of a first non-black frame, judged by frame statistics, and a log with no abort. | M1 | must | EPIC-006, EPIC-004 | Frame statistics of an all-black fixture are refused as C4 evidence; statistics with a non-zero deviation and a clean log are accepted. |
| `FR-COMPAT-006` | The platform shall accept levels C5 and C6 only on evidence from an input recording or a tester record that reaches the main menu or player control, respectively. | M1 | must | EPIC-006, EPIC-013 | A C6 claim with no recording or tester record is rejected; one with a record naming the reached point is accepted. |
| `FR-COMPAT-007` | The platform shall accept level C7 only on evidence of 30 minutes of gameplay without a crash and a recorded frame-time summary. | M3 | must | EPIC-006 | Evidence shorter than 1800 seconds or without a frame-time summary is rejected as C7 evidence. |
| `FR-COMPAT-008` | The platform shall keep compatibility reports free of game content, screenshots, disassembly, user names, machine names and absolute paths of the user's machine. | M1 | must | EPIC-006 | A scan of generated reports for the test user name, host name and data-directory path returns no match, and the schema has no field for images or code. |
| `FR-COMPAT-009` | The platform shall generate reports locally and shall never upload them; sharing a report is an action of the user. | M1 | must | EPIC-006 | A network capture during `reforgeon report` shows no outgoing connection. |
| `FR-COMPAT-010` | The GUI shall show the compatibility level and the game state of each game, with the mapping from level to the states `playable`, `experimental` and `unsupported` taken from the shared definitions. | M2 | should | EPIC-008, EPIC-006 | A table-driven GUI test checks the badge and state for one fixture per level. |
| `FR-COMPAT-011` | The project shall generate a per-title compatibility page from the stored reports, listing serial, region, revision, level, tests and next steps, with no hashes, paths or proprietary content. | Phase 3 | should | EPIC-006 | The generator produces a page for each test-set title; a lint step finds no hash-like strings or local paths. |
| `FR-COMPAT-012` | The project shall provide a differential test harness that compares recompiled-game state with a PCSX2 oracle at fixed checkpoints and reports the first divergence. | Phase 3 | should | EPIC-014 | On a synthetic homebrew fixture, the harness reports pass for an identical run and reports a divergence for a run with an injected fault. |
| `FR-COMPAT-013` | The platform shall record audio latency and drift measured against PCSX2 in the report of a rhythm title before that report may claim level C7. | Phase 3 | should | EPIC-006, EPIC-015 | The report schema requires the latency and drift fields for titles flagged as rhythm games when level C7 is claimed. |

## Open points

- Whether the engine reports the run-time fallback fraction and frame times is not known; `FR-RUN-009` stores `unavailable` rather than inventing a value.
- The flag of the bounded non-interactive run mode (`FR-RUN-010`) is not in the command table of the project decisions and must be added to the CLI design.

## References

References: `docs/research/index.md`, `docs/research/spike-s1.md`, `docs/adrs/0001-project-license.md`; shared names are defined in `docs/sdds/000-shared-definitions.md`.
