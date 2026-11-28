# God of War

## Summary

- Runner-up control title: same engine family and raw-sector disc layout as God of War II.
- Current level: C1 (disc identified). The title has not been analysed, built or run by the project.
- Evidence class: local result for identification; public claims for everything else.
- Public evidence: a permissively licensed recompiler reports it working up to the first fight; the emulator tracker marks it in-game.
- No patches. This page records a plan, not a result.

## Identity

| Item | Value |
| --- | --- |
| Serial (`GameId`) | `SCUS-97399` |
| Region | NTSC-U |
| Disc version | Recorded in the local identity record; not published |
| Boot executable name | `SCUS_973.99` (serial-shaped, from the boot entry) |
| Engine and back-end | Planned: first engine (`native-recomp`), pinned fork commit; back-end `auto` (Direct3D 12 on Windows 11). Not run yet |

## Subsystems the title stresses

Qualitative profile (class: local result).

- Heavy inline COP2 (VU0 macro mode) use, mixed with scalar floating point.
- VU microcode with overlays.
- A Sony sound library with a custom streaming layer; an IOP module embedded in the executable.
- Raw sector-address reads from a dual-layer disc; video inside the archive.
- Moderate indirect-call use.
- Public emulator notes record half-pixel offset and auto-flush handling.

## Known problems

| Item | Evidence class | Note |
| --- | --- | --- |
| Public claim: working up to the first fight only | developer claim | Not reproduced by the project |
| Specific ports were needed in the public recompiler | developer claim | Four title-specific ports reported over the GPL-licensed base; the content of those ports is not read by the project |
| What the embedded IOP module does | not verified | Metadata level only |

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
2. Build with the first engine and run the C4 check; compare with God of War II to separate title-specific from shared defects.
3. Record the first failure and its subsystem in this page.

See the [matrix](matrix.md) and [game compatibility research](../research/game-compatibility.md).
