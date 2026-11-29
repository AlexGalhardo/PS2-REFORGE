# PRD 090: Non-functional requirements

## Summary

- Covers performance, security, privacy, accessibility and localisation, portability and reliability.
- Performance budget: build within 5 minutes; full speed at native resolution on a Windows 11 x86-64 machine with a mid-range discrete GPU. Every speed figure is measured against PCSX2 on the same scene and machine; nothing beyond that budget is promised.
- Security: all discs, patches, mods, plugins and generated executables are untrusted input.
- Privacy: no telemetry; diagnostics are local and contain no game content.
- This PRD holds 25 requirements (`NFR-PERF-001` to `004`, `NFR-SEC-001` to `009`, `NFR-PRIV-001` to `004`, `NFR-A11Y-001` to `005`, `NFR-DIST-001` to `003`).

## Where the other quality attributes are

| Attribute | Requirements |
| --- | --- |
| Performance | `NFR-PERF-001` to `004` here |
| Security | `NFR-SEC-001` to `009` here; `FR-MOD-004`, `FR-MOD-005`, `FR-PLUGIN-001` in PRD 050 |
| Privacy | `NFR-PRIV-001` to `004` here; `FR-CHEAT-006` in PRD 050; `FR-COMPAT-008` in PRD 030 |
| Accessibility | `NFR-A11Y-001` to `004` here; `FR-INPUT-001` to `003` in PRD 040 |
| Localisation | `NFR-A11Y-005` here (no separate area exists) |
| Reliability | `NFR-LIB-001`, `NFR-LIB-002` in PRD 010; `NFR-RUN-001` in PRD 030 |
| Portability | `NFR-DIST-001` to `003` here |

## Hardware target

Windows 11 on x86-64 with a mid-range discrete GPU. Handhelds and integrated GPUs are outside the MVP and carry no requirement. The reference machine for measurements is recorded with each benchmark (`NFR-PERF-003`).

## Threats considered

Malformed ISO, CHD and ELF input, decompression bombs, path traversal, link following, hostile native code derived from an untrusted disc, malicious mods and plugins, tampered downloads and updates, resource exhaustion, and corrupted saves. The research basis is `docs/research/security.md`.

## Requirements

Each requirement is one testable statement. Milestones M1 to M5 and phases are defined in PRD 000; priorities are must, should or could. Epic identifiers are provisional and are fixed in the roadmap stage. Traceability to decisions, design documents and verification is in `traceability.md`.

| ID | Requirement | Milestone | Priority | Epics | Acceptance criterion |
| --- | --- | --- | --- | --- | --- |
| `NFR-PERF-001` | A build of each test-set title shall finish within 5 minutes on the reference machine of the hardware target. | M1 | must | EPIC-004, EPIC-014 | `reforgeon build` of God of War II on the reference machine records a wall time of at most 300 seconds in `build-manifest.json`; the figure is recorded for each other title built. |
| `NFR-PERF-002` | The recompiled game shall run at full speed at native resolution on the hardware target in the scenes where PCSX2 does so on the same machine, and every ratio shall be measured against PCSX2 on the same scene and machine. | M1 | should | EPIC-014, EPIC-006 | The benchmark record for a scene holds frame-time series for both programs and their ratio; the requirement is met for a scene when PCSX2 holds full speed and the ratio shows the recompiled game also holds it. |
| `NFR-PERF-003` | Each published performance record shall state the machine, the scene, the PCSX2 version, the method and the number of repetitions. | M1 | must | EPIC-014 | A documentation check fails on a benchmark record that lacks any of the five items. |
| `NFR-PERF-004` | The GUI library list shall be virtualised, so that the time to show the first screen of a list does not grow with the number of entries. | M2 | should | EPIC-008 | The time to render the first screen with 1000 fixture entries is at most twice the time with 10 entries on the same machine. |
| `NFR-SEC-001` | Every parser of untrusted input (disc image, ISO9660, CHD, ELF, patch files, mod manifests) shall return an error and never panic on malformed input, and shall have a fuzz target. | M1 | must | EPIC-002, EPIC-003, EPIC-001 | Each parser has a fuzz target and a smoke run of fixed duration in continuous integration that finds no panic; malformed fixtures return `RF-DISC-NNN` or `RF-ELF-NNN` errors. |
| `NFR-SEC-002` | The platform shall bound the memory, output size, entry count and path length it accepts from any untrusted input. | M1 | must | EPIC-002, EPIC-003 | A decompression-bomb fixture and a fixture with an oversize allocation field are rejected without exceeding the configured memory limit. |
| `NFR-SEC-003` | The platform shall confine every path derived from a disc, mod, patch or archive to its intended root and shall not follow links out of it. | M1 | must | EPIC-002, EPIC-012 | Fixtures with traversal sequences, absolute paths and links leaving the root are rejected and write nothing outside the root. |
| `NFR-SEC-004` | Every workspace crate of the MVP shall forbid `unsafe` code, and any later exception shall follow the `unsafe` policy decision. | M1 | must | EPIC-001 | Each crate root contains the forbid attribute and a continuous-integration check fails when one is missing or when `unsafe` appears. |
| `NFR-SEC-005` | The platform shall run engine and game processes with the privileges of the standard user, in a dedicated working directory, with job-object or equivalent control for cancellation and resource limits. | M1 | must | EPIC-004 | A test inspects the process token or equivalent, finds no elevation, and finds the stand-in running inside the job object. |
| `NFR-SEC-006` | The platform shall execute nothing it downloaded before its pinned SHA-256 has been verified, and shall use an encrypted transport for downloads. | M1 | must | EPIC-004 | A tampered archive is never unpacked, and the download client rejects a non-encrypted URL in the manifest. |
| `NFR-SEC-007` | The project shall check dependencies in continuous integration for known advisories and licence compatibility, and shall add no dependency without maintainer approval. | M1 | should | EPIC-001 | The CI job fails on an injected advisory or a disallowed licence in a test branch; the lock file is committed. |
| `NFR-SEC-008` | The platform shall keep any local server (including the debug servers of the GUI toolkit) off in release builds and, when it is on, bound to loopback with authentication. | M2 | must | EPIC-008, EPIC-019 | The feature list of the release profile contains no debug server feature, and a debug build's server rejects a non-loopback connection. |
| `NFR-SEC-009` | The platform shall confine the running game process further than the user's own privileges, using the operating-system sandbox of each platform, once the sandbox has been evaluated. | Phase 8 | could | EPIC-004 | Planned acceptance: a game process started by the launcher cannot read files outside its granted folders; the criteria are fixed after the evaluation. |
| `NFR-PRIV-001` | The platform shall make no network connection other than those the user starts or enables: toolchain download, patch lookup, update check. | M1 | must | EPIC-004, EPIC-017 | A network capture of a complete import, analyse, build, run and report flow with downloads disabled shows no connection; the platform contains no telemetry code. |
| `NFR-PRIV-002` | The platform shall keep diagnostic bundles local and shall exclude game content, generated code, saves, disc images and user, host and path names from them. | M1 | must | EPIC-005, EPIC-006 | A scan of a bundle made on a fixture data directory finds none of the excluded items. |
| `NFR-PRIV-003` | The analysis output shall contain metadata only (addresses, sizes, counts, names and short strings) and no instruction bytes or disassembly. | M1 | must | EPIC-003 | The `analysis.json` schema defines no field for bytes or disassembly and a test fails when a string field exceeds the short-string limit. |
| `NFR-PRIV-004` | The platform shall remove all data derived for a game (analysis, builds, reports, logs) on request and shall document the data directory layout so that the user can delete everything. | M2 | should | EPIC-007 | After removal of a fixture game with the data option, no file for its `GameId` remains except saves not named in the request. |
| `NFR-A11Y-001` | The GUI shall expose an accessible name and role for every interactive control through the platform accessibility interface. | M2 | should | EPIC-018 | An automated check enumerates the interactive controls of each screen and finds none without name and role; a screen-reader pass on Windows records the result. |
| `NFR-A11Y-002` | The GUI shall meet a contrast ratio of at least 4.5 to 1 for text in every theme and shall convey game state and compatibility level by text or icon in addition to colour. | M2 | should | EPIC-018 | A script computes the contrast of every text and background token pair; a GUI test finds a text label for every state. |
| `NFR-A11Y-003` | The GUI shall remain usable, without clipped or overlapping text, when the text size is increased to 200 percent. | M2 | should | EPIC-018 | A GUI test at 200 percent scale finds no clipped control on the main screens. |
| `NFR-A11Y-004` | The GUI shall honour the operating-system setting for reduced motion and shall offer a high-contrast theme. | M2 | could | EPIC-018 | With reduced motion set, a GUI test finds no animated transition; the high-contrast theme is selectable. |
| `NFR-A11Y-005` | The GUI shall take every user-visible string from a translation catalogue, so that a language is added by adding a catalogue and no code change. | M2 | should | EPIC-018 | A lint finds no literal user-visible string outside the catalogue; adding a test catalogue and setting `ui.language` changes the labels. |
| `NFR-DIST-001` | The platform shall target Windows 11 on x86-64 first, then Linux on x86-64 and macOS on ARM64, and no platform shall be described as supported without a real test run on it. | M1 | must | EPIC-001, EPIC-017 | The platform matrix document lists each platform with a link to a passing test run on that platform, or marks it as untested. |
| `NFR-DIST-002` | The workspace shall keep platform-specific code (paths, process control, graphics backend choice) behind interfaces in the core crates, and shall build for the Linux target in continuous integration. | M2 | should | EPIC-001 | A CI job runs the build check for a Linux target and passes. |
| `NFR-DIST-003` | The platform shall work with data and library directories whose paths contain spaces and non-ASCII characters. | M1 | must | EPIC-007, EPIC-004 | The identify, analyse, build and report flow passes with a data directory named with spaces and accented characters. |

## Open points

- The areas defined for requirement identifiers have no areas for localisation, reliability and portability; they use `A11Y`, `LIB`, `RUN` and `DIST`. Adding `I18N`, `REL` and `PORT` to the shared definitions is recommended.
- The research indicates that the best current recompiler is slower than PCSX2 in every scene its author measured. `NFR-PERF-002` is therefore conditional on PCSX2 holding full speed in the scene, and promises no ratio.
- The 5-minute build budget is an absolute figure, not a ratio against PCSX2, because PCSX2 has no build step.

## References

References: `docs/research/index.md`, `docs/research/spike-s1.md`, `docs/adrs/0001-project-license.md`; shared names are defined in `docs/sdds/000-shared-definitions.md`.
