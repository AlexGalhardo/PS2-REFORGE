# God of War II

## Summary

- Control title of the test set. It is the only title with a public full-campaign claim in an MIT-licensed recompiler.
- Current level: C4 shown, C6 likely but not confirmed by a person. Highest confirmed level for the record: C4.
- Evidence class: local result (spike S1, engine fork baseline `955a125621`).
- Heavy 3D activity ran at about 3x real time with no window for 3,600 frames without an abort.
- Picture accuracy, audio, controls and saves were not checked.
- No patches. No code of the project exists yet; this page records a spike, not a supported configuration.

## Identity

| Item | Value |
| --- | --- |
| Serial (`GameId`) | `SCUS-97481` |
| Region | NTSC-U |
| Disc version | Recorded in the local identity record; not published |
| Boot executable name | `SCUS_974.81` (serial-shaped, from the boot entry) |
| Engine and back-end | First engine (`native-recomp`), fork baseline commit `955a125621`; Direct3D 12 on Windows 11 |

## Subsystems the title stresses

Qualitative profile from the local analysis (class: local result).

- Exact vector-unit behaviour: the heaviest inline COP2 (VU0 macro mode) use of the set, many VU1 programs with code overlays, and a public emulator note that it needs exact VU flag handling.
- Mixed scalar floating point and COP2 code.
- Raw sector-address disc reads from a dual-layer disc, with media inside a large archive.
- IOP: a Sony sound library with a custom streaming layer and an IOP module embedded in the executable.
- Video inside the archive.
- Public emulator notes record several rendering workarounds (half-pixel offset, sprite alignment, auto-flush), so the graphics path is a likely source of differences.

## Known problems

| Item | Evidence class | Note |
| --- | --- | --- |
| None observed in the spike | local result | Absence of a failure in a headless run is not evidence of correctness |
| Not verified: picture, sound, controls, saves | local result | Frames were judged by statistics only, by project policy |
| Not verified: run-time compilation path | local result | Not exercised; the fallback fraction is unmeasured |

## Current level and evidence

| Item | Value |
| --- | --- |
| Highest confirmed level | C4 (first frames, no abort) |
| Likely, not confirmed | C6 (interactive gameplay) |
| Evidence | 3,600 frames without an abort; large counts of vector-unit program starts and graphics primitives, which only occur while 3D geometry is processed; all IOP modules on the disc ran; exploration found no new entry points; build completed in about three minutes |
| Evidence class | Local result; public database entries are verified facts about what those sources record |
| Fallback fraction | Not measured |

## Tests done

- Spike S1: disc to executable, then a headless run of 3,600 frames. Details in [spike S1](../research/spike-s1.md).
- No differential test against the reference emulator yet. No input replay yet.

## Patches

None.

## Next steps

1. A person with a controller confirms C5 and C6 (menus, then player control) and the report is written with `reforgeon report` once the CLI exists.
2. Reach C7: thirty minutes without a crash with frame time recorded.
3. Use this title as the measurement baseline for the [benchmark protocol](../testing/benchmark-protocol.md), against the reference emulator on the same machine.
4. Differential comparison of memory at known points with the reference emulator (planned, EPIC-014).

See the [matrix](matrix.md) for the other titles and [game compatibility research](../research/game-compatibility.md) for the public evidence.
