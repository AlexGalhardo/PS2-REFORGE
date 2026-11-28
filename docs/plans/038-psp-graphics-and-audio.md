# EPIC-038: PlayStation Portable graphics, audio and the first playable title

## Summary

- Adds what turns the runtime of EPIC-037 into something a game can use: the graphics command processor with a hardware renderer on `wgpu`, audio mixing and the console's audio codecs, and compressed video playback through FFmpeg ([ADR-0017](../adrs/0017-c-code-in-the-new-runtime.md)).
- It ends with milestone M-F of [ADR-0015](../adrs/0015-universal-platform-direction.md): one PlayStation Portable title the maintainer owns, built by the launcher and played with a controller for 15 minutes with correct picture and sound, on Windows.
- A software rasteriser is written first. It is slow, but it is the exact reference the hardware renderer is tested against, and it makes the first title debuggable.
- Work is driven by measurement: the imports report and the graphics command statistics of the test titles decide what is implemented next. Nothing is implemented because an emulator has it.
- Compatibility beyond the first title is recorded per title with evidence, never implied.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-038` |
| Name | PlayStation Portable graphics, audio and the first playable title |
| Phase | M-F |
| Milestone | M-F |
| Priority | P2 |
| Size | L (three deliveries), uncertain |
| Owner role | Runtime and hardware; platform for the FFmpeg crate |
| Status | `TODO` |
| Depends on | 037 |
| Crates touched | New: `reforgeon-psp-ge` (command processor, software rasteriser, `wgpu` renderer), `reforgeon-host-ffmpeg` (FFI); `reforgeon-psp-runtime` (audio, media calls), `reforgeon-psp-runner` |
| Branch | `epic/038-psp-ge-software`, `epic/038-psp-ge-wgpu`, `epic/038-psp-audio-media` |
| Target release | not assigned |
| Wave | after 037 delivery 1 for design; code after 037 |
| Task identifier block | `TASK-790` to `TASK-819` |

## 2. Objective

A compatibility report at level C6 for one PlayStation Portable title on Windows, from a build made by the launcher's simple flow, with the maintainer's play session as the evidence; and a renderer and an audio path whose behaviour is covered by tests that need no game.

## 3. Value

It is the second console working, which is what makes the platform universal in fact and not only in architecture.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0015 milestone M-F | `TASK-816`, `TASK-817` | `ADR-0015` | none |
| ADR-0016 section 1 item 3 (`wgpu`, SDL3, FFmpeg) | Deliveries 2 and 3 | `ADR-0016`, `ADR-0017` | new `SDD-090` |
| ADR-0017 FFmpeg limits (LGPL configuration, minimum decoders, build check) | `TASK-806` to `TASK-808` | `ADR-0017` | `SDD-090` |

## 5. Scope and out of scope

### 5.1 In scope

- Delivery 1: the graphics command list processor (state, matrices, vertex formats, primitives, texture formats and palettes, lighting, blending, tests, clears, transfers), a software rasteriser, and a frame comparison harness.
- Delivery 2: the `wgpu` renderer (pipeline and shader generation from the command state, texture cache, frame buffer handling, read-back where games need it), resolution scaling, and tests against the software rasteriser.
- Delivery 3: audio channel mixing and output; the console's two proprietary audio codecs and compressed video through one FFmpeg FFI crate; the media library calls games use; the system calls the first title still lacks; the play session.

### 5.2 Out of scope

- Texture replacement, post-processing, upscaling filters, widescreen patches.
- Networking and ad hoc play.
- Accuracy features no test title needs.
- Other host systems and Android (EPIC-039).

### 5.3 File scope

The two new crates; `crates/reforgeon-psp-runtime/src/hle/` audio and media modules; the runner's presentation path; `docs/sdds/090-psp-graphics-audio.md`; notices.

## 6. Design

1. **Command processor.** Consumes the display lists a game submits and maintains the graphics state. It is pure Rust and independent of any renderer: its output is a stream of draw calls with fully resolved state. Unknown commands are counted and reported.
2. **Software rasteriser.** Draws that stream into a memory frame buffer following the written specification of the console's rules (fill rule, colour arithmetic, texture sampling). It is the reference: slow, simple and deterministic.
3. **Hardware renderer.** Translates the same draw stream to `wgpu`. Shaders are generated per state combination and cached. The console's frame buffer lives in guest memory; the renderer keeps a host copy and synchronises on the events the specification lists (display switch, transfers, reads). Each such rule is a test.
4. **Comparison.** For every test scene, the hardware renderer's frame at native resolution is compared with the software rasteriser's, with a per-pixel tolerance fixed in advance per test; exact where the specification is integer. A negative test proves a wrong blend mode fails.
5. **Audio.** Channels are mixed in the runtime at the console's rate into the ring buffer of the host crate. Timing follows the audio clock, so that sound does not drift from the picture.
6. **FFmpeg crate.** Built from a pinned source release with only the decoders, demuxers and parsers the runtime needs, in an LGPL configuration, linked dynamically. A build check lists the enabled components and fails on any other. The crate exposes "decode this packet to samples" and "decode this picture", nothing else. Inputs come from the disc and are hostile.
7. **Measurement drives order.** After delivery 1, the maintainer's build of each owned title produces command statistics and the imports report. The first title is chosen from those numbers: the one whose missing work is smallest. It is recorded as the control title of this console.
8. **Sources.** The graphics and audio behaviour comes from public documentation, the open SDK's headers, the permissive references and observation of the oracle (frame dumps and audio captures of the project's own test programs). GPL renderer code is not read outside an approved pilot.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `reforgeon_psp_ge::{CommandProcessor, DrawCall, SoftwareRasteriser, Renderer}` | New |
| `reforgeon_host_ffmpeg` safe API | New |
| Runner options: renderer (software or hardware), internal scale | New, through the run request |
| `ge-stats.json` (commands seen, unknown, per-feature counts) | New stored file with `schema_version` |
| Control title of this console | Recorded in `docs/compatibility/` |

## 8. Tasks

Commit trailer: `Refs: EPIC-038 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-790` | Design document: command set, state, rasterisation rules, frame buffer rules, audio timing, codec list, sources | `docs/sdds/090-psp-graphics-audio.md` | markdownlint | Reviewed before code |
| `TASK-791` | Test scenes: small programs that draw each feature, written with the open SDK | `tests/psp-programs/ge/` | the documented build | One program per feature group |
| `TASK-792` | Command processor: list walking, calls and jumps, state registers, statistics | `crates/reforgeon-psp-ge/src/cmd/` | `cargo test -p reforgeon-psp-ge cmd` | Table tests; unknown commands counted |
| `TASK-793` | Vertex decoding, matrices, skinning and morphing inputs | `.../src/vertex/` | `cargo test -p reforgeon-psp-ge vertex` | Every vertex format bit combination decodes |
| `TASK-794` | Texture decoding: all formats, palettes, swizzle, mip levels | `.../src/texture/` | `cargo test -p reforgeon-psp-ge texture` | Golden pixels for generated textures |
| `TASK-795` | Software rasteriser: triangles, strips, fans, sprites, lines, points | `.../src/soft/` | `cargo test -p reforgeon-psp-ge soft_prims` | Golden frames |
| `TASK-796` | Software rasteriser: texturing, lighting, fog, colour tests, alpha, stencil, depth, blending, logic ops, clear mode | same | `cargo test -p reforgeon-psp-ge soft_state` | Golden frames |
| `TASK-797` | Block transfers and frame buffer reads and writes | `.../src/xfer/` | `cargo test -p reforgeon-psp-ge xfer` | Pass |
| `TASK-798` | Runner presents the software frame; statistics file | runner, runtime display path | `cargo test -p reforgeon-psp-runner soft_present` | Test scenes show their expected frame headless |
| `TASK-799` | Local comparison of the software rasteriser with the oracle's frames on the test scenes | `crates/reforgeon-oracle/`, local instructions | the documented local command | A pass list; differences recorded with the scene and the rule involved |
| `TASK-800` | Dependency record for `wgpu`: exact version, features, licence, notices | request record | maintainer approval recorded | Approved |
| `TASK-801` | Renderer skeleton: device, surface, frame buffer targets, present | `.../src/gpu/` | `cargo test -p reforgeon-psp-ge gpu_smoke` on a software adapter | A cleared frame is read back correctly |
| `TASK-802` | Shader and pipeline generation from the draw state, with a cache | same | `cargo test -p reforgeon-psp-ge gpu_pipeline` | Deterministic shader text per state; cache hit rate reported |
| `TASK-803` | Texture cache with invalidation on guest writes | same | `cargo test -p reforgeon-psp-ge gpu_texcache` | A changed texture is re-uploaded; an unchanged one is not |
| `TASK-804` | Frame buffer synchronisation rules and read-back | same | `cargo test -p reforgeon-psp-ge gpu_fbsync` | One test per rule of the design document |
| `TASK-805` | Hardware against software comparison on every test scene, with the negative test; CI job on a software adapter | tests, `ci.yml` | the job | Green within the recorded tolerances |
| `TASK-806` | Dependency record for FFmpeg: release, hash, configuration, enabled components, licence, notices, source offer text | request record, `THIRD_PARTY_NOTICES.md` | maintainer approval recorded | Approved |
| `TASK-807` | FFmpeg FFI crate: build recipe, component check, safe decode API | `crates/reforgeon-host-ffmpeg/` | `cargo test -p reforgeon-host-ffmpeg` | The component check fails when an unlisted component is enabled |
| `TASK-808` | Fuzz or property tests of the decode entry points | same | `cargo test -p reforgeon-host-ffmpeg prop` | No crash; errors are typed |
| `TASK-809` | Audio channels, mixing, volume, output timing | `crates/reforgeon-psp-runtime/src/hle/audio.rs` | `cargo test -p reforgeon-psp-runtime audio` | Generated tones come out at the right rate and level |
| `TASK-810` | The sound-synthesis library calls games use for effects | `.../hle/sas.rs` | `cargo test -p reforgeon-psp-runtime sas` | Envelope and mixing table tests |
| `TASK-811` | Codec calls for the two audio formats, through the FFI crate | `.../hle/atrac.rs` | `cargo test -p reforgeon-psp-runtime atrac` with streams the test encodes or generates | Decoded sample counts and loop points correct |
| `TASK-812` | Video stream calls: demux, video decode to a texture, audio track | `.../hle/mpeg.rs` | `cargo test -p reforgeon-psp-runtime mpeg` with a generated stream | Frames and timestamps as expected |
| `TASK-813` | **Manual, maintainer:** build every owned title; collect command statistics and imports reports; choose the control title | `docs/compatibility/` | `reforgeon build`, `reforgeon report` | A table per title; one chosen with the reason |
| `TASK-814` | Implement the missing system calls and graphics features of the control title, one commit per feature with its test scene | runtime and graphics crates | each feature's test | Pass |
| `TASK-815` | Triage loop: defects of the control title as `BUG-NNN`, fixed with reproductions on test programs | `docs/development/bugs/` | each reproduction | Pass |
| `TASK-816` | **Manual, maintainer:** build the control title with the simple flow and play 15 minutes with a controller | none | `docs/testing/play-session-checklist.md` | Every line passes |
| `TASK-817` | Record M-F: report, matrix, roadmap, the console's compatibility page | documents | `reforgeon report <GameId>` | C6 with the engine reference; fallback share stated |

`TASK-818` and `TASK-819` are spare.

## 9. Test strategy

The project's own test scenes are the backbone: software frames against written rules, hardware frames against software frames, both against the oracle locally. Codecs are tested with streams the tests generate or encode. Commercial titles are used only on the maintainer's machine and produce metadata only.

## 10. Security

Display lists, textures and media streams are hostile input from a disc: every address is checked against guest memory, every size capped, list walking has a step limit. Decoding runs in the game process only. The FFmpeg build enables no network protocol and no encoder.

## 11. Performance

A target is set after the control title first runs: full speed at native resolution on the reference desktop with the hardware renderer. The software renderer has no target. Shader compilation stutter is measured and recorded.

## 12. Cross-platform

Windows is proven here. The renderer uses only `wgpu` features available on Direct3D 12, Vulkan and Metal, checked by a feature list test, so that EPIC-039 is not a rewrite.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0 |
| AC-4 | `unsafe` only in the listed modules and the two FFI crates | the workspace scan | Pass |
| AC-5 | Hardware renderer matches the software reference | the job of `TASK-805` | Green, with the negative test |
| AC-6 | FFmpeg has only the approved components | `cargo test -p reforgeon-host-ffmpeg components` | Pass |
| AC-7 | The control title is at C6 on Windows | `reforgeon report <GameId>` | C6 with evidence |
| AC-8 | The maintainer played it | `TASK-816` | Signed off |

## 14. Required evidence

Scene pass lists for software, hardware and oracle comparisons; the FFmpeg component list; the per-title statistics tables; the report metadata and the checklist.

## 15. Definition of done

Three deliveries integrated; AC-1 to AC-8 pass; `SDD-090` matches the code; the matrix shows every owned title with its level and first failure.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Frame buffer effects need rules no document states | High | Medium | Test scenes that isolate each effect; the oracle's frames; record open cases |
| The control title needs far more than the test scenes cover | High | High | Choose the title by measurement (`TASK-813`); the triage loop |
| Building FFmpeg reproducibly on Windows is hard | Medium | Medium | Pin a source release and a documented recipe; a prebuilt LGPL build with a verified hash is the fallback, recorded in the dependency review |
| Renderer code written from memory of a GPL emulator | Low | Critical | Sources cited; restricted reading; provenance review |
| The milestone slips for a long time | Medium | High | Record partial levels honestly; a port pilot plan under ADR-0013 may be proposed with the measured blocker |

## 17. Stop conditions

Stop and report when: a behaviour cannot be established from permitted sources or the oracle; a GPL or non-free FFmpeg component would be needed; `unsafe` is needed outside the listed places; a commercial title's data would have to enter a test or a prompt.

## 18. Rollback

The hardware renderer can be disabled by an option, leaving the software path. The FFmpeg crate is optional at build time: without it, codec calls return the console's "not supported" result and the report says so.

## 19. Parallelisation

Delivery 1 and the FFmpeg crate (`806` to `808`) run in parallel. Delivery 2 needs delivery 1's draw stream. Audio tasks `809` to `812` run in parallel with delivery 2.

## 20. Hand-off for review

Runtime review for graphics and audio; security review for the FFmpeg crate and all parsers; performance review for the renderer's caches; release review for the FFmpeg notices. One approved commit per delivery.
