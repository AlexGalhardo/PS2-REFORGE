# EPIC-001: Workspace foundation

## Summary

- Status: DONE. The Rust workspace skeleton exists with five crates, no third-party dependencies and 28 passing tests.
- This epic is listed for traceability: it records what exists today, so that every other epic starts from the real code and not from the design documents.
- Nothing in this epic is to be redone. Changes to these files belong to the epic that owns the crate (see the roadmap).
- Verified state at the time of writing: `cargo test --workspace` runs 28 tests, all passing (analysis 3, cli 4 unit plus 4 integration, core 6, disc 8, engine 3).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-001` |
| Name | Workspace foundation |
| Phase | 0 Foundation and Research |
| Milestone | M1a (enabler) |
| Priority | P0 |
| Size | M |
| Owner role | Senior, Rust systems |
| Status | `DONE` (scaffold complete and green; enters history with the first commit of the release branch) |
| Depends on | none |
| Crates touched | All five crates (initial scaffold) |
| Branch | Not applicable (done before the release train; the repository has no commit yet) |
| Target release | `v0.1.0` |
| Wave | Foundation (before Wave A) |
| Task identifier block | `TASK-001` to `TASK-009` |

## 2. Objective

A compiling Cargo workspace whose layering matches the architecture (`reforgeon-cli` depends on `reforgeon-core`; `reforgeon-core` depends on `reforgeon-disc`, `reforgeon-analysis`, `reforgeon-engine`), with the shared vocabulary of SDD-000 already encoded as types (game identifiers, states, compatibility levels), the first parsers (`SYSTEM.CNF`, ELF header, engine stage line, command line), and the quality gates (format, lint, test) green.

## 3. Value

Gives the five Wave A epics a stable base with the lint policy already enforced (`unsafe_code = "forbid"`, pedantic clippy, `unwrap`, `expect`, `panic` and `todo` denied outside tests), so that parallel work cannot drift in style or safety rules.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-VISION-002` | Workspace and licence fields (`MIT OR Apache-2.0`) in place; no game data in the tree | ADR-0001 | SDD-000 |
| `FR-VISION-005` | Crate boundaries match the external-process engine decision | ADR-0002 | SDD-000 |
| `FR-CLI-007` | `reforgeon-cli` depends only on `reforgeon-core` | ADR-0009 | SDD-050 |
| `NFR-SEC-001`, `NFR-SEC-004`, `NFR-SEC-007` | `unsafe_code = "forbid"` at workspace level; panicking constructs denied | ADR-0006 | SDD-010, SDD-020 |
| `NFR-DIST-001`, `FR-COMM-*` (repository hygiene part) | Licence files, contribution and security documents, CI workflow files | ADR-0001, ADR-0007 | none |

Requirements that EPIC-001 only starts (full closure in later epics) are marked in `docs/prds/traceability.md` by their other epic identifiers.

## 5. Scope and out of scope

### 5.1 In scope (all done)

- Root `Cargo.toml` with `[workspace.package]` (version `0.1.0`, edition 2024, `rust-version = "1.99.0"`), `[workspace.lints]`, resolver 3, members `crates/*`.
- Five crates and their first modules (section 7).
- Tooling files: `rustfmt.toml`, `clippy.toml`, `deny.toml`, `rust-toolchain.toml`, `Taskfile.yml`, `.editorconfig`, repository documents, `.github/` workflows and templates.

### 5.2 Out of scope

- Any dependency (none is installed; each epic adds its own, see the roadmap dependency table).
- `reforgeon-app` (created only after the GUI design gate), `reforgeon-oracle` (EPIC-014), `reforgeon-mcp` (EPIC-019).

### 5.3 File scope

Closed. From now on the crate directories belong to the epics named in the roadmap. The root `Cargo.toml` is not edited by any epic of Wave A or B.

## 6. Design

The workspace follows `docs/architecture/overview.md` section 2. `GameId` lives in `reforgeon-disc` and is re-exported by `reforgeon-core`; `reforgeon-engine` already depends on `reforgeon-disc` only to name `GameId`. This edge is an exception to rule 3 of the architecture overview ("disc, analysis and engine do not depend on each other") and is kept; see the roadmap, inconsistency I-3.

Style facts that every later epic inherits: indentation by tab (width 4), doc comments on every public item, `#[must_use]` on pure accessors, errors as plain enums with hand-written `Display` (no `thiserror` yet), tests in `#[cfg(test)] mod tests` inside each module and integration tests in `crates/reforgeon-cli/tests/`.

## 7. Public contracts (what exists today)

### 7.1 `reforgeon-disc`

- `GameId` (`new(&str)`, `from_serial(&str)`, `as_str()`, `Display`, `FromStr`) and `GameIdError` (`input()`), file `src/game_id.rs`.
- `SystemCnf { boot_file: String, game_id: GameId, version: Option<String>, video_mode: Option<String> }` with `SystemCnf::parse(text: &str) -> Result<Self, SystemCnfError>`; `SystemCnfError { MissingBoot2, UnsupportedBootDevice(String), EmptyBootPath, InvalidSerial(GameIdError) }`.

### 7.2 `reforgeon-analysis`

- `ElfHeader::parse(bytes: &[u8]) -> Result<ElfHeader, ElfError>` for ELF32 little-endian MIPS headers (52 bytes); `ElfError { Truncated { needed, got }, BadMagic, UnsupportedClass(u8), UnsupportedEndianness(u8), UnsupportedMachine(u16) }`; constant `EM_MIPS`.

### 7.3 `reforgeon-engine`

- `StageLine::parse(line: &str) -> Option<StageLine>` for `== [n/total] name` lines.
- A skeleton `Engine` trait (`kind`, `is_prepared`, `prepare`, `build`, `run`), `BuildRequest { game_id, disc_path, output_dir }`, `RunRequest { build_dir, disc_path, memory_card_path }`, `EngineError { NotPrepared, BuildFailed(String), RunFailed(String) }`. EPIC-004 replaces this skeleton; nothing else uses it yet.

### 7.4 `reforgeon-core`

- `CompatLevel` (`new(u8)`, `number()`, `MAX = 9`, `Display`, `FromStr`), `GameState` and `JobState` (generated enums with `ALL`, `as_str`, `Display`, `FromStr`), re-exports of the `reforgeon-disc` types, and `pub use reforgeon_analysis as analysis; pub use reforgeon_engine as engine;`.

### 7.5 `reforgeon-cli` (binary `reforgeon`)

- `args::parse(&[String]) -> Result<Action, UsageError>` with `Action { Version, Help, Command(Invocation) }`, `Invocation { command, args, build, flags }`, `GlobalFlags { json, data_dir, offline, verbose, quiet }`; the `--build` flag is accepted for `run` only.
- `main` prints version and help, and answers every command with `RF-CLI-001: command not implemented yet` and exit code 1. Note: `RF-CLI` is not an area of the SDD-000 error registry; EPIC-005 replaces this behaviour (see its design section).

## 8. Tasks

All tasks are done. They are recorded so that the numbering `TASK-001` to `TASK-009` is stable and traceable.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-001` | Create the workspace manifest with shared package fields and lints | `Cargo.toml` | `cargo metadata --no-deps --format-version 1` | Exit code 0, five packages |
| `TASK-002` | Add `GameId` with canonical-form validation and serial conversion | `crates/reforgeon-disc/src/game_id.rs`, `lib.rs` | `cargo test -p reforgeon-disc game_id` | Tests pass |
| `TASK-003` | Add `SYSTEM.CNF` parsing (`BOOT2`, `VER`, `VMODE`) | `crates/reforgeon-disc/src/system_cnf.rs` | `cargo test -p reforgeon-disc system_cnf` | Tests pass |
| `TASK-004` | Add ELF32 header reading with bounds checks | `crates/reforgeon-analysis/src/elf.rs` | `cargo test -p reforgeon-analysis` | 3 tests pass |
| `TASK-005` | Add the engine skeleton and stage-line parsing | `crates/reforgeon-engine/src/` | `cargo test -p reforgeon-engine` | 3 tests pass |
| `TASK-006` | Add game state, job state and compatibility level types | `crates/reforgeon-core/src/state.rs`, `compat.rs` | `cargo test -p reforgeon-core` | 6 tests pass |
| `TASK-007` | Add the command-line parser and the stub entry point | `crates/reforgeon-cli/src/` | `cargo test -p reforgeon-cli` | 8 tests pass (4 unit, 4 integration) |
| `TASK-008` | Add tooling, hooks and CI workflow files | `rustfmt.toml`, `clippy.toml`, `deny.toml`, `Taskfile.yml`, `.github/` | `cargo fmt --all --check` | Exit code 0 |
| `TASK-009` | Record the quality gate as green on the workspace | none | `cargo test --workspace` | 28 tests pass, 0 failed |

## 9. Test strategy

Unit tests next to the code and four binary-level tests in `crates/reforgeon-cli/tests/cli.rs`. All inputs are literals in the test code; no fixture files exist. The gap that later epics close: no test uses a binary container, a temporary directory or a child process yet.

## 10. Security

Workspace-level `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, `panic` and `todo` denied by lint; `clippy.toml` relaxes them for test code only. `cargo-deny` configuration exists and enforces the dependency allow-list once dependencies are added.

## 11. Performance

No budget at this stage: the crates contain parsers over small inputs only.

## 12. Cross-platform

Built and tested on Windows 11 x86-64 only. Linux and macOS are not claimed as supported; the Linux build job exists as a workflow file and its results are to be confirmed by CI.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | All tests pass | `cargo test --workspace` | 28 passed, 0 failed |
| AC-4 | CLI depends only on core | `cargo tree -p reforgeon-cli --depth 1` | Lists `reforgeon-core` as the only workspace dependency |
| AC-5 | No third-party dependency yet | `cargo tree --workspace --depth 1 --edges normal` | Only workspace crates appear |

## 14. Required evidence

The outputs of AC-1 to AC-5, rerun by the orchestrator on the first release-branch commit (they pass in the working tree today).

## 15. Definition of done

Met: workspace compiles, 28 tests pass, gates green, layering matches the overview, no dependency added.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Skeleton types diverge from the SDDs (see roadmap section 7) | High | Medium | Each Wave A epic states which source wins and replaces the skeleton in its first tasks |

## 17. Stop conditions

Not applicable (epic closed). A later epic that finds a contradiction with the facts in section 7 stops and reports.

## 18. Rollback

Not applicable.

## 19. Parallelisation

Closed. It is the precondition of Wave A; the five Wave A epics branch from the release branch that contains it.

## 20. Hand-off for review

Not applicable; reviewed with the foundation stage.
