# SDD-070: MIPS recompilation kit (`reforgeon-mips`, `reforgeon-interp`, `reforgeon-recomp`)

## Summary

- Status: Proposed. Nothing in this document is implemented; every interface is planned. It is the design record of EPIC-036 (`TASK-730`) and shall be reviewed before any code of the epic starts.
- The kit decodes MIPS machine code into typed instructions, describes each instruction's effect once, interprets it, loads a guest module, discovers its functions and emits C source plus a dispatch table for the pinned compiler (ADR-0017). The first instruction set is Allegrex, the PlayStation Portable CPU.
- Three crates, all `#![forbid(unsafe_code)]`, no file-system access and no dependency on other workspace crates: `reforgeon-mips` (decoder and semantics), `reforgeon-interp` (state, memory trait, interpreter), `reforgeon-recomp` (loader, discovery, emitter).
- Hardware facts are scarce in the permitted sources. Every fact used here carries its source and a classification in section 4; everything else is **not specified** and is an open question in section 16. No instruction table, encoding or rounding rule is written from memory, and none is copied from a source.
- Hostile input is the rule: every size, offset and count is bounded, failures are typed errors with stable codes, and unknown code is reported as unknown, never guessed.
- Shared names are defined in [SDD-000](000-shared-definitions.md); the names this design needs are proposed in Appendix A.

## 1. Purpose and scope

### 1.1 Purpose

Provide the translation front half for a console whose CPU is of the MIPS family: pure functions with exactly checkable results, testable without a runtime, a GPU or a real game ([EPIC-036](../plans/036-mips-recompilation-kit.md), section 3). The runtime side (system services, memory mapping, threads) is EPIC-037; this document fixes the interface between the two.

### 1.2 In scope

- Decoder with typed operands for the base integer set, the console's integer extensions, the floating-point unit and the vector unit including prefix instructions.
- Typed semantic description of each instruction; the interpreter; guest state and a memory trait.
- Module loader, function and jump-table discovery with a coverage report, C emitter, dispatch table, fallback hook, strict-compile and equivalence checks.

### 1.3 Out of scope

- System services, graphics, audio, threads, decryption (EPIC-035 and EPIC-037 to EPIC-038).
- The PlayStation 2 main processor and any change to `reforgeon-analysis` or to the PlayStation 2 engine.
- A back-end without an external compiler; optimisation passes beyond readable, correct C.

## 2. Requirements covered

| Source | Obligation | Section |
| --- | --- | --- |
| ADR-0015 layer "recompilation kit" | Decoders, discovery, emitter and fallback interpreter for the MIPS family; no intermediate representation shared by every instruction set | 3, 15 |
| ADR-0017 | The generator is Rust; the generated code is C, built by the pinned clang, never committed; no hand-written C | 10, 11 |
| ADR-0006 | `unsafe` policy; the kit is on the `forbid` side | 14 |
| ADR-0013, ADR-0016 section 2, licensing rule | Sources, provenance, restricted reading of copyleft code | 4 |
| `.agents/rules/compiler.md` | Tests per instruction for register semantics, endianness, overflow, sign extension, delay slots, alignment, floating point and vectors; discovery with explicit "not covered"; fallback share reported; unsupported constructs fail loudly | 5 to 13 |
| EPIC-036 sections 8 to 11 | Tasks `TASK-731` to `TASK-752`, security, performance | 16, 12, 13 |

## 3. Design overview

```text
decrypted module bytes (EPIC-035)
        |
        v
  reforgeon-recomp::load_module  --->  LoadedModule (segments, entry, imports, exports, relocation targets)
        |
        v
  reforgeon-recomp::discover     --->  Discovery (functions, indirect sites, coverage)   [uses reforgeon-mips]
        |
        v
  reforgeon-recomp::emit_c       --->  Vec<Unit> of C text + dispatch table + layout descriptor
                                          (written under the build directory by the caller)

  reforgeon-interp::{step, run_block} runs the same instructions through the same semantic description:
  the reference for the equivalence tests and, at run time, the fallback for a dispatch miss.
```

| Crate | Content | Depends on |
| --- | --- | --- |
| `reforgeon-mips` | `Isa`, `Instruction`, `decode`, `encode`, operand and flow types, the semantic description, table data with origin | nothing in the workspace |
| `reforgeon-interp` | `GuestState`, `Memory` trait, `Host` trait, `step`, `run_block` | `reforgeon-mips` |
| `reforgeon-recomp` | loader, discovery, emitter, `CoverageReport`, test builders (feature `test-support`) | `reforgeon-mips`; `reforgeon-interp` as a development dependency only (equivalence tests) |

Rules:

- Layering follows the architecture rule: nothing depends upward, no crate depends on `reforgeon-core`, `reforgeon-analysis` or any runtime crate. The runtime crates (EPIC-037) depend on the kit, never the reverse.
- The kit never reads or writes a file and never starts a process; callers pass bytes in and receive values out. Confinement of the output to the build directory is the caller's duty (`TASK-751`), and the kit has no API that takes a path.
- No per-game logic exists in any kit code. A game appears only as input bytes.
- All C text, including the runtime header and the equivalence harness, is produced by Rust code from templates inside the crates. No `.c` or `.h` file is checked in (ADR-0017: no hand-written C).
- Tests build every guest program from instruction values created by the test itself or by the kit's assembler helpers. No game data enters a test, a log or a prompt.

## 4. Sources, provenance and the facts this design uses

### 4.1 Sources

| Id | Source | Licence position | Kind of use here | Read for this document |
| --- | --- | --- | --- | --- |
| S1 | `docs/plans/036-mips-recompilation-kit.md` | project document | requirements | yes |
| S2 | ADR-0006, 0013, 0015, 0016, 0017, `.agents/rules/` (compiler, licensing, reverse-engineering, documentation) | project documents | decisions and rules | yes |
| S3 | `docs/research/01-viabilidade-por-plataforma.md` section 3.2 and `docs/research/03-catalogo-de-referencias.md` | project research notes; their claims are developer claims or inferences | what the catalogue allows per source | yes |
| S4 | `sp00nznet/psprecomp`, commit `14749c1f9a94`, files `docs/ARCHITECTURE.md`, `docs/RECOMPILER.md`, `docs/VFPU.md`, `docs/CONTAINERS.md` | MIT; the catalogue allows study, a port of a unit keeps its notice and is recorded (ADR-0016 section 2) | design reference only. No code, table or text is copied. Its statements are the claims of its author and are not verified against hardware | documents only; no source files read. A game-specific bring-up log in the same repository was not used |
| S5 | `Decompollaborate/rabbitizer`, commit `724a49a5b4dbfb99f1a9e6992e63964fd29c90c8`, version 1.16.2 | MIT; development-only dependency needs approval (`TASK-733`) | independent decoding oracle, executed. Its tables are not read, so that the oracle stays independent of ours | `README.md` and `Cargo.toml` only |
| S6 | Public manuals that the README of S5 lists for the base set, the Allegrex extensions, the floating-point unit and the vector unit (four documents on third-party hosts plus a web chapter) | unknown to me | would be the primary specification | **not reached and not read.** Their provenance and licence are unknown; see O-01 |
| S7 | PSPSDK (BSD-3-Clause), uOFW (MIT-style) | permissive | interface and behaviour facts for the loader and imports (ADR-0016) | **not read** for this document; planned for `TASK-742` |
| S8 | PPSSPP (GPL-2.0 or later) | copyleft | behaviour oracle, run as a separate program in EPIC-037; source never read | not read |
| S9 | `pspautotests` | no licence | local test runs only, never copied (EPIC-037) | not read |

`references/copyleft/` and every emulator source were not read. The provenance record required by `.agents/rules/licensing.md` goes into `docs/references.md` before the first table row is written (`TASK-732`), naming each source, its exact commit or edition and the rows it supports.

### 4.2 Classification

Each fact has one class: **DC** developer claim (stated by a project author, not verified here), **INF** inference, **HYP** hypothesis, **NS** not specified (no permitted source was read; never filled from memory). No fact below is a **verified fact**: no primary document was reached.

### 4.3 Facts used

| Id | Statement | Source | Class | Used in |
| --- | --- | --- | --- | --- |
| F-01 | The CPU is a 32-bit MIPS core with a floating-point unit (coprocessor 1) and a vector unit (coprocessor 2) that has prefix instructions | S1 section 1, S3, S4 | DC | 5, 6, 7 |
| F-02 | Branches and jumps execute the following instruction first; "likely" forms skip that instruction when the branch is not taken | S4 (`RECOMPILER`, `ARCHITECTURE`); S2 requires delay-slot tests | DC | 7, 10 |
| F-03 | The floating-point unit is single precision only and the 64-bit integer instructions are absent | S4 | DC | 5, 12 |
| F-04 | The integer set differs from the generic published MIPS32 manual in these groups: count leading bits, multiply-accumulate, extra minimum and maximum, bit and byte reversal, interrupt-control moves, a rotate encoded as an overloaded shift, and operand roles in the byte-shuffle group | S4 `ARCHITECTURE` | DC | 5 |
| F-05 | The vector unit has 128 single-precision registers addressed as eight 4x4 matrices; one 7-bit register field names a scalar, pair, triple, quad, row, column or matrix depending on other bits; the lane count comes from two non-adjacent encoding bits; three prefix instructions change the operands or the write mask of the next vector instruction | S4 `VFPU` | DC | 5, 6, 12 |
| F-06 | There is no TLB; addresses decode by their top bits to fixed regions, and each region has mirrors that differ in cache behaviour; main memory size differs by model | S3 (no TLB, 32 or 64 MB), S4 `ARCHITECTURE` | DC | 7, 11 |
| F-07 | A decrypted module is an ELF32 little-endian MIPS file, either a fixed-address executable or a relocatable module with its own `e_type` value; a module-information section lists exports and imports | S4 `CONTAINERS` | DC | 8 |
| F-08 | The system boundary is a set of library calls identified by numbers, called through import stubs | S2 ADR-0016 context | INF | 8, 10 |
| F-09 | A return through the return-address register ends a function; a jump through another register is a computed jump | S4 `RECOMPILER` | DC (adopted as a design rule, HYP until tested) | 9 |

Every other hardware statement, in particular encodings, exceptions, shift and division results, rounding, vector prefix lifetime and the numeric memory map, is **NS**.

### 4.4 How the tables are built and their origin recorded

1. Table data lives in checked-in Rust source files, one row per encoding, with the columns: mnemonic, match and mask, operand layout, flow flags, group, **source id** (a key into `docs/references.md`), **status** (`documented`, `oracle-agreed`, `exception`, `unverified`).
2. Route A (preferred): each row is written by the author from a primary document that the maintainer's provenance review clears (O-01). Route B (fallback if A is refused): a recorded port of the MIT tables of S4 under ADR-0016 section 2, with its notice, after an audit of the exact commit (O-02). The route is a maintainer decision; this design does not choose it.
3. Independence: the differential test against S5 (`TASK-733`) is only worth something if our tables do not derive from S5's. They shall not.
4. A test fails when a row has no source id, a duplicated key, or overlapping match patterns without a stated priority. A row with status `unverified` decodes but is refused by the emitter (section 10.6).
5. A word that matches no row is `Invalid`. A word in a recognised instruction family with no row yet is `Unrecognised { family }`. This distinction is adopted from S4: an invalid word is probably data and stops discovery on that path; an unrecognised word is code the kit cannot yet name, discovery goes on, the emitter refuses, and the coverage report counts it separately so that the number is not flattered.

## 5. Decoder (`reforgeon-mips`)

### 5.1 Interface (planned pseudocode)

```text
enum Isa { Allegrex }                       // #[non_exhaustive]; the only value now
fn decode(isa: Isa, word: u32) -> Decoded   // total: every u32 decodes, no panic, no allocation
enum Decoded { Insn(Instruction), Invalid { word }, Unrecognised { family, word } }
struct Instruction { op: Op, operands: Operands, flow: Flow }
fn encode(isa: Isa, insn: &Instruction) -> Option<u32>   // None for values that have no encoding
```

- `Op` has one variant per mnemonic. `Operands` is typed: general register index, floating-point register index, vector register (`index` 0..=127 plus a `shape`), immediate with its signedness, shift amount, branch offset, jump target field, coprocessor register, vector size and condition fields. No mnemonic or operand is ever a string.
- `Flow` says what the next-instruction rule is: `Sequential`, `Branch { likely }`, `Jump`, `JumpRegister { is_return }`, `Call`, `CallRegister`, `Trap`, with `has_delay_slot`. Target computation takes the instruction address: `target(pc)`.
- The decoder is stateless per word. Vector prefix state is not decoded; it belongs to the state (sections 6 and 7).

### 5.2 Groups and tasks

| Group | Content | Task | Sources of rows | Notes |
| --- | --- | --- | --- | --- |
| Base integer | loads, stores, arithmetic, logic, shifts, multiply and divide with the two result registers, branches, jumps, system call and break | `TASK-732` | S6 (O-01), F-04 | the base set is a published MIPS family set; the console's divergences are group extensions below |
| Console integer extensions | the F-04 groups | `TASK-734` | S6, F-04 | each divergence has its own pinning test |
| Floating-point unit | arithmetic, compare, convert, move and branch forms; single precision only (F-03) | `TASK-735` | S6 | compare and flag semantics are NS (O-05) |
| Vector unit | loads and stores, moves, arithmetic, conversions, matrix operations, the three prefix instructions, control moves and branches | `TASK-736` | S6, F-05 | demand-ordered; families without a row decode as `Unrecognised` |

### 5.3 Property tests (`TASK-737`)

- Every `u32` decodes without panic (exhaustive over the primary opcode and function fields, random over the rest).
- For every valid instruction, `decode(encode(i)) == i` and `encode(decode(w)) == w` for words that decode to an instruction whose fields are all significant. Words with ignored bits are listed in the exception list with the reason.

### 5.4 Differential test (`TASK-733`)

S5 is wired as a development-only dependency after maintainer approval (`.agents/rules/dependencies.md`: exact version, licence, build script and `unsafe` use recorded in the request; the crate wraps a C library, so its build needs the toolchain the project already uses). Random words and words generated from every table row are decoded by both; mnemonic and operands are compared after a documented mapping between the two vocabularies. A difference is a bug in a table, or a row of the exception list with a reason and a source. The list is reviewed with the delivery.

## 6. Semantics, written once (`reforgeon-mips`)

Each `Op` has a typed description with this shape:

| Part | Content |
| --- | --- |
| Reads and writes | registers and state fields, including the two multiply-result registers, the vector prefix state and control registers |
| Value | a small expression tree over 32-bit integers and 32-bit floats from a closed operator set whose integer operators are defined as wrapping, with explicit sign and zero extension and explicit shift-count rule per row |
| Memory | kind (load, store), width, signedness, address expression (base plus offset), partial-word forms |
| Control | none, conditional (expression, target, likely), jump, jump register, call |
| Faults | the faults the instruction can raise, from the set the kit can specify |

- The interpreter evaluates the description; the emitter prints it as C. They share it, so they cannot drift silently. They can share a mistake: equivalence between them shows consistency, not hardware truth. Hardware truth comes from table tests against the cited rows (this epic) and from the differential tests against the oracle emulator (EPIC-037).
- This description is internal to the MIPS family. It is not the shared intermediate representation that ADR-0015 rejects, and it makes no attempt to describe any other family.
- Where a description is not practical (vector corner cases, prefix interactions) the interpreter and emitter have hand-written code and a dedicated equivalence test (`TASK-741`, `TASK-747`).
- **Faults.** The architectural exception set of the console is NS (O-03). The kit models a fault as a typed outcome (`Fault { kind, pc }`) returned to the caller. A construct whose behaviour is NS returns `Fault::Unspecified(case_id)` and is listed in this document. The kit never continues with an approximation (compiler rule).

## 7. Interpreter and guest state (`reforgeon-interp`)

### 7.1 State and memory (`TASK-738`)

```text
struct GuestState {                 // planned
    gpr: [u32; 32],  hi: u32, lo: u32,  pc: u32,
    fpr: [u32; 32],  fcr31: u32,    // float bits are stored as u32; conversion is explicit
    vfpu: [u32; 128], vpfx: [Prefix; 3], vcontrol: [u32; N],   // N and layout: NS (O-06)
    fallback_insns: u64,            // counted for the compatibility record
}
trait Memory { fn read(&mut self, addr: u32, width: Width) -> Result<u32, MemFault>;
               fn write(&mut self, addr: u32, width: Width, value: u32) -> Result<(), MemFault>; }
trait Host   { fn syscall(&mut self, state: &mut GuestState, code: u32) -> HostResult; }
```

- Registers are 32 bits wide (F-01, F-03). The register zero is hardwired to zero by `step`, not by the caller.
- `Memory` is a trait so that the same interpreter serves the tests (a bounds-checked flat memory built from a region list with mirrors, `test-support`) and the run-time fallback (the runtime supplies its mapped memory). The kit needs no `unsafe` for either. The numeric map, mirrors and model sizes are NS (O-09); the test memory takes them as parameters, and no constant is baked into the kit.
- Access outside every region, a straddling access and an alignment violation return `MemFault`. Whether the console faults, wraps or tolerates a misaligned access is NS (O-03); until specified the interpreter faults.
- Byte order of guest memory is little-endian per F-07 (module header claim); an ordered `Width` read/write pair keeps the order out of every other module. Hosts of the first targets are little-endian; the generated C asserts it (section 11).

### 7.2 Execution (`TASK-739` to `TASK-741`)

- `step` executes one instruction; for a branch or jump it executes the branch and its delay slot as one unit, so `pc` never rests inside a slot and the outcome is deterministic (F-02). Likely forms skip the slot when not taken.
- A branch or jump inside a delay slot, a delay slot that raises a fault, and an interrupt arriving between branch and slot are NS (O-11). `step` returns `Fault::Unspecified` for the first; the other two do not arise (no interrupts are modelled).
- `run_block` runs until a control transfer leaves straight-line code or a bound of instructions is reached (a parameter; default 4096) and returns the next `pc`. It is the unit the runtime calls on a dispatch miss.
- Floating point (`TASK-740`) and vector (`TASK-741`): rounding, NaN, denormal handling, compare and flag behaviour, conversion rounding, control register layout, prefix lifetime and the precision of the vector transcendental operations are all NS (O-05, O-06). The interpreter implements a case only when its row cites a source; every other case returns `Fault::Unspecified(case_id)` and is listed in an open-case table appended to this document at delivery, as EPIC-036 section 15 requires. Host `f32` arithmetic is never assumed to equal the console's.
- Prefix handling: prefix state is part of `GuestState`. The consuming instruction applies the swizzle, negation, constant forcing and write mask that F-05 names, then the prefix is cleared. Which instructions consume or clear a prefix and what a pending prefix does to a non-vector instruction are NS (O-06).

## 8. Loader (`reforgeon-recomp::load_module`, `TASK-742`)

- **Input** is the decrypted module bytes (EPIC-035 delivers them; this crate never sees keys). **Output** is `LoadedModule`: owned segments with address, bytes, size in memory and permissions; entry address; exports and imports as numeric identifier plus stub address (names from the module are bounded, kept as opaque bytes for the report only and never emitted); the list of relocation targets; the chosen base.
- Per F-07 the file is ELF32 little-endian MIPS, fixed-address or relocatable. The kit reads it with its own bounds-checked reader (the analysis crate's reader is specific to the other processor and the kit shall not depend on it; O-15 records the duplication).
- Relocation types, how a relocatable module is based, how the module-information section lays out exports and imports, import-stub layout and the module's start convention are NS in the sources read (O-07); S7 is the planned source. Until a type is specified the loader refuses a module that uses it (`RF-MOD-006`), never skips it.
- Test (`TASK-742`): a synthetic relocatable module, built in the test by `ModuleBuilder`, loads at two bases and the interpreter produces the same state. Hostile cases: offsets and sizes beyond the file, overflowing sums, overlapping segments, relocation indices beyond the table, table counts beyond the limits, zero-size and huge segments.

## 9. Discovery (`reforgeon-recomp::discover`)

### 9.1 Algorithm (`TASK-743`, `TASK-744`)

1. Seeds: the entry address, exports, relocation targets, and code pointers found in data (a word that points into an executable segment, aligned, and referenced from a data or relocation site).
2. Work list: decode forward from each seed; follow direct branches and calls; split basic blocks at targets. A function ends at a return (F-09); a jump through another register is an `IndirectSite`.
3. Jump tables: recognise the compiler pattern of a bounds check, a scaled index, a table load and a register jump; read the table entries from data while each entry points into an executable segment, up to the table cap. The exact patterns are NS (O-12); they are derived from synthetic code produced by the project's own test-program toolchain, never from retail code, and each recognised pattern has a test and a "not recognised" negative test.
4. Import stubs are not functions; calls to them become import calls (section 10.5).
5. Every entry, jump-table target and relocation target is a dispatch candidate. Anything else stays unknown.

### 9.2 Result and coverage

```text
struct Discovery { functions, indirect_sites, unknown_regions, counts }
enum Targets { Proven(Vec<u32>), Unproven }          // an unproven site falls to the fallback at run time
struct CoverageReport { code_bytes, function_bytes, unknown_bytes, unrecognised_bytes,
                        functions, indirect_total, indirect_unproven }
```

- The analyser never invents code. Unknown stays unknown; at run time it is executed by the interpreter and counted.
- `coverage.json` (`schema_version` 1) holds aggregate numbers only: no address, no instruction word, no name. A per-function list stays inside the build directory as a private detail file the CLI may write; whether addresses of function entries may appear in agent-visible files is the policy question already open in SDD-020 (O-14).
- Coverage is a measurement, not a claim of correctness. A high share of function bytes says nothing about behaviour.

## 10. Emitter (`reforgeon-recomp::emit_c`)

### 10.1 Output shape (`TASK-745` to `TASK-748`)

- One C function per guest function, named from its address (`rf_f_<hex address>`), taking a pointer to the guest state and the entry address it was entered at. Names, comments and strings never contain text taken from the module; a comment may carry the address and a mnemonic taken from the kit's fixed table.
- Units: output is split into translation units bounded by function count and bytes (defaults in section 12), plus one unit with the dispatch table, one with the import stubs, and one header. Splitting keeps compile time and memory bounded.
- Everything is returned as `Vec<Unit { name, text }>`. The caller writes it under the build directory only (section 3).

### 10.2 Control flow and delay slots

- Intra-function control flow becomes labels and `goto`. A direct call to a known function becomes a C call; a direct transfer to another function's label goes through the dispatch (10.4).
- Delay slots use the standard duplication technique. The branch condition and the target are read into temporaries before the slot executes, so a slot that writes a register the branch reads cannot change the decision (F-02, S4 `RECOMPILER`). An ordinary branch or jump hoists the slot above the transfer; a likely branch executes the slot only on the taken path. A label on the instruction in a slot makes that instruction exist twice: once inside the sequence and once at its own address.
- A branch or jump inside a slot, and any construct NS in section 7.2, makes `emit_c` fail with `RF-RECOMP-002`, naming the address class and never emitting a guess.

### 10.3 Calls and returns

- A guest function returns the guest address at which control continues (`uint32_t`). A call site compares it with the expected return address: equal, continue inline; different, hand the address to the dispatch and propagate. This keeps non-standard returns correct without a shadow stack.
- Guest threads switch only inside system-call hooks. Because emitted code uses the host stack for nested calls, the runtime shall give each guest thread its own host stack or equivalent (O-10). The kit states the requirement; EPIC-037 owns the choice.

### 10.4 Dispatch table and fallback (`TASK-746`)

- The table maps a guest address to the function that contains it. A function that has dispatchable interior labels starts with a switch on the entry address that jumps to the label. A lookup miss calls `rf_hook_miss(state, pc)`, which the runtime implements by running the interpreter for one block and returning the next address, and which increments the fallback counters. Address normalisation (mirror folding) is done by the runtime before lookup (F-06).
- Rule from `.agents/rules/compiler.md`: the fallback share of executed instructions is reported with every compatibility record. A build that works only through the fallback is not a success.

### 10.5 Memory, system calls and imports (`TASK-748`)

- Memory access goes through inline helpers declared in the generated header and backed by the runtime: a fast path through a base pointer and mask, and a call to `rf_hook_bad_access` for anything the mapping refuses. The kit fixes names, widths and signatures; the mapping parameters are NS (O-09).
- A system-call instruction becomes `rf_hook_syscall(state, code)`. How the console encodes the call and its number is NS (O-08); the hook receives the raw code field and the runtime decodes it.
- An import call becomes a call through a generated thunk `rf_imp_<index>` that calls `rf_hook_import(state, nid)`. Unimplemented imports are listed by the runtime's report, never hidden.

### 10.6 Refusals

The emitter refuses with a typed error, and emits nothing for the function, when it meets an `Unrecognised` or `unverified` instruction, a `Fault::Unspecified` case, or a construct on the NS list. The function is then covered by the fallback and counted in the coverage report as unrecognised bytes.

### 10.7 Strict C and undefined behaviour (`TASK-750`)

- Target language level C11, compiled by the pinned clang with warnings as errors under strict flags; both are Proposed here and fixed with `TASK-749` (O-13).
- Undefined behaviour is avoided by construction: all integer arithmetic is on unsigned types with explicit conversions for signed semantics; shift counts are masked in C (whether the masked result equals the console's is the row's fact, not this design's); memory is accessed through `memcpy`-style helpers, never through casts of pointers; float and integer views are converted with bit-cast helpers.
- The generated header asserts a little-endian host with `_Static_assert` and rejects any other.

## 11. Runtime interface

The interface is the contract between the emitted code and EPIC-037's runtime crate; the runtime side is implemented there (`TASK-763`) and may need `unsafe` there, never in the kit.

| Item | Definition |
| --- | --- |
| State | `struct rf_cpu` with fixed-width fields in the order of `GuestState` plus a host pointer and the memory mapping fields. Its layout is emitted in the header with `_Static_assert` on size and offsets and as a layout descriptor that the runtime's Rust `repr(C)` mirror is tested against |
| Function | `uint32_t rf_f_<addr>(rf_cpu *c, uint32_t entry)` |
| Dispatch | `rf_dispatch(c, pc)`: table lookup, call, or `rf_hook_miss` |
| Hooks (provided by the runtime) | `rf_hook_miss`, `rf_hook_syscall`, `rf_hook_import`, `rf_hook_bad_access`, `rf_hook_fault` |
| Memory helpers | named widths for load and store, including the partial-word forms; signatures fixed here |
| Counters | instructions executed in the fallback, misses, bad accesses |

Versioning: the header carries an interface version number; a runtime built for another version refuses to link. A change to this table is a change to this document first.

## 12. Limits, hostile input and failure behaviour

All limits are policy defaults in a `Limits` struct that the caller may lower; they are not hardware facts. They are tuned by the benchmark of section 13.

| Input | Default limit | Behaviour when exceeded or malformed |
| --- | --- | --- |
| Module size | 64 MiB | `RF-MOD-004`, nothing loaded |
| Segments, imports, exports | 64; 65,536; 65,536 | `RF-MOD-004` naming the limit |
| Relocation entries | 4,194,304 | `RF-MOD-004` |
| Any offset, size, index or sum | checked against its container, overflow-checked | `RF-MOD-003` |
| Functions discovered | 1,048,576 | `RF-RECOMP-001`, no partial result |
| Jump-table entries (one table; all tables) | 4,096; 1,048,576 | the table is `Unproven`; discovery goes on; a counter is reported |
| Work-list length | 4,194,304 | `RF-RECOMP-001` |
| Emitted unit | 4 MiB of text and 2,000 functions | the unit is split; a single function above the bound is refused (`RF-RECOMP-002`) |
| Cancellation | checked per function | `RF-RECOMP-003`, no partial output returned |

- Every public function returns a typed error and never panics; the workspace lints deny `unwrap`, `expect`, `panic` and `todo`, and release builds keep overflow checks (EPIC-036 section 10).
- Emitted C never contains module text, and a failing step returns no partial units: a caller writes either all units of a successful call or nothing.
- Fuzz or property targets: `decode` (total), `load_module`, `discover` and `emit_c` on hostile synthetic modules, with the memory bound of each asserted.

## 13. Performance

Section 11 of EPIC-036 is the budget: analysis and emission of a 5 MB code section in under a minute and under 2 GB on the reference desktop, measured by a benchmark with a synthetic module of that size (`TASK-749` job, recorded in the delivery evidence). Discovery uses one bit per instruction word for "seen" and bounded vectors; emission streams units. Compile time of the emitted C is recorded, not budgeted. These numbers are not yet measured: no code exists.

## 14. `unsafe` position

None is expected, and none is allowed in the kit: all three crates carry `#![forbid(unsafe_code)]` through the workspace lint table (ADR-0006 rule 1 applies to the kit as to the current crates; the Proposed future-crate clause is not needed). The kit has no FFI, no executable memory and no raw guest memory: memory is a trait. The runtime crate that owns the mapped memory and calls the emitted C holds the only `unsafe` (EPIC-037). The development-only oracle dependency (S5) wraps C code, but it is a dependency, not project code (ADR-0006 rule 2). If a task finds that `unsafe` is needed in the kit, that is a stop condition of the epic (EPIC-036 section 17), not a design change made in code.

## 15. Shared by the MIPS family and specific to Allegrex

This section only marks where the Allegrex assumptions live, so that the processor of another MIPS console is not shut out. The maintainer wants an own PlayStation 2 engine in the future (decision D-053, recorded outside the documents read for this design); the path is open and no plan is approved. Nothing here designs that processor, promises reuse or adds an abstraction for it (YAGNI; ADR-0015).

| Part | Shared by the family (unchanged by a second instruction set) | Allegrex-specific |
| --- | --- | --- |
| Decoder | word-in, typed-instruction-out, `Invalid` versus `Unrecognised`, flow classification, the table row format and provenance rule | the rows, the F-04 groups, the floating-point and vector groups |
| Semantics | the description shape and the closed integer operators | floating-point and vector semantics, fault set |
| Interpreter | `step` with delay-slot pairing, `run_block`, the `Memory` and `Host` traits | state fields for the vector unit and prefixes, 32-bit register width |
| Loader | the bounds-checked ELF32 reading approach and the limits struct | module type, relocation rules, import and export layout |
| Discovery | the algorithm, coverage report and caps | jump-table patterns of the console's toolchain, import-stub shape |
| Emitter | delay-slot technique, return-address protocol, dispatch table, unit splitting, strict-C rules | vector and floating-point output, system-call encoding |
| Runtime interface | hook names and the layout-descriptor method | state field set, memory mapping parameters |

The only decision taken now is negative: Allegrex assumptions (register width, absent doubleword instructions, single-precision floating point, memory map) shall appear only in the modules of the right-hand column and in `Isa`-selected tables, not in the shared logic. Whether the state needs wider registers for another processor, and what else would change, is for that processor's own design.

## 16. Tasks, tests and open questions

### 16.1 Tasks and how each part is tested

| Task | Part | Section | Test |
| --- | --- | --- | --- |
| `TASK-730` | this document | all | reviewed before code starts; markdownlint, old-names and content checks |
| `TASK-731` | crate skeletons | 3, 14 | build; lint table; `forbid(unsafe_code)` present |
| `TASK-732` | base decoder | 5 | table tests for every row; row-metadata test (source id, key uniqueness) |
| `TASK-733` | oracle | 5.4 | differential test with a reviewed exception list |
| `TASK-734` | integer extensions | 5 | table tests; differential |
| `TASK-735` | floating-point decoder | 5 | table tests |
| `TASK-736` | vector decoder | 5 | table tests; `Unrecognised` accounting |
| `TASK-737` | totality and round trip | 5.3 | property tests |
| `TASK-738` | state and memory | 7.1 | bounds, mirrors, fault tests |
| `TASK-739` | integer interpreter | 7.2 | table tests with expected state, delay-slot matrix including the slot-writes-branch-register case |
| `TASK-740` | floating-point interpreter | 7.2 | table tests only for rows with a source; open-case table |
| `TASK-741` | vector interpreter | 7.2 | table tests; prefix tests |
| `TASK-742` | loader | 8 | two-base test; hostile set |
| `TASK-743` | direct discovery | 9 | exact function sets on synthetic modules |
| `TASK-744` | indirect discovery, coverage | 9.2 | tables found; unknown regions reported; negative patterns |
| `TASK-745` | integer emitter | 10.2, 10.3 | golden C; delay-slot cases |
| `TASK-746` | dispatch | 10.4 | every dispatchable label reachable; miss reaches the hook |
| `TASK-747` | floating-point and vector emitter | 10.6 | golden C; refusal tests |
| `TASK-748` | stubs, splitting | 10.5, 12 | units under the bound; no module text in output |
| `TASK-749` | equivalence | 10.7 | emitted C compiled by the pinned clang versus the interpreter on generated programs, exact state equality; a negative test proves the comparison can fail; dedicated CI job so the `--ignored` tests are never silently skipped |
| `TASK-750` | strict compile | 10.7 | warnings as errors; undefined-behaviour sanitiser on the equivalence programs |
| `TASK-751` | development command | 9.2, 12 | prints aggregate coverage; writes C only under the build directory |
| `TASK-752` | manual, maintainer | 9.2 | coverage numbers of an owned title recorded as numbers only |

### 16.2 Open questions and facts not specified

| Id | Question or missing fact | Needed by | Proposed way to close it |
| --- | --- | --- | --- |
| O-01 | May the manuals listed in S6 be used as specification? Their hosts are third-party and their provenance is unknown to me. I could not check them | `TASK-732` | maintainer and provenance review; the rows' source ids depend on it |
| O-02 | Table route A (written from primary documents) or B (recorded port of the MIT tables of S4)? | `TASK-732` | maintainer decision, with the commit audit if B |
| O-03 | Base instruction-set level of the CPU; the exception set; behaviour of misaligned access, signed overflow, divide by zero, shift-count rule, the multiply and divide result registers (all NS) | `TASK-732`, `TASK-739` | primary document per row; until then `Fault::Unspecified` |
| O-04 | Encodings of every row (NS by design: not copied, not from memory) | `TASK-732` to `TASK-736` | section 4.4 |
| O-05 | Floating-point rounding, NaN and denormal rules, compare and flag behaviour, control register (NS) | `TASK-735`, `TASK-740` | primary document; EPIC-037 differential test |
| O-06 | Vector unit: prefix lifetime and consumers, overlapping register shapes, control registers and their count, transcendental precision, rounding (NS) | `TASK-736`, `TASK-741` | primary document; EPIC-037 differential test |
| O-07 | Relocation types and rules, module layout for imports and exports, import-stub shape, start convention (NS) | `TASK-742` | S7 (PSPSDK, uOFW) to be read in `TASK-742` |
| O-08 | Encoding of a system call and its number (NS) | `TASK-748` | S7 |
| O-09 | Numeric memory map, mirror masks, scratchpad and VRAM ranges, model differences (F-06 gives only the shape) | `TASK-738` | S7; EPIC-037 `TASK-762` |
| O-10 | Guest threads on the host stack (section 10.3): one host stack per guest thread, or another design | EPIC-037 `TASK-763` | decision in SDD-080 before the emitter is final |
| O-11 | Branch in a delay slot, fault in a slot, label in a slot (NS) | `TASK-739`, `TASK-745` | refuse now; specify when a source exists |
| O-12 | Jump-table patterns of the console's compilers (NS) | `TASK-744` | derive from the project's own test-program toolchain (EPIC-037 `TASK-761`) |
| O-13 | C language level, strict flags, sanitiser set, pinned clang version on the Linux CI image | `TASK-749`, `TASK-750` | decide with the equivalence job; Proposed C11 |
| O-14 | May addresses of function entries appear in agent-visible files? (same question as SDD-020 O-6) | `TASK-744`, `TASK-751` | policy decision; default is aggregates only |
| O-15 | The kit and the analysis crate each read ELF32; a shared reader would couple the layers | `TASK-742` | accept the duplication now; revisit after delivery 2 |
| O-16 | Mapping of kit errors to exit codes of the CLI command | `TASK-751` | SDD-000 owner |
| O-17 | Cost of the fallback bridge between the C state and `GuestState` (copy in and out per block) | EPIC-037 `TASK-763` | measure; the layout descriptor allows sharing the layout later |

## Appendix A. Names proposed for SDD-000 (not yet in SDD-000)

These are Proposed. SDD-000 has one editor at the moment and is not changed by this task.

| Kind | Name | Meaning |
| --- | --- | --- |
| Crates | `reforgeon-mips`, `reforgeon-interp`, `reforgeon-recomp` | section 3 (add to the planned-crates table of SDD-000 section 13) |
| Types | `Isa` (`Allegrex`), `Decoded`, `Instruction`, `Op`, `Operands`, `Flow`, `GuestState`, `Memory`, `Host`, `Width`, `MemFault`, `Fault`, `LoadedModule`, `Discovery`, `Targets`, `CoverageReport`, `Limits`, `Unit` | sections 5 to 10 |
| Functions | `reforgeon_mips::{decode, encode}`, `reforgeon_interp::{step, run_block}`, `reforgeon_recomp::{load_module, discover, emit_c}` | EPIC-036 section 7 |
| Error codes | `RF-MOD-001` not a module of a supported kind; `RF-MOD-002` unsupported module kind or machine; `RF-MOD-003` malformed header or table; `RF-MOD-004` limit exceeded or range outside its container; `RF-MOD-005` no executable segment; `RF-MOD-006` relocation type not specified | section 8, 12 |
| Error codes | `RF-RECOMP-001` discovery limit exceeded; `RF-RECOMP-002` unsupported construct refused by the emitter; `RF-RECOMP-003` cancelled | sections 9, 10, 12 |
| Stored file | `coverage.json` with `schema_version`; fields in section 9.2, aggregates only | EPIC-036 section 7 |
| Generated C | prefix `rf_`; `rf_cpu`, `rf_f_<hex address>`, `rf_imp_<index>`, `rf_dispatch`, hooks `rf_hook_miss`, `rf_hook_syscall`, `rf_hook_import`, `rf_hook_bad_access`, `rf_hook_fault`; interface version constant | section 11 |
| Concepts | `Unrecognised` versus `Invalid` decode results; fallback counters named `fallback_insns` and misses | sections 4.4, 7.1, 10.4 |

Other documents that name SDD-070 or the epic and may need a line when this document is accepted (not changed here): the SDD list in `docs/README.md`, which says `sdds/010` to `050`; the planned-crates table in SDD-000 section 13; `docs/references.md` (the provenance record of section 4.1).

## References

- [EPIC-036](../plans/036-mips-recompilation-kit.md), [EPIC-037](../plans/037-psp-runtime-and-host.md), [EPIC-035](../plans/035-psp-disc-identity-and-decryption.md)
- [ADR-0006](../adrs/0006-unsafe-policy.md), [ADR-0013](../adrs/0013-gpl-licence-and-native-engine.md), [ADR-0015](../adrs/0015-universal-platform-direction.md), [ADR-0016](../adrs/0016-psp-runtime-and-user-keys.md), [ADR-0017](../adrs/0017-c-code-in-the-new-runtime.md)
- [SDD-000](000-shared-definitions.md), [SDD-020](020-analysis.md)
- [`../references.md`](../references.md), [`../research/03-catalogo-de-referencias.md`](../research/03-catalogo-de-referencias.md)
