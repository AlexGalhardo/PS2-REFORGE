# EPIC-032: PlayStation 2 engine on Linux

## Summary

- Makes the PlayStation 2 engine prepare, build and run games on Linux x86-64 through the launcher and the command line, and proves it with a real test on the maintainer's Linux machine. First half of milestone M-C of [ADR-0015](../adrs/0015-universal-platform-direction.md).
- Today the launcher and the command line build and pass their tests on Linux, but the engine cannot be used there: the built-in pin has toolchain entries for Windows only, and the preparation step runs Windows scripts (`docs/research/00-estado-atual.md`, section 6).
- The engine's upstream states that it runs on Linux and its CI builds there. That is the author's claim; this epic reproduces it through the project's own contract.
- The work is in the launcher's engine adapter and pin, not in the engine's translation or runtime code. A defect found in the engine on Linux is fixed in the engine with its own reproduction.
- "Supported" is written only after the real test of `TASK-655`.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-032` |
| Name | PlayStation 2 engine on Linux |
| Phase | M-C |
| Milestone | M-C |
| Priority | P1 |
| Size | M |
| Owner role | Platform and infrastructure; runtime for engine defects |
| Status | `TODO` |
| Depends on | 029 (M-A); 028; 024 delivery 1 (Linux launcher packages, done) |
| Crates touched | `reforgeon-engine` (pin, preparation, launcher paths), `reforgeon-core` (platform checks), `tools/release/`, `.github/workflows/` |
| Branch | `epic/032-ps2-engine-linux` |
| Target release | after M-B |
| Wave | parallel with 021 and 023; before 033 in `reforgeon-engine` |
| Task identifier block | `TASK-640` to `TASK-659` |

## 2. Objective

On a Linux x86-64 machine with a Vulkan driver, `reforgeon engine prepare`, `build` and `run` work for the control title with no manual step other than the system packages the documentation lists, and a report at level C6 exists with the Linux engine reference.

## 3. Value

Linux is the cheapest second system and includes handheld PCs. It also forces the preparation step to stop assuming Windows, which macOS needs next.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0015 milestone M-C (Linux part) | `TASK-655`, `TASK-656` | `ADR-0015` | none |
| ADR-0005 (pinned toolchain, SHA-256, offline after first use) on Linux | `TASK-641` to `TASK-645` | `ADR-0005` | `SDD-030` |
| `docs/release/platforms.md`: engine refuses cleanly where it is not available | `TASK-640` | `ADR-0011` | `SDD-030` |

## 5. Scope and out of scope

### 5.1 In scope

- Toolchain pin entries for Linux x86-64: compiler, build tools and the graphics and windowing libraries the engine links, each with URL, size and SHA-256.
- A preparation path that does not use PowerShell or a Windows shell, with the same verification and the same events.
- Probes, executable names, `PATH` construction and process supervision for Linux.
- The decision between pinned archives and system packages for each component, recorded with reasons.
- CI: prepare the engine from a cache and build the synthetic program on a Linux runner.
- The real test on the maintainer's machine, and the documentation.

### 5.2 Out of scope

- Linux ARM64 for the engine (the launcher already builds there).
- Packaging formats beyond the existing portable archive.
- Sandboxing of the built game.
- macOS (EPIC-033).

### 5.3 File scope

`crates/reforgeon-engine/src/` (`builtin_pin.toml`, `pin.rs`, `prepare*.rs`, `launcher.rs`, `native.rs`, `process.rs`) and its tests; `crates/reforgeon-core/src/` platform and doctor checks; `tools/release/`; `.github/workflows/ci.yml`; `docs/engine/`, `docs/release/`.

## 6. Design

1. **Refuse first.** Before any pin exists for a system, `engine prepare` there ends with a stable error code and a plain message, not with a half-prepared tree. This closes `TASK-466` of EPIC-024.
2. **Pin per host.** The pin format already keys toolchain tables by system. Add the Linux table. Each entry names its origin, version, size and hash; the manifest hash that identifies the toolchain includes the host.
3. **Pinned versus system.** Default proposal, to be confirmed by `TASK-641` with measurements: pin the compiler, CMake and Ninja as archives (predictable, no root); require the graphics driver and the development files of the windowing library from the system, checked by `doctor` with a clear message, unless a relocatable prebuilt archive exists upstream.
4. **Preparation in Rust.** The steps that Windows delegates to a script (unpack, seed archives, configure and build the engine's tools) are driven by the adapter directly on Linux, or by the engine's own POSIX setup script if it needs no change. `TASK-642` decides after reading the pinned engine's scripts.
5. **Supervision.** Process groups and termination already exist for Unix. Orphan recovery already works on Linux only.
6. **Events and manifests** are identical to Windows, so the launcher needs no Linux-specific screen.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `builtin_pin.toml` | New `[[pins.toolchain.linux]]` entries |
| `EngineRef.toolchain_manifest_sha256` | Differs per host, as designed |
| Error code for "engine not available on this host" | Registered in `SDD-000` by `TASK-640` |
| `doctor` | New checks: Vulkan loader present, required system libraries present |

## 8. Tasks

Commit trailer: `Refs: EPIC-032 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-640` | Clean refusal of `engine prepare` on a host without a toolchain table | `crates/reforgeon-engine/src/prepare_engine.rs`, `SDD-000` | `cargo test -p reforgeon-engine prepare_unsupported_host` | Stable code, no file written under the engine root |
| `TASK-641` | Decide each component's source (pinned archive or system package) with sizes and licences | `docs/engine/toolchain-linux.md` | markdownlint | A table: component, version, origin, licence, size, hash, decision, reason |
| `TASK-642` | Read the pinned engine's Linux setup path; record what it needs and whether it runs unchanged | `docs/engine/toolchain-linux.md` | markdownlint | Step list with the engine files that implement each step |
| `TASK-643` | Linux toolchain entries in the pin, with a pin test | `crates/reforgeon-engine/src/builtin_pin.toml`, `tests/pin*.rs` | `cargo test -p reforgeon-engine pin` | Entries parse; hashes have the right form; manifest hash differs from Windows |
| `TASK-644` | Preparation path for Linux without Windows scripts | `crates/reforgeon-engine/src/prepare_engine.rs`, `launcher.rs` | `cargo test -p reforgeon-engine prepare_linux` | With a fake archive source, the tree, the prepared record and the events match the specification |
| `TASK-645` | Probes, executable names and `PATH` for Linux | `crates/reforgeon-engine/src/prepare_engine.rs`, `native.rs` | `cargo test -p reforgeon-engine probes` | No `.exe` assumption remains on the Unix path |
| `TASK-646` | Archive extraction: formats and permission bits used by the Linux archives | `crates/reforgeon-engine/src/prepare.rs` | `cargo test -p reforgeon-engine extract` | Executable bits kept; links and traversal still refused |
| `TASK-647` | `doctor` checks for the system parts | `crates/reforgeon-core/src/doctor*` | `cargo test -p reforgeon-core doctor_linux` | Missing loader or library reported with its code and a plain hint |
| `TASK-648` | Run path on Linux: runner name, back-end option, controller and audio events | `crates/reforgeon-engine/src/launcher.rs`, `output.rs` | `cargo test -p reforgeon-engine run_linux` | The fake runner receives the Linux command line |
| `TASK-649` | Local smoke: real `prepare`, `verify`, and build and run of the synthetic program on Linux | none (recorded in `docs/engine/smoke-without-disc.md`) | `reforgeon engine prepare && reforgeon engine verify` then the synthetic build | All exit 0; durations recorded |
| `TASK-650` | CI job: cached toolchain, build the synthetic program on a Linux runner | `.github/workflows/ci.yml` | the job on the branch | Green; no disc, no game data |
| `TASK-651` | Engine defects found on Linux: one `BUG-NNN` and one fix commit each | engine source, `docs/development/bugs/` | each reproduction | Passes |
| `TASK-652` | Pin update after fixes, with audit | pin files, `docs/engine/pin-record.md` | `cargo test -p reforgeon-engine pin` | Pass |
| `TASK-653` | Documentation: install requirements, data directory, known limits | `docs/release/platforms.md`, site install page source | markdownlint | Linux x64 row says "engine: experimental" until `TASK-656` |
| `TASK-654` | Release check for the Linux archive includes the engine pin for Linux | `tools/release/` | `python -I -m unittest discover -s tools/release/tests` | Pass |
| `TASK-655` | **Manual, maintainer:** on the Linux machine, build the control title with the simple flow and play 15 minutes with a controller | none | `docs/testing/play-session-checklist.md` | Every line passes |
| `TASK-656` | Record the result: report, matrix row for Linux, platforms page, roadmap | `docs/compatibility/`, `docs/release/platforms.md`, `docs/plans/00-roadmap.md` | `reforgeon report <GameId>` | C6 with the Linux engine reference; the platforms page says "supported" only now |

`TASK-657` to `TASK-659` are spare.

## 9. Test strategy

Adapter tests with fake archive sources and the fake engine run on Linux in CI. The real preparation is a local smoke and a cached CI job. The milestone is the manual play session.

## 10. Security

Same rules as Windows: archives verified by SHA-256 before use, extraction validated against traversal and links, system tools called by trusted absolute paths, child environment cleared to an allow-list, no root and nothing installed system-wide.

## 11. Performance

Record preparation time, build time of the control title and one frame-time measurement. No budget; the numbers go next to the Windows ones.

## 12. Cross-platform

Linux x86-64 with glibc 2.35 or newer, the launcher's existing base. The epic must not change Windows behaviour: the Windows preparation tests keep their counts.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes on Linux and Windows | `cargo test --workspace` | Exit code 0 on both runners |
| AC-4 | Real preparation on Linux | `reforgeon engine prepare && reforgeon engine verify` | Exit code 0; second run offline also 0 |
| AC-5 | Synthetic program builds and runs on Linux in CI | the job of `TASK-650` | Green |
| AC-6 | The control title is at C6 on Linux | `reforgeon report <GameId>` | C6 with the Linux engine reference |
| AC-7 | The maintainer played it | `TASK-655` | Signed off |

## 14. Required evidence

The toolchain table, the pin record, smoke durations, the CI job link, the report metadata and the checklist.

## 15. Definition of done

Tasks `640` to `656` done; AC-1 to AC-7 pass; documents say exactly what was tested (distribution, GPU, driver).

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| A needed library has no relocatable prebuilt archive | Medium | Medium | System package with a `doctor` check; documented per distribution family |
| Driver differences change rendering | Medium | Medium | Record GPU and driver in every report; no general claim |
| The engine's setup needs changes on Linux | Medium | Medium | `TASK-642` before `TASK-644`; changes land in the engine |
| Toolchain download size | Low | Low | Recorded and shown in the consent dialog |

## 17. Stop conditions

Stop and report when: preparation needs root or a system-wide install; a component cannot be pinned by hash and no system fallback is acceptable; the Windows path would have to change behaviour.

## 18. Rollback

Remove the Linux toolchain table from the pin: `engine prepare` on Linux returns to the clean refusal of `TASK-640`.

## 19. Parallelisation

Runs beside 021 (runtime half) and 023 if their files are disjoint: 023 touches the engine crate's fetch helper, so the orchestrator sequences those two commits. EPIC-033 starts in `reforgeon-engine` after this epic's `TASK-646`.

## 20. Hand-off for review

Runtime review for the adapter; security review for the download and extraction changes; release review for tooling and CI. One approved commit.
