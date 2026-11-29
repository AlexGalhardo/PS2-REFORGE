# SDD-020: Boot executable analysis (`reforgeon-analysis`)

## Summary

- Status: Proposed. Nothing in this document is implemented; every interface is planned.
- `reforgeon-analysis` takes the bytes of a game's boot executable (and optional IOP module files) and produces `analysis.json`: ELF32 MIPS headers, segments, sections, instruction-class statistics, syscall stub detection, an IOP module inventory and candidate VU microcode regions.
- The output is metadata only: addresses, sizes, counts, short names. It never contains code bytes, instruction words, disassembly or file contents.
- It is the evidence that moves a game from compatibility level C1 to C2 (executable analysed); it does not discover functions, translate code or replace the engine's own code discovery.
- The crate is `#![forbid(unsafe_code)]`, depends on no other workspace crate, parses with an own bounds-checked reader, and enforces size and count limits on every table it reads.
- Shared names are defined in [SDD-000](000-shared-definitions.md). Requirement areas: FR-RECOMP (evidence for translation), FR-COMPAT, FR-CLI (`analyze`), NFR-SEC, NFR-PRIV, NFR-PERF.

## 1. Purpose and scope

### 1.1 Purpose

Give the project, and the people and tools that work on a title, a cheap, deterministic, privacy-preserving first look at a boot executable: what shape it has, how much of it is code, which kernel calls it makes, which IOP drivers it carries, and where vector-unit programs might hide. The facts feed the compatibility report ([SDD-040](040-core.md)) and guide investigations such as the audio-streaming module issue seen on one test title ([spike-s1.md](../research/spike-s1.md)).

### 1.2 In scope

- ELF32 little-endian MIPS executables as used by the PlayStation 2 main processor.
- Program headers (segments) and section headers, where present.
- A linear sweep of executable segments that classifies each 32-bit word into an instruction class and counts classes.
- Detection of kernel-call stubs (a load of the call number, a `syscall`, a return).
- Inventory of IOP modules found inside the executable and in module files supplied by the caller.
- Heuristic detection of regions that look like vector-unit microcode, and sections named as such.
- The `analysis.json` format, its determinism and its privacy rules.

### 1.3 Out of scope

- Function discovery, control-flow graphs, indirect-call resolution. The research shows that static analysis resolves only a small share of indirect calls and that the product's own function discovery is a later component ([reverse-engineering.md](../research/reverse-engineering.md), sections 3 and 5); the engine does its own discovery at translation time.
- Disassembly output of any kind, and any code excerpt in any artefact.
- Packed boot programs (some titles pack the executable on the disc and need a title-specific unpacking step in the engine): reported as not an ELF; unpacking is not done here.
- Per-game logic. Statistics are computed the same way for every title.
- Running Ghidra or any external tool. Ghidra remains a development-time oracle and is never part of the product.

## 2. Requirements covered

| Area | Obligation |
| --- | --- |
| FR-RECOMP | Provide the structural facts the translation stage relies on (executable ranges, entry point, call-stub evidence) in a stable file |
| FR-COMPAT | Produce the C2 evidence record with explicit criteria |
| FR-CLI | Back `reforgeon analyze` ([SDD-050](050-cli.md)) |
| NFR-SEC | Hostile-input safe: no panics, no unbounded allocation, no `unsafe` |
| NFR-PRIV | Output limited to metadata; no code leaves the process in any form |
| NFR-PERF | Analysis of a typical executable in well under a second |

## 3. Design overview

```text
boot executable bytes --> ElfReader (bounds-checked) --> ElfInfo { header, segments, sections }
                                   |
                                   +--> executable ranges --> word sweep --> InstructionStats
                                   |                                   +--> SyscallStubs
                                   |                                   +--> VuCandidates (heuristic)
                                   +--> embedded IOP module scan --+
module files from disc (bytes, supplied by core) -----------------+--> IopInventory
all of the above --> AnalysisReport --> analysis.json (core writes it atomically)
```

Layering: the crate does not read discs. Core obtains the boot executable and candidate module files from `reforgeon-disc` and passes bytes in. This keeps parsing separate from I/O and makes every entry point a pure function over `&[u8]`, which is what fuzzing and tests need.

Candidate dependencies (from the project allow-list; each addition subject to the project's dependency review): `serde` and `serde_json` (output), `thiserror` (errors), `sha2` (module fingerprints). ELF parsing uses an own reader: the executables are ELF32 little-endian MIPS only, the format is small, and an own reader keeps the unsafe-free, bounds-checked surface fully under the project's control. General ELF crates discussed in [rust-ecosystem.md](../research/rust-ecosystem.md) are not on the allow-list and would need review.

## 4. Public interface (planned)

```rust
// planned: reforgeon-analysis public API

pub struct AnalysisLimits {
    pub max_elf_bytes: u64,            // 64 MiB
    pub max_program_headers: u16,      // 256
    pub max_section_headers: u16,      // 4096
    pub max_name_len: usize,           // 64 bytes, printable ASCII only
    pub max_embedded_modules: u32,     // 256
    pub max_module_bytes: u64,         // 4 MiB each
    pub max_vu_candidates: u32,        // 1024
    pub max_syscall_stubs: u32,        // 16_384
    pub max_warnings: u32,             // 256
}

pub struct AnalysisInput<'a> {
    pub game_id: GameId,                       // from reforgeon-disc, defined in SDD-000
    pub boot_name: &'a str,                    // file name on the disc, as identified
    pub executable: &'a [u8],
    pub modules: &'a [ModuleFile<'a>],         // optional files supplied by the caller
}

pub struct ModuleFile<'a> { pub name: &'a str, pub bytes: &'a [u8] }

pub fn analyze_executable(
    input: &AnalysisInput<'_>,
    limits: &AnalysisLimits,
    cancel: &AtomicBool,
) -> Result<AnalysisReport, AnalysisError>;

// individually usable, pure, fuzzable
pub fn parse_elf(bytes: &[u8], limits: &AnalysisLimits) -> Result<ElfInfo, AnalysisError>;
pub fn classify_word(word: u32) -> InstructionClass;
pub fn sweep_executable_ranges(bytes: &[u8], elf: &ElfInfo) -> SweepResult;
pub fn inspect_iop_module(bytes: &[u8], limits: &AnalysisLimits) -> Result<IopModuleInfo, AnalysisError>;

pub enum InstructionClass {
    Nop, AluImmediate, AluRegister, Shift, MultiplyDivide, Load, Store,
    Load128, Store128, Branch, BranchLikely, Jump, JumpLink, JumpRegister,
    Syscall, Break, Cop0, Cop1Fpu, Cop2Vu0Macro, Mmi, CacheSyncPrefetch, Unknown,
}
```

## 5. Data structures and file formats

### 5.1 ELF parsing rules

| Item | Rule |
| --- | --- |
| Identification | Magic `7F 45 4C 46`, class 1 (32-bit), data 1 (little-endian), version 1; otherwise RF-ELF-001 or RF-ELF-002 |
| Machine | MIPS (value 8); other machines RF-ELF-002 |
| Type | Executable (2) for the boot program; IOP modules have a vendor type and are handled by `inspect_iop_module` |
| Header sizes | `e_phentsize` shall be 32 and `e_shentsize` shall be 40 when the tables are present; otherwise RF-ELF-003 |
| Tables | `offset + count * entsize` is checked with overflow-safe arithmetic and against the file length before any entry is read; counts above the limits are RF-ELF-004 |
| Section count escape (`e_shnum` zero with a non-zero section header offset) | Reported as a warning and treated as no sections; the extended count form is not followed in v1 |
| Names | Section names are read from the string table with a bounded scan; non-printable bytes are replaced; length capped at `max_name_len` |
| Segments | Only loadable segments are analysed. `filesz` shall not exceed `memsz`; `offset + filesz` shall lie inside the file; `vaddr + memsz` shall not overflow; segments outside the 32 MiB main memory window are recorded with a warning; overlaps between segments are refused by the rule of section 7, "Segment overlap" |
| Executable ranges | Loadable segments with the execute flag, intersected with the file bytes they actually have (`filesz`), aligned inward to 4-byte words |
| Stripped files | Retail executables often carry no symbols and few or no sections; absence of sections is normal and not a warning |

### 5.2 Instruction-class statistics

The sweep walks each executable range in 4-byte words and classifies each word by primary opcode and function field. It is a classifier, not a decoder: no operands are extracted except the few listed below. The class table is written from the public architecture documentation and validated in tests against an independent decoder (section 10).

Recorded numbers:

- Total words swept; words per class; share of `Unknown` words (a high share indicates data mixed into code segments, as the research observed).
- Call evidence: number of `JumpLink` words and of distinct in-range targets (a count of candidate function entries, not a list of addresses).
- Return and indirect-jump evidence: counts of register jumps through the return register, other register jumps, and register-and-link jumps.
- Raw `syscall` word count.

Caveat stated in the output: a linear sweep also counts data and unreachable code; the numbers are indicators, not exact instruction counts.

### 5.3 Syscall stubs

A stub is a short run (at most four words, no intervening branch) containing, in order: an immediate load into the call-number register (add-immediate or or-immediate from the zero register), a `syscall`, and a return through the return register. The number is the signed immediate as encoded. The report lists each stub's address and number, a histogram of numbers, and the count of `syscall` words that matched no stub (inline calls). Call names are not stored in v1; an optional name table derived from public documentation can be added as a reviewed data file.

### 5.4 IOP module inventory

PlayStation 2 games load driver programs onto the second processor. Two sources are inventoried:

- Embedded images: occurrences of the ELF magic inside the boot executable (outside the header) whose header validates as an IOP module (32-bit little-endian MIPS with the IOP module type); size computed from its own tables, capped by `max_module_bytes`; at most `max_embedded_modules`.
- Module files supplied by core (files from the disc whose first bytes validate as the same format). Core applies the file-count and size caps before passing bytes.

For each module the report records: source (`embedded` with offset, or `disc-file` with the file name), module name and version when the module information section is present, size, a SHA-256 fingerprint, and the segment layout. The exact layout of the module information section is confirmed against public documentation and synthetic samples before implementation (open question O-1). Module names are short strings and permitted in agent-visible metadata under the project's data policy; no module code is excerpted. The documented narrow exception for short excerpts of IOP middleware during a time-boxed, logged investigation is not implemented by this crate and does not alter its output.

### 5.5 VU microcode candidates

Static detection is heuristic, because vector-unit programs are mostly uploaded at run time and the engine records them during its exploration runs (spike S1: 113 programs for one title, 1 for another). Two signals:

- Name signal: sections whose names indicate vector-unit data or text (for example names beginning `.vu`).
- Pattern signal: 8-byte-aligned windows in data-like regions where a configurable share of 64-bit instruction pairs carries the encodings of the vector-unit no-operation pair and the end-of-program bit pattern. Each region is reported with offset, length and a score.

Every entry carries `confidence: "name"` or `"heuristic"`. False positives and misses are expected; the heuristic is calibrated against synthetic fixtures and, locally by the maintainers, against retail executables without recording any of their bytes (open question O-2). Whether the vector-unit microcode decoding tables exist in the chosen disassembly toolchain is a separate, unverified matter in [reverse-engineering.md](../research/reverse-engineering.md), section 7.

### 5.6 `analysis.json`

Path: `games/<GameId>/analysis.json`. Written by core with the atomic protocol in [SDD-040](040-core.md). Keys are emitted in a fixed order and arrays in a stable order (by address), so that the same input yields byte-identical output apart from `generated_at`.

```json
{
  "schema_version": 1,
  "game_id": "SCUS-97481",
  "generated_at": "2026-11-28T12:00:00Z",
  "reforge_version": "0.1.0",
  "input": { "boot_name": "SCUS_974.81", "size_bytes": 4194304 },
  "elf": {
    "class": 32, "endian": "little", "type": "exec", "machine": "mips",
    "flags": "0x20924001", "entry": "0x00100008"
  },
  "segments": [
    { "index": 0, "vaddr": "0x00100000", "file_offset": "0x00000100", "file_size": 3801088,
      "mem_size": 3801088, "flags": "r-x" },
    { "index": 1, "vaddr": "0x004a0000", "file_offset": "0x003a0100", "file_size": 200000,
      "mem_size": 900000, "flags": "rw-" }
  ],
  "sections": [ { "name": ".text", "type": "progbits", "addr": "0x00100000", "size": 3801088, "flags": "ax" } ],
  "instruction_stats": {
    "words_swept": 950272,
    "by_class": { "alu_immediate": 190000, "load": 150000, "store": 90000, "unknown": 12000 },
    "unknown_share": 0.0126,
    "jump_link_words": 21000,
    "distinct_call_targets": 5600,
    "return_jumps": 4900,
    "other_register_jumps": 900,
    "register_link_jumps": 2300,
    "syscall_words": 140
  },
  "syscall_stubs": {
    "count": 120,
    "items": [ { "address": "0x00101200", "number": -60 } ],
    "histogram": [ { "number": -60, "count": 1 } ],
    "unmatched_syscall_words": 20
  },
  "iop_modules": [
    { "source": "embedded", "offset": "0x00200000", "name": "example_mod", "version": "1.2",
      "size_bytes": 20480, "sha256": "<64 hex digits>" },
    { "source": "disc-file", "file": "EXAMPLE.IRX", "name": "example_drv", "version": "2.0",
      "size_bytes": 30720, "sha256": "<64 hex digits>" }
  ],
  "vu_candidates": [
    { "offset": "0x00300000", "length_bytes": 2048, "confidence": "heuristic", "score": 0.82 }
  ],
  "warnings": [ { "code": "RF-ELF-W01", "message": "segment outside main memory window", "context": "segment 3" } ],
  "limits_hit": [],
  "evidence": {
    "level": "C2",
    "criteria": {
      "elf_parsed": true,
      "has_executable_segment": true,
      "entry_in_executable_segment": true,
      "executable_type": true,
      "statistics_computed": true
    },
    "satisfied": true
  }
}
```

All numbers are illustrative; the file contains no instruction words, byte excerpts, strings from game data beyond the capped names above, or paths. `evidence.satisfied` is true only when every criterion is true; the level record in the library ([SDD-040](040-core.md)) cites this file.

## 6. Algorithms

### 6.1 Reader

All parsing goes through a `Reader` over `&[u8]` whose methods (`u8`, `u16`, `u32`, `slice`, `cstr`) return `Result` and use checked arithmetic. No direct indexing of untrusted offsets exists in the crate, enforced by deny-level lints for indexing and slicing in this crate.

### 6.2 Sweep

For each executable range, iterate `chunks_exact(4)`, convert to `u32` (little-endian), classify with a `match` on the primary opcode and, for the register and coprocessor groups, on the function or format field. The loop is branch-light and allocation-free; cancellation is checked every 64 KiB. The syscall stub detector keeps a four-word window; the call-target set is a bounded `HashSet` of in-range, word-aligned targets (cap: number of words in the range, hence bounded by the file size).

### 6.3 Embedded module scan

Search for the magic using a bounded forward scan (memchr-style loop written without `unsafe`), validate each candidate header cheaply, compute its extent from its tables, reject extents beyond the file or above the cap, and skip past accepted modules so that nested false matches are not double counted.

### 6.4 VU heuristic

Slide an 8-byte-aligned window of 256 bytes over non-executable file regions; score by the share of pairs matching the no-operation and end-bit patterns; merge adjacent windows above the threshold; emit up to `max_vu_candidates` by descending score, then sort by offset for the output.

## 7. Error handling

| Code | Meaning | Notes |
| --- | --- | --- |
| RF-ELF-001 | Not an ELF file (including packed boot programs) | Analysis cannot proceed; the game stays at C1 |
| RF-ELF-002 | Unsupported ELF kind (not 32-bit little-endian MIPS) | |
| RF-ELF-003 | Malformed header or table (sizes, offsets, overflow) | |
| RF-ELF-004 | A limit was exceeded | The report names the limit |
| RF-ELF-005 | No executable segment | |
| RF-ELF-006 | Cancelled | |
| RF-ELF-W01 and following | Warnings carried in the report (entry outside executable segments or misaligned, segment outside the main memory window, extended section count not followed, truncated or skipped module, data in code, ELF type not executable); registered in SDD-000 section 8.3 | Do not fail the analysis; may leave `evidence.satisfied` false |

As implemented (TD-020): a section-name table whose last byte is not NUL is `RF-ELF-004` (a string table ends with NUL); `addi` from `$zero` into `$v1` loads a syscall number like `addiu`; the `e_ident` version byte is not validated (no registered warning code, and a refusal could reject files the console loads).

As implemented (EPIC-003): `evidence.satisfied` requires all five criteria above, including `executable_type` (`e_type` is `ET_EXEC`); an entry point that is not 4-byte aligned counts as outside the executable segments; overlapping segments are `RF-ELF-004` by the rule of "Segment overlap" below (corrected under BUG-019); section and module names are scanned for their terminator within the name cap only and stored truncated to it.

**Segment overlap.** This is what the code does, and it is the project's current choice (decision D-130 a on BUG-019). It is not a statement about how the PS2 loads a program or what memory beyond the file bytes holds. A refusal does not say that a file is wrong, and an acceptance does not say that it is right.

Only loadable segments (program header type `PT_LOAD`) are checked. Other headers are skipped, but they count in the indices that an error names. The checks run in three steps, and the first failure ends the parse. All these errors are `RF-ELF-004`:

1. **Each loadable header, in table order,** with these checks in this order. A failure is `InvalidSegment` with the index of that header, and its text is "segment N: " and the reason:
   - `filesz` is at most `memsz` ("file size exceeds memory size");
   - the file bytes `[offset, offset + filesz)` end inside the file ("data lies outside the file");
   - `vaddr + memsz` is at most 2^32 ("address range overflows"). A range may end at exactly 2^32, and nothing wraps.
2. **Shared file bytes, for all pairs of executable segments** (flag `PF_X`) that have file bytes (`filesz` above 0). If the file ranges `[offset, offset + filesz)` of two of them meet, the error is `InvalidSegment` with the index of the **later** header of the first pair found: "segment N: executable segments share file bytes". Any other pair may share file bytes.
3. **Memory, for all pairs of loadable segments** that use memory (`memsz` above 0), whatever their flags and file bytes. If the memory ranges `[vaddr, vaddr + memsz)` of two of them meet, the error is `OverlappingSegments` with the indices of both headers of the first pair found, the earlier one first: "segments N and M overlap in memory". The addresses from `vaddr + filesz` to `vaddr + memsz` are part of the range. A segment with `memsz = 0` overlaps nothing.

Step 2 finishes for every pair before step 3 starts. In both steps, each segment is compared with the later ones in table order, before the next segment is. Ranges that only touch do not meet. Addresses are compared only as numbers, so an overlap through different addresses of the same memory is not found. `docs/research/ps2-hardware.md` lists KSEG0 and KSEG1 as mirrors, but this rule does not use that. The checks of the program header table (entry size, count and place in the file) run before these steps, and the section headers are read after them.

A boot program that is refused makes `analyze_boot_executable` return the error and no analysis. The `analyze` job of the core, its only caller in the product, then returns before it writes `analysis.json`, and an existing file is left as it is. The exit code is 10: SDD-000 sections 6.3 and 8.1 win over the older mapping at the end of this section.

**IOP modules.** `inspect_iop_module` uses the same `parse_elf`, so the same rule applies to each module on its own, and the function returns the error. `analyze_boot_executable` does not fail because of a module. The result depends on where the module comes from:

- **Module files given by the caller:** if `inspect_iop_module` returns an error, whatever its code, the module is left out of the inventory and a warning `RF-ELF-W04` is added, with the sanitised file name as context. The `analyze` job chooses these files first. It skips, without a warning, a file that is too large or cannot be read, stops at its limits on the number and total size of files, and gives no files if the folder listing fails.
- **Modules found in the boot program:** the scan passes a place to `inspect_iop_module` only if a valid ELF file header with the IOP module type starts there. **Any other place is skipped without a warning,** even if it is a damaged module. If `inspect_iop_module` returns an error, the module is left out and a warning `RF-ELF-W04` is added, with the offset as context. The scan then continues after the four magic bytes.

The text of both warnings is "truncated or malformed IOP module". If the error is a limit, the name of the limit is also added to `limits_hit`. Two limits of the scan only add their name to `limits_hit`, without a warning, and end the scan: `max_scan_candidates` and `max_embedded_modules`. They do not stop the module files. Above `max_warnings`, a warning is dropped and only `max_warnings` is added to `limits_hit`, so **a module can be missing from the inventory without its own warning**. Cancellation is not a module error: it ends the whole analysis.

The brief's exit-code table has no dedicated entry for ELF failures. This draft maps RF-ELF-001 to RF-ELF-005 to exit code 1 and RF-ELF-006 to 40, and asks SDD-000 to decide (open question O-4). Partial results are never written: on error no `analysis.json` is produced and an existing one is left untouched.

## 8. Security considerations

- The executable comes from a disc image and is hostile input. All offsets, sizes and counts are validated before use; allocations are bounded by the limits struct or by the input length; the crate has no `unsafe` and no recursion on input structure.
- The sweep never executes, emulates or decodes semantics beyond classification, so a hostile executable cannot influence control flow of the analyser.
- Privacy: the output type has no field that can hold code. The serialisation layer is a closed set of typed structs; there is no generic "details" map that could be filled with excerpts. Names are length-capped and restricted to printable ASCII. A test enumerates the output schema and fails if a field of type bytes or a free-form string appears outside the approved list.
- The module fingerprints are hashes of module files, not of the disc image, and are stored only in the local `analysis.json`; they are not copied into public documents or shared reports unless the user opts in ([SDD-040](040-core.md), report generation).
- Determinism prevents analysis output from becoming a side channel for the host environment: no timestamps other than `generated_at`, no host paths, no environment data.

## 9. Performance considerations

The sweep is linear in code size. For code segments of 2 to 9 MB (as in the local analyses cited by the research) the work is a few million word classifications, expected in the low hundreds of milliseconds at worst; to be measured on the target machine. Memory is the executable plus small tables. Reading the executable and module files from the disc is core's cost and is bounded by the caps in [SDD-010](010-disc.md). Module fingerprinting reads each module once.

## 10. Test strategy

Fixtures are synthetic ELF files built inside the tests by an `ElfBuilder` (feature-gated `test-support`), never extracted from retail discs.

| Fixture | Content |
| --- | --- |
| Minimal valid executable | One executable segment of deterministic instruction words, one data segment, no sections |
| Rich executable | Sections with names, stub sequences, jump-and-link storms, register jumps, MMI and coprocessor words, a data island of non-instruction words |
| Syscall stub catalogue | Positive and negative stubs: with delay-slot variants, with intervening branches, with call numbers positive and negative, overlapping windows |
| Synthetic IOP module | A small ELF of the module type with a module information section carrying a name and version; embedded into a host executable at known offsets; nested and truncated variants |
| VU data | Regions built from the no-operation and end-bit patterns with noise, and a section named as vector-unit data |
| Hostile set | Table offsets beyond the file, overflowing counts, `filesz > memsz`, zero `phentsize`, huge `shnum`, string table without terminator, entry outside every segment, 64 MiB cap boundary |

Layers:

- Unit tests per class group, plus table-driven tests of `classify_word` for every primary opcode and every function value in the groups the classifier distinguishes.
- Independent decoder cross-check: `classify_word` is compared over generated words against an independent R5900 decoder used only as a development oracle. The ecosystem survey names a candidate for this role; it is not on the dependency allow-list and its use as a development dependency needs the project's dependency review ([rust-ecosystem.md](../research/rust-ecosystem.md), summary item 2). Words the oracle does not recognise must map to `Unknown` or be documented exceptions.
- Golden test: `analysis.json` for the synthetic rich executable is compared byte for byte (ignoring `generated_at`) with a checked-in golden file; the golden file is synthetic and redistributable.
- Property tests: sweeping a concatenation equals the sum of sweeping parts; no input panics; counts never exceed words swept.
- Schema privacy test (section 8).
- Fuzz targets: `parse_elf`, `inspect_iop_module`, `analyze_executable`; seeds from the builders.
- Local-only, never in CI: maintainers may compare aggregates (counts, ratios) against their own retail executables to calibrate the VU heuristic; only aggregates are written down, consistent with the policy in [reverse-engineering.md](../research/reverse-engineering.md), section 6.

## 11. Open questions

| Id | Question | Why it matters |
| --- | --- | --- |
| O-1 | Exact layout of the IOP module information section (name, version, sizes) and which type value identifies a module | Needed to fill the inventory correctly; confirm against public documentation and synthetic samples |
| O-2 | Thresholds and window size for the VU heuristic; acceptable false-positive rate | Without calibration the field is informational only |
| O-3 | Should a name table for syscall numbers ship as a data file, and from which public source? | Readability of reports versus provenance review |
| O-4 | Exit-code mapping for RF-ELF failures (the brief defines none) | CLI contract; decided in SDD-000 |
| O-5 | Should embedded-module scanning also cover compressed or encrypted module containers some titles use? | Out of scope until a test title needs it |
| O-6 | Whether the distinct-call-target count should be replaced by a list once the data policy allows addresses of function entries in agent-visible files | Policy question; metadata (addresses, counts) is allowed, bulk listings are not defined |
