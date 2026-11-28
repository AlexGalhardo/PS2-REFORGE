# Dragon Ball Z: Budokai Tenkaichi 3

## Summary

- Runner-up for the second slot: the smallest indirect-call surface of the set, which makes it a good test of everything except code discovery.
- Current level: C1 (disc identified). The title has not been analysed, built or run by the project.
- Evidence class: local result for identification; public claims for everything else.
- Public evidence: a GPL-licensed recompiler fork reports logos, title, menus and fights at about 30 frames per second with video skipped. The project cannot reuse that code.
- No patches. This page records a plan, not a result.

## Identity

| Item | Value |
| --- | --- |
| Serial (`GameId`) | `SLUS-21678` |
| Region | NTSC-U |
| Disc version | Recorded in the local identity record; not published |
| Boot executable name | `SLUS_216.78` (serial-shaped, from the boot entry) |
| Engine and back-end | Planned: first engine (`native-recomp`), pinned fork commit; back-end `auto` (Direct3D 12 on Windows 11). Not run yet |

## Subsystems the title stresses

Qualitative profile (class: local result).

- Scalar floating point dominates; light COP2 use; the VU0 microprograms are not called.
- VU microcode present, with overlays.
- Audio and video through a commercial middleware: an audio middleware on the IOP plus Sony sequencer modules, and video as PSS files through the image processing unit.
- Single-layer disc with a regular file system.
- Public emulator notes record a software sprite path for small draws and half-pixel and native-scaling settings, so the graphics path is a likely difference source.

## Known problems

| Item | Evidence class | Note |
| --- | --- | --- |
| Public claim: video skipped in a GPL-licensed recompiler | developer claim | Not reproduced; indicates the video path is a gap |
| Whether the engine accepts a CHD image of this title | not verified | ISO is the safe assumption |
| Legal status of using a public decompilation as a symbol map | not verified | Needs review before any use |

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

1. Run `analyze` for C2 evidence when the CLI exists.
2. Build and run the C4 check; record whether the video path blocks start-up.
3. If it boots, compare frame pacing and audio behaviour with the reference emulator under the [benchmark protocol](../testing/benchmark-protocol.md).

See the [matrix](matrix.md) and [game compatibility research](../research/game-compatibility.md).
