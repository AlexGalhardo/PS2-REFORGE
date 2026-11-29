# EPIC-015: Guitar Hero III runtime investigation

## Summary

- Detailed plan, written on 2026-11-28 against `release/v0.4.0`, with EPIC-004, EPIC-006 and EPIC-014 integrated and EPIC-016 detailed and finalized on 2026-11-28 but not implemented (roadmap blocker B-1). Nothing in this file is implemented. Not scheduled for a release train; the plan exists so the repository-side tools can be built with synthetic data while the real investigation waits for the owner.
- Goal: find and document why Guitar Hero III (`SLUS-21672`) builds but stalls during start-up after its audio-streaming IOP module loads (spike S1, level C3 on the compatibility page), as a written, time-boxed, logged investigation under the narrow exception of ADR-0004, and hand a behaviour description to the engine fork for the fix. The finding is either a root cause or the statement that the time box ended without one (`FR-GH-004`).
- The rule that shapes the whole plan: agents never run the engine on a game or a BIOS, and never read a disc. Everything that needs the real disc, the real engine or the real reference emulator running a real game is a manual step for the owner with an exact checklist (section 8.2), never an agent task. What agents build is the tooling that makes the manual session short, bounded, enforced and metadata-only: an investigation record and an excerpt ledger that refuse what ADR-0004 forbids, a bounded run, a metadata-only trace summary and its classifier, two small oracle tools, the audio latency and drift measurement for rhythm titles (`FR-COMPAT-013`), and the report fields that carry the result.
- Twenty tasks in the block `TASK-270` to `TASK-289`, all used. Fourteen are startable now against synthetic data and the fake engine (`TASK-270` to `TASK-283`); six are manual sessions for the owner (`TASK-284` to `TASK-289`) and are `BLOCKED` until the pinned engine exists (B-1, EPIC-016) and the owner has run the v0.1.0 disc smoke check on this title. The plan does not claim the stall is understood: the four hypotheses of section 6.2 are untested and stay labelled as hypotheses.
- Two things this epic does not do: it does not fix the fork (a fix is an EPIC-016 change, requested by the finding and by the fork request of `TASK-278`), and it does not claim playability (the audio drift tools are delivered and tested on synthetic data; a real measurement needs a title that reaches C6, which is not this epic's outcome).
- Open owner questions: Q-1 to Q-6 in section 20, each with a recommendation. None adds a dependency or `unsafe`.
- Note of 2026-11-28: EPIC-026 may later move the engine into this repository's `engine/` directory. This plan keeps working against the current fork. After Delivery 1 of EPIC-026, a future fix can be a separate `engine/` task. No SPU2 fix is assumed, and this epic's scope does not change.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-015` |
| Name | Guitar Hero III runtime investigation |
| Phase | 3 Compatibility Expansion |
| Milestone | none (phase 3) |
| Priority | P2 |
| Size | L |
| Owner role | Senior, runtime and hardware (repository tools); the owner for every manual task |
| Status | `TODO` (not scheduled). Repository tasks `TASK-270` to `TASK-283` are startable; `TASK-284` to `TASK-289` are manual and `BLOCKED` on B-1 and the owner's disc smoke check |
| Depends on | `EPIC-004` (run supervision, fake engine), `EPIC-006` (report and evidence validator), `EPIC-014` (PINE client, snapshots, harness): all integrated. `EPIC-016` (the pinned fork, trace and snapshot changes): detailed plan (finalized 2026-11-28), not implemented; only the manual tasks and the real use of `TASK-281` wait for it |
| Crates touched | `crates/reforgeon-core/` (new `investigation` module, report additions), `crates/reforgeon-engine/` (run limits, trace summary collection), `crates/reforgeon-oracle/` (trace summary, audio measurement, two examples), `crates/reforgeon-cli/` (one command group, one flag); `docs/compatibility/` and `docs/research/` for the record and the fork request. The fork repository is outside this workspace and untouched |
| Branch | `epic/015-gh3-runtime-investigation` from the active release branch |
| Target release | Not assigned (phase 3) |
| Wave | To be set by the orchestrator |
| Task identifier block | `TASK-270` to `TASK-289` (all twenty used) |

## 2. Objective

After this epic, and once the owner has run the manual tasks, the repository holds: an investigation record for `SLUS-21672` with a written question and a time box set before any analysis, an excerpt ledger with one line per use of an IOP middleware excerpt (date, module name, purpose, line count, minutes, result) that the tooling refuses to extend after the time box, past the line cap, or for a module that is not middleware; a bounded and idle-limited run that turns a stall into a recorded outcome instead of a one-hour wait; a metadata-only trace summary of the stalled run, classified by what operation never completed; a differential comparison of memory ranges between the reference emulator and the recompiled run at named checkpoints; and a result recorded in the compatibility report (`investigation` key) and on `docs/compatibility/guitar-hero-iii.md`, with either the root cause written as a behaviour description or the statement that the time box ended. Separately, the report accepts and validates audio latency and drift for rhythm titles, so that no rhythm title can claim C7 without them.

## 3. Value

Guitar Hero III is the strategic title and the highest technical risk of the test set; the Guitar Hero extension (`EPIC-020`) stays blocked until the stall is resolved (`FR-GH-003`). A bounded, enforced, metadata-only method turns an open-ended reverse-engineering task into one the owner can run in an afternoon, keeps game code out of every agent context (ADR-0004), and leaves a record the next contributor can audit. The same tools serve any later title that stalls the same way.

## 4. Requirements covered

### 4.1 Closed or partly closed by this epic

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-GH-004` | The record and ledger types and their rules (`TASK-270`, `TASK-271`), the commands (`TASK-272`), the report key and page (`TASK-273`), the manual investigation and its closure (`TASK-284` to `TASK-289`). Closed only when the manual tasks have produced a record with a root cause or the time-box statement, plus the ledger. Until then: partly open, by tooling only | ADR-0004 | none |
| `FR-COMPAT-013` | The optional `audio_sync` object, the rhythm-title rule at C7 and its validation (`TASK-274`), the latency and drift computation (`TASK-275`), the local onset extractor (`TASK-276`). Closed for the schema and the validator; the measured value for Guitar Hero III cannot exist before the title reaches C6, so no value is claimed | ADR-0008 | SDD-040 |
| `FR-GH-003` (stall half) | The report carries the investigation result; the extension gate itself (level C6 offered, C3 blocked) is `EPIC-020` | none | SDD-040 |
| `FR-COMPAT-004`, `FR-COMPAT-005` (use only) | A new known issue and next step in the title's report use the existing fields | none | SDD-040 |

### 4.2 Left to other epics or blocked

| Item | Owner or reason |
| --- | --- |
| The fix of the stall in the fork | `EPIC-016` (fork changes), requested by the finding |
| Trace points, headless bounded run and snapshot producer inside the engine | `EPIC-016`; this plan writes the request (`TASK-278`) and the consumers; the producers are `BLOCKED` on B-1 |
| Real audio latency and drift of Guitar Hero III | After C6; manual measurement session in a later plan, with the tools of this epic |
| Reading the reference emulator's savestates | Roadmap B-4 (a decompression dependency outside the allow-list); this epic uses the live PINE protocol only |
| The Guitar Hero extension, song packs | `EPIC-020` |
| The other five test titles | Not in scope |
| A conformance or "playable" claim | Never made here; the result is a level with evidence and the fallback fraction, "not measured" until a counter exists |

## 5. Scope and out of scope

### 5.1 In scope

- Investigation record, excerpt ledger and their enforcement (`TASK-270` to `TASK-273`).
- Audio synchronisation measurement and the report rule for rhythm titles (`TASK-274` to `TASK-276`).
- The metadata-only trace summary, its classifier, the fork request (`TASK-277`, `TASK-278`), its collection by the adapter against the fake engine (`TASK-281`).
- Bounded and idle-limited runs (`TASK-279`, `TASK-280`).
- Two oracle examples: a read-only PINE range snapshot and an offline snapshot comparison (`TASK-282`, `TASK-283`).
- The manual investigation sessions (`TASK-284` to `TASK-289`), as checklists.

### 5.2 Out of scope

- Running the engine, a disc, a BIOS or the reference emulator by an agent, ever. Fixtures are synthetic and built in test code.
- Any disassembly, decompiler output or listing of game code in an agent context, in a test, in a fixture or in a document. Excerpts of IOP middleware are the one exception, under section 6.3, only in a manual session, never in a committed file.
- Any use of the public decompilation of this title or of another emulator's source (ADR-0001): behaviour is described from observation and public hardware documentation only. The AGPL decompilation listed in the research is not consulted.
- Engine behaviour changes, the fork itself, distribution, the extension.
- A new dependency: none is needed.

### 5.3 File scope

- `crates/reforgeon-core/src/investigation/` (new), `src/layout.rs` (one accessor), `src/report/types.rs`, `src/report/attest.rs`, `src/report/evidence.rs`, `src/report/markdown.rs`, `src/core_report.rs` (optional keys only), `src/lib.rs` (one module line), `src/error.rs` and its table (four rows), tests `tests/investigation_*.rs`, `tests/report_audio_sync.rs`.
- `crates/reforgeon-engine/src/process.rs`, `src/types.rs`, `src/native.rs`, `src/events.rs` (one event, additive), `src/test_support.rs` and the fake engine modes, `tests/run_limits.rs`, `tests/trace_summary.rs`.
- `crates/reforgeon-oracle/src/trace_summary.rs`, `src/audio_sync.rs` (new), `src/lib.rs` (exports), `examples/pine_snapshot.rs`, `examples/snapshot_diff.rs` (the `examples/` directory is new), `tests/trace_summary.rs`, `tests/audio_sync.rs`, `tests/audio_onsets.rs`, `tools/audio_onsets.py` (new, under the crate).
- `crates/reforgeon-cli/src/commands.rs`, `src/args.rs`, `src/handlers/investigation.rs` (new), `src/handlers/mod.rs`, `src/render/`, tests `tests/investigation.rs`.
- `docs/compatibility/guitar-hero-iii.md`, `docs/compatibility/investigations/` (new, the committed record `gh3-startup-stall.md` written by the owner's closure task), `docs/research/gh3-fork-request.md` (new, `TASK-278`).
- Shared files: no `Cargo.toml` edit that adds a dependency; `Cargo.lock` must not change. `docs/sdds/000-shared-definitions.md` and `docs/sdds/050-cli.md` are edited only by the orchestrator (section 6.6). `reforgeon-analysis` and `reforgeon-disc` are read-only.

## 6. Design

### 6.1 Decisions

| Id | Question | Decision |
| --- | --- | --- |
| D-1 | Who touches the game | Only the owner. Every step that needs the disc, the prepared engine or the reference emulator running the title is a manual task with an exact checklist (section 8.2). Agent tasks use synthetic data and the fake engine. A senior who finds that a task needs the real game stops (section 17). Source of the rule: `.agents/rules/game-data.md` (discs and BIOS never leave the machine; tests that need a game run locally only) and `.agents/rules/testing.md` (CI uses synthetic fixtures only). ADR-0004 does not literally forbid an agent from running the engine; it limits what an agent sees (rules 1 and 3). "Agents never run the engine on a game" is therefore this plan's own stricter rule, set by the owner's briefing, and is stated as such |
| D-2 | What the investigation is | A hypothesis-driven reduction, not a read-through of the game. Step order: reproduce with a bound; take the metadata inventory of IOP modules; capture a metadata trace summary of the stalled run; classify what never completes; compare memory at checkpoints against the reference emulator; only then, and only if the trace points at an IOP middleware module, open the excerpt session. Each step can end the investigation (root cause, or time box over) |
| D-3 | Hypotheses to test (all unverified) | H1: a SIF RPC call to the audio-streaming module is sent and its completion is never signalled. H2: an asynchronous read of the custom file I/O driver (disc read through the CD/DVD service) is requested and its completion is never signalled. H3: an IOP kernel object the module waits on (semaphore, event flag, timer alarm) is never signalled, so an IOP thread never wakes. H4: the sound-processor stream (SPU2 DMA completion or interrupt) never fires its callback. Spike S1 only shows an EE wait loop that calls an IOP module once per frame; the discriminator for each hypothesis is the classification of `TASK-277` (section 6.4). A fifth outcome is allowed: none of the four (the classifier reports `unclassified` and the time box decides) |
| D-4 | Time box | Set before the first analysis and recorded in the record: at most 8 hours of active analysis in total and at most 14 calendar days from the opening; whichever comes first ends it (Q-2). The tooling stores both limits and refuses an excerpt entry after the first one is reached. The 14 days are enforced from the opening time. The 8 hours are enforced over the minutes the owner reports on each ledger entry (`minutes`, 1 to 480, the active analysis time of that use); analysis time with no excerpt (steps 1 to 4 of section 6.2) is not measured by the tool and is limited only by the calendar limit and the owner's note. `show` prints the remaining budget with this limitation. Extending a time box is a new decision of the owner recorded in the record (a new record id), never an edit |
| D-5 | The excerpt rules, enforced by tools | ADR-0004 rule 4 as code. An entry is accepted only if: the record is open and inside its time box; the module class is `iop_middleware` (the only accepted value; any other class is refused, so game code cannot be logged as allowed); the module name is a short identifier of at most 64 printable ASCII characters; the line count is 1 to 40 and the minutes 1 to 480 (Q-3); the total of the record is at most 10 excerpts and 200 lines; the purpose is 5 to 200 printable characters; the result is one of `no_finding`, `finding`, `needs_more`, `abandoned`; the free text carries no run of 8 or more hexadecimal digits and no instruction-shaped text (a mnemonic from a small closed list followed by an operand), so a pasted line is refused by the ledger itself. The tool records that an excerpt was seen; it never stores the excerpt. The filter is a function of the text alone |
| D-6 | Where the record lives | `games/<GameId>/investigations/inv-NNN/` in the user's data directory, local only: `record.json` (question, opened, time box hours and days, status, outcome, summary) and `excerpts.jsonl` (the ledger). Atomic writes through `atomic.rs`, the per-game lock of `locks.rs`, path confinement through `DataDirLayout`. The repository holds only the closed, reviewed summary the owner writes under `docs/compatibility/investigations/` (metadata and behaviour descriptions) and the report key |
| D-7 | What counts as findings text | A behaviour description in plain words: "the file I/O module issues an asynchronous read request through function number N of server M and the runtime never sets the completion flag". Allowed: module names, sizes, counts, function and server numbers, short strings, addresses of the project's own runtime. Addresses are written in decimal, or in hexadecimal without leading zeros (at most 7 digits), because the filter of D-5 refuses any run of 8 or more hexadecimal digits. Not allowed: instruction text, byte patterns, game strings longer than a short log line, a pasted listing. The summary field of the record is capped at 600 characters with the same filter as D-5 |
| D-8 | The trace summary | A small JSON document the fork would write at the end of a bounded run (format proposed here, fixed by `TASK-277` and requested in `TASK-278`): `schema` (`1`), `frames` (EE frames completed), `wait` (the EE wait address and a count of identical visits, numbers only), and `counters`, a closed set of named counters with numeric values: `sif_rpc_bind`, `sif_rpc_call`, `sif_rpc_done`, `cdvd_read_request`, `cdvd_read_done`, `iop_sema_wait`, `iop_sema_signal`, `iop_evflg_wait`, `iop_evflg_set`, `iop_alarm_set`, `iop_alarm_fired`, `spu2_dma_start`, `spu2_dma_done`, `spu2_irq`, `ee_vblank_wait`, `ee_vblank_signal`; plus `pending`, a list of at most 32 records `{kind, server_or_object, function, age_frames}` of requests started and not completed. No free text, no memory contents. The parser caps size at 64 KiB, the counters to the closed set, the pending list to 32, numbers to 64 bits; an unknown key is an error, so the format cannot silently grow a content field. File name: `trace-summary.json` in the run's build directory, a fixed name the fork request defines |
| D-9 | Classification | Pure function over the summary: for each hypothesis, a verdict `supported`, `contradicted` or `no_data` from the counters (for example H1 is supported when `sif_rpc_call` exceeds `sif_rpc_done` and the oldest pending RPC age is at least the frames of the wait; contradicted when equal), and a result `Classification { primary: Option<Hypothesis>, verdicts, unclassified }`. The rules are a table in the module documentation with the reason of each. A summary is evidence of what the runtime did, not of why; the plan says so in the record (a classification names an operation that never completed, it does not name a cause) |
| D-10 | Bounded run | Today `ProcessLimits` (`crates/reforgeon-engine/src/types.rs`) carries `wall_clock` (default one hour) and `log_bytes`; the supervisor of a game run overrides the wall clock to `Duration::MAX` and uses `LogOverflow::Truncate`, so a run has no time limit and a stalled run waits until it is cancelled. This epic adds `wall_limit: Option<Duration>` and `idle_limit: Option<Duration>` to `RunOptions` (both `None` by default, so a normal run is unchanged) and `idle: Option<Duration>` to `ProcessLimits` (default `None`; existing literals use `..default()`). A wall limit ends the run through the existing `SuperviseError::WallClock`; an idle limit (no output line for N seconds, counting lines even when the log is truncated) ends it through the new `SuperviseError::Idle`. Both map to `EngineError::LimitExceeded` and `RF-ENGINE-007`, exit 22 during a run (SDD-000 exit table); the message contains the word `wall` or `idle`. `reforgeon run <GameId> --max-seconds N` (Proposed flag) sets the wall limit; the idle limit has no CLI flag: it is a field of the core run request, used by tests and by later tooling only (Q-4), so the manual runs of section 8.2 are bounded by the wall limit alone |
| D-11 | Differential comparison | Two read-only tools, both examples of `reforgeon-oracle` (never shipped, no new binary in the product): `pine_snapshot` reads the ranges of a checkpoint file from a running reference emulator through `PineClient` (read opcodes only, loopback only) and writes an `RFSNAP2` file; `snapshot_diff` compares two `RFSNAP2` files with the existing harness and prints the metadata-only `HarnessReport` JSON (addresses, lengths, counts). The recompiled side's snapshot needs a snapshot producer in the fork (requested in `TASK-278`, `BLOCKED` on B-1). Until it exists the comparison is one-sided and the plan says so |
| D-12 | Audio latency and drift | Inputs are two series of onset times in milliseconds (the reference and this project, same audio event sequence) produced by the local script `tools/audio_onsets.py` from a WAV the owner records locally. The audio file is game data and never leaves the machine; only the numbers do. `audio_sync::measure` pairs onsets in order, takes the latency as the median of the pair differences (project minus reference, milliseconds) and the drift as the least-squares slope of the difference against reference time, in milliseconds per minute, with the pair count; fewer than 20 pairs, an unmatched count over 10 percent, non-monotonic or non-finite input are errors. Thresholds for a pass are not set here (the PRD asks for the fields to be recorded, not for a limit) |
| D-13 | Report fields | `compat-report.json` gains optional keys (reader-ignored when unknown, as the existing optional keys): `investigation` (`id`, `status`, `outcome`, `time_box_hours`, `excerpts_logged`, `summary`) and, inside the C7 evidence and the report, `audio_sync`. Shapes: `investigation.id` string `inv-NNN`; `status` `open` or `closed`; `outcome` `root_cause`, `time_box_ended`, `not_reproducible` or `null` while open; `time_box_hours` integer 1 to 40; `excerpts_logged` integer 0 to 10; `summary` string of at most 600 characters passing the filter of D-5. `audio_sync.reference` a short name under the existing `reference` rule of `attest.rs` (letters, digits, dot, underscore, dash); `latency_ms` and `drift_ms_per_minute` finite numbers; `pairs` integer 20 to 100000; `method` the fixed string `onset-median-lsq-v1`. A closed list `RHYTHM_TITLES` in the report module (first and only entry `SLUS-21672`) marks a title as rhythm; for such a title the C7 evidence validator refuses a record without `audio_sync` (`FR-COMPAT-013`). `validate_content` and `validate_record` do not receive the game today; `TASK-274` passes the `GameId` that `EvidenceStore` already holds into `validate_record`, and adds `audio_sync` to the allowed keys of the C7 object. The key additions to SDD-000 section 11.6 are Proposed (section 6.6). Level C3 to C6 evidence is unaffected |
| D-14 | New error codes | Four codes in a new area `INV`, added with `TASK-270` to SDD-000 8.1 by the orchestrator: `RF-INV-001` a record or ledger entry failed validation (the detail names the field, never the offending text), `RF-INV-002` the time box has ended, `RF-INV-003` the excerpt was refused by the exception rules, `RF-INV-004` no such investigation or it is already closed. Exit code 1 (the row of `RF-PATCH-*` is the precedent). No new exit code |
| D-15 | Privacy of tool output | Every output of this epic (record, ledger, report key, trace summary, classification, diff report, audio numbers) is metadata under ADR-0004 rule 2. A test per output scans the serialised form for byte arrays, hex runs of 8 or more digits, instruction-shaped text, paths and non-printable characters. The audio numbers are statistics, not audio |
| D-16 | Reference emulator | Used only as a separate process through the read-only PINE client, started by the owner on their own machine with their own copy of the disc and BIOS; never linked, never driven by an agent, never shipped (ADR-0001, ADR-0002). The investigation records its version and the PINE slot as aggregates in the manual result |
| D-17 | The fix | Not here. The closing task writes the finding as a behaviour description and a fork issue text (what to complete, where, what to observe afterwards); `EPIC-016` implements it. The owner re-runs the C4 check after the fork fix (a manual task of the fork's epic); this epic only records that the check is pending |
| D-18 | Fork changes follow EPIC-016 | Trace points, bounded-run flags and the snapshot producer are fork changes and enter only through EPIC-016's maintenance rules and pin-update procedure (its section 6.6, written by its `TASK-304`): written from scratch from this plan's behaviour descriptions (no emulator or decompilation source, ADR-0001); merged into the fork's `reforgeon/base` by merge or cherry-pick, never rebased; the provenance checklist of the audit record applies; a new fork commit is a new pin through the seven-step procedure (clean-clone commit check, deterministic archive built twice, tag `reforge-base-<commit7>` and asset upload by the orchestrator, anonymous download check, toolchain hashes if a script changed, `builtin_pin.toml` edit with `cargo test -p reforgeon-engine --test builtin_pin --test drift`, previous pin entry kept) with an audit record under `docs/engine/`. The manual tasks `TASK-287` and `TASK-288` wait for that new pin to be integrated and `engine prepare` to be re-run |

### 6.2 The investigation as a reduction

| Step | Question | Source | Can end the investigation with |
| --- | --- | --- | --- |
| 1 Reproduce | Does the build stall again, and where does the bounded run end? | `TASK-285` (manual): bounded run, `stalled` outcome, counts of log lines | "does not reproduce": the record closes as `not_reproducible` and the compatibility page is corrected |
| 2 Inventory | Which IOP modules are loaded, which is the audio-streaming one, which the file I/O driver? | `reforgeon analyze` metadata (module names, sizes, count), `TASK-286` (manual) | The charter is written here, before any excerpt |
| 3 Trace summary | What was requested and never completed? | `TASK-287` (manual, `BLOCKED` on the fork trace), classifier of `TASK-277` | A single hypothesis supported with a pending request names the stuck operation: the finding can be written without an excerpt |
| 4 Differential | Does memory at the stall point differ from the reference at the same stage? | `TASK-288` (manual), examples of `TASK-282`, `TASK-283` | A divergence at a named range points at the state that was not produced |
| 5 Excerpt session | If and only if steps 3 and 4 point at an IOP middleware module and cannot decide: why does that module wait? | `TASK-289` (manual), ledger, D-5 | Root cause as a behaviour description, or `time_box_ended` |
| 6 Closure | Result, record, report key, page, fork request | `TASK-289`, `TASK-273` | Always |

### 6.3 The narrow exception, operationally

This restates `.agents/rules/game-data.md` and ADR-0004 rule 4 as a procedure for `TASK-289`. It does not widen them.

1. The written question and the time limits exist in the record before the session (`reforgeon investigation open`).
2. The module is one of the IOP middleware modules named in the inventory of `TASK-286`: the audio-streaming module or the file I/O driver. Never the game's own executable, never another module class.
3. The owner produces the excerpt with a local disassembler on their own machine and decides whether to place it in the agent session; at most 40 lines at a time. Nothing goes to an external service other than the agent session the exception already allows; no file holds the excerpt; no document, test or commit receives it.
4. Immediately after each use the owner runs `reforgeon investigation excerpt` (module, purpose, line count, minutes, result; the tool stamps the date). The tool refuses an eleventh entry, a wrong class and anything shaped like code in the text.
5. The agent's reply restates findings as behaviour in words. The excerpt is not repeated back, quoted or stored.
6. The session ends at the time box or earlier, with `reforgeon investigation close`. The owner then reviews the ledger against rule 4 (the periodic check of ADR-0004's validation strategy) and records the review in the manual result.

### 6.4 Classification table (D-9)

| Hypothesis | Supported when | Contradicted when | Counters read |
| --- | --- | --- | --- |
| H1 SIF RPC completion | `sif_rpc_call` greater than `sif_rpc_done` and a pending `sif_rpc` older than the wait | equal and no pending `sif_rpc` | `sif_rpc_bind`, `sif_rpc_call`, `sif_rpc_done` |
| H2 asynchronous read completion | `cdvd_read_request` greater than `cdvd_read_done` and a pending `cdvd_read` | equal | `cdvd_read_request`, `cdvd_read_done` |
| H3 IOP kernel object never signalled | a pending `iop_sema` or `iop_evflg` or `iop_alarm` older than the wait, with waits above signals or alarms set above fired | waits and signals balanced and no such pending item | `iop_sema_*`, `iop_evflg_*`, `iop_alarm_*` |
| H4 sound stream callback never fires | `spu2_dma_start` greater than `spu2_dma_done`, or `spu2_irq` equal to zero while DMA started | done equals start and interrupts counted | `spu2_dma_*`, `spu2_irq` |

The table is the module documentation of `trace_summary.rs`; a test per row builds a synthetic summary for each verdict. `no_data` is returned when the needed counters are absent (an older fork build).

### 6.5 Modules

- `reforgeon-core::investigation`: `record.rs` (`InvestigationRecord`, status, outcome, time box arithmetic over a caller-supplied unix time), `ledger.rs` (`ExcerptEntry`, `ExcerptLedger`, the rules of D-5, a text filter shared with the privacy tests), `store.rs` (directory layout of D-6, listing, id allocation `inv-001`, atomic write, lock).
- `reforgeon-oracle`: `trace_summary.rs` (parser, caps, `classify`), `audio_sync.rs` (`measure`), examples.
- `reforgeon-engine`: `ProcessLimits.idle`, `RunOptions` limits, `SuperviseError::Idle`, optional trace-summary collection after a bounded run.
- `reforgeon-cli`: `investigation open|excerpt|close|show`, flag `--max-seconds` on `run`.

### 6.6 Proposed additions to the shared definitions (before the tasks that need them)

The orchestrator makes these in `docs/sdds/000-shared-definitions.md` and `docs/sdds/050-cli.md`. They are Proposed until then and the tasks that depend on them do not start earlier.

| Where | Addition | Needed by |
| --- | --- | --- |
| SDD-000 8.1 | Add `INV` to the area list of the format line (`RF-<AREA>-NNN`) and four rows `RF-INV-001` to `RF-INV-004` with the meanings of D-14; in the exit-code table (SDD-000 section 7) add `RF-INV-*` to exit 1, and the same in SDD-050 section 7 | `TASK-270` onward |
| SDD-000 11.6 | Optional keys `investigation` and `audio_sync` with the shapes listed in D-13; the C7 rule: the evidence of a title in `RHYTHM_TITLES` needs `audio_sync` | `TASK-273`, `TASK-274` |
| SDD-000 11.2 | `games/<GameId>/investigations/inv-NNN/` with `record.json` and `excerpts.jsonl` | `TASK-270` |
| SDD-050 6 (a new subsection after 6.9, and the `run` subsection 6.6) | The group `reforgeon investigation open\|excerpt\|close\|show` and its flags (`--question`, `--hours`, `--days`, `--module`, `--purpose`, `--lines`, `--minutes`, `--result`, `--outcome`, `--summary`, `--id`); the flag `--max-seconds` of `run` | `TASK-272`, `TASK-280` |
| SDD-030 8.2 and 9.5 | In 8.2: the `wall_limit` and `idle_limit` run options, the `idle` field of the limits and the fact that a game run has no default wall clock; in 9.5: the optional `trace-summary.json` in the build directory, its caps and that it is metadata only | `TASK-279`, `TASK-281` |

## 7. Public contracts

Planned. Exact signatures are fixed by the tests of the named tasks.

```rust
// reforgeon-core::investigation
pub enum InvestigationStatus { Open, Closed }
pub enum InvestigationOutcome { RootCause, TimeBoxEnded, NotReproducible }
pub struct InvestigationRecord { /* id, game_id, question, opened_unix, hours, days, status, outcome, summary */ }
pub fn open(layout: &DataDirLayout, id: &GameId, question: &str, hours: u32, days: u32, now_unix: i64) -> Result<InvestigationRecord, CoreError>;
pub struct ExcerptEntry { pub at_unix: i64, pub module: String, pub purpose: String, pub lines: u32, pub minutes: u32, pub result: ExcerptResult }
pub enum ExcerptResult { NoFinding, Finding, NeedsMore, Abandoned }
pub fn log_excerpt(layout: &DataDirLayout, id: &GameId, inv: &str, entry: &ExcerptEntry, now_unix: i64) -> Result<(), CoreError>; // RF-INV-002 / 003
pub fn close(layout: &DataDirLayout, id: &GameId, inv: &str, outcome: InvestigationOutcome, summary: &str, now_unix: i64) -> Result<InvestigationRecord, CoreError>;
pub fn show(layout: &DataDirLayout, id: &GameId, inv: &str) -> Result<InvestigationView, CoreError>; // counts and remaining budget, never excerpts

// reforgeon-oracle
pub struct TraceSummary { /* schema, frames, wait, counters, pending */ }
impl TraceSummary { pub fn parse(bytes: &[u8]) -> Result<Self, OracleError>; }
pub enum Hypothesis { SifRpc, AsyncRead, IopObject, SoundStream }
pub enum Verdict { Supported, Contradicted, NoData }
pub struct Classification { pub primary: Option<Hypothesis>, pub verdicts: Vec<(Hypothesis, Verdict)>, pub unclassified: bool }
pub fn classify(summary: &TraceSummary) -> Classification;
pub struct AudioSync { pub latency_ms: f64, pub drift_ms_per_minute: f64, pub pairs: u32 }
pub fn measure(reference_ms: &[f64], project_ms: &[f64]) -> Result<AudioSync, OracleError>;

// reforgeon-engine (additive)
// RunOptions gains wall_limit: Option<Duration> and idle_limit: Option<Duration> (None by default)
// ProcessLimits gains idle: Option<Duration>; SuperviseError gains Idle(Duration),
// mapped to EngineError::LimitExceeded and RF-ENGINE-007
```

`reforgeon-core` gains no function that reads or prints an excerpt. `show` returns counts, dates, module names, results and the remaining budget only.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command and expected result. Commit trailer `Refs: EPIC-015 TASK-NNN`. Commands from the repository root. Test data is synthetic and built in test code.

### 8.1 Repository tasks (startable)

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-270` | Investigation record and store: the types of section 7, time box arithmetic over a caller-supplied time, the layout accessor `investigations_dir`, id allocation, atomic write under the per-game lock, the four `RF-INV-*` codes in the error table, the record text filter of D-7 | `crates/reforgeon-core/src/investigation/{mod,record,store}.rs`, `src/layout.rs`, `src/error.rs`, `src/lib.rs`, `tests/investigation_record.rs` | `cargo test -p reforgeon-core --test investigation_record` and `cargo test -p reforgeon-core error_table` | Open then show round-trips; a question of 4 or 301 characters is `RF-INV-001`; hours 0 or 41 and days 0 or 15 are refused; ids are `inv-001`, `inv-002`; a path outside the game directory cannot be reached through any id; two writers serialise on the lock; a summary with a 9-digit hex run or `lw $a0, 0($v0)` is refused; the error table test passes with the four rows |
| `TASK-271` | Excerpt ledger: `ExcerptEntry`, the rules of D-5 (class, line cap, counts, text filter, closed result set, time box), append-only `excerpts.jsonl` written atomically, `show` returns aggregates only | `crates/reforgeon-core/src/investigation/ledger.rs`, `tests/investigation_ledger.rs` | `cargo test -p reforgeon-core --test investigation_ledger` | 40 lines accepted and 41 refused (`RF-INV-003`); 0 and 481 minutes refused; the eleventh entry and the 201st total line are refused; an entry after the time box (days from the opening, and the sum of reported minutes against the hours, each tested on its edge) is `RF-INV-002`; a module name with a path separator, a non-ASCII character or 65 characters is refused; a purpose containing an instruction-shaped text is refused with a detail that names the field and not the text; a property test over random text never panics and never accepts an 8-digit hex run; `show` output contains no purpose text |
| `TASK-272` | CLI group `reforgeon investigation open\|excerpt\|close\|show`, registered Proposed flags, exit code 1 for `RF-INV-*`, human and `--json` output, help and reference text; needs the SDD-050 additions | `crates/reforgeon-cli/src/commands.rs`, `src/args.rs`, `src/handlers/{mod,investigation}.rs`, `src/render/`, `tests/investigation.rs` | `cargo test -p reforgeon-cli --test investigation` and `cargo test -p reforgeon-cli --test matrix` | The four subcommands run end to end against a temporary data directory with the fake backend; `excerpt` for a class other than middleware is not expressible (no flag value exists); the matrix test finds the registry and the reference documentation equal; help never prints an excerpt-reading option |
| `TASK-273` | Report integration: optional `investigation` key (D-13), a known issue and next step derived from a closed investigation, the Markdown section, privacy scan | `crates/reforgeon-core/src/report/{types,markdown}.rs`, `src/core_report.rs`, `tests/report_investigation.rs` | `cargo test -p reforgeon-core --test report_investigation --test report_contract --test report_privacy` | A closed record yields the key with counts and summary; an open or absent record yields no key and the golden reports of EPIC-006 are byte-identical; the Markdown shows the outcome in words; a summary that fails the text filter never reaches the report |
| `TASK-274` | Audio sync fields: `audio_sync` in the report, `RHYTHM_TITLES`, the C7 rule for rhythm titles in the evidence validator (an `audio_sync` object with latency, drift, pairs and reference is required; for any other title it is optional) | `crates/reforgeon-core/src/report/{types,attest,evidence}.rs`, `tests/report_audio_sync.rs` | `cargo test -p reforgeon-core --test report_audio_sync --test report_evidence` | A C7 attestation for `SLUS-21672` without `audio_sync` is refused with the C7 message that names the field; the same record for another serial passes; non-finite numbers, fewer than 20 pairs and a `reference` that breaks the existing short-name rule is refused; the existing evidence tests are unchanged |
| `TASK-275` | `audio_sync::measure` (D-12): median latency, least-squares drift per minute, pair count, input validation | `crates/reforgeon-oracle/src/audio_sync.rs`, `src/lib.rs`, `tests/audio_sync.rs` | `cargo test -p reforgeon-oracle --test audio_sync` | Two series offset by a constant 12 ms give latency 12 and drift 0 within 0.001; a series stretched by 0.1 percent gives drift of 60 ms per minute within 0.5 percent; 19 pairs, an unsorted series, `NaN` and a series with 30 percent unmatched are errors; properties: symmetric sign, shift invariance of drift, never panics on random input |
| `TASK-276` | Local onset extractor `tools/audio_onsets.py`: reads a PCM WAV with the Python standard library, energy-envelope onset detection with a documented threshold, prints onset times in milliseconds as JSON; refuses files over a size cap and non-PCM input; never prints samples | `crates/reforgeon-oracle/tools/audio_onsets.py`, `tests/audio_onsets.rs` | `cargo test -p reforgeon-oracle --test audio_onsets` | The test synthesises a WAV of 40 clicks at known times and finds each within 5 ms; a silent file gives an empty list; a 600 MiB header is refused before reading; output keys are exactly `onsets_ms` and `count`; the test is skipped with a message when no Python 3 is found, and the hand-off says which |
| `TASK-277` | Trace summary parser and classifier (D-8, D-9, section 6.4), hostile-input caps, a documented table | `crates/reforgeon-oracle/src/trace_summary.rs`, `src/lib.rs`, `tests/trace_summary.rs` | `cargo test -p reforgeon-oracle --test trace_summary` | One synthetic summary per hypothesis and verdict classifies as the table says; an absent counter gives `no_data`; an unknown key, 65 KiB input, 33 pending records, a string where a number is expected and a negative count are errors; a serialised classification passes the privacy scan; a property test never panics |
| `TASK-278` | The fork request, as a document: the trace points and the counters of D-8 with the exact JSON schema, the snapshot producer (writes `RFSNAP2` for a checkpoint file), the headless bounded-run flags the runner must accept, the rule that tracing is off by default and costs nothing when off, the fixed file name `trace-summary.json`, the provenance statement (written from this document, no code from another emulator), the pin-update consequence of D-18, and what to observe after a fix; for `EPIC-016`, to be implemented in the fork | `docs/research/gh3-fork-request.md` | `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/research/gh3-fork-request.md` and `rg -n "TODO\|TBD" docs/research/gh3-fork-request.md` | Lint 0 errors; no placeholder text; the schema in the document equals the parser's accepted keys (a test in `tests/trace_summary.rs` reads the schema block from the document and parses an example from it); no game data in the file |
| `TASK-279` | Bounded run in the supervisor: per-run wall limit and idle limit (D-10), `SuperviseError::Idle`, mapped to `RF-ENGINE-007` with a detail, an event `RunStalled` (additive) before termination | `crates/reforgeon-engine/src/{process,types,native,events}.rs`, `src/test_support.rs`, `tests/run_limits.rs` | `cargo test -p reforgeon-engine --test run_limits` and `cargo test -p reforgeon-engine --test cancel --test contract` | The fake engine in a `silent` mode is terminated after the idle limit with the whole process tree gone and the event emitted; a `chatty` mode never trips it; a wall limit ends a chatty run; with neither limit set a run behaves as today; cancellation still wins over both limits; the contract and cancel tests pass unchanged |
| `TASK-280` | `reforgeon run <GameId> --max-seconds N`: validation (1 to 3600), mapping to the wall limit, exit 22 for `RF-ENGINE-007` with `wall` in the detail; the idle limit has no flag (Q-4) | `crates/reforgeon-cli/src/{commands,args}.rs`, `src/core_backend.rs`, `crates/reforgeon-core/src/run.rs`, `tests/run_max_seconds.rs` | `cargo test -p reforgeon-cli --test run_max_seconds` and `cargo test -p reforgeon-cli --test matrix` | With the fake engine a 1-second limit ends a hanging run with exit 22 and a message that says the limit and not a path; 0 and 3601 are exit 2; a normal run is unchanged; the registry matches the reference |
| `TASK-281` | Collect the optional trace summary after a bounded run: the adapter looks for the summary file in the build directory by a fixed name, applies the size cap, parses it through the oracle's parser through a function the core calls (the engine crate only hands the bytes; no dependency from engine to oracle), and records the classification counts in the run record | `crates/reforgeon-engine/src/native.rs`, `crates/reforgeon-core/src/run.rs`, `tests/trace_summary.rs` (engine and core) | `cargo test -p reforgeon-engine --test trace_summary` and `cargo test -p reforgeon-core --test run_job` | With the fake engine writing a synthetic summary the run record carries `trace_summary: present` and the classification; absent or oversized files are recorded as `absent` and `refused`, never an error of the run; the file is not copied into reports. Real use is `BLOCKED` on the fork trace (B-1, EPIC-016) |
| `TASK-282` | Example `pine_snapshot`: read the ranges of one named checkpoint of a checkpoint file from a PINE endpoint and write an `RFSNAP2` file; read opcodes only; loopback only; exits with a message when no emulator answers | `crates/reforgeon-oracle/examples/pine_snapshot.rs`, `tests/examples.rs` | `cargo test -p reforgeon-oracle --features test-support --test examples pine_snapshot` | Against the fake PINE server the written file round-trips through `SnapshotFileSource`; a non-loopback endpoint is refused; a closed port returns an error inside the configured timeout; the test enumerates the example's calls and finds no write opcode |
| `TASK-283` | Example `snapshot_diff`: compare two `RFSNAP2` files for a checkpoint file through the existing harness and print the metadata-only report JSON; exit code 0 for equal, 1 for divergence, 2 for error | `crates/reforgeon-oracle/examples/snapshot_diff.rs`, `tests/examples.rs` | `cargo test -p reforgeon-oracle --features test-support --test examples snapshot_diff` | Equal snapshots exit 0; a planted difference at a known address is reported at that address with the run counts and no byte values (scan of stdout); a mismatched checkpoint name is refused (the `RFSNAP2` check); the output of the privacy test passes |

### 8.2 Manual tasks for the owner

These need the disc, the pinned engine or the reference emulator. No agent runs them or reads their inputs; the owner records aggregates only, in the investigation record or in a local note, and pastes into an agent session nothing beyond metadata (and, in `TASK-289` only, the excerpts allowed by section 6.3). Status of all six: `BLOCKED` until B-1 (the pinned fork, EPIC-016) is resolved and the owner has run `reforgeon engine prepare` and one `reforgeon build` of this title with the pinned engine (the `v0.1.0` disc smoke check, which this plan does not assume has happened). Each lists its own further prerequisite.

| Task | Prerequisite | Checklist (exact) | Result to record |
| --- | --- | --- | --- |
| `TASK-284` | B-1 resolved; the engine prepared; the title in the library | 1. `reforgeon engine status` shows `prepared`. 2. `reforgeon library list` shows `SLUS-21672` with level C2 or higher. 3. `reforgeon build SLUS-21672`; note exit code and duration. 4. `reforgeon doctor`; note its overall result. 5. Confirm the original disc image is unchanged (size and modification time as before). | Engine commit (short), exit code, build duration, the build id, doctor result, "original unchanged: yes/no". No path, no disc hash |
| `TASK-285` | `TASK-284`; `TASK-279`, `TASK-280` integrated | 1. `reforgeon run SLUS-21672 --max-seconds 120`. 2. Note the exit code (22 expected for a stall) and whether the message says `wall` or `idle`. 3. Repeat twice more. 4. Open the run log's line count only (do not paste lines). | Reproduced: yes/no, count of 3 runs that stalled, log line counts, frames completed if the log prints them. If it does not stall, close the record as `not_reproducible` and stop |
| `TASK-286` | `TASK-285`; `TASK-270` to `TASK-272` integrated | 1. `reforgeon analyze SLUS-21672`, then open the `iop_modules` list of its `analysis.json` (SDD-000 11.4): module names, sizes and source (`disc` or `builtin`); the command output shows only the count. 2. Identify which names are the audio-streaming module and the file I/O driver (by name only). 3. `reforgeon investigation open SLUS-21672 --question "<one sentence>" --hours 8 --days 14` before anything else is analysed. 4. Note the printed investigation id. | Count of modules, the names of the two candidates, the investigation id, the time-box values. The question text is the one stored |
| `TASK-287` | `TASK-286`; the fork's trace and bounded-run changes landed, a new pin audited and integrated per D-18, and `engine prepare` re-run; `TASK-281` integrated | 1. `reforgeon run SLUS-21672 --max-seconds 120` with tracing on as the fork documents. 2. `reforgeon investigation show <id>` to confirm the budget. 3. Run the classifier on the summary (the run record shows `trace_summary: present` and the classification). 4. Record counters that differ from each other (for example calls against completions) as numbers. | The `Classification` (primary, verdict per hypothesis, unclassified), the pending list (kinds, server or object numbers, function numbers, ages), frames completed. If a hypothesis is supported and the pending request names the operation, `TASK-289` may skip the excerpt session |
| `TASK-288` | `TASK-286`; a reference emulator of the owner's with the owner's copy of the disc and BIOS; the fork's snapshot producer landed and pinned per D-18 | 1. Choose checkpoints (the named stage of start-up, the stall point) and write a checkpoint file of ranges (addresses and lengths from the metadata of `TASK-287`). 2. Start the reference emulator on the disc; enable its PINE slot. 3. `cargo run -p reforgeon-oracle --example pine_snapshot -- <checkpoints.toml> <checkpoint> <ref.snap>`. 4. Produce the recompiled side's snapshot with the fork's producer. 5. `cargo run -p reforgeon-oracle --example snapshot_diff -- <checkpoints.toml> <checkpoint> <ref.snap> <project.snap>`. 6. Stop the emulator. | Emulator version, PINE slot, checkpoint names, the first divergence address and run count, or "no divergence", per checkpoint. No byte values |
| `TASK-289` | `TASK-286`, `TASK-287`; optionally `TASK-288`; the record open and inside its time box | If the trace and the comparison decide it: skip to step 6. 1. Confirm `reforgeon investigation show <id>` reports time left. 2. Disassemble only the named IOP middleware module locally. 3. Place at most 40 lines of it in the agent session, stating the question. 4. Immediately `reforgeon investigation excerpt <id> --module <name> --purpose "<why>" --lines <n> --minutes <m> --result <no_finding\|finding\|needs_more\|abandoned>`. 5. Repeat within the caps. 6. Write the finding as a behaviour description (D-7); `reforgeon investigation close <id> --outcome <root_cause\|time_box_ended\|not_reproducible> --summary "<text>"`. 7. Review the ledger against rule 4 of ADR-0004 and note the review. 8. Write `docs/compatibility/investigations/gh3-startup-stall.md` (question, time box, steps run, hypotheses with verdicts, the finding or the time-box statement, the ledger lines, what was not verified) and the update of `docs/compatibility/guitar-hero-iii.md`. 9. `reforgeon report SLUS-21672` and confirm the `investigation` key. 10. Write the fork issue text for `EPIC-016` from the finding. | Outcome, ledger counts (excerpts, lines, sessions hours), the review result, the report key present. The C4 re-run after the fork fix is recorded by `EPIC-016`, not here |

A manual task is done only when its result is recorded; a task that was not run is stated as not run, never as passed.

Startable now: `TASK-270` to `TASK-283` (`TASK-272`, `TASK-273` and `TASK-274` need the section 6.6 additions; `TASK-280` needs the SDD-050 flag row). Order: `TASK-270`, `TASK-271`, then `TASK-272`, `TASK-273`, `TASK-274` and the oracle tasks `TASK-275` to `TASK-277` in parallel, `TASK-278`, then `TASK-279`, `TASK-280`, `TASK-281`, `TASK-282`, `TASK-283`.

## 9. Test strategy

- Pure Rust, table-driven with property tests: the ledger rules, the time box arithmetic, the text filter, the trace summary parser, the classification table, the audio measurement. They carry the logic of `FR-GH-004` and `FR-COMPAT-013`.
- Process tests with the fake engine: the idle and wall limits with tree termination, the optional trace summary, cancellation precedence. No real engine, no download.
- Oracle tests with the in-process fake PINE server and synthetic snapshots: the two examples end to end, hostile inputs, no write opcode.
- Privacy tests per output (D-15): serialised record, ledger view, report key, trace summary, classification, diff report and audio numbers are scanned for byte arrays, hex runs, instruction-shaped text and paths.
- Documentation checks: markdown lint on the new documents; the fork request schema is parsed by the tests.
- Not covered by any automated test, by design: whether the real fork emits the summary, whether the real runner accepts the bounded-run flags, whether the stall is one of the four hypotheses, whether a fix works, Linux and macOS, real audio. These are the manual tasks and the fork's own acceptance.
- Data: all synthetic. No game, BIOS, disc, audio or screenshot enters the repository or an agent context.

## 10. Security

- Hostile input: the trace summary file is written by an untrusted game process through the fork and is parsed with hard caps (64 KiB, closed counter set, 32 pending records, 64-bit numbers, unknown keys refused). The record and ledger inputs are bounded and filtered. The PINE client stays read-only by construction (EPIC-014 D-3); the examples add no write call and a test checks it.
- Game data: no excerpt is stored by any tool; the ledger holds module name, purpose, count and result. A purpose or summary that looks like code or data is refused. The audio file stays local; only onset numbers leave the extractor. Records live in the user's data directory, not in the repository.
- Exception hygiene: the module class value `iop_middleware` is the only one the tool accepts, so the narrow exception cannot be silently extended; extending it needs a new decision (ADR-0004), not a flag.
- Process limits: the idle and wall limits only add ways to end a run earlier; a run is still confined to its working directory with a scrubbed environment; cancellation wins.
- Disc: opened read-only through the private copy as today; no task here touches the original; a manual step checks it is unchanged.
- Network: none added. The reference emulator is reached over loopback only.
- Licensing: behaviour derived from observation; no emulator source, no decompilation, no code from the references folder is read or ported (ADR-0001).
- Tests: `TASK-271`, `TASK-277`, `TASK-279`, `TASK-282`, `TASK-283`.

## 11. Performance

- No time budget is claimed for the product path. The idle limit polls on the supervisor's existing 50 ms cycle and adds no thread.
- The classification and the measurement are linear in input size and bounded by the caps (64 KiB summary, 100,000 onsets per series, a cap stated in `TASK-275`).
- The investigation is itself bounded: 8 hours of analysis and 14 days, and a run of at most 120 seconds per attempt in the checklists.
- Measurements of frame time or audio latency of the title are not produced here.

## 12. Cross-platform

- Evidence platform for the manual tasks: Windows 11 x86-64, the owner's machine and the owner's reference emulator. Linux and macOS: the crates compile and the pure and fake-engine tests run in CI; no claim about the real title on those platforms.
- PINE endpoints differ by platform (loopback TCP slot on Windows, a socket path elsewhere, EPIC-014 D-4); `pine_snapshot` uses `default_endpoint` and accepts an explicit endpoint.
- Tree termination on timeout uses the safe default of EPIC-004 (no job objects, B-6); the idle limit does not change that.
- Line endings: documents LF; the ledger file is LF JSON lines.
- `audio_onsets.py` needs Python 3 and nothing else; its test is skipped with a message when it is absent (a recorded gap, not a pass).

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | Record and ledger enforce ADR-0004 (`FR-GH-004` tooling) | `cargo test -p reforgeon-core --test investigation_record --test investigation_ledger` | Pass; every refusal case of D-5 is covered |
| AC-5 | CLI group and registry | `cargo test -p reforgeon-cli --test investigation --test matrix` | Pass; no option reads or prints an excerpt |
| AC-6 | Report key and rhythm rule (`FR-GH-004`, `FR-COMPAT-013`) | `cargo test -p reforgeon-core --test report_investigation --test report_audio_sync --test report_contract` | Pass; EPIC-006 goldens unchanged |
| AC-7 | Audio measurement | `cargo test -p reforgeon-oracle --test audio_sync --test audio_onsets` | Pass (the onset test states when Python is absent) |
| AC-8 | Trace summary and classification | `cargo test -p reforgeon-oracle --test trace_summary` | Pass; the fork request schema equals the parser |
| AC-9 | Bounded run | `cargo test -p reforgeon-engine --test run_limits --test cancel --test contract` and `cargo test -p reforgeon-cli --test run_max_seconds` | Pass; tree gone after idle and wall termination |
| AC-10 | Oracle examples | `cargo test -p reforgeon-oracle --features test-support --test examples` | Pass; no write opcode, loopback only |
| AC-11 | Privacy | the privacy scans inside AC-4, AC-6, AC-8, AC-10 and `cargo test -p reforgeon-oracle --features test-support --test privacy` | Pass |
| AC-12 | No new dependency, no `unsafe` | `git diff $(git merge-base release/v0.4.0 HEAD)..HEAD --stat -- Cargo.lock "**/Cargo.toml"` and `git diff $(git merge-base release/v0.4.0 HEAD)..HEAD -- crates \| rg -n '^\+[^/]*\bunsafe\b'` | No output from either (the second exits 1 for no match) |
| AC-13 | Documents lint | `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/plans/015-gh3-runtime-investigation.md docs/research/gh3-fork-request.md` | 0 errors |
| AC-14 | No game data in the diff | `git diff $(git merge-base release/v0.4.0 HEAD)..HEAD --stat` reviewed against section 5.3 | Only the listed paths; no disc, audio, listing or hash of a game file |
| AC-15 | Manual tasks (only after the owner's sessions) | the checklists of section 8.2 | Each recorded as aggregates, or stated as not run; the epic is not closed as `DONE` for `FR-GH-004` while any is not run |

## 14. Required evidence

Outputs of AC-1 to AC-14 summarised with test counts before and after; the per-privacy-scan list of classes covered (names only); the dependency statement (`Cargo.lock` unchanged); the skipped-test list (the onset test when Python is absent); for each manual task its recorded aggregate or the statement "not run" with the reason, the investigation id, the ledger counts, the classification, the hypotheses and their verdicts, the time spent against the time box, and the fallback fraction of the title, stated as "not measured" while no counter exists. Evidence class for the investigation result: local result, with engine reference, date and environment. Metadata only.

## 15. Definition of done

- Every startable task committed separately, in order, each green on its own; the manual tasks stated as run (with their recorded result) or not run (with the reason).
- AC-1 to AC-14 run again at the final commit and passing; AC-15 stated as not run when no manual session happened.
- No file outside the file scope changed; `Cargo.lock` unchanged; the section 6.6 additions are made by the orchestrator before the tasks that need them.
- The fork request is delivered to `EPIC-016`; the finding (or the time-box statement) is on the compatibility page and in the report.
- The epic is `DONE` for the repository tools when `TASK-270` to `TASK-283` pass, and `DONE` for `FR-GH-004` only when `TASK-289` has produced the record. The roadmap row says which.
- Hand-off written; no background process left running.

## 16. Risks

| Id | Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- | --- |
| R-1 | The pinned fork never gets the trace points or the snapshot producer | Medium | Steps 3 and 4 of the reduction are impossible; only the excerpt session remains | The fork request is explicit and small; the idle and bounded run still reproduce; the record can close as `time_box_ended` with the state of the evidence |
| R-2 | The stall is none of the four hypotheses | Medium | `unclassified`, time spent | Allowed outcome of D-3; the time box decides |
| R-3 | The cause lies in the game's own code or in the EE side, not in the IOP middleware | Medium | The exception does not cover it; the investigation cannot go further with excerpts | The tool refuses other classes; the record states "outside the exception"; a new decision (ADR-0004 conditions for reconsidering) is the owner's, not a flag |
| R-4 | Time box too tight or too loose | Medium | Wasted effort or an unfinished result | Q-2 asks the owner; an extension is a new record with a stated reason |
| R-5 | A purpose or summary leaks code through creative wording | Low | Game data in a record | Text filter, length caps, owner review of the ledger, and the record never stores excerpts |
| R-6 | The ledger rules are too strict for a legitimate finding text | Low | Friction | The rules are documented in the error detail; the cap values are Q-3 |
| R-7 | The real runner's bounded-run flags differ from the request | Medium | The wall limit comes from the supervisor, not the runner, so runs are still bounded | `TASK-279` bounds by the supervisor; the headless flags are only a convenience |
| R-8 | Audio drift cannot be measured because the title never reaches C6 | High | `FR-COMPAT-013` has no value for this title | The schema and tools are delivered and tested; the plan claims no value |
| R-9 | Another epic edits `report/types.rs` or the error table at the same time | Medium | Merge conflict | One report-touching epic is integrated at a time; the orchestrator rebases the drift tests |
| R-10 | Python is not installed where CI runs | Low | The onset test is skipped | The skip prints a message; `TASK-276` states it in the hand-off |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) instead of improvising when:

- A task would need a disc, a BIOS, the prepared engine, the reference emulator, a game audio file or any game-derived content (D-1). This is the first stop condition for every task of this epic.
- A premise is false: the report validator, the supervisor limits, the PINE client or the snapshot format do not match this plan.
- A change outside the file scope, a dependency outside the allow-list, or `unsafe` would be needed.
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped (other than the documented Python skip) or weakened.
- The section 6.6 additions are not in the shared definitions when a dependent task starts.
- A tool, a test or a document would carry an excerpt, a listing, a byte pattern, an executable or a disc hash.
- Behaviour could only be derived by reading emulator or decompilation source.

## 18. Rollback

The branch is discarded before integration, or the commits are reverted in reverse order. After release: the new report keys are optional, so an older reader ignores them; the new `RF-INV-*` codes and the `investigation` command group are additive; local investigation records are the user's data and stay on disk after a revert (a version without the module ignores the directory). The idle and wall limits default to off (a game run has no time limit today), so a revert changes no normal run.

## 19. Parallelisation

- `reforgeon-oracle` tasks (`TASK-275` to `TASK-277`, `TASK-282`, `TASK-283`) touch only that crate and run beside `reforgeon-core` and `reforgeon-engine` tasks.
- `TASK-270` to `TASK-274` share `reforgeon-core` (error table, report types) with `EPIC-010`, `EPIC-011` and `EPIC-012`; one report-touching or error-table-touching epic is integrated at a time (R-9). `TASK-279` and `TASK-281` touch `reforgeon-engine`, which `EPIC-016`'s consumers and `EPIC-012` also use.
- `TASK-272` and `TASK-280` edit the CLI registry with other command epics (`EPIC-010`, `EPIC-011`, `EPIC-013`); rebase the matrix test.
- The manual tasks are serial and wait for the owner and for `EPIC-016`.
- The orchestrator integrates first: the section 6.6 additions.

## 20. Hand-off for review

The reviewer receives this epic, its acceptance criteria, the public contracts, the diff against the branch point and the final commit. The hand-off lists the commits with the verification result of each, each acceptance criterion as pass or fail, deviations with reasons, the open questions below, the manual tasks as run or not run, and what was not verified (the real engine, the real disc, the reference emulator, the real stall, the fork, Linux and macOS, real audio).

Blockers of this epic (roadmap format: reason, options, recommendation):

| Id | Blocker | Affects | Options | Recommendation |
| --- | --- | --- | --- | --- |
| B-1 (roadmap) | No pinned fork or pin; no real `engine prepare` | `TASK-284` to `TASK-289`, real use of `TASK-281` | Create the fork and the pin (`EPIC-016`); or pin the spike commit temporarily | Maintainers create the fork first; all repository tasks proceed on the fake engine meanwhile |
| B-15-1 | The fork has no trace points, bounded-run flags or snapshot producer | `TASK-287`, `TASK-288` | Implement in the fork from the request of `TASK-278`; or investigate with the excerpt session alone | Request the trace and the snapshot producer; they are small, off by default and also useful to the other five titles |
| B-15-2 | Owner has not run the disc smoke check on this title with the pinned engine | `TASK-284` onward | Owner runs `TASK-284` | Do it as soon as B-1 is resolved |
| B-4 (roadmap) | Savestate reading needs a dependency outside the allow-list | Memory comparison from a savestate | Approve a crate; own reader; live protocol only | Live protocol only, as this plan does |

Open questions for the owner:

- **Q-1 (open, scope)**: Is the plan allowed to ask the fork for trace points and a snapshot producer (`EPIC-016`, small, off by default)? Recommendation: yes; without them only the excerpt session remains, which is the costlier use of the exception.
- **Q-2 (open, time box)**: Confirm 8 hours of active analysis and 14 calendar days. Recommendation: 8 hours and 14 days; a longer investigation is a new record with a new reason.
- **Q-3 (open, caps)**: Confirm 40 lines per excerpt, 10 excerpts, 200 lines in total and 1 to 480 reported minutes per entry. Recommendation: as proposed; it matches "short excerpts" and can only be raised by a new decision.
- **Q-4 (open, interface)**: Should the idle limit be exposed as a flag? Recommendation: no, it stays a field of the core run request; the normal `run` gains `--max-seconds` alone.
- **Q-5 (open, registry)**: May the orchestrator add the `INV` error area, the `investigation` group and the report keys to the shared definitions? Recommendation: yes, as Proposed rows, in the section 6.6 order.
- **Q-6 (open, reference emulator)**: Which version of the reference emulator will the owner use for `TASK-288`, and may the version string be recorded in the compatibility page? Recommendation: yes; record the version string and the PINE slot only; never a path, a BIOS name or a BIOS hash.
