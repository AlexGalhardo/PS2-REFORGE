# EPIC-031: Console registry and engine contract version 2

## Summary

- Removes the PlayStation 2 assumptions from the console-neutral parts of the platform, as [ADR-0015](../adrs/0015-universal-platform-direction.md) decides, without changing what a PlayStation 2 user sees.
- Adds a **console registry**: one interface per console for identifying a disc, analysing an executable and describing saves and input. PlayStation 2 becomes its first implementation.
- Replaces the engine contract's fixed, PlayStation 2 shaped types with **contract version 2**: guest, host and target are separate; an engine declares its capabilities and its stages; progress is versioned JSON Lines instead of scraped text; a build can be an export.
- Stored data gains a console dimension with a tested migration. Version 1 of the contract keeps working until the PlayStation 2 engine speaks version 2.
- This epic adds no second console and no new target. It is the seam that EPIC-034 (Android) and EPIC-035 to EPIC-039 (PlayStation Portable) need.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-031` |
| Name | Console registry and engine contract version 2 |
| Phase | M-D |
| Milestone | M-D |
| Priority | P1 |
| Size | L (two deliveries) |
| Owner role | Rust systems; compiler and recompilation for the contract |
| Status | `TODO` |
| Depends on | 028, 029 (M-A reached); 026 delivery 1 for the engine-side emitter (`TASK-628`) |
| Crates touched | `reforgeon-disc`, `reforgeon-analysis`, `reforgeon-engine`, `reforgeon-core`, `reforgeon-cli`, `reforgeon-app`; `engine/` for the emitter |
| Branch | `epic/031-console-registry` (delivery 1), `epic/031-engine-contract-v2` (delivery 2) |
| Target release | after M-C |
| Wave | sequential inside the epic; see section 19 |
| Task identifier block | `TASK-610` to `TASK-639` |

## 2. Objective

The scheduler, storage, settings mechanics, events, command line and launcher contain no PlayStation 2 type; everything console-specific is reached through the registry or lives in the PlayStation 2 implementation; and an engine can be asked to build for a target other than the host.

## 3. Value

Generalising with one engine and one console costs less than with two (research note `02-tradeoffs.md`, section 3). Without it, a second console or an export target means `if` statements on the console in universal code.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0015 section 2 (layers) and section 3 (contract version 2) | All tasks | `ADR-0015` | `SDD-000`, `SDD-010`, `SDD-020`, `SDD-030`, `SDD-040` |
| ADR-0018 (target differs from host; export) | `TASK-622`, `TASK-625` | `ADR-0018` | `SDD-030` |
| Architecture rule "names are added to the shared definitions first" | `TASK-610`, `TASK-620` | none | `SDD-000` |

## 5. Scope and out of scope

### 5.1 In scope

- Delivery 1: `Console` identifier and registry; a console-qualified title identity; PlayStation 2 identity and analysis moved behind the registry; library, layout and reports carry the console; schema migrations; command line and launcher show the console.
- Delivery 2: contract version 2 types (guest, target, capabilities, declared stages, export result); the JSON Lines event protocol and its parser; a fake engine that speaks version 2; the PlayStation 2 adapter speaking version 2 with the text parser kept as version 1; the engine-side event emitter.

### 5.2 Out of scope

- Any second console, any new target, any new toolchain.
- A change to saves, patches or settings behaviour for PlayStation 2 users.
- The recompilation kit and runtimes (EPIC-036 onward).

### 5.3 File scope

Per delivery, the crates named in section 1. The shared definitions are edited only by the first task of each delivery. Root `Cargo.toml` is never edited.

## 6. Design

### 6.1 Identity

- `ConsoleId` is a closed, registered set, serialised as a short lower-case string. A new value is added to the shared definitions first.
- A title is identified by the pair (console, console-specific identifier). The current `GameId` stays the PlayStation 2 form. The storage key and every directory under the data directory use the pair. A PlayStation 2 only data directory migrates by inserting the console; the migration is reversible until the first write.
- The registry maps a disc to at most one console by content, never by file extension, and reports "not recognised" with a stable code.

### 6.2 Registry interface

One trait with the operations the core calls today on PlayStation 2 types: identify, read the boot executable, analyse, describe the save model (for example one memory card file, or a folder per save), describe the input model. Implementations are constructed in one place; the core receives them by injection, as it already receives the engine.

### 6.3 Contract version 2

- **Request:** guest console, title, target (system and CPU), options. The host is implicit.
- **Capabilities:** which guests, hosts and targets the engine serves; whether it needs a compiler on the host; execution mode (ahead-of-time with interpreter fallback, with run-time compilation, or other); whether it can run, export, or both.
- **Stages:** the engine declares its ordered stage list at the start of a job; the launcher shows whatever it declares.
- **Events:** one JSON object per line on standard output, with a `v` field, an event name and a payload defined in the shared definitions. Unknown events are ignored with a debug log; a malformed line is an error with a stable code. Free text goes to standard error and is treated as a log.
- **Result:** either a runnable artefact (when the target is the host) or an exported artefact with its kind and path. "Run" is refused for an export with a stable code.
- **Versioning:** the adapter negotiates by asking the engine for its contract version. The PlayStation 2 adapter keeps the version 1 text parser until the pinned engine emits version 2.

### 6.4 What does not change

Process supervision, cancellation, limits, the private disc copy, the layering rule, and the rule that only `reforgeon-engine` knows engine internals.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `ConsoleId`, `TitleId` (console plus identifier) | New, in the disc crate; registered in `SDD-000` |
| `ConsoleRegistry`, trait `Console` | New, in the core's dependency set; constructed by the binaries |
| `library.json`, `identity.json`, directory layout | `schema_version` bumped; console field and path component; migration |
| `Engine` trait | Version 2 methods and types; `ENGINE_CONTRACT_VERSION = 2`; version 1 adapter path kept |
| Event protocol | New section in `SDD-000` and `SDD-030` |
| Command line | `--target <system>-<cpu>` on `build`; JSON output carries `console` and `target`; existing flags unchanged |

## 8. Tasks

Commit trailer: `Refs: EPIC-031 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-610` | Shared definitions for delivery 1: console identifier, title identity, layout, error codes | `docs/sdds/000-shared-definitions.md`, `010`, `040` | markdownlint | Sections added; nothing else changed |
| `TASK-611` | `ConsoleId` and `TitleId` types with parsing and serialisation | `crates/reforgeon-disc/src/` | `cargo test -p reforgeon-disc title_id` | Round-trip and rejection tests pass |
| `TASK-612` | Make the sector source and the ISO and CHD readers a public, console-neutral container API | `crates/reforgeon-disc/src/` | `cargo test -p reforgeon-disc container` | Existing reader tests pass through the public API |
| `TASK-613` | Move PlayStation 2 identification behind a `Console` implementation | `crates/reforgeon-disc/src/ps2/` | `cargo test -p reforgeon-disc` | Same test count; identity output byte-identical on the fixtures |
| `TASK-614` | Registry trait and construction; core receives it by injection | `crates/reforgeon-core/src/console.rs`, `core.rs` | `cargo test -p reforgeon-core console_registry` | A fake console can be registered in tests |
| `TASK-615` | PlayStation 2 analysis behind the registry | `crates/reforgeon-analysis/`, core analyse job | `cargo test -p reforgeon-analysis` and `cargo test -p reforgeon-core analyze` | Same counts; `analysis.json` identical on fixtures |
| `TASK-616` | Library, layout and locks keyed by title identity; schema migration | `crates/reforgeon-core/src/library.rs`, `layout.rs`, `schema.rs` | `cargo test -p reforgeon-core migration_console` | A version-N directory opens as N+1 with every game present; interrupted migration recovers |
| `TASK-617` | Save model and input model described by the console; PlayStation 2 behaviour unchanged | `crates/reforgeon-core/src/saves/`, run job | `cargo test -p reforgeon-core saves` | Same counts |
| `TASK-618` | Reports and compatibility data carry the console; region table moves to the console | `crates/reforgeon-core/src/report/` | `cargo test -p reforgeon-core report` | Golden files updated once, by the bless variable, in this commit only |
| `TASK-619` | Command line and launcher show the console and accept console-qualified identifiers | `crates/reforgeon-cli/`, `crates/reforgeon-app/` | `cargo test -p reforgeon-cli` and `cargo test -p reforgeon-app` | JSON output has `console`; old identifiers still accepted for PlayStation 2 |
| `TASK-620` | Shared definitions for delivery 2: contract version 2, capabilities, event protocol, export | `docs/sdds/000-shared-definitions.md`, `030` | markdownlint | Sections added |
| `TASK-621` | Version 2 types: guest, target, capabilities, declared stages | `crates/reforgeon-engine/src/contract.rs`, `types.rs`, `events.rs` | `cargo test -p reforgeon-engine contract_v2` | Type and serialisation tests pass |
| `TASK-622` | Target model: system, CPU, artefact kind; host detection; "export" result | `crates/reforgeon-engine/src/target.rs` | `cargo test -p reforgeon-engine target` | Table tests for every pair in the shared definitions |
| `TASK-623` | JSON Lines event parser with limits and stable errors | `crates/reforgeon-engine/src/protocol.rs` | `cargo test -p reforgeon-engine protocol` | Property tests: never panics on arbitrary bytes; bounded memory |
| `TASK-624` | One shared fake engine crate for tests, speaking version 2 (replaces the four copies) | `crates/reforgeon-engine/tests/support/` exported under the test-support feature | `cargo test --workspace` | Same counts; one fake engine source |
| `TASK-625` | Core build job: target in the request; run refused for an export | `crates/reforgeon-core/src/build.rs`, `run.rs` | `cargo test -p reforgeon-core build_target` | Export produces a record and no run action |
| `TASK-626` | PlayStation 2 adapter implements version 2 on top of the version 1 text parser | `crates/reforgeon-engine/src/native.rs` | `cargo test -p reforgeon-engine native` | Same behaviour; capabilities report Windows host and target only |
| `TASK-627` | `--target` on the command line; target shown in the launcher's build screen | `crates/reforgeon-cli/`, `crates/reforgeon-app/` | their test suites | A target the engine does not serve is refused with its code |
| `TASK-628` | Engine-side emitter: the PlayStation 2 engine prints version 2 events | `engine/` scripts and tools | the engine's own tests plus `cargo test -p reforgeon-engine native_v2` against recorded output | The adapter parses a real build's events |
| `TASK-629` | Switch the adapter to the version 2 protocol when the pinned engine supports it; keep version 1 for older pins | `crates/reforgeon-engine/src/native.rs`, pin record | `cargo test -p reforgeon-engine` and a real `engine prepare`, `build` of the synthetic program | Both paths pass |
| `TASK-630` | Documents: architecture overview, glossary, command line reference | `docs/` | markdownlint | Clean |

`TASK-631` to `TASK-639` are reserved for review findings and the migration's follow-ups.

## 9. Test strategy

Golden comparison of every stored file on the existing fixtures before and after delivery 1; migration tests including interruption at each step; property tests for the protocol parser; a conformance suite that any engine adapter must pass, run against the fake engine and the PlayStation 2 adapter.

## 10. Security

The event stream is untrusted input: line length, nesting depth, string sizes and total events per job are capped, with tests. A console implementation receives a bounded reader, never a path. Migrations write atomically and keep the previous files until the new ones verify.

## 11. Performance

Opening a library of 1,000 titles after migration takes no longer than before, measured by the existing benchmark of the store if one exists, or a new one added in `TASK-616`.

## 12. Cross-platform

Target names are the same strings on every host. Host detection is tested on the three desktop systems in CI.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0 |
| AC-4 | No PlayStation 2 type in console-neutral modules | A test that scans the listed modules for the PlayStation 2 module path | Pass |
| AC-5 | An existing data directory migrates | `cargo test -p reforgeon-core migration_console` | Pass |
| AC-6 | A fake second console and a fake export target work end to end | `cargo test -p reforgeon-core fake_console_end_to_end` | Identify, add, build as export, run refused |
| AC-7 | The real engine still builds the synthetic program | `reforgeon engine prepare`, then `build` on Windows | Exit code 0 |

## 14. Required evidence

Test counts per crate before and after each delivery; the golden diff of `TASK-618`; the migration test list; the conformance suite result for both adapters.

## 15. Definition of done

Both deliveries integrated; AC-1 to AC-7 pass; the shared definitions and SDDs match the code; the four fake engines are one.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| A migration corrupts a library | Low | Critical | Atomic writes, kept originals, interruption tests, `doctor` check |
| The abstraction is shaped by one console and fits the second badly | Medium | Medium | AC-6 with a deliberately different fake console; EPIC-035 may request changes while the interface is young |
| Delivery 2 waits for the engine import | Medium | Medium | Tasks `620` to `627` use the fake engine; only `628` and `629` wait |
| Scope creep into new features | Medium | Medium | Out-of-scope list; golden comparison |

## 17. Stop conditions

Stop and report when: a stored format must change beyond the console field; a PlayStation 2 behaviour would change; the engine cannot emit structured events without a design change; a migration cannot be made reversible.

## 18. Rollback

Delivery 1 after release: the migration keeps the previous files for one version, and the previous version's reader refuses the new schema with a clear message. Delivery 2: the version 1 path stays, so reverting the adapter switch is one commit.

## 19. Parallelisation

Delivery 1 and delivery 2 share `reforgeon-core` and run in sequence. Inside delivery 1, `611` to `613` (disc) run in parallel with `615` (analysis). EPIC-032 and EPIC-033 touch `reforgeon-engine` preparation code: the orchestrator integrates them before delivery 2 starts.

## 20. Hand-off for review

Compiler review for the contract and protocol; security review for the parser and the migration; QA review for the conformance suite. Each delivery is reviewed and approved as one commit.
