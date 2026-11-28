# Guitar Hero III: Legends of Rock

## Summary

- Strategic title (target of a planned extension) and the highest technical risk of the set.
- Current level: C3. The build completes but the program stalls during start-up, so C4 is not reached.
- Evidence class: local result (spike S1, engine fork baseline `955a125621`).
- The translated code runs and sits in a legitimate wait loop right after its audio-streaming IOP module loads. Hypothesis, not verified: an asynchronous operation of that module or of the file I/O driver is never completed by the runtime.
- This points at a runtime gap (IOP, sound or disc streaming), not at translation.
- No patches. The title must not be a dependency of the first phase.

## Identity

| Item | Value |
| --- | --- |
| Serial (`GameId`) | `SLUS-21672` |
| Region | NTSC-U |
| Disc version | Recorded in the local identity record; not published |
| Boot executable name | `SLUS_216.72` (serial-shaped, from the boot entry) |
| Engine and back-end | First engine (`native-recomp`), fork baseline commit `955a125621`; Direct3D 12 on Windows 11 (not reached at run time) |

## Subsystems the title stresses

Qualitative profile (class: local result).

- Audio is a functional requirement: many streamed audio files, so latency and drift decide playability even when the game "runs".
- IOP: an audio-streaming module and a custom file I/O driver. These are the suspected cause of the stall.
- Substantial COP2 use mixed with scalar floating point; VU0 microprograms called; VU microcode with overlays.
- Moderate indirect-call use.
- Video as PSS files through the image processing unit.
- A single large archive on a single-layer disc.
- Public emulator notes record a vector-unit rounding mode as required to avoid crashes, a draw-skip counter and texture reads from the render target, so the graphics path needs series-specific handling.
- Network stack present; dispensable offline.

## Known problems

| Item | Evidence class | Note |
| --- | --- | --- |
| Start-up stall after the audio-streaming IOP module loads | local result | Root cause not determined |
| Does not get past the intro on a permissively licensed emulator | verified fact (public tracker) | Same symptom class |
| Needs a specific vector-unit rounding mode on the reference emulator | verified fact (emulator database) | The comment states the symptom, not the cause |
| No PS2 recompiler publicly cites this title | verified fact (negative search, medium confidence) | Forums and video were not searched |

## Current level and evidence

| Item | Value |
| --- | --- |
| Highest confirmed level | C3 (recompilation completed, one vector-unit program translated) |
| Evidence | Build exit status 0 in about one minute; exploration found no new entry points; the run shows no graphics primitives and no vector-unit program starts, consistent with a wait before any rendering |
| Evidence class | Local result |
| Fallback fraction | Not measured |

## Tests done

- Spike S1: disc to executable, then a headless run that stalled. Details in [spike S1](../research/spike-s1.md).

## Patches

None.

## Next steps

1. Investigate the audio-streaming and file I/O IOP path (EPIC-015): trace which asynchronous request never completes, using metadata and short strings; excerpts of audio middleware follow the logged, time-boxed exception in the project decisions.
2. Fix in the engine fork or in the project's own runtime wrapper, and re-run the C4 check.
3. After C4, measure audio latency and drift against the reference emulator before claiming C7.
4. Keep the title out of the first phase's exit criterion (see [game compatibility research](../research/game-compatibility.md)).

See the [matrix](matrix.md). The music extension is planned in EPIC-020 and is independent of the core.
