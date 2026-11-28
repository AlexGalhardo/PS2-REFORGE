# EPIC-033: PlayStation 2 engine on macOS (Apple Silicon)

## Summary

- Makes the PlayStation 2 engine prepare, build and run games on macOS on Apple Silicon through the launcher, and proves it with a real test on the maintainer's Mac. Second half of milestone M-C of [ADR-0015](../adrs/0015-universal-platform-direction.md).
- It reuses the host-neutral preparation path of EPIC-032 and adds what only this system needs: the vendor's command line tools as a prerequisite, code signing of what is built on the machine, the ARM64 code paths of the engine checked against a scalar reference, and the Metal back-end.
- The engine's upstream has a maintainer for this system and builds on it in CI. That is the author's claim; this epic reproduces it through the project's contract.
- Signing and notarising the **launcher** download needs the maintainer's enrolment in the vendor's developer programme (99 US dollars a year, read on 2026-11-28). That is a maintainer decision recorded here as an open question; the engine work does not wait for it.
- Intel Macs are out of scope.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-033` |
| Name | PlayStation 2 engine on macOS (Apple Silicon) |
| Phase | M-C |
| Milestone | M-C |
| Priority | P1 |
| Size | M to L |
| Owner role | Platform and infrastructure; runtime for engine defects |
| Status | `TODO` |
| Depends on | 032 through `TASK-646`; 029; 024 delivery 1 (macOS launcher package, done) and its phase 2 |
| Crates touched | `reforgeon-engine`, `reforgeon-core` (doctor), `tools/release/macos/`, `.github/workflows/`, the engine source for ARM64 fixes |
| Branch | `epic/033-ps2-engine-macos` |
| Target release | after EPIC-032 |
| Wave | after 032 in `reforgeon-engine` |
| Task identifier block | `TASK-660` to `TASK-679` |

## 2. Objective

On an Apple Silicon Mac with the vendor's command line tools installed, `reforgeon engine prepare`, `build` and `run` work for the control title, and a report at level C6 exists with the macOS engine reference.

## 3. Value

Completes the three desktop systems the maintainer set as the condition for starting Android work.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0015 milestone M-C (macOS part) | `TASK-675`, `TASK-676` | `ADR-0015` | none |
| ADR-0005 on macOS | `TASK-661` to `TASK-664` | `ADR-0005` | `SDD-030` |
| ADR-0014 section 6: vector code matches a scalar reference on every target | `TASK-667` | `ADR-0014` | none |
| ADR-0011 (signing stated honestly) | `TASK-670`, `TASK-673` | `ADR-0011` | none |

## 5. Scope and out of scope

### 5.1 In scope

- Detecting the vendor's command line tools and SDK, with a plain message when they are missing. The project does not download or redistribute them.
- Toolchain entries for macOS ARM64 for what can be pinned (build tools, graphics and windowing libraries).
- Ad hoc signing of the built runner and of any library the engine compiles and loads during play, if the system requires it; verified by a test, not assumed.
- The engine's x86 vector code paths: each of the six runtime files that use x86 intrinsics is confirmed to have an ARM64 or scalar path, and that path is compared with a scalar reference.
- The Metal back-end selection and its option.
- CI on the Apple Silicon runner: cached preparation and the synthetic program.
- The real test and the documentation.

### 5.2 Out of scope

- Intel Macs; a universal binary of the engine.
- Notarisation of built games (they are not distributed).
- App Store distribution.
- The launcher's notarisation pipeline itself, unless the maintainer answers Q-1 with "yes"; then it is `TASK-673`.

### 5.3 File scope

Same crates as EPIC-032, the macOS files of `tools/release/`, the macOS CI jobs, `docs/engine/`, `docs/release/macos*.md`, and the engine source for the fixes of `TASK-668`.

## 6. Design

1. **Prerequisite, not download.** The compiler, linker and SDK come from the vendor's tools on the machine. `doctor` and `engine status` report their presence and version. The toolchain manifest hash records the pinned parts plus the detected tool version, so two machines with different tools produce different engine references.
2. **Signing what is built locally.** A program built on the machine is not quarantined, and the linker signs ad hoc on this CPU (inference, to be verified by `TASK-665`). The same must hold for a library compiled during play and loaded into the running game. If loading fails under the system's rules, the fallback is to disable run-time compilation on this host and use the interpreter, recorded in the capabilities.
3. **Vector code.** The parity rule of ADR-0014: for every routine with an x86 path, a test feeds the same inputs to the ARM64 path and to a scalar reference and compares exactly, including the console's rounding and flag behaviour.
4. **Graphics.** The engine draws through WebGPU, which uses Metal here. The back-end option of EPIC-029 gains the value for this system.
5. **Launcher signing (open question Q-1).** Today's package is signed ad hoc and not notarised, and the documentation tells the user how to open it. With enrolment, the release workflow signs with a Developer ID certificate and notarises; the certificate lives in a protected environment, never in the repository.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `builtin_pin.toml` | New `[[pins.toolchain.macos]]` entries |
| `doctor`, `engine status` | Report the vendor tools' presence and version |
| Capabilities | May state "no run-time compilation on this host" |
| `run.backend` values | Adds the Metal value where the shared definitions list it |

## 8. Tasks

Commit trailer: `Refs: EPIC-033 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-660` | Detect the vendor's command line tools and SDK; clean refusal when missing | `crates/reforgeon-engine/src/prepare_engine.rs`, `crates/reforgeon-core/src/doctor*` | `cargo test -p reforgeon-engine macos_tools` | A stable code and a plain hint; no download attempted |
| `TASK-661` | Decide each component's source for this host | `docs/engine/toolchain-macos.md` | markdownlint | Table as in EPIC-032 `TASK-641` |
| `TASK-662` | macOS toolchain entries in the pin | `crates/reforgeon-engine/src/builtin_pin.toml`, tests | `cargo test -p reforgeon-engine pin` | Entries parse; manifest hash differs per host |
| `TASK-663` | The toolchain manifest hash includes the detected tool version | `crates/reforgeon-engine/src/pin.rs` | `cargo test -p reforgeon-engine manifest_hash_host_tools` | Two versions give two hashes; Windows and Linux hashes unchanged |
| `TASK-664` | Preparation path on macOS, reusing EPIC-032's | `crates/reforgeon-engine/src/prepare_engine.rs` | `cargo test -p reforgeon-engine prepare_macos` | Tree, record and events match |
| `TASK-665` | Experiment on a real Mac: does a locally built runner start, and does a library compiled during play load? Record the exact behaviour | `docs/engine/macos-signing.md` | manual, with the commands and their output summarised | A yes or no for each case with the system version |
| `TASK-666` | Signing step or run-time compilation switch, according to `TASK-665` | `crates/reforgeon-engine/src/`, engine source if needed | `cargo test -p reforgeon-engine macos_codesign` | The chosen behaviour, tested with a fake tool |
| `TASK-667` | Parity tests for the six files with x86 vector paths | engine source tests | the engine's test target for these files on the Apple Silicon runner | Exact equality with the scalar reference; a negative test proves the comparison can fail |
| `TASK-668` | Fix ARM64 defects found, one commit each | engine source, `docs/development/bugs/` | each reproduction | Passes |
| `TASK-669` | Metal back-end option and run path | `crates/reforgeon-engine/src/launcher.rs`, settings | `cargo test -p reforgeon-engine run_macos` | The fake runner receives the option |
| `TASK-670` | Documentation: prerequisites, how to open the not-notarised launcher, limits | `docs/release/macos.md`, `platforms.md` | markdownlint | "Engine: experimental" until `TASK-676` |
| `TASK-671` | Local smoke: real `prepare`, `verify`, synthetic build and run | `docs/engine/smoke-without-disc.md` | the commands | Exit 0; durations recorded |
| `TASK-672` | CI job on the Apple Silicon runner: cached toolchain, synthetic program, parity tests | `.github/workflows/ci.yml` | the job | Green |
| `TASK-673` | Only if Q-1 is "yes": sign with Developer ID and notarise the launcher in the release workflow | `tools/release/macos/`, `release.yml` | the release check on a draft | The draft's app passes the system's assessment tool |
| `TASK-674` | Pin update after fixes, with audit | pin files, `docs/engine/pin-record.md` | `cargo test -p reforgeon-engine pin` | Pass |
| `TASK-675` | **Manual, maintainer:** on the Mac, build the control title with the simple flow and play 15 minutes with a controller | none | `docs/testing/play-session-checklist.md` | Every line passes |
| `TASK-676` | Record the result: report, matrix row, platforms page, roadmap; M-C reached if EPIC-032 is done | documents | `reforgeon report <GameId>` | C6 with the macOS engine reference |

`TASK-677` to `TASK-679` are spare.

## 9. Test strategy

Adapter tests with fakes run in the macOS CI job. Parity tests run on real ARM64 hardware in CI. Signing behaviour is established by one manual experiment and then guarded by a test with a fake tool plus the real-run smoke.

## 10. Security

No entitlement is added that the engine does not need. If run-time compilation stays enabled, the compiled library is written only inside the build's working directory and its path is validated before loading. A signing certificate, if used, never enters the repository or a log.

## 11. Performance

Record preparation, build and one frame-time measurement. No budget.

## 12. Cross-platform

macOS 11 or newer on ARM64, the launcher's deployment target. Windows and Linux preparation tests keep their counts.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes on the three systems | `cargo test --workspace` | Exit code 0 |
| AC-4 | Real preparation on macOS | `reforgeon engine prepare && reforgeon engine verify` | Exit code 0 |
| AC-5 | Vector parity | the job of `TASK-672` | Green, with the negative test |
| AC-6 | The control title is at C6 on macOS | `reforgeon report <GameId>` | C6 with the macOS engine reference |
| AC-7 | The maintainer played it | `TASK-675` | Signed off |

## 14. Required evidence

The signing experiment record with the system version, the parity test list, the toolchain table, smoke durations, the report metadata and the checklist.

## 15. Definition of done

Tasks `660` to `676` done (`673` only if Q-1 is "yes"); AC-1 to AC-7 pass; the platforms page states the tested machine and system version.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| A library compiled during play cannot be loaded | Medium | Medium | `TASK-665` first; interpreter fallback recorded in capabilities |
| An ARM64 vector path is wrong in a way games tolerate until they do not | Medium | High | Exact parity tests against a scalar reference |
| The vendor's tool version changes behaviour | Medium | Low | Version in the engine reference and in every report |
| Users cannot open a not-notarised launcher | High | Medium | Documentation now; Q-1 for the real fix |

## 17. Stop conditions

Stop and report when: a prerequisite would have to be downloaded or redistributed by the project; signing needs a certificate; a parity test cannot be made exact and no tolerance was justified in advance; an entitlement would weaken the hardened runtime of the launcher.

## 18. Rollback

Remove the macOS toolchain table: `engine prepare` returns to the clean refusal.

## 19. Parallelisation

Starts after EPIC-032 `TASK-646` because both edit the preparation code. `TASK-667` and `TASK-668` are in the engine source and run in parallel with the adapter tasks.

## 20. Hand-off for review

Runtime review for the adapter and the parity tests; security review for signing and loading; release review for CI and packaging.

## Open questions for the maintainer

| Id | Question | Recommendation |
| --- | --- | --- |
| Q-1 | Enrol in the vendor's developer programme so that the launcher download is signed and notarised? | Yes, before the first release that announces macOS as supported. Until then the package stays ad hoc and the documentation says so |
| Q-2 | Bundle identifier (question Q-3 of EPIC-024, Proposed in ADR-0019) | `io.github.alexgalhardo.reforgeon` |
