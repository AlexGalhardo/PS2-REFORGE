# Compiler and recompilation

Applies to analysis code now and to the planned own-engine crates (`reforgeon-ir`, `reforgeon-translate`) later. The gate to start an own engine is measured criteria, not preference.

- Correctness before performance. Compiling is not correctness; reaching a menu is not "playable"; a fallback to an emulator is not a successful static recompilation.
- Every instruction implementation is derived from hardware specifications or permissive sources and has tests for: register semantics, endianness, overflow, sign extension, delay slots, alignment, floating point and SIMD where relevant.
- Cover discovery of functions, indirect jumps, overlays, loading, interrupts, DMA and timing with explicit tests or an explicit "not covered" note.
- Use where appropriate: property-based tests (`proptest`), differential tests against an authorised reference, golden tests, deterministic replay, fuzzing of parsers and decoders.
- Report the fraction of executed code that came from a run-time fallback with every compatibility level record.
- Never special-case a game inside universal translation code.
- Generated code and executables are translations of proprietary code: they stay under `builds/`, are never committed, uploaded or shared.
- Unsupported constructs fail with a clear error, never a silent approximation.
