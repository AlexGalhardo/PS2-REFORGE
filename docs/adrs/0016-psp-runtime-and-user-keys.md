# ADR-0016: PlayStation Portable support with an own Rust runtime and user-supplied keys

## Summary

- PlayStation Portable is the second console. Its recompiler and runtime are new code written in Rust in this repository, not a wrapper around a third-party engine.
- Implementation works from permissively licensed sources and public documentation. PPSSPP is the behaviour oracle, run as a separate program.
- Every executable on a retail disc is encrypted. REFORGEON implements the algorithm and reads the keys from a file the user provides. **No key is stored in the repository or in any release.** An already decrypted executable is accepted too.
- Porting code from a GPL emulator is allowed only as an approved pilot under ADR-0013, one named unit at a time.
- Nothing here is implemented. The work is EPIC-035 to EPIC-039.

## Status

**Accepted** on 2026-11-28 (maintainer, planning interview). The key file format and its location are fixed by EPIC-035 in the shared definitions.

**Deciders:** the maintainers.

## Context

Facts checked on 2026-11-28 (sources and commits in `docs/research/03-catalogo-de-referencias.md`):

| Fact | Source |
| --- | --- |
| No static recompiler for this console is past one working game. One MIT toolkit reaches gameplay in one title with a software renderer; one GPL tool has one playable title on Windows; one MIT framework needs a hand-written profile per game and has had no push for three months | READMEs of `sp00nznet/psprecomp`, `Jstar269/Nakagawa-Recomp`, `jessicanataliagta/PSPRecomp` |
| PPSSPP is licensed GPL-2.0 or later, needs no BIOS and emulates the system at a high level | [PPSSPP README](https://github.com/hrydgard/ppsspp) |
| "Every executable module on a retail PSP disc is encrypted"; the plain boot file on the disc is zero-filled | `docs/DECRYPT.md` of `sp00nznet/psprecomp` (MIT) |
| That toolkit states that its repository holds no decryption keys; another tool embeds "the public decryption tables PPSSPP also ships" | READMEs of `sp00nznet/psprecomp` and `Jstar269/Nakagawa-Recomp` |
| PSPSDK is BSD-licensed and uOFW carries an MIT-style licence text | `LICENSE` and `COPYING` files of `pspdev/pspsdk` and `uofw/uofw` |
| `pspautotests` has no licence: its licence file is a placeholder | `LICENSE.txt` of `hrydgard/pspautotests` |
| A MIT decoder covers the Allegrex and R5900 instruction sets and has Rust bindings | README of `Decompollaborate/rabbitizer` |

Why this console second (engineering inference, not a measurement): one main CPU of the MIPS family already used by PlayStation 2, a fixed memory map without a TLB, a system boundary made of library calls identified by numbers, executables with import and relocation tables, and a graphics model close to modern APIs.

## Decision

### 1. Own runtime in Rust

1. The recompiler (decoder, function discovery, code emitter, fallback interpreter) and the runtime (system calls at a high level, graphics, audio, input) are Rust crates of this workspace, created by their epics.
2. The generated game code is C, compiled by the pinned clang (ADR-0017).
3. Graphics use `wgpu`. Window, input and audio output use SDL3; audio and video codecs use FFmpeg (ADR-0017).
4. On desktop systems the built game runs as a child process, like PlayStation 2 builds.

### 2. Sources

| Source | Use |
| --- | --- |
| `sp00nznet/psprecomp` (MIT), `jessicanataliagta/PSPRecomp` (MIT) | Read as design references; a port of a unit keeps its notice and is recorded in the provenance file |
| PSPSDK (BSD), uOFW (MIT) | Interface and behaviour facts: names, numbers, structures, call semantics |
| `overdrivenpotato/rust-psp` (MIT) | Build the project's own test programs |
| PPSSPP (GPL-2.0 or later) | Oracle: behaviour is observed by running it. Its source is read only for test and audit work, except inside an approved ADR-0013 pilot |
| `pspautotests` (no licence) | Run locally as tests; never copied into the repository, never redistributed |
| GPL recompilers for this console | Restricted reading, same rule as PPSSPP |

A port pilot is proposed only when a reimplementation attempt is recorded as blocked, and it follows every provenance rule of ADR-0013.

### 3. Keys and decryption

1. REFORGEON implements the public decryption scheme in its own code.
2. The key material comes from a file the user places in the data directory. The launcher says plainly when the file is missing and what it must contain; it never downloads it and never links to a place to get it.
3. A disc whose executable is already decrypted, or a decrypted executable supplied beside the disc, is accepted without any key.
4. Keys, decrypted executables and anything derived from them are local-only data under `.agents/rules/game-data.md`: never committed, logged, uploaded or put in a diagnostic bundle. Tests use keys and modules the project generates itself.
5. Firmware files are refused as input.

### 4. Formats

The disc reader gains what this console needs (compressed disc images and the package container) behind the existing sector-source seam. Identification reads the console's own metadata files. EPIC-035 owns the list.

## Decision drivers

- The rule that the project distributes no key, firmware or game data.
- Rust by default, and a runtime that is portable from its first commit.
- A second console must not depend on a single-author third-party engine.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Drive a GPL third-party recompiler as a child process | One author, one playable game, Windows only; its keys are embedded |
| Build on PPSSPP's core and replace its JIT with ahead-of-time code | A large C++ GPL fork; the opposite of Rust by default; the product would be a modified emulator |
| Embed the published key tables | Breaks the legality rule; puts distribution of the keys under the maintainer's name |
| Accept only decrypted executables | Lowest legal exposure, but it breaks the "drop the disc" flow for every user |

## Trade-offs and consequences

- The first playable title takes longer than with a port of emulator code: the high-level system layer grows one call at a time.
- A user needs one extra step (the key file) before the first build. The launcher must explain it without jargon.
- The oracle crate must speak to a second emulator; EPIC-037 extends it.

## Risks

| Risk | Mitigation |
| --- | --- |
| Compatibility stays at a handful of titles | Report levels with evidence per title; measure which calls block each title before choosing work |
| A unit is ported from memory of GPL code | Provenance record and separate review per ADR-0013; restricted reading stays the rule outside pilots |
| Key handling leaks material into logs or bundles | Tests that scan logs, events and bundles for the generated test keys |
| Codec work stalls the first title | FFmpeg through one FFI crate (ADR-0017) |

## Validation strategy

- Differential tests against PPSSPP on the project's own test programs and on `pspautotests` run locally.
- Decoder tests against an independent decoder.
- The milestone M-F: one title the maintainer owns, played with a controller on Windows, with a report that carries the evidence.

## Conditions for reconsidering

- The legal position on user-supplied keys changes.
- After EPIC-037, the measured share of system calls still missing for the test titles shows that reimplementation cannot reach M-F in reasonable time; then a port pilot plan is written.

## References

- `docs/research/01-viabilidade-por-plataforma.md` section 3.2 and `03-catalogo-de-referencias.md` sections 2.2 and 6
- ADR-0004, ADR-0013, ADR-0015, ADR-0017
- EPIC-035 to EPIC-039
