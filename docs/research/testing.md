# Testing strategy: a review of the migrate-to-rust skill, oracles, fixtures and translator correctness

Consulted 2026-11-28. Nothing described here was executed, built or cloned by this project.

## Summary

1. The ideas in the `migrate-to-rust` skill (stages, golden outputs, A/B parity with a logged tolerance, bounded self-correction, an append-only test ledger) transfer to a binary recompiler; its source-level audit, SoA/SIMD stage, infographic and global `#![forbid(unsafe_code)]` do not. Three conflicts with project rules are listed in section 1.4. High confidence on content (verified fact), medium on the adaptation (inference).
2. PCSX2 as an oracle has few real hooks (verified fact): PINE (16 opcodes; EE memory plus savestate/title/status), savestates (zip of raw memories), GS dumps with a headless runner (GS only), `.p2m2` input recordings and trace logs. No registers, breakpoints, stepping or gdb stub.
3. Best redistributable conformance set: `ps2autotests` (ISC, hardware-captured expected outputs per its README, frozen since 2019). QEMU has an R5900 implementation with 8 tests; SingleStepTests has an r3000 set but no R5900 set.
4. Correctness techniques for a translator: per-instruction differential fuzzing, per-function translation validation, property tests, deterministic replay. Proposed tolerance policy (inference): integer and memory exact; R5900 floating point and VU bit-exact; epsilon only for audio and video.
5. Proposed strategy (inference, section 6): local-only tests with retail games versus public CI with redistributable fixtures only.
6. Rust tooling versions are the latest stable on 2026-11-28; adding any of them as a dependency needs project approval.

## Evidence classes

**[VF]** verified fact; **[DC]** developer claim; **[INF]** inference; **[HYP]** hypothesis.

## 1. The `migrate-to-rust` skill (google/skills)

### 1.1 Commit and files read

Commit consulted: `10c799ee69bcdb10b82836403d1531bfcc3d9d24` (2026-11-27), path `skills/developers/migrate-to-rust` (VF). Repository licence not verified.

| File | Size | Read |
| --- | --- | --- |
| `SKILL.md` | 12,536 bytes | in full |
| `references/pgo_and_telemetry_guide.md` | 17,673 bytes | in full |
| `scripts/telemetry.py` | 42,399 bytes | partly (constants and buckets, model resolution via the `MIGRATE_TO_RUST_MODEL` environment variable, derived metrics and scorecard) plus a grep of all function/subparser definitions; confirmed to import only the Python standard library and to contain no network or subprocess calls (it is a local JSON ledger and HTML renderer) |
| `references/infographic_template.html` | 63,070 bytes | not read; grep only (loads Google Fonts; no other external references) |

No instruction-like text aimed at a reader other than the skill's own prescriptions was found.

### 1.2 What it prescribes

- **Role and goal:** migrate legacy C++/Fortran/Java/Python/C/Shell to "100% Safe, PGO-tuned Rust" with live telemetry, a first-person narrative and an HTML infographic.
- **Stage 0:** clone; initialise `migration_telemetry.json`; run a census scan; then a confirmation gate presenting the build command, run command and directory before compiling or running cloned code. Capture golden outputs across deterministic seeds and log baseline wall time and peak RSS.
- **Stage 1:** audit (latent bugs, performance, safety, hygiene, architecture), then a six-section blueprint (audit, target architecture with a legacy-to-Rust mapping, API modernisation, test/fuzz/parity strategy, four-stage benchmark and PGO plan, phased roadmap), then proceed directly to Stage 2.
- **Stage 2:** workspace with `#![forbid(unsafe_code)]`, a deterministic PRNG parity layer, files of at most 400 lines (hard limit 600), full rustdoc with doc-tests; `safe_rust` then `soa_simd` benchmarks. A test loop (unit, doc, `proptest`; `cargo test --all-targets`, `--doc`, `clippy --all-targets`) logs every run. Parity: A/B legacy versus Rust over N seeds within a documented epsilon, logging each iteration and bisecting the first divergence. PGO: `-Cprofile-generate`, 3-5 workloads, `llvm-profdata merge`, `-Cprofile-use` with `lto="fat"`, `codegen-units=1`, `panic="abort"`; re-verify tests and parity on the PGO binary.
- **Loop limits:** bounded self-healing of at most 5 iterations or 15 minutes per phase, then record the partial state and document the gap.
- **Definition of done:** forbid(unsafe) crate, zero clippy warnings (documented exceptions), tests with proptest and at least 95% branch coverage, A/B parity, four logged benchmark stages, rendered infographic.
- **Telemetry:** `scripts/telemetry.py` subcommands (init, start/end-bucket, scan-codebase, log-opportunity, log-test-run, log-parity-run, log-benchmark, log-spotlight, set-story, render-infographic), time buckets and a scorecard computed from measured values.

### 1.3 Idea, transfer, adaptation

The adaptation column is inference.

| Idea | Transfers? | Adaptation here |
| --- | --- | --- |
| Golden capture before changing anything | Yes | Oracle traces/state (PCSX2, hardware via ps2autotests), not a legacy build |
| Deterministic seeds | Yes | Seeds for instruction fuzzing and deterministic input replay |
| A/B parity with a tolerance logged per iteration | Yes | Interpreter/oracle versus translated code; tolerance by data class (section 4) |
| Bisect the first divergence | Yes | First diverging instruction/PC or frame |
| Bounded self-correction, record partial state | Yes | Same rule; document gaps |
| Append-only test-run ledger | Yes | Small custom schema; no dependency on the Python script |
| Staged performance baselines | Yes, reinterpreted | The speed baseline is PCSX2 itself; timing parity is not a goal |
| PGO as a late optional step | Yes | Only after correctness |
| Logging latent bugs found in the reference | Yes | Differences between PCSX2 and hardware |
| Stage 0 confirmation gate | Partly | Stricter than needed: the reference is only read; the oracle is a separately installed binary |
| Source audit and legacy-to-Rust mapping | No | No source; use symbol/function maps |
| LOC, comment-density and nesting metrics | No | Irrelevant for generated code |
| SoA/SIMD stage | No | Generated code is not hand-ported |
| First-person story and infographic | No | Cosmetic |
| 95% branch coverage of the translator crate | Partly | Useful for the translator but says nothing about guest-code coverage, which needs guest-level coverage (functions/instructions executed) |
| Epsilon on outputs | Partly | Integer/memory exact; FP bit-exact; epsilon only for audio/video |

Gaps the skill does not cover: translation validation, per-instruction differential fuzzing, completeness of code discovery, handling of unknown code at runtime, HLE conformance.

### 1.4 Conflicts with project rules

1. **Stage approval gates versus continuous progression.** The skill moves from Stage 1 to Stage 2 "without pausing between milestones" and lets the agent judge "Definition of Done". Adaptation: keep the Stage 0 gate and add gates at every stage boundary.
2. **`#![forbid(unsafe_code)]` and a "0 unsafe blocks" metric versus isolated, justified `unsafe` in a runtime.** A runtime needs `unsafe` for guest memory access, code pages (JIT) and FFI. Adaptation: `forbid(unsafe_code)` in the analyzer and translator front-end crates; `deny(unsafe_code)` with justified `#[allow]` and SAFETY comments in the runtime crate; Miri on the isolated pieces; track unsafe blocks as a metric rather than a zero target.
3. **Reference code is never executed versus Stage 0 "confirm then build/run the cloned legacy code".** Here the reference is only read; the oracle is a separately installed emulator binary and parity uses its outputs.

## 2. Differential testing against PCSX2: every hook that exists

All verified facts, PCSX2 master `c8e5f5692753`, release v2.8.2, 2026-11-28. Per-hook detail is in `emulators.md`.

| Hook | Use for differential testing | Limit |
| --- | --- | --- |
| PINE (slot 28011): Read8/16/32/64, Write8/16/32/64, Version, SaveState, LoadState, Title, ID, UUID, GameVersion, Status (re-checked) | Compare EE RAM at known points; drive savestates | No registers, breakpoints, stepping, run-N-cycles, IOP/VU; reply at most 450000 bytes |
| Savestates | Seed guest memory from the raw memory blobs (INF) | Register file inside `Internal Structures.dat` (format not read) |
| GS dump and `pcsx2-gsrunner` | Scriptable GS oracle (headless, `-surfaceless`); compare a custom renderer with PCSX2's software renderer | GS only |
| `-elf` | Run test ELFs under PCSX2 (INF) | No "run N frames and exit" flag found |
| `.p2m2` plus start savestate | Deterministic input replay | Cross-version determinism not verified |
| `TraceLogsEE` trace categories | Coarse per-instruction oracle (INF) | Heavy; format not verified |
| Qt debugger | Manual inspection | No gdb stub found (file names only) |
| `tests/ctest` | n/a | No CPU conformance suite |

- A BIOS is required, so tests depending on PCSX2 run locally or in private CI. PCSX2 is GPL-3.0+: treat it as an external binary and do not copy code (not legal advice).
- A scriptable alternative candidate is PS2e (gdb stub for EE/IOP, `--cycles`, headless): developer claim, accuracy unverified (HYP).

## 3. Other oracles and fixtures

| Source | Licence | What it offers | Limits |
| --- | --- | --- | --- |
| `unknownbrackets/ps2autotests` (HEAD `97469ffbed`, 2019-11-16, 32 stars) | ISC | Test programs with `.expected` captured from hardware (DC): `cpu/{ee, ee_cop0, ee_fpu, ee_simd, iop, vu0_macro}`, `dma/{dmac, spr, vif}`, `gs`, `kernel`, `memory/ee`, `vu`; prebuilt `.elf`/`.irx`; stdout output | Frozen; hardware validity is a claim; boot without a BIOS under a recompiled runtime not verified |
| QEMU TCG R5900 (`tx79.decode`, `tx79_translate.c`, 8 `test_r5900_*` tests) | GPL-2.0-or-later | Independent R5900 implementation; mult/div/HI-LO tests | Small coverage; MMI not verified; do not copy code |
| SingleStepTests | r3000: MIT | Per-instruction R3000 tests (PS1, from ares), useful for the IOP (INF) | No R5900 set (organisation listing verified); a project set must be generated from an oracle |
| Dolphin FifoCI | BSD-2-Clause | GPU FIFO replay and frame comparison; PS2 analogue is GS dump plus gsrunner | Precedent only |
| PSXRecomp conformance lane | NOASSERTION | PS1 precedent: test ROMs (`ps1-tests`, MIT) pinned by commit, oracle logs, hash receipts; `gte-test-all` 1,150 of 1,150 (DC) after the oracle exposed bugs | Results are claims |
| ps2sdk / ps2dev (self-built ELFs) | AFL-2.0 / MIT | Self-authored redistributable ELFs | Code patterns differ from retail |
| Open homebrew | Open PS2 Loader AFL-3.0; wLaunchELF NOASSERTION | Possible fixtures | Prefer self-built ELFs |

- No other public R5900 CPU test ROMs were found (search not exhaustive). RPCS3 and the mGBA suite were not read.
- BIOS images and commercial games cannot be CI fixtures; tests that need them run locally or in private CI.

## 4. Compiler-correctness techniques for a binary translator

### 4.1 Techniques

- **Per-instruction differential fuzzing:** random register/memory state plus a short instruction sequence, run on an oracle interpreter (own, PCSX2 or QEMU) and on translated code, compare full state (128-bit GPRs, HI/LO/HI1/LO1, FPU, FCR, VU0 where used, memory). Precedents verified to exist: Cranelift `fuzzgen` and `interpreter`, wasmtime `cranelift-fuzzgen.rs` and `differential.rs`, QEMU `tests/tcg` and R5900 system tests, JSON per-instruction R3000 tests. The RISU/QEMU random-instruction method is general knowledge and was not re-verified.
- **Translation validation (INF/HYP):** run interpreter and translated code from the same savestate for N instructions per function and compare state; needs a built-in interpreter (also the PSXRecomp lesson).
- **Property tests (`proptest`):** decoder/encoder round trips, delay-slot and branch-likely invariants, address translation, softfloat identities; totality (every decodable opcode either translates or is reported, never silently dropped).
- **Deterministic replay:** input recording plus savestate plus fixed RNG; golden state hashes (e.g. eeMemory plus registers at frame N) compared across runs and against the oracle.

### 4.2 Tolerance policy (inference: proposed, not adopted)

| Data | Policy |
| --- | --- |
| Integers and memory | Exact |
| FPU and VU (R5900 FP is non-IEEE) | Bit-exact with a soft-float model; no epsilon |
| Audio | Sample hash if the SPU2 model is deterministic, or a dB tolerance for resampled output |
| Video | Exact with a software GS; perceptual threshold (SSIM or maximum per-pixel delta, calibrated per game) with a GPU renderer |
| Timing | Not compared |

## 5. Rust test tooling

crates.io `max_stable_version`, 2026-11-28 (VF). "Per GitHub" means repository metadata.

| Tool | Stable | Licence | Maturity / notes |
| --- | --- | --- | --- |
| cargo-nextest | 0.9.152 | Apache-2.0 (repository) | active (push 2026-11-27) |
| proptest | 1.12.0 | Apache-2.0 per GitHub (crate MIT OR Apache-2.0, to confirm in Cargo.toml) | active |
| cargo-fuzz | 0.13.2 | Apache-2.0 per GitHub | libfuzzer-sys 0.4.13, arbitrary 1.5.0 |
| cargo-llvm-cov | 0.9.2 | Apache-2.0 per GitHub | active |
| cargo-mutants | 27.1.0 | MIT | released 2026-06 |
| Miri | rustup component (nightly) | Apache-2.0 per GitHub | no GitHub releases; checks unsafe only, slow, no FFI to arbitrary native code |
| criterion | 0.8.2 | Apache-2.0 per GitHub | maintained fork at `criterion-rs/criterion.rs` (active 2026-11-24); the original repository last pushed 2026-04-23 |
| insta | 1.49.0 | not checked | snapshot tests, useful for golden traces |

Adding any of these as a dependency requires prior project approval; the versions are the latest stable at consultation.

## 6. Proposed strategy (inference and proposal, not a decision)

- **Local-only tests with retail games and a BIOS:** differential runs against PCSX2 (savestate, PINE, gsrunner), `.p2m2` replays, golden state hashes, frame comparison. Results and data stay on the developer's machine; no third-party assets enter the repository.
- **Public CI with redistributable fixtures only:** translator unit and property tests, differential fuzzing against the project's own interpreter, self-built ELFs from ps2sdk/ps2dev (Docker image with a pinned tag), and ps2autotests binaries (ISC) once confirmed to boot without a BIOS. If they do not, move that lane to private CI.
- Supporting rules: isolate `unsafe` and check it with Miri, keep the own interpreter as a permanent oracle for the translator, use a small test-ledger schema, and gate each stage on approval.

## Open inconsistencies

- One source note says the guide was read in full by the first reader; the re-check read only sections 1-2. Both readings are recorded; no content conflict.
- The same notes describe the oracle both as an emulator binary and, in the conflict analysis, as "not cloned code"; the distinction kept here is a separately installed binary versus cloned and executed source.
- The repository licence of `google/skills` was not recorded; no source contradicts this. Update 2026-11-28: the `LICENSE` file at the root of the repository is the Apache-2.0 text (<https://raw.githubusercontent.com/google/skills/HEAD/LICENSE>, read on that date). This matches `docs/references.md`. The record above is kept as written.

## Not verified

- The `google/skills` repository licence (settled on 2026-11-28, see the update above); the full content of `telemetry.py`; `infographic_template.html` (not read).
- Hardware validity of ps2autotests `.expected` files; whether its ELFs boot without a BIOS under a recompiled runtime.
- PCSX2 trace log format and volume; `.p2m2` determinism across versions; the register layout in savestates; whether PINE reaches IOP/VU; whether `-nogui` is truly headless.
- MMI coverage in QEMU's R5900 tests; third-party R5900 test suites outside the SingleStepTests organisation; Dolphin/RPCS3-specific fuzzing; RISU.
- Crate licences of proptest and nextest (repository metadata only); the `insta` licence.
- The practical effectiveness of the strategy in section 6: it is a proposal, not validated.
