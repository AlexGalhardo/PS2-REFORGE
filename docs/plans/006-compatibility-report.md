# EPIC-006: Compatibility report

## Summary

- Wave B2, after `reforgeon-core` delivery 2 (EPIC-007) is integrated. Crate touched: `reforgeon-core`, confined to a new `report` module and one new file that adds methods to `Core`.
- Delivers compatibility levels C1 to C9 as evidence-backed records, `Core::report` (job kind `report`) and `Core::attest`, the `compat-report.json` of SDD-000 section 11.6 and its deterministic Markdown rendering, and the game-state transitions that a report causes.
- A level is claimed only with its evidence; unmeasured values are shown as "not measured"; a fallback to an emulator is never a successful static recompilation; reports contain metadata only and no host paths.
- Ten tasks (`TASK-090` to `TASK-099`), one commit each, all data synthetic.
- Divergences between SDD-040, SDD-000 and the PRD are resolved in section 6 (file names, report shape, how levels above C3 are recorded).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-006` |
| Name | Compatibility report |
| Phase | 1 First Native Execution |
| Milestone | M1a |
| Priority | P1 |
| Size | M |
| Owner role | Senior, Rust systems (data modelling, privacy) |
| Status | `TODO` (blocked until `EPIC-007` delivery 2 is integrated) |
| Depends on | `EPIC-007` delivery 2 (library, jobs, records, build manifest, `Core`), `EPIC-003` and `EPIC-004` through it |
| Crates touched | `crates/reforgeon-core/src/report/`, `crates/reforgeon-core/src/core_report.rs`, `crates/reforgeon-core/tests/report_*.rs`, and the two lines of `src/lib.rs` that declare and re-export the module |
| Branch | `epic/006-compatibility-report` |
| Target release | `v0.1.0` |
| Wave | B2 |
| Task identifier block | `TASK-090` to `TASK-099` |

## 2. Objective

After this epic, `Core::report(&GameId)` reads the stored identity, analysis, build manifest and recorded evidence of a game, computes the highest evidenced level with its engine reference and fallback information, writes `games/<GameId>/reports/<BuildId>.md` and then `.json` atomically, updates the game state through the core state machine, and returns the paths; `Core::attest` records a human-observed or scripted level (C4 to C9) with its evidence; and no report ever contains a host path, an image hash (unless asked), game content or a name derived from game data.

## 3. Value

Turns M1a results into shareable, honest records: the maintainers can publish what a test title reached and with which engine, and every claim is traceable to a stored artifact. It is the evidence format for the phase-1 exit criterion.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-COMPAT-001` | `.json` and `.md` per report with `schema_version` (command wiring in EPIC-005) | ADR-0008 | SDD-040, SDD-050 |
| `FR-COMPAT-002` | Levels C0 to C9, each record with level, evidence reference, engine reference, fallback fraction | ADR-0008 | SDD-000, SDD-040 |
| `FR-COMPAT-003` | C1 to C3 derived from stored artifacts; C4 and above only with a referenced evidence record | ADR-0008 | SDD-040 |
| `FR-COMPAT-004` | Highest evidenced level and the first failing level with its reason | ADR-0008 | SDD-040 |
| `FR-COMPAT-005` | C4 only on first-non-black-frame statistics and a log with no abort | ADR-0004 | SDD-040 |
| `FR-COMPAT-006` | C5 and C6 only on an input recording or tester record (the harness that produces recordings is EPIC-013 and EPIC-014; this epic validates the record) | ADR-0008 | SDD-040 |
| `FR-COMPAT-008`, `FR-COMPAT-009` | No game content, host path, user or machine name; local generation, never uploaded | ADR-0004, ADR-0008 | SDD-040 |
| `FR-VISION-006`, `FR-VISION-007` | Honest levels with engine reference; fallback is not success | ADR-0008 | SDD-040, SDD-000 |
| `FR-RUN-009` | Run summaries in the report | ADR-0008 | SDD-030, SDD-040 |
| `NFR-PRIV-002` | Allow-listed fields only | ADR-0004 | SDD-050, SDD-040 |

Left to other epics: `FR-COMPAT-007` C7 acceptance is implemented as a validator here but needs real 30-minute evidence (M3); `FR-COMPAT-013` (audio drift for rhythm titles) belongs to EPIC-015; `FR-COMPAT-010` (GUI display) to EPIC-008; `FR-COMPAT-011` and `-012` to Phase 3.

## 5. Scope and out of scope

### 5.1 In scope

- Report and level types, evidence types and validators for C1 to C9 (C8 and C9 as attested records with their documented rules).
- The evidence store, the level evaluator, state mapping, JSON and Markdown writers, `Core::report`, `Core::attest`, privacy tests, goldens.

### 5.2 Out of scope

- Producing evidence: frame capture and statistics, input recording, tester forms (EPIC-013, EPIC-014 and later). This epic stores and validates records someone else produces.
- The CLI flags that would expose attestation (`--attest`, `--note`, `--include-image-hash` are Proposed in SDD-050 and not registered; roadmap blocker B-8). `Core::attest` exists and is tested; the CLI does not expose it in v0.1.0 unless the flags are registered.
- Per-title public compatibility pages, uploading or sharing, the compatibility database.

### 5.3 File scope

- May edit: `crates/reforgeon-core/src/report/` (new), `crates/reforgeon-core/src/core_report.rs` (new), `crates/reforgeon-core/tests/report_*.rs` (new), and in `src/lib.rs` only the lines that declare `mod report;`, `mod core_report;` and re-export the report public items.
- Root `Cargo.toml` is never edited and no dependency is added (`serde`, `serde_json` already present from EPIC-007). `Cargo.lock` must not change; if it does, stop.
- Not allowed: any other file of `reforgeon-core`, any other crate. If a change to EPIC-007 code is needed (for example a missing `GameEvent` variant), stop and report.

## 6. Design

Follow SDD-040 section 5.5 and 10 for behaviour and SDD-000 sections 5 and 11.6 for names and shapes. Where sources disagree, these decisions bind this epic.

| Id | Divergence | Decision |
| --- | --- | --- |
| D-1 | File names: SDD-000 section 11.6 and section 4 use `reports/<BuildId>.json` and `.md`; SDD-040 section 10 uses `report-<UTC>.json` | SDD-000 wins: `games/<GameId>/reports/<BuildId>.json` and `<BuildId>.md`, one pair per build; a second report for the same build replaces the pair atomically (the previous JSON is kept as `.bak` by the atomic writer). A game without any build cannot be reported (`RF-LIB-004`) |
| D-2 | Report shape: SDD-000 section 11.6 (`disc`, `engine`, `level`, `levels[{level, confirmed_at, method, evidence, notes}]`, `fallback_kind`, `environment`, `frame_time`, `known_issues`, `next_steps`) versus SDD-040 section 10 (`identity`, `levels[{mode, engine_ref, recorded_at}]`, `current_level`, `analysis`, `build`, `runs`, `notes`) | SDD-000 wins for every field it defines. `mode` `measured` and `attested` map to `method` `automated` and `manual`. The SDD-040 aggregate blocks (`analysis` counts, `build` summary, `runs` summaries) are added as optional keys `analysis_summary`, `build_summary`, `run_summaries`, which readers ignore if unknown |
| D-3 | How levels above C3 are recorded: SDD-040 says through `report --attest ...`; the flags are not registered | Evidence records are appended by `Core::attest` to `games/<GameId>/reports/evidence.jsonl` (one JSON object per line, whole line in one write under the game lock, truncated last line tolerated on read). The report generator reads the file; it never invents a level above C3 |
| D-4 | Library field `compat_level` (SDD-000 section 11.7) | Updated by `Core::report` through the library store of EPIC-007 to the highest evidenced level for the latest build |
| D-5 | Image hash in the report: SDD-000 omits it ("keep reports shareable"); SDD-040 allows an explicit option | Omitted always in this epic; no option exists |
| D-6 | State transitions by report | Use only the transitions of SDD-000 section 3.2 through `LibraryStore::set_state`; `unsupported` is recorded only through an explicit evidence record of kind `unsupported` (never inferred from a failed build, SDD-000 rule 4) |
| D-7 | Fallback fraction | Taken from the build manifest's `fallback_kind`; `fallback_fraction` is `null` ("not measured") because no counter exists (SDD-030 O-9); never a made-up number. `fallback_kind: emulator` caps the recompilation levels: C3 and above are not granted |

Level rules implemented (levels are cumulative per `EngineRef`; results with different `EngineRef` values are never merged):

| Level | Source | Rule |
| --- | --- | --- |
| C1 | `identity.json` | Valid serial, region, boot executable name, image hash present |
| C2 | `analysis.json` | `image_sha256` equals the identity's hash and `evidence.satisfied` is true; a stale or unsatisfied file does not count |
| C3 | `build-manifest.json` | `outcome: succeeded`, all six stages `ok`, an executable recorded, `fallback_kind` not `emulator` |
| C4 | evidence record | First non-black frame by frame statistics (non-black frame count above zero out of sampled frames) and exit status without abort, for the same build |
| C5 | evidence record | Input recording or tester record of menu navigation with changing frames and no abort |
| C6 | evidence record | Input recording or tester record of interactive gameplay |
| C7 | evidence record | Duration of at least 1,800 seconds without a crash and `frame_time` with mean, 95th and 99th percentile and sample count |
| C8 | evidence record | Main storyline completed on the same engine reference, with notes |
| C9 | evidence record | Documented per-game criteria reference, all met |

Dependencies: none added.

## 7. Public contracts

Wave B3 (EPIC-005 `report` wiring) and the GUI rely on exactly these items, exported from `reforgeon_core`:

```rust
// planned; crate reforgeon-core, module report
pub struct CompatReport { /* SDD-000 section 11.6 fields plus optional analysis_summary, build_summary, run_summaries */ }
pub struct LevelRecord { pub level: CompatLevel, pub confirmed_at: String, pub method: Method, pub evidence: serde_json::Value, pub notes: Option<String> }
pub enum Method { Automated, Manual }                          // as_str(): "automated", "manual"
pub enum EvidenceKind { FirstFrame, MenuNavigation, Gameplay, StableGameplay, CampaignComplete, FullCompatibility, Unsupported }
pub struct EvidenceRecord { /* game_id, build_id, engine_ref, level, kind, method, recorded_at, evidence, notes */ }
pub struct ReportPaths { pub json: String, pub markdown: String }   // paths relative to the data directory, with '/'
pub struct ReportSummary { pub level: CompatLevel, pub first_failing: Option<(CompatLevel, String)>, pub paths: ReportPaths }

impl Core {
    pub fn report(&self, id: &GameId) -> Result<JobHandle, CoreError>;       // result value: ReportSummary as JSON (the compat-report object is in the file)
    pub fn attest(&self, id: &GameId, record: NewEvidence) -> Result<(), CoreError>;   // appends to evidence.jsonl after validation; RF-LIB-006 on conflict
}
pub fn evaluate_levels(input: &ReportInput) -> LevelEvaluation;               // pure; used by tests and by Core::report
```

Serialised shapes: the report is `compat-report.json` of SDD-000 section 11.6 with `schema_version` 1; keys `snake_case`; paths relative; timestamps RFC 3339 UTC; no field for an image hash, host path, user name, machine name, log text, module names or file names from the disc.

## 8. Tasks

Every task is one commit with the trailer `Refs: EPIC-006 TASK-NNN`. Commands run from the repository root.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-090` | Add the report types (`CompatReport`, `LevelRecord`, `Method`, environment, frame time, known issues) with serde and a test that the serialised keys equal the field list of SDD-000 section 11.6 | `src/report/mod.rs`, `src/report/types.rs`, `src/lib.rs` | `cargo test -p reforgeon-core report::types` | Tests pass: exact key set, `schema_version` 1, `method` strings, optional keys absent when empty |
| `TASK-091` | Add the evidence store: `EvidenceRecord`, append to `reports/evidence.jsonl` under the game lock in one write per line, validation on append (level C4 to C9 or `unsupported`, known kind for the level), tolerant read of a truncated last line | `src/report/evidence.rs`, `tests/report_evidence.rs` | `cargo test -p reforgeon-core --test report_evidence` | Tests pass: append then read; a truncated last line is skipped with a warning; an invalid level or kind is rejected; concurrent appends from two threads keep every line intact |
| `TASK-092` | Add the measured evaluator for C1 to C3 as a pure function over typed inputs (identity record, analysis summary with hash and `satisfied`, build manifest view), including staleness and the emulator-fallback rule | `src/report/levels.rs` | `cargo test -p reforgeon-core report::levels` | Tests pass: C1 only with identity; C2 granted only when the hashes match and `satisfied` is true; C3 requires `succeeded`, six `ok` stages, an executable and `fallback_kind` other than `emulator`; an emulator fallback grants no C3 |
| `TASK-093` | Add the validators for attested levels C4 to C9 (D-3 and the table of section 6): C4 frame statistics and no abort, C5 and C6 recording or tester record, C7 duration at least 1,800 seconds with frame-time summary, C8 and C9 documented fields | `src/report/attest.rs` | `cargo test -p reforgeon-core report::attest` | Tests pass: an all-black statistic fixture is rejected for C4; a C6 claim without a recording or tester reference is rejected; 1,799 seconds is rejected for C7 and 1,800 accepted; frame time missing is rejected for C7 |
| `TASK-094` | Add the cumulative logic: highest evidenced level, first failing level with its reason, separation by `EngineRef` and `BuildId` (evidence for another engine or build never counts), and the rule that C6 implies C1 to C5 evidence exists for that engine reference | `src/report/levels.rs` | `cargo test -p reforgeon-core report::cumulative` | Tests pass: a stalled run fixture reports highest C3 and first failing C4 with a reason; evidence for engine A ignored when the build used engine B; a C6 record without C4 and C5 evidence yields highest C3 with the gap named |
| `TASK-095` | Add the state mapping and transitions: level to `built`, `experimental` or `playable` per SDD-000 sections 3.2 and 5, applied through `LibraryStore::set_state`, with `unsupported` only from an explicit `unsupported` evidence record, and the update of `compat_level` in the library entry | `src/report/state_map.rs` | `cargo test -p reforgeon-core report::state_map` | Tests pass: C3 maps to `built`, C4 and C5 to `experimental`, C6 and above to `playable`; a drop below C6 gives `experimental`; a failed build alone never gives `unsupported`; invalid transitions are rejected with `RF-LIB-006` |
| `TASK-096` | Add the deterministic Markdown renderer from the report value with a fixed template (summary table, one section per level with method and evidence summary, build and run summaries, the statement that a fallback to an emulator is not a successful static recompilation, "not measured" for null values), without a template engine | `src/report/markdown.rs` | `cargo test -p reforgeon-core report::markdown` | Tests pass: golden strings for a C3 report and a C4 attested report; two renderings are byte-identical; null `fallback_fraction` renders "not measured"; attested levels say "recorded by a person, not measured" |
| `TASK-097` | Add the privacy allow-list and tests: a builder that copies only allow-listed fields, a scan of the JSON and Markdown outputs for host paths of the test machine, the temporary directory, image hashes, module names, disc file names, user and machine names; checked-in synthetic golden files for C1, C2, C3 and attested C4 | `src/report/privacy.rs`, `tests/report_privacy.rs`, `tests/golden/report_c1.json`, `report_c2.json`, `report_c3.json`, `report_c4.json` | `cargo test -p reforgeon-core --test report_privacy` | Tests pass; goldens compare byte for byte (volatile fields normalised); injecting a path string into a note field is rejected or redacted by the builder (test shows which) |
| `TASK-098` | Implement `Core::report` and `Core::attest`: job kind `report` through the scheduler, input gathering (identity, analysis, latest build manifest, `runs.jsonl` summaries, evidence file), write the `.md` file then the `.json` file atomically under the game lock, events (`job.started`, `job.finished` with `ReportSummary`), `RF-LIB-001` and `RF-LIB-004` errors, state and index update | `src/core_report.rs`, `tests/report_job.rs` | `cargo test -p reforgeon-core --test report_job` | Tests pass with the fake engine from EPIC-007 delivery 2: a built game reports C3 and state `built`; after an attested C4 record the report says C4 and state `experimental`; the JSON appears only after the Markdown; no build gives `RF-LIB-004`; job events end with exactly one terminal event |
| `TASK-099` | Freeze the contract: document every public item, add `tests/report_contract.rs` using only the items of section 7, re-run the privacy scan on the end-to-end output, run the documentation build | `src/report/mod.rs`, `tests/report_contract.rs` | `cargo doc -p reforgeon-core --no-deps` and `cargo test -p reforgeon-core --test report_contract` | Documentation builds without warnings; contract test passes |

## 9. Test strategy

- Pure-function tests for the evaluator and validators (tables over every level and every rejection reason), golden files for the writers, a privacy scan over every output, an end-to-end job test with the fake engine and synthetic images.
- Fixtures: identity and analysis records built by the EPIC-007 test helpers, manifests produced by the fake engine, evidence records built in the tests. No retail data.
- Not covered: real evidence (frame statistics from a real run, 30-minute sessions), GUI display, platform differences beyond line endings (reports are written with `\n`).

## 10. Security

- Reports and bundles are built from an allow-list of fields; there is no "include" feature. Free-text notes are length-capped (1,024 bytes), single-line, printable text only, and scanned for path-like strings (rejected or redacted, TASK-097).
- No network access; reports are generated locally and never uploaded.
- Evidence file parsing is bounded (line length cap, record count cap of 10,000) and tolerant of a truncated tail; nothing from it is executed or used as a path.
- The report file name comes from a validated `BuildId`; all writes go through the atomic writer and confinement checks of EPIC-007.

## 11. Performance

- No budget at this stage: a report reads a handful of small files. The evidence read cap keeps the worst case bounded (TASK-091 test with 10,000 lines under 1 second in a debug build).

## 12. Cross-platform

- Output uses `\n` only and `/` in relative paths on every platform. Acceptance evidence from Windows 11 x86-64; other platforms from CI once the workflow runs; nothing is claimed as supported.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Workspace passes | `cargo test --workspace` | Exit code 0; every test that passed before still passes; no ignored test |
| AC-4 | Level rules | `cargo test -p reforgeon-core report::levels` and `cargo test -p reforgeon-core report::attest` | Pass; each rejection reason of section 6 has a test |
| AC-5 | Privacy | `cargo test -p reforgeon-core --test report_privacy` | Passes |
| AC-6 | End-to-end report job | `cargo test -p reforgeon-core --test report_job` | Passes |
| AC-7 | Contract and docs | `cargo test -p reforgeon-core --test report_contract` and `cargo doc -p reforgeon-core --no-deps` | Pass; no warnings |
| AC-8 | No dependency added | `git diff <branch point>..HEAD -- Cargo.lock crates/reforgeon-core/Cargo.toml` | Empty |
| AC-9 | File scope respected | `git diff --stat <branch point>..HEAD` | Paths limited to the list of section 5.3 |
| AC-10 | No `unsafe` | search for `unsafe` in the new files | No match |

## 14. Required evidence

Outputs of AC-1 to AC-10 (summarised), test counts for `reforgeon-core` before and after, the golden file list, the privacy scan patterns used, the table of rejection reasons covered, and deviations of section 6 as implemented. Metadata only.

## 15. Definition of done

- All ten tasks committed one by one, each green on its own; all acceptance criteria pass on the final commit.
- Only the files of section 5.3 changed; no dependency added.
- Section 7 contract exists with exactly those names.
- No process left running.
- The hand-off proposes: SDD-040 section 10 reconciliation (D-1 to D-3), registration of `--attest` and `--note` if the maintainers want CLI exposure (blocker B-8), a CHANGELOG entry.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| EPIC-007 delivery 2 types differ from what this epic assumes | Medium | Medium | Stop condition; the orchestrator refreshes this epic before dispatch |
| No tool yet produces C4 to C6 evidence, so the validators have no real input | High | Low | Validators are tested with synthetic records; evidence producers are EPIC-013 and EPIC-014 |
| Free-text notes leak a host path | Medium | High | Allow-list, caps, path-pattern rejection, scan test |

## 17. Stop conditions

Stop and report (reason, attempts, options, recommendation) when:

- The EPIC-007 delivery 2 contract is missing or different from section 7 of that epic.
- A dependency, a change to another file of `reforgeon-core` or to another crate would be needed.
- A report would have to include a host path, a disc hash or game content to pass a test.
- A test would have to be disabled or weakened.

## 18. Rollback

Discard the branch before integration. After integration, revert the task commits in reverse order. Reverting removes only the `report` module and `Core::report`; stored `evidence.jsonl` files from test runs are temporary. If the CLI `report` command (EPIC-005 `TASK-082`) is already integrated, revert it first.

## 19. Parallelisation

Runs alongside EPIC-005 delivery 2 (B2) because the file scopes are disjoint (`reforgeon-core` report files versus `reforgeon-cli`); the CLI `report` wiring (`TASK-082`) waits for this epic. It must not run at the same time as another epic that edits `reforgeon-core` (EPIC-007 delivery 2 must be integrated first).

## 20. Hand-off for review

The reviewer receives this epic, the acceptance criteria, section 7 and the diff of `epic/006-compatibility-report` against its branch point. The hand-off lists: commits and verification results per task, AC-1 to AC-10 outcomes, deviations (D-1 to D-7 as implemented), open questions, and what was not verified (real evidence, GUI display, other operating systems).
