# Game compatibility and initial title selection

Sources: PCSX2 `GameIndex.yaml` @ d0e4941f7f (master), Play! tracker labels, and READMEs of the recompilers named below, consulted 2026-11-28. Nothing was recompiled or run by the project.

Evidence classes: verified fact / developer claim / inference / hypothesis / local result. Related documents: `recompilers.md`, `emulators.md`, `testing.md`, `guitar-hero.md`.

## Summary

- The initial test set has six titles, all NTSC-U, all at level **C1** (disc identified) when this research was written: Dragon Ball Z: Budokai Tenkaichi 3, God of War, God of War II, Marvel: Ultimate Alliance, Guitar Hero III: Legends of Rock and Justice League Heroes. A later spike ran three of them through an existing engine; current levels are in `spike-s1.md` and in `../compatibility/matrix.md`.
- Guitar Hero III and Justice League Heroes are the maintainers' first test targets, and the selection follows that.
- Proposed selection of three: slot 1 God of War II, as the control; slot 2 Justice League Heroes; slot 3 Guitar Hero III.
- Warning: no PS2 recompiler cites Guitar Hero III or Justice League Heroes. They are the two titles with the *least* prior evidence in the set. Confidence: high for "not found on GitHub"; forums and video were not searched.
- Guitar Hero III is the highest risk: on Play! it does not get past the intro, and on PCSX2 it depends on a VU1 rounding setting annotated "Crashes without". Confidence: high (sources read directly).
- God of War II is therefore recommended as the first disc of the first experiment: it is the only title with a full-campaign claim in an MIT recompiler, and it separates "the tool is broken" from "the game is not supported".
- All six are "Playable" (compat 5 of 6) on PCSX2, which serves as the oracle for all of them.
- The MVP must not depend on Guitar Hero III. Making it a first test target is compatible with that only if the Phase 1 exit criterion stays "any title of the set reaches gameplay". Pending decision (section 5).

## 1. Public evidence per title

Classes: GameIndex entries and Play! labels are **verified fact** about what the sources record; status in recompilers is a **developer claim**.

| Title | PCSX2 GameIndex (master, `GameIndex.yaml` @ d0e4941f7f) | Play! (tracker) | Recompilers |
| --- | --- | --- | --- |
| Dragon Ball Z: Budokai Tenkaichi 3 | compat 5. `halfPixelOffset 5`, `nativeScaling 4`, `beforeDraw OI_DBZBTGames` (16x16 and 64x64 draws go through a software sprite path) | `state-playable` (issue 135) | Only `z3xox/BT3-Recomp` (GPL-3.0 fork of PS2Recomp): "logos, title, menus, fights ~30 fps; FMVs skipped". Idle since 2026-10-01 |
| God of War | compat 5. `halfPixelOffset 5`, `autoFlush 1` | `state-ingame` (issue 199) | ps2-native-recomp: up to the first fight. Four specific ports over PS2Recomp |
| God of War II | compat 5. `mvuFlag 0` (exact VU flags), `halfPixelOffset 5`, `alignSprite 1`, `autoFlush 1`, `nativeScaling 1` | `state-ingame` (issue 200) | ps2-native-recomp: "played from start to end" (a named tester). ps2-web-recomp: combat at 60 fps |
| Marvel: Ultimate Alliance | compat 5. `vu1ClampMode 3` | `state-ingame` + `issue-idledetection` (issue 1972) | No evidence found |
| Guitar Hero III: Legends of Rock | compat 5. **`vu1RoundMode: 0 # Crashes without.`**; `textureInsideRT 1`, `autoFlush 1`, `halfPixelOffset 4`, `nativeScaling 1`, `getSkipCount GSC_GuitarHero` | **`state-intro`** (issue 962): "Game shows intro or main menu, but gameplay cannot be accessed" | None: absent from the ps2-native-recomp README and from its issues and those of PS2Recomp. Close relative: `GHClassic` (Guitar Hero **II** over a PS2Recomp fork, GPL-3.0), a different engine |
| Justice League Heroes | compat 5. `vuClampMode: 2 # Ingame capes become SPS mess with lower than extra VU clamp.`; `textureInsideRT 1`, `estimateTextureRegion 1`, `gpuPaletteConversion 1` | `state-ingame` (issue 1795) | None: absent from the same places |

```text
- Claim: Guitar Hero III and Justice League Heroes have no evidence in PS2 recompilers.
  Class: verified fact (negative search) | Confidence: medium
  Source: README of exoteric33/ps2-native-recomp @ 955a125621 (grep); issue searches in
          exoteric33/ps2-native-recomp and ran-j/PS2Recomp for "Guitar Hero" and "Justice League"; 2026-11-28
  Evidence: zero results in all four places
  Limits: ps2-web-recomp, ps-recomp, forums, Discord and video were not searched
```

```text
- Claim: On PCSX2, Guitar Hero III depends on the VU1 rounding mode and Justice League Heroes on the extra VU clamp.
  Class: verified fact | Confidence: high
  Source: https://github.com/PCSX2/pcsx2 bin/resources/GameIndex.yaml @ master, read at the source on 2026-11-28
  Evidence: the two entries transcribed in the table above
  Limits: the comment states the symptom, not the cause
```

What this implies for the project's runtime (inference):

- **Four of the six titles depend on exact VU arithmetic** (flags in God of War II, clamping in Marvel: Ultimate Alliance and Justice League Heroes, rounding in Guitar Hero III). VU floating-point semantics are a requirement of the first slice, not polish.
- Guitar Hero III uses a draw-skip counter (`GSC_GuitarHero`) and texture-inside-render-target: PCSX2's hardware renderer needs a series-specific hack. A new renderer will stumble there.
- Justice League Heroes and Guitar Hero III both need `textureInsideRT`: both read the framebuffer as a texture.

## 2. Technical profile (local result, qualitative)

| Criterion | Budokai Tenkaichi 3 | God of War | God of War II | Marvel: Ultimate Alliance | Guitar Hero III | Justice League Heroes |
| --- | --- | --- | --- | --- | --- | --- |
| Recompiler support | GPL fork, idle | MIT (partial) + 4 GPL ports | MIT ("start to end") | None | **None** | **None** |
| Public documentation | A matching decompilation exists (legal assessment needed before any use) | Open ports | Same | Not found | A partial decompilation under AGPL-3.0, a wiki with no licence, GPL toolkits | Not found |
| Executable complexity | Smallest indirect-call surface of the set | Moderate | Moderate | Largest executable; very heavy use of indirect calls | Moderate use of indirect calls | Very heavy use of indirect calls (C++ virtual dispatch), several times the God of War titles |
| VU0 macro mode (COP2) | Light use | Heavy use | Heaviest use | Light use | Substantial use | Almost no inline VU0 macro-mode code |
| VU0 microprograms | Not called | Not called | Not called | Called rarely | Called | Called |
| Scalar FPU | Dominant | Mixed with COP2 | Mixed with COP2 | Dominant | Mixed with COP2 | FPU-dominated |
| VU microcode | Present, with overlays | Overlays | Overlays | Not located in the executable | Present, with overlays | Present, with overlays |
| Non-standard IOP drivers | CRI ADX middleware, Sony MIDI sequencer modules | Sony 989snd sound library with a custom streaming layer; an IOP module embedded in the executable | Same | CRI ADX and custom audio/file drivers | An audio-streaming IOP module and a custom file I/O driver | Ships an unnamed custom IOP module; audio middleware IOP code embedded in the executable |
| Audio | ADX via CRI | Custom streamer over 989snd | Same | ADX plus a custom driver | Many streamed audio files; a rhythm game: audio latency and drift are functional requirements | Through audio middleware and the standard sound library |
| Video | PSS files (IPU) | Inside the archive | Inside the archive | CRI Sofdec video files | PSS files (IPU) | Bink video decoded on the EE (no IPU) |
| Disc | DVD5, file system | DVD9 read by raw sector address | DVD9 read by raw sector address | DVD5, many files | DVD5, a single large archive | DVD5, many files |
| Dispensable offline | n/a | n/a | n/a | Network code, DNAS | Network stack | Network code, DNAS |

## 3. Initial selection

### Slot 1: advanced compatibility already: **God of War II**

- The only title with a full-campaign claim in an MIT recompiler.
- Role: **control**. If the tool cannot take God of War II to gameplay on the project's machine, the problem is the environment or the tool, and trying the others is pointless.
- **Runner-up:** God of War.

### Slot 2: validates different subsystems: **Justice League Heroes**

- The maintainers' choice, and technically complementary to God of War II: almost no inline COP2, FPU-dominated, C++ with virtual dispatch (several times the indirect calls of God of War), VU0 microprograms, Bink video decoded on the EE (no IPU), many files instead of raw sector reads.
- Known risk: needs the extra VU clamp; an unnamed custom IOP module and audio middleware code embedded in the executable.
- **Runner-up:** Dragon Ball Z: Budokai Tenkaichi 3, which has the smallest indirect-call surface and some recompilation evidence.

### Slot 3: strategic candidate: **Guitar Hero III**

- It is the target of the planned custom-songs extension (`guitar-hero.md`) and is one of the maintainers' first test targets.
- It is also the **highest technical risk** of the six: it does not reach gameplay on Play!, needs exact VU1 rounding on PCSX2, and, being a rhythm game, audio latency or drift makes it unplayable even when it "runs".
- Useful public knowledge exists, but under restrictive licences (AGPL decompilation; GPL toolkits). Using it as reading material requires the provenance rule in `licensing.md`.
- **Runner-up:** Marvel: Ultimate Alliance, as a generality test.

### Recommended test order in spike S1

1. **God of War II**: hours, not days. Validates the environment and gives the measurement baseline.
2. **Justice League Heroes**: the first title with no safety net.
3. **Guitar Hero III**: last, already knowing how the tool fails.

Starting directly with Guitar Hero III and Justice League Heroes has this cost: a failure on day one would have no diagnosis.

## 4. Compatibility levels: proposed refinement

Keeps C0-C9 and adds what must be recorded alongside each level so the level is auditable:

| Level | Criterion | Minimum evidence |
| --- | --- | --- |
| C0 | Not tested | n/a |
| C1 | Disc identified | Serial, region, `VER`, checksums of the image and the executable |
| C2 | Executable analysed | Function map, unresolved indirect jumps, IOP modules classified, VU microcode located |
| C3 | Recompilation completed | Build log, AOT coverage (%), list of fallbacks |
| C4 | Boots | First non-black frame plus a log with no abort |
| C5 | Working menus | Reproducible input recording up to the main menu |
| C6 | Gameplay started | Same, up to player control |
| C7 | Stable gameplay | 30 min without a crash plus recorded frame time |
| C8 | Campaign completed | Final save plus a tester report |
| C9 | Complete | Criteria documented per game |

Each level record also carries the **back-end** used and the **fraction of code executed by fallback**. "C8 via fallback to an emulator" does not count as static recompilation. For Guitar Hero III, C7 also requires a measurement of audio latency and drift against PCSX2.

## 5. Pending decision

**Does the Phase 1 exit criterion become "Guitar Hero III or Justice League Heroes in gameplay"?**

- Recommendation: **no**. Keep "any title of the set at C6 with the existing recompiler", with Guitar Hero III and Justice League Heroes as priority investigation targets.
- Reason: the project brief fixes that the MVP does not depend on Guitar Hero III, and the evidence says it is the hardest case.
- Consequence of deferring: the Stage 5 roadmap has no acceptance criterion for Phase 1.

## 6. Not verified

- None of the recompiler status claims was reproduced.
- Evidence on Guitar Hero III, Justice League Heroes and Marvel: Ultimate Alliance outside GitHub (forums, Discord, video).
- Whether ps2-native-recomp accepts a CHD image of Budokai Tenkaichi 3 or only ISO.
- Why Guitar Hero III crashes without `vu1RoundMode 0` and why Play! does not get past the intro.
- What the unnamed custom IOP module of Justice League Heroes and the embedded IOP module of God of War do.
- The legal status of using the Budokai Tenkaichi 3 or Guitar Hero III decompilations as a symbol map.
