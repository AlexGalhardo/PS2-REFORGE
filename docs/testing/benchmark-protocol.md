# Benchmark protocol

## Summary

- Performance is measured against the reference emulator, on the same scene, on the same machine, in the same session. A number without its reference pair is never published.
- Hardware, driver, operating system, engine reference and build identifiers are recorded with every result.
- Each measurement uses a fixed warm-up, at least ten timed runs and reports percentiles, not only means.
- Metrics: build time by stage, frame time (mean, 95th and 99th percentile), run-time compilation pauses, and memory.
- Spike S1 measured build time and headless speed only. Comparison with the reference emulator, frame-time split and run-time compilation pauses are not measured yet.
- Nothing here is implemented; "shall" marks a requirement on the future measurement tooling.

## 1. Scope and rules

1. A benchmark answers one question: is the project's result faster, slower or equal to the reference emulator on the same scene and machine, and what does it cost to build?
2. The reference is the pinned stable release of the reference emulator (see [emulators](../research/emulators.md)), run as a separate program with default settings except those listed in the record.
3. Performance is never compared across different machines, drivers or engine references.
4. Correctness comes first: a benchmark is valid only for a run that reached its target level (at least C4, and C6 for gameplay scenes). A run that falls back to an emulator is not a static-recompilation result (see [SDD-000](../sdds/000-shared-definitions.md), section 5).
5. Timing is measured by the project's tools, not by eye. Frame content is never stored; only timings and counters.

## 2. Hardware and environment record

Every result shall carry this record (in the result file, not in the title pages):

| Field | Content |
| --- | --- |
| CPU | Model, physical and logical cores, base and boost clock policy |
| Memory | Capacity and speed |
| GPU | Model class and memory; driver version |
| Operating system | Name, build number |
| Power and thermal | Power plan, plugged in, no background load noted, cooling state |
| Display | Resolution, refresh rate, synchronisation setting |
| Project | Application version, `EngineRef`, `BuildId`, graphics back-end, internal scale |
| Reference | Reference emulator version, renderer, internal scale, speed hacks (none unless listed) |
| Title | `GameId`, scene name, compatibility level of the run |

The target machine class is Windows 11 x86-64 with a mid-range discrete GPU. Other classes (integrated GPUs, handhelds) are outside the first release and are not benchmarked.

## 3. Scenes

A scene is a reproducible, named stretch of play with a start condition and a duration.

- A scene shall be reproducible by a savestate plus an input recording, or by a scripted input sequence from a clean boot.
- Scenes are chosen to stress different subsystems: a menu scene, a light 3D scene, a heavy 3D scene (many geometry programs), a video scene.
- Scene definitions are metadata: title, start condition, duration and the subsystem they stress. They never contain game content.
- The control title is the baseline; each additional title adds its own scenes only after it reaches the level the scene needs.

## 4. Method

1. Reboot is not required, but close other applications, disable overlays and screen capture, and let the machine idle until temperatures settle.
2. Run the reference emulator first, then the project's build, then the reference emulator again. If the two reference runs differ by more than 3%, discard the session and repeat it.
3. Warm-up: run the scene for 30 seconds (or the scene's first loop) and discard it. The warm-up covers shader and pipeline compilation, asset streaming and, for the project, the run-time compilation path.
4. Measure: at least 10 timed runs per configuration, each at least 60 seconds of steady play, with the same scene start condition. Fixed internal scale and synchronisation setting; report both vertical-sync on and off if both are measured.
5. Order the runs alternately (reference, project, reference, project, ...) to spread drift.
6. Record the raw samples. Report the median of the run medians and the spread (minimum and maximum across runs).
7. Re-run after any change of driver, operating system update or engine reference.

## 5. Metrics

### 5.1 Build time by stage

For each build, from the build manifest: the duration of each of the six stages (`disc`, `executable`, `translate`, `explore`, `vector-units`, `build`) and the total. Also record the number of exploration rounds and the jobs setting. Report cold (empty toolchain and caches) and warm (prepared toolchain) separately. Target: a build within five minutes on the target machine class.

### 5.2 Frame time

- Mean, 95th and 99th percentile frame time in milliseconds, and the sample count (as in the `frame_time` object of `compat-report.json`).
- Also the count of frames over twice the median (stutters) and the longest frame.
- Presented frame time (what reaches the screen), not only the time the game logic takes.
- Required from level C7. Target: full speed at native resolution on the target machine class.

### 5.3 Run-time compilation pauses

For code first seen at run time, record the number of events, and for each the pause length; report the count, the median and the maximum, and how many fall inside gameplay versus at loading. Also record whether a compiler is needed on the user's machine for that path. In spike S1 this path was not exercised; until it is measured, no claim is made.

### 5.4 Memory

Peak and steady-state working set of the game process, peak of the build (engine and compiler processes together), and disk used by one build. These are measured with operating-system counters, sampled at least once per second.

### 5.5 Not metrics

Audio quality, picture accuracy and input latency are correctness or experience questions, handled by the [test strategy](strategy.md) and by the title pages. For rhythm titles, audio latency and drift against the reference are required for level C7 and are recorded as a separate measurement.

## 6. Reporting

A published benchmark shall contain:

- the hardware and environment record (section 2);
- the scene definitions and the number of runs;
- both the project result and the reference result, side by side, with the ratio;
- the spread, not only the central value;
- the engine reference and build identifiers, and the date;
- the limits of the comparison (what was not measured).

### 6.1 What must never be published

- A number for the project without the reference number measured on the same machine in the same session.
- A comparison between different machines, drivers or settings.
- A result without percentiles when a frame-time claim is made.
- Results from a run that did not reach the level its scene requires, or that used an emulator fallback, presented as static recompilation.
- Averages that hide stutter; "faster than the reference" without the scene and the setting names.
- Frames, captures or audio from a retail title.
- Numbers from the spike as if they were comparisons: the spike speeds (about 3x and 6x real time with no window) are headless figures and say nothing about presented frame rate.

## 7. Storage of results

Result files shall be JSON with a `schema_version`, kept under the data directory's reports area for local runs, and summarised in documentation only when they satisfy section 6. The result format is added to the shared definitions before it is implemented.

## 8. Status

| Item | State |
| --- | --- |
| Build time | Measured once per title in spike S1 (one to three minutes on one machine); no protocol run yet |
| Headless speed | Measured in spike S1; not a frame-time result |
| Comparison against the reference emulator | Not measured |
| Frame-time percentiles | Not measured |
| Run-time compilation pauses | Not measured |
| Memory | Not measured |

Tracked as technical debt in [tech-debt](../development/tech-debt.md).
