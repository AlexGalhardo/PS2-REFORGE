# Compatibility matrix

## Summary

- Six titles form the initial test set. All are NTSC-U discs and all are identified (level C1 or higher).
- Three titles were run through the first engine in spike S1: God of War II (C4 shown, C6 likely but not confirmed), Justice League Heroes (C4), Guitar Hero III (C3, stalls at start-up).
- Three titles were identified only: God of War, Dragon Ball Z: Budokai Tenkaichi 3, Marvel: Ultimate Alliance (C1).
- Every level shown here is a result for one engine reference. Results obtained with different engine references are never merged.
- Evidence is metadata only. No images, audio, hashes, file listings or disassembly are published.
- Nothing in this matrix means a platform or title is supported; no code of the project exists yet. See the level definitions in [SDD-000, section 5](../sdds/000-shared-definitions.md).

## Matrix

| Title | Serial | Region | Disc version | Engine reference | Level reached | Evidence | First failure | Next step |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| [God of War II](god-of-war-ii.md) (control title) | SCUS-97481 | NTSC-U | recorded locally, not published | fork baseline `955a125621` | C4 shown; C6 likely, not confirmed | Local result (spike S1): 3,600 frames without an abort, heavy 3D activity, about 3x real time with no window | None observed. Picture, sound and interactive control were not checked | Confirm C5 and C6 with a person and a controller; then C7 with frame time |
| [Justice League Heroes](justice-league-heroes.md) | SLUS-21304 | NTSC-U | recorded locally, not published | fork baseline `955a125621` | C4 | Local result (spike S1): 18,000 frames, stable, about 6x real time; activity pattern of videos and 2D menus | Gameplay not reached: automatic button presses did not start a level. C5 not confirmed | Play with a controller to confirm C5 and look for C6 |
| [Guitar Hero III: Legends of Rock](guitar-hero-iii.md) | SLUS-21672 | NTSC-U | recorded locally, not published | fork baseline `955a125621` | C3 | Local result (spike S1): the build completed; the program runs but waits in a loop | Start-up stall right after the audio-streaming IOP module loads (C4 not reached). Root cause not determined | Investigate the IOP audio-streaming and file I/O path (EPIC-015) |
| [God of War](god-of-war.md) | SCUS-97399 | NTSC-U | recorded locally, not published | — | C1 | Local result: disc identified by the survey | Not run | Run the Phase 3 sequence: analyse, build, run |
| [Dragon Ball Z: Budokai Tenkaichi 3](dragon-ball-z-budokai-tenkaichi-3.md) | SLUS-21678 | NTSC-U | recorded locally, not published | — | C1 | Local result: disc identified by the survey | Not run | Run the Phase 3 sequence; check whether the engine accepts a CHD image |
| [Marvel: Ultimate Alliance](marvel-ultimate-alliance.md) | SLUS-21374 | NTSC-U | recorded locally, not published | — | C1 | Local result: disc identified by the survey | Not run | Run the Phase 3 sequence |

Notes:

- "Fork baseline `955a125621`" is the commit of the engine the project forks, used unmodified in spike S1. The full `EngineRef` (kind, full commit, toolchain manifest hash) is recorded in each build manifest once the adapter exists.
- The fraction of executed code that came from a run-time fallback was not measured in spike S1. For the three run titles, the run-time compilation path was not exercised, so `fallback_fraction` is "not measured" rather than zero.
- "Disc version" is the `VER` value of the disc's `SYSTEM.CNF`. It is stored in the local identity record and is not repeated here.
- Public emulator databases list all six titles as playable on PCSX2, which serves as the oracle (see [emulators](../research/emulators.md) and [game compatibility](../research/game-compatibility.md)).

## Level definitions

The levels C0 to C9, their required evidence and their rules are defined once, in [SDD-000, section 5](../sdds/000-shared-definitions.md). This matrix does not restate them. The points that matter when reading it:

- A level is claimed only with its evidence attached. A "likely" or "not confirmed" result is recorded as the highest confirmed level plus a note.
- Levels are cumulative per engine reference.
- A level reached only through an emulator fallback is not a successful static recompilation.
- For Guitar Hero III, C7 additionally requires a measurement of audio latency and drift against the reference emulator (see [benchmark protocol](../testing/benchmark-protocol.md)).

## Updating the matrix

1. A row changes only when a compatibility report (`compat-report.json`) with evidence exists for that title and engine reference.
2. Change the level, the evidence, the first failure and the next step together, and update the title's page in the same change.
3. Add a CHANGELOG entry for any level change.
4. Never copy game content, images, hashes or local paths into the matrix or the title pages.
