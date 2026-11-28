# Marvel: Ultimate Alliance

## Summary

- Runner-up for the third slot and a generality test: the largest executable of the set with very heavy indirect-call use.
- Current level: C1 (disc identified). The title has not been analysed, built or run by the project.
- Evidence class: local result for identification; the emulator tracker marks it in-game.
- No public PS2 recompiler evidence was found for this title.
- No patches. This page records a plan, not a result.

## Identity

| Item | Value |
| --- | --- |
| Serial (`GameId`) | `SLUS-21374` |
| Region | NTSC-U |
| Disc version | Recorded in the local identity record; not published |
| Boot executable name | `SLUS_213.74` (serial-shaped, from the boot entry) |
| Engine and back-end | Planned: first engine (`native-recomp`), pinned fork commit; back-end `auto` (Direct3D 12 on Windows 11). Not run yet |

## Subsystems the title stresses

Qualitative profile (class: local result).

- Code discovery: very heavy use of indirect calls in the largest executable of the set.
- Scalar floating point dominates; light COP2 use; VU0 microprograms called rarely; VU microcode was not located in the executable.
- IOP: an audio middleware plus custom audio and file drivers.
- Video through a commercial video middleware (Sofdec files).
- Single-layer disc with many files.
- Public emulator notes record a vector-unit clamping mode and an idle-detection issue in the tracker.
- Network code and an online-authentication layer are present and dispensable offline.

## Known problems

| Item | Evidence class | Note |
| --- | --- | --- |
| No recompiler evidence found | verified fact (negative search, medium confidence) | Forums, Discord and video were not searched |
| Idle-detection issue on a permissively licensed emulator | verified fact (public tracker) | Relevant to timing and wait loops |
| Where the vector-unit microcode lives | not verified | Not located in the executable |

## Current level and evidence

| Item | Value |
| --- | --- |
| Highest confirmed level | C1 |
| Evidence | Disc identified (serial, region, boot executable name, image hash recorded locally) |
| Evidence class | Local result |
| Engine reference | None: never built |

## Tests done

None beyond identification.

## Patches

None.

## Next steps

1. Run `analyze` for C2 evidence when the CLI exists; check how many indirect jump sites remain unresolved.
2. Build and run the C4 check; this is the best test of code discovery in the set.
3. Record the first failure and its subsystem here.

See the [matrix](matrix.md) and [game compatibility research](../research/game-compatibility.md).
