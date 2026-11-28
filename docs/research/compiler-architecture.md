# Compilation architectures (A-G) and feasibility verdict

Sources: README files and source trees of the projects named below, at the commits cited in each block, consulted 2026-11-28. Nothing was cloned, built or run by the project; every "it runs" statement is a third-party claim. Related documents: `recompilers.md`, `emulators.md`, `testing.md`, `ps2-hardware.md`, `rust-ecosystem.md`, `cross-platform.md`.

Evidence classes: verified fact / developer claim / inference / hypothesis / local result.

## Summary

- Verdict: purely static recompilation of generic PS2 software is not viable. What exists and works is AOT plus a fallback for code not seen at build time (option E), with the rest of the console emulated. Confidence: high (five independent projects converge on this).
- First vertical slice: option F, using `exoteric33/ps2-native-recomp` (MIT) as an external process, starting with God of War II. Confidence: medium (the project is one month old, has one author, and nothing was run by the project).
- Long term (a hypothesis to prove, not a decision): E with a runtime and translator written in Rust; back-end D (Cranelift, in process) as first bet, A (emit C, build with an embedded clang) as plan B, C (LLVM) only as a future optimiser layer if measurement justifies it.
- B (generate Rust) and G (PCSX2 core) are rejected as product directions; G remains useful as a test oracle.
- A custom IR is not yet justified. Its benefit (one translator for AOT, runtime-discovered code and the reference interpreter, with no toolchain on the user's machine) is plausible but not demonstrated. Spike S2 decides.
- EE code speed is probably not the bottleneck: the two projects that measured point at the GS and the VUs. Choose a back-end for compile latency and absence of a toolchain, not for peak code quality. Confidence: medium (two developer claims, no measurement by the project).
- Largest uncertainty: whether an existing recompiler really runs the project's test titles, and where frame time goes. Spike S1 answers this in days.
- Premise to question: today's best PS2 recompiler is slower than PCSX2 in every scene its own author measured, so "faster than an emulator" cannot be a product promise.

## 1. The seven paths against the evidence

| Option | Who already does it | State of the evidence |
| --- | --- | --- |
| A) ELF to C/C++ to Clang/MSVC | N64Recomp, XenonRecomp, PS2Recomp, ps2-web-recomp, ps2-native-recomp | Only path with commercial games reported running (developer claim; READMEs checked) |
| B) ELF to Rust to rustc | Nobody at scale. Kirikae has a Rust back-end described as "reference, small programs" | Negative search plus rust-lang/rust issue 122944 (giant function: 30 min, over 32 GB) |
| C) Own IR to LLVM | RPCS3 (PPU/SPU): embedded LLVM, AOT on first run, `.obj` cache by hash | Verified fact in the RPCS3 code; no precedent for PS2 |
| D) Own IR to Cranelift | Kirikae (Switch to x64, preview): one `.obj` per 1024 functions plus an interpreter | One small project; no production emulator on Cranelift found |
| E) AOT + fallback | ps2-web-recomp, ps2-native-recomp, ps-recomp, PSXRecomp (PS1), Kirikae | Dominant pattern; PS2Recomp, which has no fallback, needs per-game TOML/stubs |
| F) Reuse an existing recompiler | Ports of God of War, Budokai Tenkaichi 3 and Guitar Hero 2 (GHClassic) over PS2Recomp; ps2-native-recomp derives from ps2-web-recomp | Feasible today; the licence decides (MIT vs GPL-3.0) |
| G) PCSX2 core + AOT | `luisbraganca/ps2n` | Works on 8 games (claim), but at 0.93-1.00x of PCSX2 time: no gain |

## 2. Criteria comparison

Scale: ++ strong, + good, 0 neutral, - weak, -- blocking. Each rating is an inference from the facts in section 3.

| Criterion | A (C/C++) | B (Rust) | C (LLVM) | D (Cranelift) | E (structure) | F (reuse) | G (PCSX2) |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| Correctness | + (C undefined behaviour is a risk) | + | ++ (explicit semantics in the IR) | ++ | required | 0 (inherits others' bugs) | ++ (mature) |
| Code performance | ++ | ++ | ++ | + (about 14% behind LLVM on wasm) | n/a | + | ++ |
| Compile time | - (minutes; pauses at runtime) | -- | - | ++ | n/a | - | - |
| Portability (Win/Linux/macOS ARM64) | + (needs a toolchain per OS) | - | - (ship LLVM per OS) | + (no `eh_frame` on Mach-O; W^X on macOS) | n/a | 0 | 0 |
| Debugging | ++ (readable code, native debugger) | + | 0 | - (weak debug info) | n/a | + | + |
| Modding (hooks, patches) | ++ (replace a function by symbol) | + | + | + (own dispatch table) | n/a | 0 | - |
| Licensing | ++ | ++ | ++ (Apache + LLVM exception) | ++ (same) | n/a | MIT ok / GPL taints | -- (GPL-3.0+ for the whole project) |
| Security | - (external compiler processing generated code; downloaded DLL/zip) | - | + | ++ (in process, Rust) | n/a | - | 0 |
| Engineering cost | + | -- | -- | - | high, unavoidable | ++ at the start | + |
| Testability | + | + | ++ | ++ (interpretable IR = internal oracle) | n/a | - | + |
| Ergonomics for automated contributors | + | + | - | ++ (all Rust, one `cargo test`) | n/a | - (foreign C++) | -- (huge C++ code base) |
| Does the user need a toolchain? | Yes, or embed clang | Yes (rustup + linker) | No | No, if loaded in process | n/a | Yes | Yes (PCSX2 build) |

### How each option handles the four hard problems

| Problem | A | C / D | F (ps2-native-recomp) | F (PS2Recomp) | G |
| --- | --- | --- | --- | --- | --- |
| Indirect jumps | Address-to-function table at runtime; `switch` for detected jump tables | Same, with the table under our control | Same plus fallback | `lookupFunction`; failure = log and unwind | PCSX2 dispatcher |
| Code generated/loaded at runtime | External compiler at runtime (pause of seconds to minutes) or an interpreter | In-process compilation (ms) or an interpreter | Translates, builds with an embedded clang, loads the library; validates by original words | Not supported; RFC 438 open | Interpreted, then compiled |
| Overlays | Recompile each image plus a table swap | Same | Covered by the mechanism above | Open | Covered |
| VU microcode | Record in test runs, translate by hash, interpret the unknown | Same, with the same back-end as the EE | Does exactly this | `ps2xVuGen` plus a VIF1 interpreter | PCSX2 microVU |

## 3. Discriminating facts

```text
- Claim: Every static recompiler with commercial games reported emits C/C++.
  Class: verified fact (about the output) / developer claim (about "games running") | Confidence: high / medium
  Source: READMEs of N64Recomp@598ce20, XenonRecomp@ddd128b, PS2Recomp@ccc1655, ps2-web-recomp@d8a0a45,
          ps2-native-recomp@955a125, consulted 2026-11-28
  Evidence: README statements of each project
  Limits: nothing was compiled or run by the project
```

```text
- Claim: ps2-native-recomp needs a C++ compiler on the user's machine at runtime, and solves this by
         downloading llvm-mingw by itself.
  Class: verified fact (README) | Confidence: high
  Source: https://github.com/exoteric33/ps2-native-recomp README @ 955a125621, checked 2026-11-28
  Evidence: "A real C++ compiler turns the result into a small library. (So a C++ compiler must be on the PC;
            the app brings its own.)"; "llvm-mingw is a plain zip that the app can download by itself"
  Limits: download size and pause durations not measured; issues 147 and 112 report black screens and
          freezes of seconds to minutes (secondhand report; the issues were not re-read in full)
```

```text
- Claim: Replacing PCSX2's dynarecs with AOT code brings no relevant speed gain.
  Class: developer claim | Confidence: medium
  Source: https://github.com/luisbraganca/ps2n README @ bbe4e561e7, checked 2026-11-28
  Evidence: times of 0.93 to 1.00x of stock PCSX2, in the maintainer's own sessions
  Limits: 8 games, one author, methodology not audited
```

```text
- Claim: In the best current PS2 recompiler, time goes to the GS, not the EE, and PCSX2 is faster.
  Class: developer claim | Confidence: medium
  Source: ps2-native-recomp README @ 955a125621 ("PCSX2 was faster in every scene"; "This is where most of
          the time goes", GS section)
  Limits: one laptop, scenes chosen by the author
```

- **Cost of compiling generated C++** (README/catalogue claims, no primary benchmark): 20-60 min on first build (GTA Vice City Stories, PS2); about 16 GB of RAM and about 10 GB of disk, about 7,800 source files (BT3-Recomp); "ISO to page in 3.5 min, 8 cores" (ps2-web-recomp, God of War II). The order-of-magnitude difference between them comes from granularity (units of 16 KiB of guest code vs. one file per function) and was not explained by measurement.
- **Cranelift 0.138.0:** emits ELF/COFF/Mach-O; `i128` "may not be supported by all instructions in all backends"; no `__eh_frame` on Mach-O; `cranelift-jit` describes itself as "extremely experimental" and does not use `MAP_JIT`. Compilation about 10x faster and code about 14% slower than LLVM on wasm workloads (project claim; not emulator code).
- **Embedded LLVM:** `inkwell` 0.11.0 covers LLVM 12-23; requires building/pinning LLVM per platform; RPCS3 proves the "no compiler on the user's machine" model.
- **Local result:** all six executables contain 21-34 call sites of `FlushCache`. Headless analysis resolved the target of about 1-6% of indirect calls (for example 21 of 2,327 in one title and 299 of 34,374 in the largest), and in the largest executable left 361 of 550 computed jumps without a destination. A run-time dispatch table is therefore not optional for any of the test titles. See `reverse-engineering.md`.

## 4. Why not B and not G

**B (generate Rust).** It gives LLVM the same volume of IR as A, adds borrowck/MIR, and requires `rustup` plus a linker on the user's machine. No precedent at scale. Rust's guarantees do not apply to code that manipulates a register array and flat memory. Dominated by A (build speed) and by D (time to first run). Condition to reopen: a measurement showing rustc is competitive at 1 M or more translated instructions.

**G (PCSX2 core).** It conflicts with three fixed decisions at once: Rust-first (inherits hundreds of thousands of lines of C++), freedom to choose the licence (GPL-3.0+ would be mandatory), and independence from a BIOS. And the only project that tried it did not get faster than PCSX2. It is "PCSX2 with one extra step". It serves as an **oracle** in a separate process.

## 5. Verdict

### First vertical slice (Phase 1)

**F with `exoteric33/ps2-native-recomp` as an external tool**, driven by the project's Rust code through its command line: import disc, identify, invoke the tool, run.

- Why: it is MIT, does not need a BIOS, needs no per-game configuration (claim), and lists two of the project's initial test titles (God of War II "played from start to end"; God of War up to the first fight).
- What this is **not**: it is not the project's own recompiler, proves nothing about Rust, and is not the basis of the product. It is a baseline and study material.
- Mandatory boundary: separate process, no code copied into the workspace, input/output contract defined by the project, so that swapping the back-end in Phase 4 does not break the launcher.
- Runner-up: `ran-j/PS2Recomp` (largest community, 20+ contributors), but GPL-3.0, no fallback, and manual work per game.

### Long term

**E with a Rust runtime and translator**, in three layers (the design of PSXRecomp and ps2-native-recomp):

1. AOT of what static analysis finds.
2. Code discovered at runtime: translated by the *same* translator, compiled in process and cached on disk by content hash.
3. A reference interpreter for the rest, which is also the internal oracle for differential tests.

Back-end: **D first**, because it is the only one that delivers layers 1 and 2 without an external toolchain and without C++ in the build, with millisecond latency. **A as plan B** (emit C from the same IR and build with an embedded clang, an already proven path). **C** stays as an optional optimiser layer, only with measurement.

A custom IR enters as a **hypothesis**: it is only justified if D or C is adopted and the reference interpreter consumes it. If spike S2 fails and the project stays on A, the IR can be skipped in favour of a direct emitter, as all existing recompilers do.

### Abandonment criteria

| Path | Abandon if... |
| --- | --- |
| F / ps2-native-recomp | (a) it cannot take God of War II (the control) to gameplay on Windows 11 within 2 days of effort (failure on Guitar Hero III or Justice League Heroes does **not** invalidate F, it only shows the tool's limit); or (b) the planned provenance audit finds GPL code in the repository; or (c) the project stops (30 days without commits) before the project has its own slice |
| D / Cranelift | (a) 128-bit/MMI operations cannot be expressed without falling back to `i128` unsupported on x86-64 *or* aarch64; or (b) EE code is 2x or more slower than clang `-O2` *and* the EE accounts for over 30% of frame time; or (c) executable memory on macOS ARM64 requires giving up notarisation |
| A as plan B | embedding clang requires redistributing Microsoft CRT/SDK without a clear licence (llvm-mingw sidesteps this; to be confirmed) |
| E / "static" as positioning | more than about 20% of the code executed in gameplay comes from layer 2 or 3 in the test titles; then the product is an emulator with an AOT cache and should be described that way |
| The project as "faster than an emulator" | after Phase 1, no scene of the test titles runs faster than on PCSX2 and there is no concrete renderer plan; the value becomes modding, extensions and native integration |

### Spikes

**S1: "Where is the time and how much code is dynamic?"** (resolves the largest uncertainty; 2-4 days; requires approval to run third-party code).
Build `ps2-native-recomp` at a pinned commit and run, in this order: God of War II as the control, then Justice League Heroes and Guitar Hero III, the two titles the maintainers chose as first test targets and which appear on no recompiler's list. Measure in each: build time; number and duration of runtime compile pauses; the fraction of executed code that came from AOT, runtime compilation and the interpreter; frame time split into EE / VU / GS / IOP; the same scene on PCSX2 v2.8.2; for Guitar Hero III, audio latency and drift. Record how far each title gets (C3-C7) and the first failure.
The result decides: whether F is right for Phase 1; whether layer 2 must be fast (favours D) or rare (A suffices); whether an EE back-end is worth the investment or the problem is the renderer.

**S2: "Is Cranelift suitable for the R5900?"** (3-5 days; no third-party code, no game images).
A minimal R5900 decoder plus translation to Cranelift IR of a subset (32/64-bit integers, `lq`/`sq`, 10 MMI instructions, FPU with clamp) plus a reference interpreter of the same IR. Run the CPU programs of `ps2autotests` (ISC) and a differential fuzzer interpreter vs. compiled. Measure compile time per 1,000 instructions and speed against the same fragment in C with clang `-O2`, on x86-64 and aarch64.
The result decides: D or A as back-end, and whether a custom IR pays for itself.

## 6. What the `migrate-to-rust` skill adds here

Details and the list of what was read are in `testing.md`. For the compiler architecture:

| Skill idea | Adaptation |
| --- | --- |
| Baseline and golden outputs before changing anything | Capture oracle state (PCSX2 savestates, `ps2autotests` output) before writing each translation |
| A/B parity with seeds and epsilon | Interpreter vs. compiled, and the project's runtime vs. PCSX2; **exact** for integers, memory and FPU; epsilon only for audio and image |
| Self-correction loop with a cap (5 iterations) | Applies to automated contributors: after the cap, record the remaining divergence instead of insisting |
| Telemetry ledger | One file per game build: functions discovered, AOT coverage, fallbacks, time per stage; feeds the compatibility report |
| PGO with `llvm-profdata` | Applicable to the Rust runtime and, in plan B, to the generated C. Not applicable to Cranelift. Evaluate only in the performance phase |
| `#![forbid(unsafe_code)]` | **Conflict.** Proposal for an ADR: `forbid` in the analysis, decoding, IR and CLI crates; `deny` with justified exceptions (`// SAFETY:`) in the emulated-memory, executable-code and FFI crates; generated code has its own policy (it is not Rust) |
| Continuous advance between stages | **Conflict.** This project's approval gates prevail |
| Build and run the clone | **Conflict.** Here the confirmation gate becomes a general rule: no reference is executed without specific approval (the case of spike S1) |

## 7. Not verified

- No recompiler was built or run; every "it runs" statement is a third-party claim.
- Compile times and RAM: README prose only, no primary measurement.
- `i128` performance and SIMD coverage in Cranelift for R5900 operations; code quality on an emulator workload.
- Apple requirements for JIT/AOT (the pages did not open in the tool); Windows CFG/ACG policies.
- Redistribution licence of the Microsoft CRT/SDK and the Apple SDK; contents and licence of llvm-mingw.
- Why the projects prefer clang-cl over `cl.exe`.
- The real fraction of dynamic code in the initial test titles (this is what S1 measures).
