# Spike S1: an existing recompiler on the initial test titles

Run on 2026-11-28 on Windows 11 (8-core desktop CPU, 32 GB RAM, mid-range discrete GPU, Direct3D 12). Everything below is a **local result** unless marked otherwise. Nothing produced by the spike (generated C++, executables, libraries) is kept in or distributed by this repository.

## Summary

1. The tool works in a clean, confined setup: from disc image to native executable in one to three minutes per title, with no system-wide installation and no BIOS.
2. **God of War II (control title): runs.** 3,600 frames without aborting, with heavy 3D activity, at about 3x real time with no window.
3. **Justice League Heroes: boots and runs stably; gameplay not reached.** 18,000 frames at 60 pictures per second and about 6x real time, but only videos and menus. Automatic button presses did not start a level.
4. **Guitar Hero III: builds, but stalls during start-up**, right after its audio-streaming IOP module loads. Root cause not determined.
5. No code escaped the static pass in the parts that were executed: zero new entry points in all three exploration runs. This covers the first minutes only.
6. Build cost was far lower than the figures reported by other projects (59 to 193 seconds against "20 to 60 minutes").
7. The research verdict stands and is stronger for the first phase: driving this tool as an external process is viable.
8. Not measured: playability, audio, picture accuracy, comparison with PCSX2, and the split of frame time between subsystems.

## Setup

| Item | Value |
| --- | --- |
| Tool | `exoteric33/ps2-native-recomp` at commit `955a125621343c5dfbb08d3e9724fea4d6bfb299` (MIT), after a read-only provenance and safety audit of that commit |
| Toolchain | The project's own portable toolchain script: llvm-mingw 20260908 (clang 23.1.1), CMake 4.4.4, Ninja 1.13.2, Python 3.13.16; every archive checked against a pinned SHA-256 |
| Path used | Command line only (`portable.ps1`, `setup.sh --native-only`, `port.sh <name> <disc> --native-only`); the graphical app and its self-update were not used; no patch lookup |
| Confinement | Dedicated folder outside the repository, standard user, read-only copies of the disc images |

## Results

| Metric | God of War II | Justice League Heroes | Guitar Hero III |
| --- | ---: | ---: | ---: |
| Disc to executable | 193 s | 63 s | 59 s |
| Exit code | 0 | 0 | 0 |
| Exploration rounds / new entry points | 1 / 0 | 1 / 0 | 1 / 0 |
| Vector-unit programs translated | 113 | 7 | 1 |
| GS primitives in 3,600 frames | 21.9 million | 0.9 million | 1 |
| VU1 programs started | 1.94 million | 4 | 0 |
| Speed with no window | about 3x real time | about 6x real time | not applicable |
| Level reached | C4 shown; C6 likely, not confirmed by eye | C4; C5 not confirmed | C3 (fails at C4) |

Captured frames were judged by statistics (mean, deviation, distinct colours) rather than by viewing them, in line with the project's policy on game-derived data.

## Reading

- **God of War II.** Millions of VU1 program starts and GS primitives in one minute only happen when 3D geometry is being transformed. All IOP modules shipped on the disc ran, including the audio middleware. Whether the picture and sound are right was not checked.
- **Justice League Heroes.** Stable for five minutes of console time. The activity pattern is video and 2D menus; a person with a controller is needed to go further.
- **Guitar Hero III.** The translated code runs and sits in a legitimate wait loop: the game calls an IOP module once per frame and waits for something that never arrives. Hypothesis (not verified): an asynchronous operation of the audio-streaming or file-I/O module is never completed by the runtime. This is a runtime gap (IOP, sound or disc streaming), not a translation failure. It matches the public evidence that this title does not reach gameplay in one permissively licensed emulator.

## What this changes

| Research question | Answer from the spike |
| --- | --- |
| Does an existing recompiler run the test titles? | Yes for God of War II; at least to the menus for Justice League Heroes; no for Guitar Hero III |
| How much code comes from the run-time fallback? | None in the parts executed; the run-time compilation path was not exercised and remains unmeasured |
| What does building cost? | One to three minutes per title on this machine |
| Abandonment criterion for the "reuse" option | Not triggered |

Consequences:

1. The first phase is close to demonstrated. Its real work becomes the project's own Rust wrapper and the process contract.
2. Guitar Hero III needs runtime work on an IOP middleware driver, not translator work.
3. The low build cost weakens the case for an in-process code generator as a necessity for ahead-of-time translation. What remains is code first seen at run time and not requiring a compiler on the user's machine.

## Not verified

- Playability, controls, saves, audio and picture accuracy.
- Comparison with PCSX2 on the same scenes; frame-time split by subsystem.
- The run-time compilation path (pauses, library cache).
- The root cause of the Guitar Hero III stall.
- The other three test titles were not run.
