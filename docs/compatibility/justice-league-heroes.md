# Justice League Heroes

## Summary

- Second title of the test set and the first with no safety net: no PS2 recompiler publicly cites it.
- Current level: C4. C5 is not confirmed and C6 was not reached.
- Evidence class: local result (spike S1, engine fork baseline `955a125621`).
- It ran stably for 18,000 frames at about 6x real time with no window, but the activity pattern is videos and 2D menus. Automatic button presses did not start a level.
- Technically complementary to God of War II: FPU-dominated code, heavy indirect calls, VU0 microprograms, video decoded on the main CPU.
- No patches. This page records a spike, not a supported configuration.

## Identity

| Item | Value |
| --- | --- |
| Serial (`GameId`) | `SLUS-21304` |
| Region | NTSC-U |
| Disc version | Recorded in the local identity record; not published |
| Boot executable name | `SLUS_213.04` (serial-shaped, from the boot entry) |
| Engine and back-end | First engine (`native-recomp`), fork baseline commit `955a125621`; Direct3D 12 on Windows 11 |

## Subsystems the title stresses

Qualitative profile (class: local result).

- Indirect calls: the heaviest use in the set (C++ virtual dispatch), several times that of the God of War titles. This stresses discovery of code reached only through indirect jumps.
- Scalar floating point dominates; almost no inline COP2 code.
- VU0 microprograms are called; VU microcode is present with overlays.
- Bink video decoded on the main CPU, with no use of the image processing unit.
- Many files on a single-layer disc instead of raw sector reads.
- IOP: an unnamed custom module on the disc and audio middleware code embedded in the executable.
- Public emulator notes record a need for a stronger vector-unit clamping mode, so vector arithmetic details can matter once gameplay starts.

## Known problems

| Item | Evidence class | Note |
| --- | --- | --- |
| Gameplay not reached | local result | Automatic input did not start a level; a person with a controller is needed |
| Public note on vector clamping (capes render incorrectly with weaker clamping) | verified fact (emulator database) | Symptom recorded by that source; the cause is not stated |
| Network code present | verified fact (public) | Dispensable offline |

## Current level and evidence

| Item | Value |
| --- | --- |
| Highest confirmed level | C4 |
| Evidence | 18,000 frames without an abort at 60 pictures per second of console time; only video and menu activity pattern; very few vector-unit program starts; exploration found no new entry points; build completed in about one minute |
| Evidence class | Local result |
| Fallback fraction | Not measured |

## Tests done

- Spike S1: disc to executable, then a headless run of 18,000 frames. Details in [spike S1](../research/spike-s1.md).
- No differential test yet. No scripted input yet.

## Patches

None.

## Next steps

1. Play with a controller to confirm C5 (menus) and try to reach C6 (a level).
2. If gameplay starts, record the first rendering or arithmetic difference against the reference emulator and its subsystem.
3. Find out what the unnamed custom IOP module does (metadata and short strings only; any disassembly excerpt of audio middleware follows the logged, time-boxed exception in the project decisions).
4. Reach C7 with frame time recorded.

See the [matrix](matrix.md) and [game compatibility research](../research/game-compatibility.md).
