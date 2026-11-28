# EPIC-036: MIPS recompilation kit in Rust (Allegrex first)

## Summary

- Creates the recompilation kit of [ADR-0015](../adrs/0015-universal-platform-direction.md): Rust crates that decode MIPS machine code, find functions, emit C, and interpret code the analysis missed. The first instruction set is Allegrex, the PlayStation Portable CPU, with its floating-point and vector coprocessors.
- It is the project's first own translator. Until now `reforgeon-analysis` only classified instruction words; it extracted no operands and built no control-flow graph.
- The output of a build is C source for the pinned clang ([ADR-0017](../adrs/0017-c-code-in-the-new-runtime.md)), one C function per guest function, plus a dispatch table from guest address to function, so that indirect jumps resolve at run time.
- An interpreter in Rust runs any guest code the emitter did not cover and is also the reference the emitted code is tested against.
- The kit is written so that the PlayStation 2 instruction set can be added later; it does not replace the PlayStation 2 engine's translator in this epic.
- Sources: public instruction-set manuals and the permissively licensed references. An independent decoder is used only as a test oracle.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-036` |
| Name | MIPS recompilation kit in Rust (Allegrex first) |
| Phase | M-F |
| Milestone | M-F |
| Priority | P2 (may start early when capacity is idle) |
| Size | L (two deliveries) |
| Owner role | Compiler and recompilation |
| Status | `TODO` |
| Depends on | 028; 035 (module headers and decrypted input) for delivery 2's end-to-end test only |
| Crates touched | New: `reforgeon-mips` (decoders and semantics), `reforgeon-recomp` (loader, discovery, emitter), `reforgeon-interp` (interpreter and guest memory model for tests) |
| Branch | `epic/036-mips-kit-decoder` (delivery 1), `epic/036-mips-kit-emitter` (delivery 2) |
| Target release | not assigned |
| Wave | parallel with PlayStation 2 platform epics |
| Task identifier block | `TASK-730` to `TASK-759` |

## 2. Objective

Given a relocatable or fixed-address guest module, the kit produces C source and a dispatch table that, compiled and linked with a minimal test harness, compute the same register and memory state as the kit's interpreter on a suite of synthetic programs, with a report of how much of the code section was covered.

## 3. Value

It is the part of the second console that can be proven without a runtime, a GPU or a real game: pure functions with exact expected results. It is also the piece a third MIPS console would reuse.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0015 layer "recompilation kit" | All tasks | `ADR-0015` | new `SDD-070` |
| ADR-0017: generator in Rust, generated code in C | `TASK-745` to `TASK-750` | `ADR-0017` | `SDD-070` |
| ADR-0006: `unsafe` policy for engine crates | `TASK-730` | `ADR-0006` | none |
| Roadmap blocker B-7 (independent decoder as oracle) | `TASK-733` | none | none |

## 5. Scope and out of scope

### 5.1 In scope

- Delivery 1: decoder with operands for the base instruction set, the console's extensions, the floating-point unit and the vector unit including its prefix instructions; a typed semantic description per instruction; the interpreter; differential tests against an independent decoder.
- Delivery 2: module loader (segments, relocations, imports and exports); function and jump-table discovery with a coverage report; the C emitter with delay slots, the dispatch table and system-call stubs; a test harness that compiles the output with the pinned clang and compares with the interpreter.

### 5.2 Out of scope

- The console's system services, graphics and audio (EPIC-037, EPIC-038).
- The PlayStation 2 instruction set and any change to `reforgeon-analysis` or to the PlayStation 2 engine.
- A back-end without an external compiler.
- Optimisation passes beyond what keeps the emitted C readable and correct.

### 5.3 File scope

The three new crates and `docs/sdds/070-recompilation-kit.md`. Root `Cargo.toml` is not edited (members are globbed). Nothing else.

## 6. Design

1. **Decoder.** A table-driven decoder that returns a typed instruction with operands, never a string. Unknown encodings decode to an explicit `Invalid` value. The table is written from the public manuals; every row cites its source in a comment or a data file.
2. **Semantics once.** Each instruction's effect is written once as a small typed description (register reads and writes, memory access, branch behaviour, exceptions). The interpreter executes it and the emitter prints it, so the two cannot drift apart silently. Where a description is not practical (vector unit corner cases), the interpreter and emitter have hand-written code and a dedicated equivalence test.
3. **Floating point and vectors.** The exact rounding, NaN and flag behaviour of the console is specified in `SDD-070` from the public documentation and checked on the oracle emulator by the differential harness in EPIC-037. In this epic the behaviour is tested against the specification with table tests; open cases are listed, not guessed.
4. **Discovery.** Start from the entry point, exports, and relocation targets; follow direct calls and branches; recognise jump tables by the compiler's patterns; treat pointer-looking constants in data as candidate entries. Everything found is an entry in the dispatch table. The result includes a coverage report: bytes of the code section in a function, bytes unknown, indirect transfers without a proven target set. The analyser never invents code: unknown stays unknown and falls to the interpreter at run time.
5. **Emitter.** One C function per guest function with the guest state passed by pointer; every label that can be a jump target is reachable through the dispatch table; delay slots are emitted by the standard duplication technique; memory access goes through inline helpers the runtime provides. Output is split into units of bounded size so that compile time and memory stay bounded. The emitted C is checked to compile without warnings under the pinned compiler's strict flags and avoids undefined behaviour (signed overflow, shifts, aliasing) by construction.
6. **Fallback.** A dispatch miss calls the interpreter for a basic block and returns. The share of instructions executed this way is counted.
7. **No game data in tests.** Programs are assembled in test code from instruction values the test builds itself, or produced by the kit's own tiny assembler helpers.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `reforgeon_mips::{Isa, Instruction, decode}` | New; `Isa::Allegrex` is the first value |
| `reforgeon_interp::{GuestState, Memory, step, run_block}` | New |
| `reforgeon_recomp::{load_module, discover, emit_c, CoverageReport}` | New |
| Runtime interface of emitted code (state layout, memory helpers, dispatch, system-call hook) | New, specified in `SDD-070`; EPIC-037 implements the other side |
| `coverage.json` | New stored file with `schema_version` |

## 8. Tasks

Commit trailer: `Refs: EPIC-036 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-730` | Design document: decoder tables and sources, semantic description, interpreter, loader, discovery, emitter, runtime interface, `unsafe` position (none expected) | `docs/sdds/070-recompilation-kit.md`, `SDD-000` names | markdownlint | Reviewed before code starts |
| `TASK-731` | Crate skeletons with the workspace lints | the three crates | `cargo test -p reforgeon-mips -p reforgeon-interp -p reforgeon-recomp` | Builds; `forbid(unsafe_code)` holds |
| `TASK-732` | Decoder: base integer instruction set with operands | `crates/reforgeon-mips/src/` | `cargo test -p reforgeon-mips base` | Table tests for every encoding row |
| `TASK-733` | Dependency request and wiring of an independent decoder as a development-only oracle | request record; `crates/reforgeon-mips/tests/` | `cargo test -p reforgeon-mips differential` | Random words decode to the same mnemonic and operands, or the difference is on a reviewed exception list |
| `TASK-734` | Decoder: the console's integer extensions | same | `cargo test -p reforgeon-mips ext` | Pass, differential included |
| `TASK-735` | Decoder: floating-point unit | same | `cargo test -p reforgeon-mips fpu` | Pass |
| `TASK-736` | Decoder: vector unit, including prefix instructions | same | `cargo test -p reforgeon-mips vfpu` | Pass |
| `TASK-737` | Property test: every 32-bit word decodes without panic; decode then encode round-trips for valid instructions | `crates/reforgeon-mips/tests/` | `cargo test -p reforgeon-mips prop` | Pass |
| `TASK-738` | Guest state and memory model for tests | `crates/reforgeon-interp/src/` | `cargo test -p reforgeon-interp state` | Mirrors and bounds as specified |
| `TASK-739` | Interpreter: integer instructions, branches and delay slots | same | `cargo test -p reforgeon-interp integer` | Table tests with expected state |
| `TASK-740` | Interpreter: floating point with the console's rounding and flags | same | `cargo test -p reforgeon-interp fpu` | Table tests from the specification; open cases listed in `SDD-070` |
| `TASK-741` | Interpreter: vector unit | same | `cargo test -p reforgeon-interp vfpu` | Table tests |
| `TASK-742` | Loader: segments, relocation types, imports and exports of the console's module format | `crates/reforgeon-recomp/src/load.rs` | `cargo test -p reforgeon-recomp load` | A synthetic relocatable module loads at two bases with the same behaviour |
| `TASK-743` | Discovery: direct control flow, exports, relocation targets | `crates/reforgeon-recomp/src/discover.rs` | `cargo test -p reforgeon-recomp discover_direct` | Functions of a synthetic module found exactly |
| `TASK-744` | Discovery: jump tables and code pointers in data; coverage report | same | `cargo test -p reforgeon-recomp discover_indirect` | Table targets found; unknown regions reported, never guessed |
| `TASK-745` | Emitter: integer code, calls, returns, delay slots | `crates/reforgeon-recomp/src/emit.rs` | `cargo test -p reforgeon-recomp emit_integer` | Golden C for small functions |
| `TASK-746` | Emitter: dispatch table and indirect transfers; fallback hook | same | `cargo test -p reforgeon-recomp emit_dispatch` | Every label dispatchable; miss calls the hook |
| `TASK-747` | Emitter: floating point and vector code | same | `cargo test -p reforgeon-recomp emit_fp` | Golden C |
| `TASK-748` | Emitter: system-call and import stubs, output splitting | same | `cargo test -p reforgeon-recomp emit_stubs` | Units stay under the size bound |
| `TASK-749` | Equivalence harness: compile emitted C with the pinned compiler and compare with the interpreter on generated programs | `crates/reforgeon-recomp/tests/equivalence/` | `cargo test -p reforgeon-recomp equivalence -- --ignored` on a machine with the toolchain; a CI job with the cached toolchain | Exact state equality; a negative test proves the comparison can fail |
| `TASK-750` | Strict-compile check of emitted C (warnings as errors, undefined-behaviour sanitiser on the equivalence programs) | same | the equivalence job with sanitiser flags | Clean |
| `TASK-751` | Command for development: `reforgeon recomp-kit analyze` and `emit` on a decrypted module, metadata output only | `crates/reforgeon-cli/` | `cargo test -p reforgeon-cli recomp_kit` | Prints coverage numbers; writes C only under the build directory |
| `TASK-752` | **Manual, maintainer:** run discovery on the boot module of an owned title; record coverage numbers only | none | the command of `TASK-751` | Function count, covered share, unknown share recorded |

`TASK-753` to `TASK-759` are reserved for review findings and instruction corner cases.

## 9. Test strategy

Table tests per encoding; differential decoding against an independent decoder; property tests; interpreter tests against the written specification; golden C for small inputs; equivalence between emitted code and interpreter on generated programs, including random straight-line programs. The `--ignored` equivalence tests are the only ones that need the compiler; a dedicated CI job runs them so they are never silently skipped.

## 10. Security

Modules are hostile input: every size, offset, relocation index and table length is checked against the segment bounds; discovery has caps on functions, table entries and work-list length. Emitted C never contains text taken from the module (names are generated from addresses). Emitted files are written only under the build's directory.

## 11. Performance

Analysis and emission of a 5 MB code section complete in under a minute on the reference desktop, and memory stays under 2 GB; both are measured by a benchmark with a synthetic module of that size. Compile time of the emitted C is recorded, not budgeted.

## 12. Cross-platform

Pure Rust. The equivalence job runs on Linux with the pinned clang; emitted C must also compile for ARM64 (checked by cross-compiling the equivalence programs without running them, until EPIC-039).

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0 |
| AC-4 | No `unsafe` in the three crates | the workspace `unsafe` scan | Pass |
| AC-5 | Differential decoding | `cargo test -p reforgeon-mips differential` | Pass with a reviewed exception list |
| AC-6 | Emitted code equals the interpreter | the equivalence CI job | Green, including the negative test and the sanitiser run |
| AC-7 | Coverage is reported, not assumed | `cargo test -p reforgeon-recomp discover_indirect` | Unknown regions appear in the report |

## 14. Required evidence

Test counts per crate; the exception list of the differential test with reasons; the equivalence job link; benchmark numbers; the coverage numbers of `TASK-752`.

## 15. Definition of done

Both deliveries integrated; AC-1 to AC-7 pass; `SDD-070` matches the code and lists the open floating-point and vector cases for EPIC-037's oracle tests.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Vector unit corner cases are wrong | High | Medium | Specification first; open cases listed; oracle tests in EPIC-037 |
| Emitted C has undefined behaviour that only some compilers expose | Medium | High | Sanitiser run; unsigned arithmetic helpers by construction |
| Discovery misses code and the interpreter share is high | Medium | Medium | Coverage report; exploration runs added later if measurements ask for them |
| Semantics written from memory of a GPL emulator | Low | Critical | Sources cited per table; restricted reading rule; provenance review |

## 17. Stop conditions

Stop and report when: a behaviour cannot be specified from permitted sources; `unsafe` would be needed; the oracle dependency is refused; real game code would have to enter a test or a prompt.

## 18. Rollback

The three crates have no dependants until EPIC-037. Delete them to roll back.

## 19. Parallelisation

Delivery 1: decoder tasks (`732` to `737`) and interpreter tasks (`738` to `741`) are in different crates and run in parallel once `TASK-730` is reviewed. Delivery 2 follows. The epic runs beside any PlayStation 2 epic.

## 20. Hand-off for review

Compiler review is mandatory for each delivery: instruction tables against their cited sources, the equivalence method, undefined behaviour in emitted C, and provenance. One approved commit per delivery.
