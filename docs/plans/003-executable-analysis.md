# EPIC-003: Executable analysis

## Summary

- Wave A, parallel with 002, 004, 005 and 007. Crate touched: `reforgeon-analysis` only.
- Delivers `analyze_boot_executable`: ELF32 MIPS headers, segments, sections, instruction-class statistics, syscall stubs, IOP module inventory and candidate vector-unit regions, as an `Analysis` value that serialises to the metadata-only `analysis.json` blocks (level C2 evidence).
- The crate reads bytes and returns counts and short names. It never returns code bytes, instruction words or disassembly, and a test enumerates the serialised keys to prove it.
- Fifteen tasks (`TASK-030` to `TASK-044`), one commit each, synthetic ELF fixtures built in test code, hostile-input matrix and property tests included.
- Divergences between SDD-020, SDD-000 and the code are resolved in section 6 (error type, entry-point name, JSON shape, error-code mapping).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-003` |
| Name | Executable analysis |
| Phase | 1 First Native Execution |
| Milestone | M1a |
| Priority | P1 (needed for `analyze`; not on the build critical path) |
| Size | L |
| Owner role | Senior, Rust systems (binary formats, hostile input) |
| Status | `TODO` |
| Depends on | `EPIC-001` (done) |
| Crates touched | `crates/reforgeon-analysis/` only |
| Branch | `epic/003-executable-analysis` |
| Target release | `v0.1.0` |
| Wave | A |
| Task identifier block | `TASK-030` to `TASK-049` (`TASK-030` to `TASK-044` used) |

## 2. Objective

After this epic, handing the bytes of a boot executable (and optional IOP module files) to `analyze_boot_executable` returns a deterministic, bounded, privacy-preserving `Analysis`: header facts, segments, sections, per-class instruction counts, call and return evidence, kernel-call stubs, an IOP module inventory with fingerprints and candidate vector-unit regions, plus the C2 evidence criteria. Hostile input never panics, never allocates beyond the limits and never executes anything.

## 3. Value

Provides the C2 evidence for `reforgeon analyze` and the facts used by the compatibility report (EPIC-006), and gives later investigations (for example the audio-streaming module issue seen on one test title, EPIC-015) a cheap first look that is safe to show to agents under the data policy.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-RECOMP-001` | Structural facts of the boot executable in a stable result (CLI wiring in Wave B) | ADR-0004 | SDD-020 |
| `FR-RECOMP-002` | ELF headers, executable ranges and entry point available to core | ADR-0002, ADR-0003, ADR-0005 | SDD-010, SDD-020 |
| `NFR-SEC-001`, `NFR-SEC-002` | Bounds-checked reader, limits, no `unsafe`, hostile-input tests | ADR-0006 | SDD-020 |
| `NFR-PRIV-003` | Output type has no field that can hold code; schema privacy test | ADR-0004 | SDD-020 |
| `FR-COMPAT-003` (C2 part) | `evidence.satisfied` with explicit criteria | ADR-0008 | SDD-020, SDD-040 |

## 5. Scope and out of scope

### 5.1 In scope

- ELF32 little-endian MIPS parsing: header, program headers, section headers, string table.
- Instruction-class classifier and linear sweep with statistics.
- Syscall stub detection, IOP module inspection and embedded scan, candidate vector-unit regions.
- The `Analysis` value, its serialisation in the shape of SDD-020 section 5.6 (without the envelope fields that core adds), limits, warnings, cancellation.
- Synthetic builders behind the Cargo feature `test-support`.

### 5.2 Out of scope

- Reading discs, writing `analysis.json` to disk, the envelope fields `game_id`, `image_sha256`, `analyzed_at`, `tool_version` (EPIC-007), the `analyze` command (Wave B).
- Function discovery, control-flow graphs, disassembly output, unpacking of packed boot programs, running any external tool, name tables for syscall numbers.
- Cross-checking `classify_word` against an independent decoder crate (the candidate crate is not on the dependency allow-list; see section 16).

### 5.3 File scope

- May edit: everything under `crates/reforgeon-analysis/`.
- Root `Cargo.toml` is never edited. `Cargo.lock` changes only through `cargo` when adding `serde`, `serde_json`, `sha2` (dependencies) and `proptest` (dev-dependency) to `crates/reforgeon-analysis/Cargo.toml`; list them in the hand-off.
- Not allowed: any other crate, adding a dependency on another workspace crate (this crate stays dependency-free of the workspace).

## 6. Design

Follow SDD-020. Where sources disagree, these decisions bind this epic.

| Id | Divergence | Decision |
| --- | --- | --- |
| D-1 | Error type: SDD-000 section 13.2 returns `ElfError`; SDD-020 introduces `AnalysisError`; the code already has `ElfError` for headers | One error type, `ElfError`, extended with new variants (malformed table, out-of-bounds segment, limit exceeded naming the limit, IOP module, cancelled) and `code() -> Option<&'static str>`; no `AnalysisError`. `Cancelled` has no code |
| D-2 | Error codes: SDD-020 section 7 defines `RF-ELF-005` (no executable segment) and `RF-ELF-006` (cancelled); SDD-000 registers `RF-ELF-001` to `-005` with other meanings and maps all of them to exit code 10 | SDD-000 wins. Mapping: not an ELF (including packed programs) `RF-ELF-001`; not 32-bit little-endian MIPS `RF-ELF-002`; truncated header or program header table, bad entry sizes `RF-ELF-003`; segment or section outside the file, illegal overlap, `filesz > memsz`, address overflow, any limit exceeded `RF-ELF-004`; unreadable IOP module list when `inspect_iop_module` is called directly `RF-ELF-005`. A missing executable segment is not an error: the analysis succeeds with `evidence.satisfied = false`. Cancellation has no code. Inside `analyze_boot_executable` a malformed IOP module becomes a warning |
| D-3 | Entry point and result names: SDD-000 `analyze_boot_executable` and `Analysis`; SDD-020 `analyze_executable` and `AnalysisReport` | SDD-000 names: `analyze_boot_executable` and `Analysis`. Input and limits follow SDD-020 (`AnalysisInput`, `ModuleFile`, `AnalysisLimits`); SDD-000's `&dyn IopModuleSource` is not used |
| D-4 | `AnalysisInput.game_id: GameId` in SDD-020 would make the crate depend on `reforgeon-disc`, contradicting the layering rule | `AnalysisInput` has `boot_name: &str`, `executable: &[u8]`, `modules: &[ModuleFile]` and no `game_id`. Core adds identity fields |
| D-5 | Shape of `analysis.json`: SDD-000 section 11.4 (`elf.program_headers`, class counters `integer`, `branch`, ..., module `source` values `disc` and `builtin`, warnings as strings) differs from SDD-020 section 5.6 | SDD-020 section 5.6 wins for every block this crate produces (`input`, `elf`, `segments`, `sections`, `instruction_stats`, `syscall_stubs`, `iop_modules`, `vu_candidates`, `warnings`, `limits_hit`, `evidence`), because it is the detailed design; core wraps them in the SDD-000 envelope fields. All serialisation lives in one module (`report.rs`) so that the orchestrator can change the shape in one place if SDD-000 is kept instead. The orchestrator reconciles SDD-000 section 11.4 after integration |
| D-6 | Warning codes `RF-ELF-W01` and following are not registry codes | Warnings keep the `RF-ELF-Wnn` form defined here (`W01` entry outside executable segments, `W02` segment outside the 32 MiB main-memory window, `W03` extended section count not followed, `W04` truncated or malformed IOP module, `W05` data mixed into code (unknown share above 0.5)); the orchestrator registers them in SDD-000 |
| D-7 | Dependency allow-list versus the independent decoder oracle of SDD-020 section 10 | Not used. `classify_word` is verified by hand-written table tests derived from public architecture documentation and by the properties of TASK-043; the oracle cross-check is a recorded blocker for a later epic |
| D-8 | Existing `ElfHeader::parse` returns the existing header-only errors | Keep `ElfHeader::parse` and its tests; `parse_elf` builds on it. Existing variants and their `Display` text stay; new variants are added |
| D-9 | Layout of the IOP module information section is open (SDD-020 O-1) | Assume the public PS2 SDK layout: ELF type `0xFF80`, a section of type `0x70000080` named `.iopmod` holding `moduleinfo u32, entry u32, gp u32, text_size u32, data_size u32, bss_size u32, version u16, name` (NUL-terminated). The builder and the reader share one documented constant block; the hand-off states the sources used. If it cannot be justified from public documentation, stop (section 17) |

Layout planned inside the crate: `error.rs`, `limits.rs`, `reader.rs`, `elf.rs` (existing, extended), `classify.rs`, `sweep.rs`, `syscall.rs`, `iop.rs`, `vu.rs`, `analysis.rs`, `report.rs`, `test_support.rs` (feature-gated). The crate attribute `#![deny(clippy::indexing_slicing)]` applies to every non-test module.

Dependencies (exact versions, recorded in `Cargo.lock`, verified as latest stable on the day of the work): `serde` (observed stable `1.0.229`, derive feature), `serde_json` (`1.0.154`), `sha2` (`0.11.2`); dev-only `proptest` (`1.12.0`). `default-features = false` where possible.

## 7. Public contracts

Wave B (EPIC-007 `Core::analyze`, EPIC-006 report, EPIC-005 `analyze`) relies on exactly these items, exported from `reforgeon_analysis`:

```rust
// planned; crate reforgeon-analysis
pub struct AnalysisLimits { /* fields of SDD-020 section 4 */ }       // Default per SDD-020
pub struct ModuleFile<'a> { pub name: &'a str, pub bytes: &'a [u8] }
pub struct AnalysisInput<'a> {
    pub boot_name: &'a str, pub executable: &'a [u8], pub modules: &'a [ModuleFile<'a>],
}
pub fn analyze_boot_executable(
    input: &AnalysisInput<'_>, limits: &AnalysisLimits, cancel: &AtomicBool,
) -> Result<Analysis, ElfError>;

pub struct Analysis {
    pub input: InputInfo, pub elf: ElfSummary, pub segments: Vec<SegmentInfo>,
    pub sections: Vec<SectionInfo>, pub instruction_stats: InstructionStats,
    pub syscall_stubs: SyscallStubs, pub iop_modules: Vec<IopModuleInfo>,
    pub vu_candidates: Vec<VuCandidate>, pub warnings: Vec<AnalysisWarning>,
    pub limits_hit: Vec<String>, pub evidence: Evidence,
}
pub struct Evidence { pub level: &'static str /* "C2" */, pub criteria: EvidenceCriteria, pub satisfied: bool }
impl Analysis {
    pub fn to_json_value(&self) -> serde_json::Value;       // blocks of SDD-020 section 5.6; stable key order
    pub fn to_json_pretty(&self) -> String;
}

pub fn parse_elf(bytes: &[u8], limits: &AnalysisLimits) -> Result<ElfInfo, ElfError>;
pub fn classify_word(word: u32) -> InstructionClass;
pub fn inspect_iop_module(bytes: &[u8], limits: &AnalysisLimits) -> Result<IopModuleInfo, ElfError>;

pub enum ElfError { /* existing variants + new ones; Display has no host path */ }
impl ElfError { pub fn code(&self) -> Option<&'static str>; }          // None only for Cancelled
// unchanged: ElfHeader, ElfHeader::parse, EM_MIPS
```

Serialisation rules that Wave B depends on: addresses and offsets as `"0x%08x"` strings, sizes as integers, arrays sorted by address or offset, `by_class` lists only non-zero classes in enum order, keys in the order of SDD-020 section 5.6, no field for bytes or free-form text beyond names capped at 64 printable ASCII characters.

Test-support (feature `test-support`): `ElfBuilder`, `IopModuleBuilder`, `HostileElf` cases; Wave B may use them as dev-dependencies.

## 8. Tasks

Every task is one commit with the trailer `Refs: EPIC-003 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-030` | Extend `ElfError` with the new variants, `code()` per D-2 and `Display`; add `AnalysisLimits` with the defaults of SDD-020; add the bounds-checked `Reader` (`u8`, `u16`, `u32`, `slice`, `cstr`, checked arithmetic) and the crate-level `indexing_slicing` deny; make existing code comply | `src/error.rs`, `src/limits.rs`, `src/reader.rs`, `src/elf.rs`, `src/lib.rs` | `cargo test -p reforgeon-analysis -- error reader` and `cargo clippy -p reforgeon-analysis --all-targets -- -D warnings` | New tests pass (every variant maps to a registered code string, `Cancelled` to `None`, reader rejects overflow and out-of-range); the 3 existing tests still pass; clippy clean |
| `TASK-031` | Add the `test-support` feature and `ElfBuilder`: a valid ELF32 LE MIPS executable with chosen executable and data segments, optional sections with names, optional entry point, deterministic instruction words | `Cargo.toml`, `src/test_support.rs` | `cargo test -p reforgeon-analysis --features test-support test_support` | Builder output parses with the existing `ElfHeader::parse` and has the requested counts |
| `TASK-032` | Implement `parse_elf`: program headers, section headers, section name table, segment rules of SDD-020 section 5.1, extended-section-count warning, limits, overflow-safe table checks, name sanitising | `src/elf.rs`, `src/limits.rs` | `cargo test -p reforgeon-analysis --features test-support parse_elf` | Tests pass for valid files and for each hostile case: table beyond the file, overflowing counts, `filesz > memsz`, zero `phentsize`, huge `shnum`, unterminated string table, `RF-ELF-003` or `RF-ELF-004` as mapped |
| `TASK-033` | Implement `InstructionClass` and `classify_word` (primary opcode plus function or format field; R5900 MMI and 128-bit load/store; COP0, COP1, COP2 groups) with table-driven tests that cover every primary opcode and every function value in the groups the classifier distinguishes, written from public architecture documentation | `src/classify.rs` | `cargo test -p reforgeon-analysis classify` | Tests pass; unrecognised words map to `Unknown`; the table in the test names the document section it came from in a comment |
| `TASK-034` | Implement `sweep_executable_ranges` and `InstructionStats` (words swept, per-class counts, unknown share, `jal` count and distinct in-range targets, return jumps, other register jumps, register-link jumps, `syscall` words); cancellation checked every 64 KiB; executable ranges aligned inward to words | `src/sweep.rs` | `cargo test -p reforgeon-analysis --features test-support sweep` | Tests pass on `ElfBuilder` programs with known counts; cancel mid-sweep returns `Cancelled`; sweeping 4 million words finishes in under 10 seconds in a debug build |
| `TASK-035` | Implement syscall stub detection (four-word window: immediate load, `syscall`, return; delay-slot variants; positive and negative numbers), the histogram and the unmatched count | `src/syscall.rs` | `cargo test -p reforgeon-analysis --features test-support syscall` | Catalogue tests pass: positive and negative stubs, intervening branch rejects, overlapping windows, unmatched `syscall` counted |
| `TASK-036` | Add `IopModuleBuilder` (test-support) and `inspect_iop_module` per D-9: type check, `.iopmod` parsing, name and version, size from the module's own tables, segment layout, caps | `src/iop.rs`, `src/test_support.rs` | `cargo test -p reforgeon-analysis --features test-support iop_module` | Tests pass for a valid module, truncated module, wrong type, missing `.iopmod`, oversize (`RF-ELF-004`) and name with control bytes (sanitised) |
| `TASK-037` | Implement the embedded module scan (bounded forward scan for the ELF magic outside the header, header validation, extent from the module's own tables, skip past accepted modules, `max_embedded_modules`), caller-supplied module files, and SHA-256 fingerprints; add `sha2` | `Cargo.toml`, `src/iop.rs` | `cargo test -p reforgeon-analysis --features test-support iop_scan` | Tests pass: modules embedded at known offsets are found with correct offset and size; nested false matches are not double counted; a truncated embedded module gives warning `RF-ELF-W04`; fingerprints equal an in-test SHA-256 of the same bytes |
| `TASK-038` | Implement candidate vector-unit regions: name signal from section names and pattern signal over 8-byte-aligned 256-byte windows in non-executable regions, merged windows, score, `max_vu_candidates`, output sorted by offset | `src/vu.rs` | `cargo test -p reforgeon-analysis --features test-support vu` | Tests pass: a section named as vector-unit data gives `confidence: name`; a constructed region of no-operation and end-bit pairs with noise gives `heuristic` with a score above the threshold; pure noise gives none |
| `TASK-039` | Assemble `analyze_boot_executable`: run parser, sweep, stubs, modules and VU; collect warnings (`W01` to `W05`) and `limits_hit`; compute `Evidence` with the four criteria; deterministic ordering; cancellation | `src/analysis.rs`, `src/lib.rs` | `cargo test -p reforgeon-analysis --features test-support analysis` | Tests pass: rich builder executable gives `satisfied = true`; no executable segment gives `false` without error; entry outside executable segments gives `W01` and `false`; two runs on the same input are equal |
| `TASK-040` | Implement serialisation in `report.rs` (`to_json_value`, `to_json_pretty`) in the shape of SDD-020 section 5.6 without envelope fields, with the formatting rules of section 7; add `serde` and `serde_json`; add the golden test with a checked-in synthetic golden file | `Cargo.toml`, `src/report.rs`, `tests/golden/rich.json`, `tests/golden.rs` | `cargo test -p reforgeon-analysis --features test-support --test golden` | Golden test passes; key order and hex formatting asserted; the golden file contains no instruction words or byte excerpts |
| `TASK-041` | Add the schema privacy test: enumerate every key of the serialised output for the rich fixture and fail on any key outside the approved list, any array of numbers longer than the documented bounds, and any string value outside printable ASCII within the name caps | `tests/privacy.rs` | `cargo test -p reforgeon-analysis --features test-support --test privacy` | Passes; adding an unapproved field makes it fail (demonstrate once in the commit message, then revert the experiment) |
| `TASK-042` | Add the hostile-input matrix and limit boundaries: each `AnalysisLimits` field at the limit (passes) and above (fails with `RF-ELF-004` and `limits_hit` named), the 64 MiB cap boundary using a sparse in-memory vector budget, zero-length inputs and one-byte inputs | `tests/hostile.rs` | `cargo test -p reforgeon-analysis --features test-support --test hostile` | One passing pair per limit; no test allocates more than 80 MiB |
| `TASK-043` | Add property tests: `parse_elf`, `inspect_iop_module` and `analyze_boot_executable` never panic on random bytes and on randomly mutated builder output; counts never exceed words swept; sweeping a concatenation equals the sum of the parts; add `proptest` | `Cargo.toml`, `tests/properties.rs` | `cargo test -p reforgeon-analysis --features test-support --test properties` | Passes with at least 256 cases per property |
| `TASK-044` | Freeze the contract: document every public item, add `tests/contract.rs` using only the items of section 7 on a builder executable, run the documentation build | `src/lib.rs`, `tests/contract.rs` | `cargo doc -p reforgeon-analysis --no-deps` and `cargo test -p reforgeon-analysis --features test-support --test contract` | Docs build without warnings; contract test passes |

## 9. Test strategy

- Unit tests per module; integration tests in `tests/` through the public API only.
- Fixtures: `ElfBuilder` (minimal and rich executables, hostile variants), `IopModuleBuilder` (valid, truncated, nested, embedded), pattern generators for vector-unit regions. Nothing is extracted from a retail disc; no fixture file except the synthetic golden JSON.
- Golden file: synthetic only, compared byte for byte.
- Properties: totality, additivity, count bounds.
- Not covered: coverage-guided fuzzing, an independent decoder cross-check, calibration of the vector-unit heuristic against retail executables (a local-only task for the maintainers that records aggregates), measurement on large real executables.

## 10. Security

- The executable is hostile. Every offset, size and count is validated before use; allocations are bounded by `AnalysisLimits` or by the input length; no recursion on input structure; no indexing of untrusted offsets (crate-level lint).
- The sweep classifies words and never decodes semantics beyond classes, so hostile input cannot steer the analyser.
- Output privacy: closed typed structs, no free-form map, names length-capped and printable ASCII; the privacy test (TASK-041) enforces it.
- Module fingerprints are hashes of module files, never of the disc image.
- No timestamps, host paths or environment data in the output (determinism).

## 11. Performance

- Budget: classification of 4 million words in under 10 seconds in a debug build (TASK-034 test); the expectation on release builds is hundreds of milliseconds, to be measured by a later task, not promised here.
- Memory: the input plus small tables; the distinct-call-target set is bounded by the number of words in range.

## 12. Cross-platform

- Pure byte processing; no platform dependency. Acceptance evidence comes from Windows 11 x86-64; Linux and macOS results come from CI once the workflow runs. Endianness is explicit (`from_le_bytes`).

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Workspace passes | `cargo test --workspace` | Exit code 0; the 3 foundation tests of this crate still pass; no ignored test |
| AC-4 | Crate tests with fixtures pass | `cargo test -p reforgeon-analysis --features test-support` | Exit code 0 |
| AC-5 | Privacy test | `cargo test -p reforgeon-analysis --features test-support --test privacy` | Passes |
| AC-6 | Golden test | `cargo test -p reforgeon-analysis --features test-support --test golden` | Passes |
| AC-7 | Hostile matrix and properties | `cargo test -p reforgeon-analysis --features test-support --test hostile --test properties` | Pass |
| AC-8 | Only allowed dependencies, no workspace edge | `cargo tree -p reforgeon-analysis --depth 1` | Normal: `serde`, `serde_json`, `sha2`; dev: `proptest`; no `reforgeon-*` crate; exact pinned versions in `Cargo.toml` |
| AC-9 | Only this crate changed | `git diff --stat <branch point>..HEAD` | Paths limited to `crates/reforgeon-analysis/` and `Cargo.lock` |
| AC-10 | Contract present and docs build | `cargo test -p reforgeon-analysis --features test-support --test contract` and `cargo doc -p reforgeon-analysis --no-deps` | Pass; no warnings |
| AC-11 | No `unsafe`, no indexing lint override | search for `unsafe` and `allow(clippy::indexing_slicing` in non-test code | No match |

## 14. Required evidence

Outputs of AC-1 to AC-11 (summarised), test counts before (3) and after, the dependency list with exact versions and the `Cargo.lock` note, the documented sources used for the opcode tables and for the IOP module layout (D-9), the list of warning codes `W01` to `W05`, and the limits with their tested boundaries. Metadata only.

## 15. Definition of done

- All fifteen tasks committed, one commit each, each green on its own.
- All acceptance criteria pass on the final commit.
- No file outside `crates/reforgeon-analysis/` and `Cargo.lock` changed.
- Section 7 contract exists with exactly those names.
- Hand-off written; no process left running.
- The hand-off proposes the SDD-020 and SDD-000 reconciliation (D-2, D-5, D-6) and a CHANGELOG entry.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Opcode table errors that no independent oracle catches | Medium | Medium (statistics only, not translation input) | Table tests per opcode and function; the properties; record the oracle cross-check as a blocker for a later epic (dependency review) |
| IOP module layout (D-9) differs from real modules | Medium | Medium | Isolated in `iop.rs`; the maintainers calibrate locally and record aggregates; warning `W04` instead of failure |
| VU heuristic produces misleading candidates | High | Low (informational, `confidence` field) | Output labelled `heuristic`; threshold constants documented; no decision depends on it |
| Serialisation shape disputed (D-5) | Medium | Low | Single module `report.rs`; one task |

## 17. Stop conditions

Stop and report (reason, attempts, options, recommendation) when:

- The IOP module layout cannot be justified from public documentation.
- A required behaviour needs a dependency outside the allow-list (for example a decoder crate).
- A change outside `crates/reforgeon-analysis/` would be needed, or the crate would have to depend on another workspace crate.
- Real executable bytes would be needed for a test.
- A test would have to be disabled or weakened.

## 18. Rollback

Discard the branch before integration. After integration, the orchestrator reverts the task commits in reverse order. No other crate consumes the contract until Wave B, so a revert before Wave B is safe; afterwards revert Wave B first. No stored file has been written yet by any released code.

## 19. Parallelisation

Runs with EPIC-002, 004, 005 and 007. The file scope is disjoint. This crate has no workspace dependency, so it cannot conflict at the manifest level; `Cargo.lock` is the only shared file and is regenerated by the orchestrator at integration. `reforgeon-core` re-exports `reforgeon_analysis as analysis` already and EPIC-007 must not depend on any new name from this epic before Wave B. Wave B waits for this epic: `Core::analyze` and `reforgeon analyze`.

## 20. Hand-off for review

The reviewer receives this epic, the acceptance criteria, section 7 and the diff of `epic/003-executable-analysis` against its branch point. The hand-off lists: commits and verification results per task, AC-1 to AC-11 outcomes, dependency changes with exact versions and the `Cargo.lock` note, deviations (D-1 to D-9 as implemented), open questions, and what was not verified (retail executables, independent decoder cross-check, release-build performance, other operating systems).
