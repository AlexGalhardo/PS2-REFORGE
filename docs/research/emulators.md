# PS2 emulators and SDKs as references and oracles

Consulted 2026-11-28. Nothing here was executed, built or cloned; statements come from repository metadata, documentation and source files read at the commits listed.

## Summary

1. PCSX2 (GPL-3.0+, latest stable v2.8.2 of 2026-09-04) is the only realistic full-system oracle, but exposes little for automated testing (verified fact): the PINE IPC reads/writes EE memory and drives savestates; there is no register access, breakpoint or stepping. It requires a BIOS dump. High confidence.
2. Its strongest scriptable hook is GS dump replay (`pcsx2-gsrunner`, headless); it covers the GS only, not whole games.
3. Best redistributable fixture set: `unknownbrackets/ps2autotests` (ISC, expected outputs captured from real hardware per its README, frozen since 2019). Own test ELFs can be built with ps2sdk (AFL-2.0) and ps2toolchain/ps2dev.
4. Play! (BSD-2-Clause) is the best permissive reference for BIOS HLE, IPU, SPU2 and GS and needs no BIOS. iris (MIT) and PS2e (MIT, Rust) are candidate references/oracles with unproven accuracy (hypothesis).
5. DobieStation (GPL-3.0, inactive since 2021) and PCSX2 source are reading material only, never a code source for a permissively licensed project (inference; not legal advice).
6. A gdb-style stub and automation port for EE and IOP exist only in PS2e (developer claim; crates present).
7. All roles below are inference about what the primary sources expose; no emulator was run.

## Evidence classes

**[VF]** verified fact; **[DC]** developer claim; **[INF]** inference; **[HYP]** hypothesis. "Re-checked" marks items confirmed again at the primary source on 2026-11-28.

## Roles at a glance

All roles are inference.

| Project | Licence | State | Proposed role |
| --- | --- | --- | --- |
| PCSX2 | GPL-3.0+ | very active | External oracle (separately installed binary; nothing copied or linked); behaviour reading with caution |
| Play! | BSD-2-Clause | active | Main permissive reference; BIOS HLE; compatibility tracker |
| DobieStation | GPL-3.0 | inactive since 2021 | Reading only |
| iris | MIT | semi-active | Reference (Vulkan GS, debugger); secondary oracle |
| yuias/PS2e | MIT | active, single author | Candidate scriptable oracle; accuracy unproven (HYP) |
| yuias/PS2BiosRebuild | 0BSD | stale | Do not adopt without legal review; clean-room status not assessed |
| paraLLEl-GS | LGPL-3.0 | maintained | Candidate GS dependency (LGPL obligations to review) and comparison renderer |
| ps2autotests | ISC | frozen (2019) | Fixture source for public CI |
| ps2sdk / ps2toolchain / ps2dev | AFL-2.0 / BSD-2-Clause / MIT | active | Tools to build own test ELFs |
| pcsx2_patches | no licence file | active | Do not redistribute; fetch on the user's machine |
| Other Rust PS2 emulators | MIT (RustEE) / n.i. | negligible | Discard |

## PCSX2

- **Licence (VF):** GPL-3.0+ (COPYING.GPLv3, SPDX "GPL-3.0+" per file). Bundled `3rdparty/` components keep their own licences (not individually verified).
- **State (VF):** master `c8e5f5692753` (2026-11-27); 16,175 stars; latest stable v2.8.2 (2026-09-04); v2.9.196..v2.9.200 are daily pre-releases. For a reproducible oracle, pin the stable release (INF).
- **BIOS:** a BIOS dump is required (VF).
- **Role (INF):** external oracle; keeping the GPL out of a product holds only if nothing is linked or copied. Not legal advice (see `licensing.md`).

### Hooks it exposes as an oracle (all VF, master `c8e5f5692753`)

| Hook | What it offers | Limit |
| --- | --- | --- |
| PINE IPC (`pcsx2/PINE.cpp`, default slot 28011; TCP on Windows, Unix socket elsewhere) | MsgRead8/16/32/64, MsgWrite8/16/32/64 (EE address space via `vtlb_ramRead/Write`), MsgVersion, MsgSaveState, MsgLoadState, MsgTitle, MsgID, MsgUUID, MsgGameVersion, MsgStatus; reply buffer at most 450000 bytes | No registers, breakpoints, stepping, run-N-cycles, IOP/VU access (re-checked) |
| GS dump and `pcsx2-gsrunner` | Capture and replay; flags `-dumpdir`, `-dump`, `-renderer`, `-upscale`, `-loop`, `-surfaceless`; scripts that run dumps and compare directories (MD5, HTML comparer) | GS replay only |
| Savestates | Zip with raw `eeMemory.bin`, `iopMemory.bin`, `eeHwRegs.bin`, `Scratchpad.bin`, `vu0/1Memory.bin`, `vu0/1MicroMem.bin`, `SPU2.bin`, `GS.bin`; major version checked | Register file lives in `Internal Structures.dat` (format not read) |
| Qt debugger (`pcsx2/DebugTools`) | Breakpoints, disassembly, symbols | GUI-oriented; no gdb stub found (negative result from file names and an issue search; HYP) |
| CLI (`pcsx2-qt/QtHost.cpp`) | `-batch`, `-nogui`, `-portable`, `-fastboot`, `-slowboot`, `-state`, `-statefile`, `-elf`, `-gameargs`, `-disc`, `-logfile`, `-bios`, `-earlyconsolelog`, `-testconfig`, `-turbo/-unlimited` | `-nogui` hides the window but still needs a display/renderer (headless operation not verified); no "run N frames and exit" flag found |
| Input recording `.p2m2` | Per-frame pad data plus optional start savestate | Cross-version determinism not verified |
| Trace logging | `TraceLogsEE` bitfields (r5900, cop0/1/2, dmac, vif, gif...), IOP/MISC sets | Volume and line format not verified; per-instruction r5900 trace is heavy (INF) |
| Own tests (`tests/ctest`) | common, x86emitter, GS swizzle, patches | No CPU conformance suite |

- `-elf` boots an ELF directly, which should allow running ps2autotests programs (INF).
- Per-title compatibility data (`GameIndex.yaml`) belongs to `game-compatibility.md`.

## Play! emulator

- **Licence (VF):** BSD-2-Clause per the `License.txt` header ("(c) 2006-2026 Jean-Philip Desjardins"); the GitHub badge shows NOASSERTION (see Open inconsistencies).
- **State (VF):** HEAD `1f27232772` (2026-10-24); 2,740 stars; built-in HLE BIOS, no external BIOS; compatibility tracker `jpd002/Play-Compatibility`.
- **Role (INF):** best permissive reference for BIOS HLE semantics, IPU, SPU2 and GS. exoteric33 and snuri00 already credit it (MPEG VLC tables, `NOTICE`). BSD-2 requires attribution when reusing material (see `licensing.md`).

## DobieStation

- **VF:** `PSI-Rockin/DobieStation`, GPL-3.0, HEAD dated 2021-04-21 (SHA not recorded), 516 stars; inactive since 2021.
- **Role (INF):** reading only; the GPL prevents reuse of its code in a permissive project. Recompiler comments (ran-j, snuri00) cite its decoding as a reference.

## iris

- **VF:** `allkern/iris`, MIT, HEAD `90dae6afaa` (2026-04-06 on master), 494 stars. **DC:** the README warns most games run at unplayable speed; Vulkan GS (up to 16x SSAA), debugger, CHD support.
- **Role (INF):** permissive reading reference; weak as an execution oracle given the stated speed.

## yuias/PS2e and PS2BiosRebuild

- **PS2e (VF):** MIT (re-checked), HEAD `74ed046d42` (2026-11-03), 1 star, Rust, 322 commits since 2026-08-10, single author; the history starts with "add CLAUDE.md" and the repository has AGENTS.md (AI-assisted development likely; INF).
- **Architecture (DC; crates present, VF):** BIOS required (SCPH-50000 reference), LLE kernel ("No HLE hooks"); interpreters and x86-64 dynasm JITs for EE, IOP, VU1; software GS over VRAM in hardware layout; IPU; SPU2 with reverb. A gdb-remote stub for EE and IOP (`ps2-debug`, `--debug-ee/--debug-iop`), a lockstep automation port (`ps2ctl`), and a headless CLI (`--cycles`, screenshots, `--press`, `--watch`, dumps, savestates). Raw 2048-sector ISO only; no compatibility list; 7 test files.
- **PS2BiosRebuild (VF):** 0BSD, `1d582d56e8` (2026-09-22), stale. **DC:** "clean room" BIOS reimplementation from a "specification derived by analysing retail ROM images"; "25/29 IOP modules built, 79/125 EE syscall slots"; a `docs/clean-room-policy.md` states its rules and limits. Legal status not assessed.
- **Role:** PS2e is a candidate scriptable oracle with unproven accuracy (HYP). PS2BiosRebuild should not be adopted without legal review.

## paraLLEl-GS

- **VF:** `Arntzen-Software/parallel-gs`, LGPL-3.0 (licence API), HEAD `cc6184af7e` (2026-10-03; pushed 2026-10-05), 180 stars, Vulkan compute GS, used by BT3-Recomp; `Themaister/parallel-gs` returns 404.
- **Role (INF):** candidate GS dependency (LGPL linking obligations to review) and comparison renderer.

## ps2autotests

- **VF:** `unknownbrackets/ps2autotests`, ISC, HEAD `97469ffbed` (2019-11-16), 32 stars, frozen.
- **Content:** test programs for a real PS2 with `.expected` outputs captured from hardware (DC, README). Directories `cpu/{ee, ee_cop0, ee_fpu, ee_simd, iop, vu0_macro}`, `dma/{dmac, spr, vif}`, `gs`, `kernel/{ee, iop}`, `memory/ee`, `vu/{assemble, games, lower, upper}`; `.elf` (EE) or `.irx` (IOP) programs print to stdout and are compared with `.expected`; prebuilt ELFs are committed (VF).
- **Role (INF):** best redistributable conformance set for CI; already used by ran-j, exoteric33 (claims 54 of 55) and ps2n. Whether the ELFs boot without a BIOS under a recompiled runtime is not verified. See `testing.md`.

## ps2sdk, ps2toolchain, ps2dev

| Item | Licence | HEAD / date | State | Notes |
| --- | --- | --- | --- | --- |
| ps2dev/ps2sdk | Academic Free License v2.0 | `37a871c4b1` / 2026-11-26 | 1,270 stars, 3,697 commits, 73 contributors; no releases | EE/IOP libraries; README: "very liberal... commercial and non-commercial"; AFL requires attribution/notice and has a patent-termination clause; bundled components may carry other licences (not verified) |
| ps2dev/ps2toolchain | BSD-2-Clause (scripts) | `41610ee0bc` / 2026-11-14 | 277 stars | Builds ps2dev forks of binutils-gdb ee-v2.45.1, gcc ee-v15.2.0, newlib ee-v4.6.0 (GPL/LGPL components); Docker CI |
| ps2dev/ps2dev | MIT | n/r | active | Docker image `ps2dev/ps2dev` with tags v1.0..v2.0.0; use a pinned tag (v2.0.0), never `latest` |
| Other ps2dev repositories | `ps2toolchain-ee` MIT; `gsKit` NOASSERTION; ps2-packer GPL-2.0; ps2stuff LGPL-2.1 | | | |

- **Role (INF):** build self-authored test ELFs (redistributable under the AFL notice), reproduce ps2autotests, targeted MMI/VU/GS micro-tests. Caveat: GCC 15/newlib output differs from retail compilers (SN Systems, Metrowerks, GCC 2.95/3.x).
- Open homebrew for fixtures: Open PS2 Loader (AFL-3.0); wLaunchELF (NOASSERTION, unclassified). Self-built ELFs are preferable.

## pcsx2_patches

- **VF:** `PCSX2/pcsx2_patches`, no licence file (README only; patches ship with PCSX2), HEAD `1fd98102b8` (2026-10-19), 389 stars; `patches/` has 1000 entries.
- **Role (INF):** optional `.pnach` source; exoteric33 downloads them on the user's machine and does not redistribute them. Without a licence they should not be added to a repository.

## QEMU as an R5900 reference

- **VF:** `qemu/qemu` HEAD `9751c6235807`; `target/mips/tcg/tx79.decode`, `tx79_translate.c` and 8 bare-metal tests `test_r5900_*.c` (mult, multu, div1, divu1, madd, maddu, mflohi1, mtlohi1) with `test-r5900.py` (GPL-2.0-or-later). Role (INF): reading and cross-checking only; do not copy GPL code. MMI coverage not verified.

## Open inconsistencies

- Play! licence: `License.txt` says BSD-2-Clause; the GitHub badge says NOASSERTION. Not reconciled. Update 2026-11-28: `License.txt` in the repository root (<https://raw.githubusercontent.com/jpd002/Play-/master/License.txt>) reads "Copyright (c) 2006-2026, Jean-Philip Desjardins" followed by the BSD 2-clause conditions, so the licence is BSD-2-Clause; the file text, not the badge, is taken as the licence statement. The record above is kept as written.
- paraLLEl-GS: a note says "LGPL-3.0+" in one place and "LGPL-3.0" in another; the licence API says LGPL-3.0. HEAD date versus push date differ by two days.
- PCSX2 headless mode: `-nogui` is reported as still needing a display, while `-surfaceless` exists only for `gsrunner`; whether the main application has a real headless mode is unverified.
- The absence of a PCSX2 gdb stub rests on file names and one issue search only.

## Not verified

- Whether PCSX2 PINE reaches IOP/VU memory or registers; whether `-nogui` runs without a display; absence of a gdb stub.
- Accuracy of PS2e and PS2BiosRebuild against hardware; legal status of the PS2BiosRebuild clean-room claim; real speed of iris.
- Individual licences under PCSX2 `3rdparty/`; the pcsx2_patches licence; AFL-2.0 obligations for bundled ps2sdk components; the DobieStation HEAD SHA.
- Whether ps2autotests ELFs boot without a BIOS under a recompiled runtime; hardware validity of their `.expected` files (developer claim).
- Other Rust PS2 emulators (RustEE, ps2rs, pups2): not inspected.
- The internal register layout of PCSX2 savestates.
