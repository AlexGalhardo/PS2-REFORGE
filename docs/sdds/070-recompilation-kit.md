# SDD-070: MIPS recompilation kit (`reforgeon-mips`, `reforgeon-interp`, `reforgeon-recomp`)

## Summary

- Status: Proposed. Nothing in this document is implemented; every interface is planned. It is the design record of EPIC-036 (`TASK-730`) and shall be reviewed before any code of the epic starts.
- The kit decodes MIPS machine code into typed instructions, describes each instruction's effect once, interprets it, loads a guest module, discovers its functions and emits C source plus a dispatch table for the pinned compiler (ADR-0017). The first instruction set is Allegrex, the PlayStation Portable CPU.
- Three crates, all with `unsafe` forbidden, no file access and no dependency on other workspace crates: `reforgeon-mips` (decoder and semantics), `reforgeon-interp` (state, memory trait, interpreter), `reforgeon-recomp` (loader, discovery, emitter).
- The permitted sources read so far say little about the hardware. Section 4 gives each fact a source and a class. Everything else is **not specified**: the kit refuses it and section 16 lists it. Nothing is written from memory or copied from a source.
- The only guest control state is the program counter. Host call frames hold no guest state, so emitted code can leave and re-enter at any block (section 10).
- Approving this document lets few tasks start. The tables, and everything built on them, wait for maintainer decisions and sources (section 16.1).
- Appendix A proposes the shared names; [SDD-000](000-shared-definitions.md) holds the accepted ones.

## 1. Purpose and scope

### 1.1 Purpose

Provide the translation half for a console whose CPU is of the MIPS family: pure functions with exactly checkable results, testable without a runtime, a GPU or a real game ([EPIC-036](../plans/036-mips-recompilation-kit.md), section 3). The runtime side (system services, memory mapping, threads) is EPIC-037. This document fixes the interface between the two.

### 1.2 In scope

- Decoder with typed operands for the base integer set, the console's integer extensions, the floating-point unit and the vector unit including prefix instructions.
- Typed semantic description of each instruction; the interpreter; guest state and a memory trait.
- Module loader, function and jump-table discovery with a coverage report, C emitter, dispatch table, fallback hook, strict-compile and equivalence checks.

### 1.3 Out of scope

- System services, graphics, audio, threads, decryption (EPIC-035, EPIC-037 and EPIC-038).
- The PlayStation 2 main processor and any change to `reforgeon-analysis` or to the PlayStation 2 engine.
- A back-end without an external compiler; optimisation passes beyond readable, correct C.
- **Not covered:** interrupts, DMA, cache effects, CPU timing, overlays, code loaded or changed while the program runs, and more than one emitted module in one program (section 10.6; O-19, O-20).

## 2. Requirements covered

| Source | Obligation | Section |
| --- | --- | --- |
| ADR-0015 layer "recompilation kit" | Decoders, discovery, emitter and fallback interpreter for the MIPS family; no intermediate representation shared by every instruction set | 3, 6, 15 |
| ADR-0017 | The generator is Rust; generated game code is C, built by the pinned clang and never committed; no hand-written C | 3, 10.8 |
| ADR-0006 | `unsafe` policy; policy for generated code (rule 4) | 10.8, 14 |
| ADR-0001, ADR-0013, ADR-0016 section 2, licensing rule | Sources, provenance, restricted reading of copyleft code | 4 |
| `.agents/rules/compiler.md` | Tests per instruction (registers, endianness, overflow, sign extension, delay slots, alignment, floating point, vectors); explicit "not covered"; fallback share reported; unsupported constructs fail loudly | 1.3, 5 to 13 |
| EPIC-036 sections 8 to 12 | Tasks `TASK-731` to `TASK-752`, security, performance, other targets | 10 to 13, 16 |

## 3. Design overview

```text
decrypted module bytes (EPIC-035)
        |
        v
  reforgeon-recomp::load_module  --->  LoadedModule (one base; segments, entry, imports, exports, relocation targets)
        |
        v
  reforgeon-recomp::discover     --->  Discovery (blocks, functions, indirect sites, coverage)
        |
        v
  reforgeon-recomp::emit_c       --->  Emission (C units, dispatch addresses, translated ranges, refusals, layout)
                                       (the caller writes the units under the build directory)

  reforgeon-interp::{step, run_block} executes the same descriptions. It is the reference
  of the equivalence tests and, at run time, the fallback for a dispatch miss.
```

| Crate | Content | Workspace dependencies |
| --- | --- | --- |
| `reforgeon-mips` | `Isa`, `Instruction`, `decode`, `encode`, operand and flow types, the semantic description, table data with its origin | none |
| `reforgeon-interp` | `GuestState`, `Memory` trait, `step`, `run_block`, test memory (feature `test-support`) | `reforgeon-mips` |
| `reforgeon-recomp` | loader, discovery, emitter, `CoverageReport`, test builders (feature `test-support`) | `reforgeon-mips`; `reforgeon-interp` for tests only |

Rules:

- No kit crate depends on `reforgeon-core`, `reforgeon-analysis` or a runtime crate. Other dependencies come only from the allow-list (`thiserror`, `serde` for the report, `proptest` and `tempfile` for tests). The oracle of section 5.4 needs its own approval.
- Kit library code never reads or writes a file and never starts a process, and no function takes a path. Keeping the output inside the build directory is the caller's duty (`TASK-751`). Only the tests of `TASK-749` and `TASK-750` start processes: the pinned clang and the programs it builds.
- No kit code contains per-game logic. A game appears only as input bytes.
- The emitter prints all generated C, including the header and its helpers, from Rust data and code. No `.c` or `.h` file is checked in, and no C source is stored in the repository under another file type. O-18 asks about two edge cases: expected text in emitter tests and the generated test driver.
- Tests build every guest program from instruction values they create themselves or through the kit's assembler helpers. No game data enters a test, a log or a prompt.

### 3.1 Public functions (planned pseudocode)

```text
type Cancel<'a> = &'a dyn Fn() -> bool
fn load_module(bytes: &[u8], base: Base, limits: &RecompLimits, cancel: Cancel) -> Result<LoadedModule, RecompError>
enum Base { FromFile, At(u32) }             // a choice that does not fit the module kind: RF-RECOMP-002
fn discover(module: LoadedModule, limits: &RecompLimits, cancel: Cancel) -> Result<Discovery, RecompError>
fn emit_c(found: &Discovery, limits: &RecompLimits, cancel: Cancel) -> Result<Emission, RecompError>
struct Emission { units: Vec<Unit>, dispatch: Vec<u32>, translated: Vec<Range<u32>>,
                  refusals: Vec<Refusal>, layout: LayoutDescriptor, coverage: CoverageReport }
struct Unit { name: String, text: String }
struct Refusal { function: u32, pc: u32, reason }
```

- `Discovery` owns the `LoadedModule` it was made from, so `emit_c` can never use a different one.
- `LayoutDescriptor` is data for the runtime: interface version, load base, the name, type, offset and size of every `rf_cpu` field, which of them are guest fields, and the import list (index, library index, number, stub address).
- `RecompError::code()` returns the stable code as text, like the errors of the existing library crates. `HasErrorCode` lives in `reforgeon-core`, so the kit does not implement it.
- **Determinism.** The same input, base, limits and kit version give byte-identical output. Every list is in address order. No unordered map, time, path or random value affects the output. Tests run each stage twice and also give discovery its roots in several orders.

## 4. Sources, provenance and the facts this design uses

### 4.1 Sources

The external sources that were read were consulted on or before 2026-11-28, the date of the first version of this document.

| Id | Source | Licence position | Kind of use here | Read for this document |
| --- | --- | --- | --- | --- |
| S1 | `docs/plans/036-mips-recompilation-kit.md` | project document | requirements; not hardware evidence | yes |
| S2 | ADR-0001, 0006, 0013, 0015, 0016, 0017 and `.agents/rules/` | project documents | decisions and rules; facts that ADR-0016 labels as inferences | yes |
| S3 | `docs/research/01-viabilidade-por-plataforma.md` section 3.2 and `docs/research/03-catalogo-de-referencias.md` | project research notes; claims of other projects or inferences | what the catalogue allows per source; low-confidence facts | yes |
| S4 | `sp00nznet/psprecomp`, abbreviated commit `14749c1f9a94`, files `docs/ARCHITECTURE.md`, `docs/RECOMPILER.md`, `docs/VFPU.md`, `docs/CONTAINERS.md` | MIT; the catalogue allows study. A ported unit keeps its notice and is recorded (ADR-0016 section 2) | design reference only; no code, table or text is copied. Its statements are its author's claims; their origin is unknown and they were not checked on hardware | those four documents only; no source file |
| S5 | `Decompollaborate/rabbitizer`, commit `724a49a5b4dbfb99f1a9e6992e63964fd29c90c8`, version 1.16.2 | MIT; a development-only dependency needs approval (`TASK-733`) | independent decoder that the tests run. Its code and tables are never read | `README.md` and `Cargo.toml` only |
| S6 | The instruction-set manuals listed in the README of S5: four documents on third-party hosts and one web chapter | **unknown** | candidate primary specification | **no** (O-01) |
| S7 | PSPSDK (BSD-3-Clause), uOFW (MIT-style) | permissive (ADR-0016) | interface and behaviour facts for the loader and imports | **no**; planned for `TASK-742` and `TASK-748` |
| S8 | PPSSPP (GPL-2.0 or later) | copyleft | oracle run as a separate program in EPIC-037 | no |
| S9 | `pspautotests` | no licence | local test runs only, never copied (EPIC-037) | no |

`references/copyleft/` and emulator source were not read. Before the first table row is written, `docs/references.md` shall list each source of the rows: title, edition or full 40-character commit, host, date consulted, licence position, how it was used and which rows it supports. That file is outside the file scope of EPIC-036, so the edit needs its own task. An abbreviated commit is enough to study a source, never to port it.

### 4.2 Classification

Each fact has one class: **DC** developer claim (stated by a project author, not checked here), **INF** inference, **HYP** hypothesis, **NS** not specified (no permitted source that was read supports it; never filled from memory). Nothing here is a verified fact, because no primary document was read. Confidence in DC and INF facts is low. They shape the design, but never make a table row executable.

### 4.3 Facts used

| Id | Statement | Source | Class | Used in |
| --- | --- | --- | --- | --- |
| F-01 | The CPU is a 32-bit MIPS core with a floating-point unit (coprocessor 1) and a vector unit (coprocessor 2) that has prefix instructions | S4; S3 for the 32-bit core and the vector unit | DC | 5, 6, 7 |
| F-02 | A branch or jump executes the following instruction first; a "likely" form skips it when the branch is not taken | S4 (`RECOMPILER`, `ARCHITECTURE`) | DC | 7, 10 |
| F-03 | The floating-point unit is single precision only and the 64-bit integer instructions are absent | S4 | DC | 5, 7 |
| F-04 | The integer set differs from the generic published MIPS32 manual in these groups: count leading bits, multiply-accumulate, extra minimum and maximum, bit and byte reversal, interrupt-control moves, a rotate encoded as an overloaded shift, and operand roles in the byte-shuffle group | S4 (`ARCHITECTURE`) | DC | 5 |
| F-05 | The vector unit has 128 single-precision registers addressed as eight 4x4 matrices. One 7-bit register field names a scalar, pair, triple, quad, row, column or matrix, depending on other bits. The lane count comes from two non-adjacent encoding bits. Three prefix instructions change the operands or the write mask of the next vector instruction | S4 (`VFPU`) | DC | 5, 6, 7 |
| F-06 | There is no TLB. Addresses decode by their top bits to fixed regions, and each region has mirrors that differ in cache behaviour. Main memory is 32 or 64 MB; which console has which size is NS here | S2 and S3 (no TLB), S3 (sizes), S4 `ARCHITECTURE` (regions and mirrors) | INF (no TLB, sizes); DC (regions and mirrors) | 7, 10, 11 |
| F-07 | A decrypted module is an ELF32 little-endian MIPS file, either a fixed-address executable or a relocatable module with its own `e_type` value. A module-information section lists exports and imports | S4 (`CONTAINERS`) | DC | 8 |
| F-08 | The system boundary is a set of library calls identified by numbers | S2 (ADR-0016 context), S3 | INF | 8, 10 |
| F-09 | A jump through the return-address register is a return; a jump through another register is a computed jump | S4 (`RECOMPILER`) | DC; used only to label indirect sites. No emitted behaviour depends on it | 9 |
| F-10 | Guest memory is little-endian | inferred from F-07 | INF | 7, 10 |
| F-11 | An instruction entered at its own address runs as an ordinary instruction, even when it is also the slot of the branch before it | inferred from F-02: that branch was not executed | INF | 7, 10 |
| F-12 | A branch or jump takes its condition and target from the register values before its slot runs | S4 (`RECOMPILER`) | DC; the rows' semantics sources must confirm it | 7, 10 |

Every other hardware statement is **NS**. That includes encodings, register counts and special registers, the zero register, link values, exceptions, shift, multiply and divide results, rounding, prefix lifetime, system calls, import stubs, relocation rules and the numeric memory map. Instruction classes named in the tasks only divide the work. They do not claim that the console has those instructions.

### 4.4 How the tables are built and their origin recorded

1. Table data lives in checked-in Rust source, one row per encoding: mnemonic, match and mask, operand layout, flow class, group, **encoding source**, optional **semantics source** (both are keys into `docs/references.md` plus the place in the source) and **oracle result** (`not-run`, `agrees`, `reviewed-exception`).
2. The maintainer chooses where the encodings come from. This document does not choose, and no row is written before that decision. **Route A:** rows are written from primary documents cleared by the maintainer's provenance review (O-01). **Route B:** a recorded port of the MIT tables of S4 (O-02). Route B needs an approved task that follows ADR-0013 section 4 and names each file and its full commit. It also needs a per-file audit of notices and ancestry (including any copyleft origin), the kept notices, a change notice, a provenance record, and proof that the tables do not derive from S5.
3. The oracle never supplies or corrects a row. After a difference, the cited source is checked again; if it does not settle the question, the row is not executable. If our rows and S5 share a manual, agreement cannot reveal an error in that manual, so the delivery lists the sources they are known to share. If our rows derived from S5, the differential test would prove nothing.
4. **A row is executable** only when it has both sources, its oracle result is not `not-run`, and its description is complete. One function in `reforgeon-mips` decides this for both the interpreter and the emitter. A row that is not executable still decodes, but the interpreter stops with `Fault::Unspecified` and the emitter refuses the function (section 10.7).
5. Tests fail for a missing encoding source, a duplicate key or an overlap without a stated priority. If the source does not say how the fixed or ignored bits of an encoding behave, only the documented values match.
6. A word that matches no row or family is `Invalid`. This says only that the kit does not know the word, not what the console does with it. A word that matches a family pattern but no row is `Unrecognised { family }`. That pattern also needs an encoding source. Neither is executable, and both end the path being decoded: an unknown word could be a branch.

## 5. Decoder (`reforgeon-mips`)

### 5.1 Interface (planned pseudocode)

```text
#[non_exhaustive] enum Isa { Allegrex }     // the only value now
fn decode(isa: Isa, word: u32) -> Decoded   // total: every u32, no panic, no allocation
enum Decoded { Insn(Instruction), Invalid { word }, Unrecognised { family, word } }
struct Instruction { op, operands }         // private fields; a checked constructor refuses values with no encoding
fn encode(isa: Isa, insn: &Instruction) -> Option<u32>   // None if this Isa has no encoding for it
fn flow(insn: &Instruction) -> Flow         // read from the row, never stored a second time
```

- `Op` has one variant per mnemonic. Operands are typed by role: a register file with a checked index, vector registers with a shape (F-05), immediates with a signedness, shift amounts, branch offsets, jump fields, control registers, sizes and conditions. No operand is a string, and mnemonics for display come from a fixed table.
- `Flow` is `Sequential`, `Branch { likely, link }`, `Jump { link }`, `JumpRegister { link, is_return }`, `SystemCall` or `Trap`, plus `has_delay_slot`. Target and link values come from the cited description, as wrapping expressions of the instruction address. `is_return` follows F-09 and only labels sites.
- Decoding has no state. Vector prefix state belongs to `GuestState`.

### 5.2 Groups and tasks

| Group | Candidate content (the sources decide) | Task |
| --- | --- | --- |
| Base integer | loads, stores, arithmetic, logic, shifts, multiply, divide, branches, jumps, system call and trap | `TASK-732` |
| Console integer extensions | the F-04 groups, each with a test that pins its difference | `TASK-734` |
| Floating-point unit | single-precision arithmetic, moves, compares, conversions and branches (F-03) | `TASK-735` |
| Vector unit | loads, stores, arithmetic, conversions, matrix operations, control, branches and the three prefix instructions (F-05) | `TASK-736` |

A test counts rows and executable rows per group, and the delivery reports both counts. A group is called complete only when a source lists everything in it.

### 5.3 Property tests (`TASK-737`)

- No `u32` causes a panic. The test covers every value of the bits that select a row in the primary and function fields, plus random values in all other bits.
- `decode(encode(i)) == i` for every valid instruction `i`. `encode(decode(w)) == w` for every valid word, except for bits that the row's source says are ignored. Those bits are compared as zero.

### 5.4 Differential test (`TASK-733`)

- **Approval.** The dependency request covers purpose, alternatives, licence, maintenance, size, build script and `unsafe` use. It pins the exact crate version and its `Cargo.lock` checksum, and ties them to the source commit. It also names the C compiler that the wrapped library needs on each CI system. No code is written against the crate before approval.
- **Inputs.** A fixed seed, printed on failure, generates random words. More words come from each row: all fixed bits, with the lowest, the highest and random values of each operand field.
- **Comparison.** Validity, mnemonic and every operand are compared through a reviewed map between the two vocabularies. If the crate has no typed operands, the request says how its output is parsed. If one side accepts a word and the other does not, that is a difference. When the oracle accepts a word that the kit calls `Invalid` or `Unrecognised`, the report counts it as a coverage gap for its group, and it never passes as agreement. A group is not delivered until each of its gaps is closed or is on the exception list.
- **Exceptions.** Each entry names one mask and match, the exact difference, the reason and its source (or "unsettled, not executable"). An entry that matches nothing fails the test. A negative test proves that a changed row is found. The list is reviewed with the delivery.
- **Limit.** Agreement is about decoding only. It says nothing about what an instruction does.

## 6. Semantics, written once (`reforgeon-mips`)

Each executable `Op` has one typed description that the interpreter evaluates and the emitter prints:

| Part | Content |
| --- | --- |
| Operands | registers and state fields read and written |
| Guards | conditions on operand values, evaluated first. Each leads to a sourced result or to `Unspecified(case)` |
| Value | a small expression tree over 32-bit patterns, built from the operators below |
| Memory | load or store, width, extension, address expression, and any partial-word or multi-word form |
| Control | none, or a condition, a target and a link value |

**Order.** Read all operands, evaluate the guards, check every memory access, load, compute, then write. If any step stops, the instruction has written nothing. A multi-word access is checked as a whole before its first write. A description that writes the same register twice is refused unless its source gives the order.

**Integer operators.** These are the project's own definitions of arithmetic, not claims about the console. The semantics source decides which of them a row uses.

| Operators | Definition |
| --- | --- |
| constant, add, subtract, and, or, xor, not | modulo 2^32 |
| left shift, logical and arithmetic right shift, rotate right | the count is 0 to 31. A constant count is checked when the description is built. A variable count needs an explicit step, stated by the row's source, that brings it into that range |
| signed and unsigned comparison, equality, select | comparisons give 0 or 1. Select evaluates both values, so neither may stop |
| zero and sign extension from 8 or 16 bits, constant bit-field extract and insert, constant bit or byte permutation, count leading zeros (32 for zero) | exact integer results |
| signed and unsigned 32x32 multiply; 64-bit add and subtract | 64-bit values are pairs of 32-bit words, modulo 2^64 |
| signed and unsigned quotient and remainder, rounded toward zero | defined only for a non-zero divisor and, when signed, not for the minimum value divided by -1. A guard handles every other input before the operator runs |

**Floating point.** Values are 32-bit patterns. No floating-point operator is defined yet, because rounding, NaN, denormal, compare, conversion and flag behaviour are NS (O-05, O-06). Before `TASK-740` or `TASK-741` uses an operator, this document shall define it as an exact function on bit patterns and cite its source. An operator may not depend on the host's NaN payloads, rounding or flush modes, fused operations, extra precision or math library. Copying a bit pattern needs no floating-point operator.

**Independence.** Equivalence tests compare two users of the same decoder and descriptions, so they cannot find an error in what both share. Therefore:

- The operators are implemented twice, in Rust and in printed C, and neither version is generated from the other. Both run the same fixed cases, whose results come from the definitions above.
- Every executable row has fixed vectors (inputs and full expected results) written from the cited semantics source, with the place in the source. Neither side may generate or correct an expected result. The same vectors run on the interpreter and on compiled C.
- The interpreter and the emitter each have their own code for control flow, delay slots and stops. Where a description is not practical (vector corner cases), each side has its own code and a dedicated equivalence test (`TASK-741`, `TASK-747`). Such an instruction needs a semantics source and fixed vectors too.
- A mutation test changes each operator and each kind of description field (source, destination, width, extension, condition, target). At least one fixed vector must fail for each change.

These tests check the kit against its cited sources, not against hardware. EPIC-037's differential runs compare behaviour with the oracle emulator. That is not hardware evidence either, and it does not replace a semantics source.

**Unspecified cases.** There are two kinds:

- **Static:** a missing semantics source, or a delay-slot case of section 7.2. The interpreter stops before any effect and the emitter refuses the function.
- **Dynamic:** only some operand values are unspecified, for example an unaligned address, a zero divisor or a signed overflow whose result the source does not give. The description has a guard. The interpreter and the emitted code stop before any effect, with the same `Unspecified(case)`. The function can still be emitted.

Each case has a stable number in one Rust table. At delivery, this document gains a table of the open cases (EPIC-036 section 15). The description serves only the MIPS family and describes no other family (ADR-0015).

## 7. Interpreter and guest state (`reforgeon-interp`)

### 7.1 State and memory (`TASK-738`)

```text
struct GuestState { pc, general registers, multiply results, floating-point registers and control,
                    vector registers: [u32; 128], vector prefix state, vector control registers }
trait Memory {
    fn fetch(&mut self, addr: u32) -> Result<u32, MemFault>;
    fn check(&self, addr: u32, len: u32, access: Access) -> Result<(), MemFault>;   // Read or Write
    fn read(&mut self, addr: u32, width: Width) -> Result<u32, MemFault>;           // 1, 2 or 4 bytes, zero-extended
    fn write(&mut self, addr: u32, width: Width, value: u32) -> Result<(), MemFault>; // the low bytes of value
}
enum MemFault { Unmapped, NotExecutable, ReadOnly, TranslatedCode }
```

- F-05 gives 128 vector registers and three prefix instructions. The other register counts, special registers (including any that reads as zero), multiply results, control registers and the format of the prefix state are NS (O-03, O-05, O-06). The type gains each field only when its source is recorded. Registers are 32 bits wide, and floating-point values are stored as bit patterns (F-01, F-03).
- Memory is a list of regions: guest base, size, backing bytes, permissions and a map of translated code words. A mirror is another region over the same bytes and the same map. The whole access must lie inside one region, and the checks cannot overflow. Memory is little-endian (F-10). The test memory takes its regions as parameters; the kit contains no address or size of the console (O-09).
- A successful `check` guarantees that the same access then succeeds. `fetch` needs an aligned address and an executable region. The description's guard handles data alignment. Without a source, an unaligned data access is a dynamic unspecified case, and an unaligned instruction address stops with `Fault::Unspecified`.
- A write that touches a translated word stops with `TranslatedCode` before it changes memory (section 10.6). In equivalence tests, the interpreter and the emitted program use the same map.

### 7.2 Execution (`TASK-739` to `TASK-741`)

```text
fn step(isa, state: &mut GuestState, mem: &mut dyn Memory) -> Result<StepDone, Fault>
fn run_block(isa, state, mem, max: u32, boundary: &dyn Fn(u32) -> bool) -> BlockResult
struct StepDone { retired: u32, transfer: bool, syscall: Option<u32> }   // the raw code field
struct BlockResult { retired: u32, end: Next | SystemCall(u32) | Budget | Fault(Fault) }
struct Fault { kind, pc: u32, in_slot: bool, address: Option<u32> }
enum FaultKind { Memory(MemFault), Invalid, Unrecognised, Unspecified(case) }
```

- **Pairs.** `step` executes one instruction, or a branch or jump together with its delay slot, so `pc` never rests in a slot. It computes the condition, target and link value from the state before the pair, runs the slot, and then writes the link value and `pc`. A not-taken likely branch skips the slot (F-02). `retired` counts executed instructions. A skipped slot is not counted.
- **Refused pairs.** These pairs are static unspecified cases (O-11), and neither half runs: the slot holds a branch, jump, system call or trap; the slot cannot be fetched, or it is `Invalid`, `Unrecognised` or a row that is not executable; the slot writes a register that the branch or jump reads, until that instruction's semantics source confirms F-12; the slot of a linking instruction reads or writes the link register; the target register of a jump is also its link register; or a conditional branch links and its source does not say what happens when it is not taken. If a source settles a case, this document and the tests change first. An instruction entered at its own address is not refused just because it is also a slot (F-11).
- **Faults.** A fault ends the run and is never delivered to the guest, because the console's exception model is NS (O-03). The stopped instruction or pair has written nothing: neither register, memory nor link value. Instructions that finished before it stay done. `pc` is the address of the stopped instruction. For a fault in a slot, `pc` is the address of the branch and `in_slot` is true. This is a rule for tests and reports, not a claim about the console. Interrupts are not modelled.
- **System calls.** A system call counts as retired. It returns its raw code field, with `pc` at the resume address given by the row's source. The caller performs the call, so the interpreter needs no callback.
- **`run_block`** runs until a transfer, a system call, a fault or `max` instructions, or until it reaches an address where `boundary` is true, after at least one retired instruction. `boundary` is true for dispatchable addresses and import stubs, so the fallback does not run past them. If the next instruction or pair does not fit in `max`, it does not start. `Budget` with zero retired instructions is therefore possible only when `max` is 0 or 1.
- **Vector prefixes.** F-05 says that a prefix affects the next vector instruction. Prefix encodings, effects, lifetime, and which instructions use or clear a prefix are NS (O-06). Prefix instructions, and every vector instruction whose result a prefix could change, stay not executable until this is specified. Prefix state is never cleared or ignored by assumption.

## 8. Loader (`reforgeon-recomp::load_module`, `TASK-742`)

- **Input:** decrypted module bytes. EPIC-035 delivers them, and this crate never sees keys. **Output:** `LoadedModule` with owned segments (address, bytes after relocation, size in memory, permissions), the entry address, exports, imports (library index, number and stub address), relocation targets that point into the module, and the base. Names from the module are kept as bounded bytes. They are never used in C, file names or log messages.
- **Format.** F-07 says that a module is an ELF32 little-endian MIPS file, fixed or relocatable. The kit has its own bounds-checked reader, because the reader of `reforgeon-analysis` targets another processor and the kit may not depend on that crate (O-15).
- **Not specified.** The values that identify a module, relocation types and their order, how the base is applied, module information, import stubs and the start convention are NS (O-07). S7 is the planned source. Before any loader code, each fact used is added to section 4.3 with its file, full commit and class, and that change is reviewed. An unknown relocation type refuses the module (`RF-RECOMP-006`) and is never skipped. Imports and exports that cannot be read also refuse it (`RF-RECOMP-003`).
- **Checks.** Every offset, size, count, index and sum is checked for overflow and against its container before anything is read or allocated. The end of a guest range is kept as a 64-bit value, so a range that ends at 2^32 does not wrap. Segments may not overlap, and their size in memory, including zero-filled bytes, has a limit. Relocations apply to a copy. Each one is checked for its full width and stays inside its segment, and any failure discards the copy.
- **Two-base test.** `ModuleBuilder` (feature `test-support`) builds a synthetic relocatable module from instructions and relocations that have sources. It is loaded at two bases in separate memories, run with the same inputs, and compared as follows:
  - Registers, memory words and stop fields that the test declares as guest addresses inside the module, and `pc`, are compared after subtracting each run's base. The test program has no other values that depend on the base.
  - Memory is compared region by region, using offsets from the start of each region. Everything else, including `retired` and the kind of stop, must be bit-identical. Code words and the fields changed by relocations are compared with expected values for each base.
  - The bases cover every carry, sign and alignment case that each relocation type's source describes. A negative test leaves out one relocation and must fail.
  - The same test runs on emitted C once `TASK-749` exists. C is emitted separately for each base.
- **Hostile cases:** truncated files; offsets, sizes and indices outside their container; sums that overflow; overlapping segments; ranges that end at or past 2^32; very large zero-filled segments; every limit at its value and one above it; loops and wrong references in tables.

## 9. Discovery (`reforgeon-recomp::discover`)

### 9.1 Roots and blocks (`TASK-743`)

- **Rooted addresses** are the entry address, exports that the module format marks as functions, and the direct branch, jump and call targets of rooted code.
- **Candidates** are relocation targets and aligned words in data that point into an executable segment. Rooted discovery, including proven tables, finishes before candidates are followed. A candidate might be data, so it and everything found only through it stay candidates. A candidate is never counted as rooted and never changes which function a rooted block belongs to. An address that is not aligned or not in an executable segment is never decoded.
- **Runs and blocks.** A *run* starts at a root, candidate or successor and continues to the first transfer (with its slot), system call or trap. The result for each word is stored, so a word is decoded at most once as part of a run, and runs that overlap share it. When discovery is finished, accepted runs are cut into blocks at every head and at the block length limit. A branch that can fall through has a successor after its slot. A call's successor is its link value and a system call's is its resume address, both from the row's source and never assumed. A trap has none. The kit assumes that calls and system calls return, so rooted means "reachable if every call returns", not "proven to be code". A pair is never split. A slot that is also a target gets its own block at its own address (F-11).
- **Unknown words.** If a run reaches an `Invalid` or `Unrecognised` word (also in a slot) or the end of its segment before it ends, the whole run is rejected. It has no successors, and its words stay unknown. Whether a run is rejected depends only on the bytes, so the order of discovery does not matter. If control reaches it at run time, the fallback runs. A candidate whose first run is rejected is dropped. Rows that decode but are not executable keep their flow, and section 10.7 refuses them later.
- **Functions.** Function entries are the rooted entry, rooted exports, rooted call targets and candidates. A candidate that points to a rooted instruction that is already in a run does not become an entry; it only adds a block head there. A candidate that points only to a slot does become an entry, because the slot's own block needs an owner. A function holds the blocks reachable from its entry through fall-through, branches, direct jumps, call continuations and proven table targets, without passing another entry. Each block has one owner. When several functions share a block, rooted functions have priority over candidates, and then the lowest entry address wins. Owners are assigned after discovery finishes, so the order of roots does not affect the result. A transfer to another function's block goes through dispatch.
- **Import stubs** are not decoded as functions. Their addresses are dispatch entries (section 10.5), so a root, candidate or target at a stub's start adds nothing. A run that reaches any other stub word, or continues into a stub, is rejected like a run with an unknown word. Stubs that overlap each other refuse the module (`RF-RECOMP-003`).

### 9.2 Jump tables and candidates (`TASK-744`)

- The patterns used by the console's compilers are NS (O-12). The **hypothesis** is a bounds check, a scaled index, a table load and a register jump. No pattern is recognised until its source or the project's own test program is recorded. Retail code is never a source.
- A table is `Proven` only if all of this holds: the recorded pattern matches exactly; the bounds check is on every path to the jump and its index does not change in between; the check gives the exact number of entries; the whole table is inside a segment that the guest cannot write; and every entry is an aligned address in an executable segment. The recogniser reads exactly that many entries, never "until an entry looks wrong". If any check fails, the site is `Unproven` and the table adds no targets.
- `Proven` only adds discovery roots. Proven targets of rooted code are rooted, and those of candidate code are candidates. An emitted jump always dispatches on the actual register value and never assumes that the value is in the set.
- Tests cover each part of the pattern missing or changed, a wrong count, a bad entry, a writable table, a second path around the check, a changed index and every limit.

### 9.3 Result and coverage

```text
struct Discovery { module, blocks, functions, indirect_sites, unknown_regions, counts }
enum Targets { Proven(Vec<u32>), Unproven }
struct CoverageReport {
    schema_version: 1, code_bytes, rooted_bytes, candidate_bytes, stub_bytes, unknown_bytes,
    unrecognised_words, functions_rooted, functions_candidate,
    indirect_total, indirect_unproven, tables_over_limit,
    refused_functions, refused_bytes,       // null until emission has run
}
```

- `code_bytes` counts the bytes that the file provides for executable segments. Each byte counts once, even if its instruction is also a slot: `code_bytes = rooted_bytes + candidate_bytes + stub_bytes + unknown_bytes`. `unrecognised_words` counts distinct words that discovery met, all of them in unknown bytes. `refused_bytes` counts rooted and candidate bytes that were not emitted. Tests check these rules. The share of rooted bytes is never reported without the candidate, unknown and refused numbers.
- `coverage.json` holds exactly this struct: totals only, with no address, word or name. The CLI may write a list per function only under the build directory, and that list never goes into a log or a prompt. Addresses in files that agents can read need the decision of O-14; until then, only totals are shown.
- Unknown code stays unknown. Coverage measures what was found, not whether it behaves correctly.

## 10. Emitter (`reforgeon-recomp::emit_c`)

### 10.1 Output shape (`TASK-745` to `TASK-748`)

- Each emitted guest function becomes one C function, `rf_f_<address>`, where `<address>` has eight lowercase hexadecimal digits. It receives the CPU state and the entry block address. The emitter chooses all names from addresses and indices. No text from the module appears in the C, and comments hold only an address and a mnemonic from the kit's fixed table.
- Output is one header, code units, dispatch units, import units and one root unit, each within the unit text limit. Each dispatch unit holds one address-ordered part of the table. The root unit lists the address range of each part and contains `rf_run`, `rf_dispatch_one` (which finds the part, then the entry) and `rf_code_overlaps`. Functions are placed in units in address order. `emit_c` returns all units in memory, bounded by the total limit (section 12), or returns an error and no units.
- Emission is for **one module at its load base**, because the C contains absolute addresses. The layout descriptor records the base. The runtime maps the bytes from `LoadedModule` at that base, or refuses to start. Loading at another base, or several modules in one program, is not designed (O-19).

### 10.2 Blocks, delay slots and the instruction budget

- Every head of an emitted block is **dispatchable**: function entries, branch and table targets, and **the link value of each call and the resume address of each system call**. Each function starts with a `switch` on its entry address that jumps to the block's label. The `default` case stops with `RF_STOP_INTERNAL`; it never falls into a block. Transfers within the function use `goto`. A transfer to any other address returns that address.
- A pair is emitted as in section 7.2. The emitted code first reads the condition, target and link value into local variables. Then it runs the slot, checks for a stop, writes the link value, and transfers. A likely branch runs its slot only when taken. A slot instruction with its own block is emitted twice (F-11).
- **Budget.** `rf_cpu` has a `budget`: how many instructions and import calls may still run. At the start of each block the code compares `budget` with the block's instruction count, including the slot. If the budget is too small, the code stops with `RF_STOP_BUDGET` at the block address, before any effect. Otherwise it subtracts the count. If a likely slot is skipped or an instruction stops early, the code gives back the part that did not run. `retired_emitted` is updated the same way and is exact at every stop and call-out. A block never holds more than `RF_MIN_BUDGET` instructions (section 12). `rf_run` refuses a smaller budget, so each call can make progress and every loop ends.
- Each import call also takes 1 from `budget`, but is not a retired instruction. With no budget left, it stops with `RF_STOP_BUDGET` at the stub address before calling the hook. A loop that only calls imports therefore ends too.
- The interpreter counts instructions in the same way, but a budget stop can fall at a different point. Emitted code stops only between blocks, so where it stops depends on block boundaries and coverage. Section 11.2 says how tests compare the two. Whether the thread schedule may depend on these points is O-10.

### 10.3 Calls, returns and the host stack

- **Rule.** A C function returns the guest address to run next. Every call uses the same steps. After running the pair and writing the link value, the code calls the target and compares the returned address with the link value, which is a constant of that call site. If they match, nothing has stopped and the same function owns the block at that address, it continues in that block. Otherwise it returns that address **unchanged** to its own caller. It never dispatches the address itself. The outermost loop (`rf_run`) dispatches whatever address reaches it.
- **Why this is correct.** Apart from its position in the code, a host frame holds no guest state. Everything is in `rf_cpu` or guest memory, and no guest value is kept in a local variable across a call. A frame continues only at the address the guest really goes to, so continuing there equals dispatching that address. The link value of each call is dispatchable when its block was emitted, and otherwise the fallback runs it. Execution can therefore continue there even after its frame is gone. This also covers tail calls, recursion, a changed return address and a jump out of several calls. It does not depend on F-09 and needs no shadow stack.
- **Stack limit.** `depth` counts nested emitted calls on the current host stack. A call made at the limit (section 12) returns the target address to its caller instead of nesting, without comparing it. Each outer frame then follows the rule above. If none of them matches, `rf_run` continues from that address. Guest recursion therefore cannot overflow the host stack. The limit changes speed, not results. A compiler flag limits each frame's size, so the runtime can work out how much stack it needs.
- **Guest threads (O-10).** Emitted code can leave with all its state in `rf_cpu` when its budget ends or when a hook asks it to yield. It can then resume with `rf_run` at the returned address. A hook can instead switch to another host stack and later return normally, if EPIC-037 gives each guest thread its own host stack **and its own `rf_cpu`** (guest fields, budget, stop fields, running flag and depth). The memory regions and code maps stay shared. Both designs fit this interface. EPIC-037 chooses in `SDD-080`, along with where counted yields happen, what each guest thread owns, and how the runtime calls guest callbacks. Until it does, a nested `rf_run` on the same state is refused. The kit does not assume that threads switch only at system calls: EPIC-037 section 6 also plans counted switches.

### 10.4 Dispatch, stops and fallback (`TASK-746`)

```text
rf_run(c, pc, budget):                      // returns the stop kind
    refuse (RF_STOP_INTERNAL) if already running or budget < RF_MIN_BUDGET; clear the stop fields; running = 1; depth = 0
    while no stop:  pc = rf_dispatch_one(c, pc)
    c->pc = pc;  running = 0;  return the stop kind
rf_dispatch_one(c, pc):                     // a search in a sorted constant table, one entry, no loop
    exact match -> return entry(c, pc);  otherwise -> c->pc = pc; return rf_hook_miss(c)
```

- A refused nested `rf_run` changes nothing and returns `RF_STOP_INTERNAL` only to its caller, so the outer run keeps its stop fields.
- **Indirect calls and jumps.** An indirect jump returns the register value. An indirect call calls `rf_dispatch_one` on the register value once and then follows the rule of section 10.3, including the depth limit. A direct call to a function that was not emitted does the same. Unaligned and unknown addresses miss the table, and the fallback stops on those that it cannot fetch.
- **Exact addresses.** Lookup never changes the address. Code entered through a mirror could compute different targets and link values, so a mirror address that was not emitted is a miss. The interpreter runs it with its real `pc`, and the instructions count as fallback. Treating mirrors as the same code needs a source and a reviewed proof (O-09).
- **Stops.** `rf_cpu` records the first stop: its kind, `pc`, `in_slot`, address and case. Kinds are `BUDGET`, `YIELD` and `RUNTIME` (both set only by hooks; `RUNTIME` carries a runtime reason code), `MEMORY`, `CODE_WRITE`, `INVALID`, `UNRECOGNISED`, `UNSPECIFIED` and `INTERNAL`. Every operation that can stop is followed by a check. If there is a stop, the code returns the resume or fault address, and each caller returns it unchanged. Faults cannot be resumed. `BUDGET` and `YIELD` can be resumed at the returned address. `RUNTIME` can be resumed only if the runtime says so. No `longjmp`, C++ exception or Rust panic may cross generated frames.
- **Call-outs.** Before any hook, all guest fields, `pc`, the budget and the counters in `rf_cpu` are up to date. Each hook returns the next address. After a hook returns, generated code reads every field again.
- **Miss hook.** The runtime copies every guest field from `rf_cpu` to `GuestState` and calls `run_block` with the smaller of the remaining budget and the fallback limit. It then copies every guest field back, **also after a stop**, subtracts the retired instructions from `budget`, adds them to `retired_fallback`, counts one miss, and converts the result. `Next` returns `pc`. `SystemCall` uses the same runtime function as `rf_hook_syscall` and returns its address. `Budget` becomes a `BUDGET` stop if the remaining budget ended the block; otherwise `pc` is returned and dispatched again. A fault becomes the stop of the same name; `MemFault::TranslatedCode` becomes `CODE_WRITE`. Each miss therefore retires an instruction or stops. The layout descriptor lists every guest field. A test writes a different value into each one, sends it through both copies and checks all of them, so it fails if a new field is not copied.
- **Fallback share.** The share is `retired_fallback / (retired_emitted + retired_fallback)`, and "not measured" when both are zero. It is reported with every compatibility record. A build that works only through the fallback is not a successful recompilation.

### 10.5 Memory, system calls and imports (`TASK-748`)

- **Memory helpers** are `static inline` functions in the generated header. They use the region list in `rf_cpu`, which the runtime provides. The check `off = addr - base; off < size && width <= size - off` uses unsigned values and also finds accesses that cross the end of a region. The helper checks permissions, and for stores the map of translated words, before it accesses memory. A failed check sets `MEMORY` or `CODE_WRITE`. A mask alone is not enough: it would turn an invalid address into a valid one. If EPIC-037 wants a faster mapping, it must prove the same results, including for mirrors, region ends and code writes. Device registers are not memory regions, so accesses to them stop until EPIC-037 specifies them (O-09).
- **System calls** end a block and call `rf_hook_syscall(c, code)` with the raw code field and the resume address in `c->pc`. Code continues in the next block only if the hook returns that resume address without a stop. Otherwise it returns the hook's address, as after a call. How the console encodes calls is NS (O-08).
- **Imports.** Each import stub address is in the dispatch table as `rf_imp_<index>`, which returns the result of `rf_hook_import(c, index)`. The layout descriptor lists each index with its library index and number, because this design does not assume that a number is unique across libraries. Stub behaviour and the return address are NS (O-07), so the runtime returns the next address. The runtime reports unknown imports and never treats them as successful calls.

### 10.6 Code that changes while the program runs

- Emitted code is valid only for the bytes it was translated from. `Emission.translated` lists the address ranges of every word that emitted code uses, including slots, and of every import stub that a thunk replaces. The stub size comes from the facts of O-07. The runtime builds the region maps from this list, and mirrors share them.
- A guest store to any of these words stops with `CODE_WRITE` **before** it changes memory, even if it would write the same value. The interpreter stops in the same way. Data words that share a segment with code are not affected.
- Code can also change when the runtime itself writes memory, for example when it reads a file or loads a module. The runtime checks the range first, with `rf_code_overlaps(c, addr, len)`, and refuses the write if it touches translated code. The helper also treats ranges that wrap or leave the regions as overlaps. EPIC-037 must route every runtime write through this check, including writes from host threads or DMA.
- Any other response, such as marking code as invalid and interpreting it, is not designed (O-20). Overlays, unloading and cache operations are not covered (O-19, O-20). Unknown code has no emitted version: the interpreter reads its words from memory each time, and writes to it are allowed. Cache effects are not modelled.
- Tests cover emitted and interpreted stores to a normal address, a mirror, a slot, part of a word, a range across two words, code reached only through a candidate, and nearby data. They also cover import stubs and runtime writes.

### 10.7 Refusals

- A refusal applies to **one function**; emission continues. A function is refused when it contains a static unspecified case, a row that is not executable, or more code than the limits allow. The emitter outputs nothing for it, leaves its addresses out of the dispatch table and the translated ranges, and adds a `Refusal` with code `RF-RECOMP-008`. Its bytes count as refused. At run time its addresses miss the table and the interpreter runs them. The interpreter stops at the same unspecified case if it is reached, so neither side guesses.
- Dynamic unspecified cases do not refuse a function. They become checked stops (section 6).
- If a limit on the total output is exceeded, the whole call fails (`RF-RECOMP-004`).

### 10.8 Generated-code policy and strict C (`TASK-750`)

- **Policy (ADR-0006 rule 4).** Generated C comes only from this project's generator and its definitions under the project licence. It is never edited by hand. Generated **game** code stays in the build directory, and is never committed, published, logged or put in a diagnostic bundle. Compiler warnings are errors, and equivalence tests cover the generator.
- **Compiler settings.** Proposed, fixed with `TASK-749` (O-13): the pinned clang with `-std=c11 -Wall -Wextra -Werror -Wconditional-uninitialized -ffp-contract=off`. Optimised builds also use `-Wframe-larger-than=1024`; debug and sanitiser builds do not, so the runtime may not use them to size its stack. No fast-math flag is allowed. The code must be correct without `-fwrapv` or `-fno-strict-aliasing`. Only `<stddef.h>`, `<stdint.h>` and `<string.h>` are included, and no math library is used. The header refuses hosts that are not little-endian or 64-bit, and `_Static_assert` checks the size of every type it uses.

Rules for the emitted C:

| Risk | Rule |
| --- | --- |
| Signed overflow and integer promotion | Narrow values become `uint32_t` before arithmetic or shifts, and `uint64_t` before a 32x32 multiply. Signed operations work on unsigned bit patterns. Signed comparison flips the sign bits. Arithmetic right shift never shifts a negative value. Out-of-range values are never converted to a signed type |
| Shifts and rotates | Counts are 0 to 31. The case of 0 never shifts by 32 |
| Division | Runs only after the guard. Signed division uses unsigned magnitudes, including for the minimum value |
| Aliasing and alignment | Guest bytes are read and written only with `memcpy` through `unsigned char *`. Generated code never casts a guest pointer to another type. Guest memory and `rf_cpu` never overlap |
| Bounds | Every check happens before the host pointer is computed. Table indices are checked, and every `switch` has a `default` |
| Uninitialised values and `goto` | Local variables are initialised and live in their own braces. No jump enters those braces. Each label is followed by an empty statement and is emitted only when used |
| Order of effects | Each side effect is a separate statement. No expression relies on the order in which its operands are evaluated |
| Loops | Every backward transfer updates the budget, and every loop ends. No code tells the compiler that a path cannot be reached |
| Floating point | Section 6 applies. Generated code does no host floating-point operation unless this document defines it exactly |
| Concurrency | One host thread at a time uses `rf_cpu` and guest memory. Any sharing with other host threads needs a separate rule in EPIC-037 |

- **Checks.** Equivalence programs run without optimisation and with the planned optimisation level, and both results must match. They also run with the address and undefined-behaviour sanitisers, which stop at the first error. Sanitisers do not find every aliasing, initialisation or ordering error, so the rules above also have tests on the generated text. The same C must compile for 64-bit ARM Linux with the strict flags. It is not run there until EPIC-039, and this does not show that the target works.

## 11. Runtime interface and equivalence

### 11.1 Interface version 1

The runtime side is EPIC-037 `TASK-763`. Any `unsafe` it needs stays there, never in the kit.

| Item | Definition |
| --- | --- |
| State | `rf_cpu`: the guest fields, `pc`, `budget`, `depth`, the running flag, the stop fields, three 64-bit counters (`retired_emitted`, `retired_fallback`, `misses`), the region list and count, and an opaque host pointer. Until O-03, O-05 and O-06 close, the generator and the kit's tests use only the fields that already have a source. Version 1 is fixed after that, and no runtime uses the interface before then. The header checks them with `_Static_assert`, and the layout descriptor lists them so the runtime can test its Rust `repr(C)` copy |
| Region | guest base, size, permissions, host pointer, and the map of translated words (or none). Size is never zero, a range may end at 2^32 but not beyond it, and guest ranges do not overlap. Mirrors share the host pointer and the map |
| Generated functions | `uint32_t rf_f_<address>(rf_cpu *c, uint32_t entry)`, `uint32_t rf_imp_<index>(rf_cpu *c, uint32_t entry)`, `uint32_t rf_dispatch_one(rf_cpu *c, uint32_t pc)`, `uint32_t rf_run(rf_cpu *c, uint32_t pc, uint32_t budget)`, `uint32_t rf_code_overlaps(const rf_cpu *c, uint32_t addr, uint32_t len)` |
| Hooks in the runtime | `uint32_t rf_hook_miss(rf_cpu *c)`, `uint32_t rf_hook_syscall(rf_cpu *c, uint32_t code)`, `uint32_t rf_hook_import(rf_cpu *c, uint32_t index)`. Each returns the next address and may set a stop. Memory failures and unspecified cases are stops, not hooks |
| Memory helpers | `rf_load8`, `rf_load16` and `rf_load32` take `(rf_cpu *c, uint32_t addr)` and return a zero-extended `uint32_t` (0 after a stop, and never used). `rf_store8`, `rf_store16` and `rf_store32` take `(rf_cpu *c, uint32_t addr, uint32_t value)`. `rf_check_range(rf_cpu *c, uint32_t addr, uint32_t len, uint32_t write)` covers multi-word accesses and returns 1 on success. Generated code sets the fault `pc` and slot flag before each call |
| Constants | `RF_STOP_*`, `RF_MIN_BUDGET`, `RF_MAX_DEPTH` and `RF_INTERFACE_VERSION` |
| Version | Generated code defines the symbol `rf_interface_v1`, and the runtime refers to that exact name. A different version fails to link. The runtime also checks the version and base in the layout descriptor before its first run. Any interface change is made in this document first |

The caller keeps all pointers valid during a run. Region bytes, maps and `rf_cpu` never overlap. The generated code never frees or keeps a pointer. EPIC-037 checks these rules where Rust calls C.

### 11.2 Equivalence tests (`TASK-749`)

1. The test creates an executable module from a fixed seed, which it prints on failure. Programs cover straight-line code, branches and likely branches (taken and not taken), every kind of call and return, changed return addresses, recursion past the depth limit, indirect calls and jumps, tail calls, every kind of stop, dispatch misses, code writes and each dispatchable block head. They contain only executable rows, plus separate tests that expect a refusal.
2. Emitted code runs in a child process built with the pinned clang. The emitter's generator also prints its test driver from the program data (O-18). The driver checks all input, including counts, reads the initial state and memory, and writes the complete result in a small format with size limits. In this test, the miss, system-call and import hooks stop with a `RUNTIME` reason and all state. For a miss, the Rust test runs `run_block`. For a system call or import, it applies a fixed test rule. It then updates the same counters and budget and starts a new child at the new address. Because a new child has no old host frames, this also tests section 10.3. In a second mode, the system-call and import hooks apply the same fixed rules inside the driver and return normally, so that execution also continues in existing frames. Both modes must give the same result. EPIC-037 `TASK-763` tests a miss hook that returns normally, because it links the real fallback.
3. The reference starts from the same state and runs with `step`, using the same rules for imports and system calls. If emitted code stops because its budget ends, the test compares the states after the same number of instructions **and** import calls. Both counts are needed, because an import call retires no instruction. The driver and the reference each count import calls. At any other stop, the interpreter must stop for the same reason.
4. **Exact equality** means that all of these match: every guest field and `pc` (as bit patterns), every byte of every region, the total number of retired instructions, the number of import calls, the kind and fields of the stop, and the order and arguments of all system calls and imports. For a budget stop, only the reference's stop kind is ignored, because its run ended when the test reached the target count. The comparison does not include host pointers, the `depth` value, the running flag, or the split between emitted and fallback counters. Only tests with a fixed coverage check that split. Uninitialised bytes and struct padding are never compared.
5. Each program also runs with depth limits 0, 1 and the default, and with several budgets from the minimum to more than the program needs. After a `BUDGET` stop, the test resumes until the program ends. The final state, the total count and the calls must be the same each time. A refused function must give the same result through the interpreter as in the reference, including an unspecified stop.
6. Negative tests change one field of each kind, one memory byte, one counter and one stop field, and change one emitted operator and one delay-slot order. Each change must make the comparison fail.
7. The compiler and test programs run with fixed argument lists, without a shell, in private temporary folders, and with limits on time, output and memory. On a timeout, the test ends the whole process group. Failed tests stop their child processes. The `--ignored` tests fail if the toolchain is missing; they do not pass or skip. A separate CI job always runs them (O-13).

## 12. Limits, hostile input and failure behaviour

All limits in this table are **project policy**, not hardware facts. Callers may lower them, but the constructor of `RecompLimits` refuses higher values. The runtime interface limits are constants in version 1 and cannot be changed by the caller. The benchmark in section 13 may lead to new defaults, which are then changed here.

| Input | Default and maximum | Behaviour when exceeded |
| --- | --- | --- |
| Module file; total size of segments in memory | 64 MiB each | `RF-RECOMP-004` |
| ELF program headers; sections; total name bytes | 64; 4,096; 1 MiB | `RF-RECOMP-004` |
| Imports; exports | 65,536 each | `RF-RECOMP-004` |
| Relocations | 4,194,304 | `RF-RECOMP-004` |
| Executable bytes | 16 MiB | `RF-RECOMP-004` |
| Blocks and waiting work items; functions | 4,194,304 each; 1,048,576 | `RF-RECOMP-004`. Each address enters the work list once |
| Indirect sites; refusals | 1,048,576 each | `RF-RECOMP-004` |
| Jump-table entries: one table; all tables | 4,096; 1,048,576 | The site is `Unproven` and `tables_over_limit` increases. Sites are processed in address order |
| Instructions in a block | 1,024, with a pair kept whole (`RF_MIN_BUDGET`, fixed by the interface) | The block ends and its successor becomes a block head |
| Emitted instructions per function, including copied slots | 16,384 | Function refused (section 10.7) |
| Code unit: text; functions | 4 MiB; 2,000 | A new unit starts. A function that does not fit in one unit is refused |
| All text, including the header, dispatch and import units; number of units | 1 GiB; 4,096 | `RF-RECOMP-004`. Text size is checked before it is added. The dispatch and import units are split at the same text limit |
| Nested emitted calls | 256 (`RF_MAX_DEPTH`, fixed by the interface; tests can build with 0 or 1) | Return to `rf_run` (section 10.3) |
| Instructions in one `run_block` call from the miss hook | 1,024 | Return the next address to dispatch |
| Memory regions | 64 | The runtime refuses to start |
| Memory estimate of one stage, including its input and output | 1.75 GiB | `RF-RECOMP-004` |

- **Memory.** Each list checks its limit before it grows. Sizes are computed with checked arithmetic, and an allocation whose size comes from the input uses a fallible reservation (`RF-RECOMP-004` on failure). The limits on single lists do not keep the total under 2 GB, so each stage also adds up the capacity of everything it holds and checks the memory estimate before each growth, counting old and new buffers while data moves. Tests check the estimate. The benchmark measures the real peak, because an estimate does not include the allocator's own use.
- **Cancellation.** Every stage calls `cancel` at the start, at least once every 4,096 records, words, blocks or printed instructions, at least once per 1 MiB copied, and before it returns. It returns `RF-RECOMP-007` and no output. Sorting and other single steps have limits on their size, so the delay is bounded. Emitted code is stopped through its budget, and child processes through their caller.
- **Errors.** Invalid ranges and tables give `RF-RECOMP-003`. Public functions do not panic on input. The code uses checked access and arithmetic (or explicitly wrapping arithmetic for guest values). Release builds keep overflow checks on, so an unchecked overflow would be a panic, not a typed error. If a stage fails, it returns no partial result.
- **Tests.** Each limit has tests at its value, one above it, and with a lower configured value. Property tests feed hostile input to `decode`, `load_module`, `discover` and `emit_c`. Cancellation tests stop each stage at its start, during work and before it returns. Work counters, not elapsed time, check that the work is bounded. Adding a fuzzing tool needs its own approval.

## 13. Performance

EPIC-036 section 11 sets the budget: analysing and emitting a 5 MB code section in under a minute and under 2 GB on the reference desktop. A benchmark measures it with a synthetic module of that size. The delivery records time, peak memory, size of the C text, number of blocks and compile time. Compile time has no budget. Other things that affect compile time are limited by section 12. A caller that runs the compiler also limits its time, memory, output and number of parallel processes, and can cancel it. A compiler failure fails the build. It never turns a function into fallback code without a report. No task in EPIC-036 owns the benchmark yet, and nothing has been measured because no code exists.

## 14. `unsafe` position

None is expected, and none is allowed in the kit. All three crates inherit the workspace lint `unsafe_code = "forbid"`. ADR-0017 keeps this rule for all crates except its FFI crates, and ADR-0006's proposed exceptions do not apply to the kit. The kit has no FFI, executable memory or raw guest memory. In EPIC-037, the runtime may need `unsafe` to map memory and call emitted C, but only after the proposed part of ADR-0006 is accepted. The test oracle S5 is a dependency, not project code (ADR-0006 rule 2). If the kit needs `unsafe`, work stops (EPIC-036 section 17).

## 15. Shared by the MIPS family and specific to Allegrex

This section shows where the code depends on Allegrex. It does not design or promise support for another processor, and it adds no abstraction for one (YAGNI; ADR-0015). Another processor needs its own approved plan and design.

| Part | Independent of one instruction table | Specific to Allegrex and its console |
| --- | --- | --- |
| Decoder | `decode` and `encode` interface, the kinds of unknown word, table and provenance rules | rows, families and operands |
| Semantics | description structure and integer operators | row effects, unspecified cases, floating-point and vector behaviour |
| Interpreter | stop, budget and memory checks | state fields, register width, pairs and prefixes |
| Loader | checked access and limits | module type, relocations, imports and exports |
| Discovery | ownership, coverage and limits | flow from rows, jump-table patterns, import stubs |
| Emitter and runtime interface | stops, dispatch, splitting and C rules | state layout, printed operations, pairs, system calls and memory regions |

Only code for Allegrex is written. A part in the middle column is not automatically correct for another processor. Allegrex details stay in the modules of the right-hand column and in the tables that `Isa` selects.

## 16. Tasks, tests and open questions

### 16.1 Tasks, tests and what blocks them

A task starts only when the tasks and questions it waits for are closed. All code also waits for the approval of this document and for the epic's dependency on EPIC-028. Delivery 2 also waits for the review of delivery 1. Where the table names a part, that part can start once its own conditions are met. The task is complete only when all its tests pass.

| Task | Part (section) | Tests | Waits for |
| --- | --- | --- | --- |
| `TASK-730` | this document | documentation checks and independent review | none |
| `TASK-731` | crates (3, 14): only `Isa`; `Width`, `Access` and `MemFault`; `RecompLimits` and `RecompError`. No stubs that return data | crates build, inherit the lints and test their limits and errors | none |
| `TASK-732` | base decoder (4.4, 5) | every row, its source and overlaps | 731, O-02 (choice of route), O-01 for route A, the source record, O-04 |
| `TASK-733` | oracle (5.4) | differential and negative tests; reviewed exceptions | the request can start now; code waits for its approval and 732 |
| `TASK-734` | integer extensions (5) | each row and the differential test | 732, 733, O-04 |
| `TASK-735` | floating-point decoder (5) | each row and the differential test | 732, 733, O-04, O-05 for control encodings |
| `TASK-736` | vector decoder (5) | each row, unknown families and the differential test | 732, 733, O-04, O-06 for operands and prefixes |
| `TASK-737` | decoder properties (5.3) | all words without a panic; encode and decode round trips | 734, 735, 736 |
| `TASK-738` | state and memory (7.1) | bounds, region ends, mirrors, permissions and writes to code; state fields | memory part: 731. State parts: integer O-03, floating point O-05, vector O-06 |
| `TASK-739` | integer interpreter (6, 7.2) | operators, fixed vectors, mutations, every pair case, stops and budgets | 734, the memory and integer state parts of 738, O-03. O-11 cases stay refused |
| `TASK-740` | floating-point interpreter (6, 7.2) | sourced vectors and open cases | 735, 739, the floating-point state part of 738, O-05 |
| `TASK-741` | vector interpreter (6, 7.2) | sourced vectors, prefixes and open cases | 736, 739, the vector state part of 738, O-06 |
| `TASK-742` | loader (8) | two-base test and hostile input | 739, O-07 |
| `TASK-743` | direct discovery (9.1) | exact functions, owners, root order and unknown words | 742 |
| `TASK-744` | tables and coverage (9.2, 9.3) | candidates and coverage rules; exact and rejected tables | 743; tables also wait for O-12 |
| `TASK-745` | integer emitter (10.1 to 10.3, 10.6 to 10.8) | expected C, pairs, calls, budgets, changes to code and refusals | 739, 743, O-18 |
| `TASK-746` | dispatch and fallback (10.3, 10.4) | every block head, misses, stops, state copies and depth | 745 |
| `TASK-747` | floating-point and vector emitter (6, 10) | expected C, fixed vectors and refusals | 740, 741, 746 |
| `TASK-748` | stubs and splitting (10.5, 12) | system calls, imports, unit and total limits, no module text | 746, O-07, O-08 |
| `TASK-749` | equivalence (11.2) | exact equality, negative tests, required CI job and the emitted two-base test | 744 except its jump-table part, 747, 748, O-13, O-18 |
| `TASK-750` | strict C (10.8) | warnings, optimisation levels, sanitisers and compiling for ARM64 | 749, O-13 |
| `TASK-751` | development command (9.3, 12) | coverage totals only; output confined to the build directory | 744, 748, O-14, O-16, O-21 |
| `TASK-752` | coverage of an owned title (maintainer) | totals only; no claim that the title works | 751 and decrypted input from EPIC-035 |

### 16.2 Open questions and facts not specified

| Id | Question or missing fact | Blocks | How to close it |
| --- | --- | --- | --- |
| O-01 | May the manuals of S6 be used as a specification? Each title, edition, host, origin and licence must be listed first. They were not read or checked | route A: `TASK-732` to `TASK-736` and everything after them | provenance review and a maintainer decision for each document |
| O-02 | Where the rows come from: route A or route B. Route B also needs an approved port, an audit and a place for its provenance record | `TASK-732` to `TASK-736` and everything after them | maintainer decision. Neither route has been chosen. Clearing an encoding source does not settle what instructions do (O-03, O-05, O-06) |
| O-03 | Base instruction set, integer registers, the zero register, multiply and divide results, alignment, overflow, shift counts, traps, exceptions and link values (NS) | state in `TASK-738`; `TASK-739` and later | a permitted semantics source for each row, or a refused case |
| O-04 | Every encoding, fixed and ignored bits, and family pattern (NS) | `TASK-732` to `TASK-736` | section 4.4 |
| O-05 | Floating-point registers, control encodings, rounding, NaN, denormals, conversion, comparison and flags (NS) | parts of `TASK-735` and `TASK-738`; `TASK-740`, `TASK-747` | a permitted source. EPIC-037 can compare with the oracle emulator, but that is not a source |
| O-06 | Vector register mapping, overlapping operands, control registers, rounding, precision of special functions, and everything about prefixes except F-05 (NS) | parts of `TASK-736` and `TASK-738`; `TASK-741`, `TASK-747` | as O-05 |
| O-07 | Module types, relocation rules, module information, import stubs, the return address after an import, and the start convention (NS) | `TASK-742`, `TASK-748` | read S7 at full commits, then add and review the facts before any code |
| O-08 | System-call encoding, code field and resume address (NS) | `TASK-748` and the row for that instruction | a cleared encoding source and S7 |
| O-09 | Numeric memory map, mirrors, model differences, device registers and faster memory access | not the test memory with parameters; EPIC-037 `TASK-762` and real programs | permitted source and SDD-080; a reviewed proof before treating mirrors as the same code or using a faster mapping |
| O-10 | One host stack per guest thread, or returning to `rf_run` before a switch? Also: where counted yields happen, whether schedules may depend on coverage, what each thread owns, and how callbacks work | EPIC-037 `TASK-763` and `TASK-765`; not the kit's emitter | **EPIC-037 decides in SDD-080.** Both designs fit sections 10.3 and 10.4. Support for nested runs needs a reviewed interface change |
| O-11 | Every refused pair of section 7.2, and what the console does after a fault in a slot (NS) | not the rest of `TASK-739` and `TASK-745`; these cases are refused or stop | source, then a reviewed change |
| O-12 | Jump-table patterns of the console's compilers (NS). The test-program tools are planned in EPIC-037 `TASK-761`, which comes after this epic | the jump-table part of `TASK-744`, and so `TASK-751`, `TASK-752` and the end of delivery 2 | a permitted source, or a change to the plans that makes the test programs earlier. Until then, every such site is `Unproven` |
| O-13 | Exact pinned clang and sanitiser libraries for Windows and for the Linux CI image, flags and optimisation level. The engine pin of ADR-0005 has no Linux entry today. The CI file is outside the epic's file scope | `TASK-749`, `TASK-750` | approve exact tools and checksums, and add the CI change to the plan. Section 10.8 has the proposed flags |
| O-14 | May agents see function addresses? This also covers addresses in public logs and test output from owned titles (SDD-020 O-6) | any address list; the output rules of `TASK-751` | policy decision. The default is totals only, so that choice can be recorded without allowing addresses |
| O-15 | The kit and the analysis crate each have their own ELF32 reader | nothing | accept now; review after delivery 2 |
| O-16 | CLI exit codes for kit errors | `TASK-751` | editor of SDD-000 |
| O-17 | Cost of copying state for each fallback block | nothing in the kit | measure in EPIC-037. A shared layout needs a safe, reviewed design |
| O-18 | Does ADR-0017 allow expected C text for synthetic programs in Rust tests, and a C test driver that the generator prints but that is not game code? ADR-0017 lists only generated **game** code | `TASK-745` and `TASK-747` (expected text), `TASK-749` (driver), and tasks that wait for them | maintainer confirms the scope of ADR-0017. If not, change the tests or amend the ADR before that work. No exception is assumed |
| O-19 | Can the runtime always use the base chosen at build time? How are several modules, overlays, unloading and name conflicts handled? | EPIC-037 module loading; programs with more than one emitted module | EPIC-037 design, with a reviewed interface change if needed. Version 1 refuses them |
| O-20 | How to react to changed code, including runtime writes, cache operations and replaced modules | programs that change translated code | EPIC-037 design and permitted sources. Version 1 stops before the write |
| O-21 | `TASK-751` edits the CLI, which may depend only on `reforgeon-core`. EPIC-036 lists neither change in its file scope, and no approved layer links core to the kit | `TASK-751`, `TASK-752` | maintainer changes the plan and layer contract. This document chooses no dependency route |

## Appendix A. Names proposed for SDD-000 (not yet in SDD-000)

These names are **Proposed**. This task does not change SDD-000.

| Kind | Name | Meaning |
| --- | --- | --- |
| Crates | `reforgeon-mips`, `reforgeon-interp`, `reforgeon-recomp` | section 3; for the planned crates in SDD-000 section 13.7 |
| `reforgeon_mips` | `Isa` (`Allegrex`), `Decoded`, `Instruction`, `Op`, `Operands`, `Flow`, `decode`, `encode`, `flow` | section 5 |
| `reforgeon_interp` | `GuestState`, `Memory`, `Access`, `Width`, `MemFault`, `Fault`, `FaultKind`, `StepDone`, `BlockResult`, `step`, `run_block` | section 7 |
| `reforgeon_recomp` | `Base`, `Cancel`, `RecompLimits`, `RecompError`, `LoadedModule`, `Discovery`, `Targets`, `CoverageReport`, `Emission`, `Unit`, `Refusal`, `LayoutDescriptor`, `load_module`, `discover`, `emit_c` | sections 3, 8 to 10 |
| Error area | `RECOMP` | new area for SDD-000 section 8. The area `MOD` is already used for game mods (EPIC-012) |
| Error codes | `RF-RECOMP-001` input is not an ELF module; `RF-RECOMP-002` unsupported module kind, machine or base choice; `RF-RECOMP-003` invalid header, table, range or overlap; `RF-RECOMP-004` size, work or memory limit exceeded; `RF-RECOMP-005` no executable segment; `RF-RECOMP-006` relocation type not specified; `RF-RECOMP-007` cancelled | returned errors |
| Refusal code | `RF-RECOMP-008` function refused by the emitter | a refusal in a successful result, not a returned error |
| Stored file | `coverage.json` (`schema_version` 1) | fields of section 9.3, totals only |
| Generated C | `rf_cpu`, `rf_f_<address>`, `rf_imp_<index>`, `rf_run`, `rf_dispatch_one`, `rf_code_overlaps`, `rf_load*`, `rf_store*`, `rf_check_range`, `rf_hook_miss`, `rf_hook_syscall`, `rf_hook_import`, `rf_interface_v1`, `RF_STOP_*`, `RF_MIN_BUDGET`, `RF_MAX_DEPTH`, `RF_INTERFACE_VERSION` | section 11 |

If this document is accepted, other documents may need separate changes: the SDD list in `docs/README.md`, the planned crates in SDD-000 section 13.7, and the source records in `docs/references.md`.

## References

- [EPIC-036](../plans/036-mips-recompilation-kit.md), [EPIC-037](../plans/037-psp-runtime-and-host.md), [EPIC-035](../plans/035-psp-disc-identity-and-decryption.md)
- [ADR-0001](../adrs/0001-project-license.md), [ADR-0006](../adrs/0006-unsafe-policy.md), [ADR-0013](../adrs/0013-gpl-licence-and-native-engine.md), [ADR-0015](../adrs/0015-universal-platform-direction.md), [ADR-0016](../adrs/0016-psp-runtime-and-user-keys.md), [ADR-0017](../adrs/0017-c-code-in-the-new-runtime.md)
- [SDD-000](000-shared-definitions.md), [SDD-020](020-analysis.md)
- [`../references.md`](../references.md), [`../research/01-viabilidade-por-plataforma.md`](../research/01-viabilidade-por-plataforma.md), [`../research/03-catalogo-de-referencias.md`](../research/03-catalogo-de-referencias.md)
