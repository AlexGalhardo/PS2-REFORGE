# PS2 hardware subsystems from the point of view of a static recompiler and runtime

Consulted 2026-11-28. No repository was built or run; nothing was cloned.

Evidence tags: **[verified]** = verified fact (primary source opened); **[dev claim]** = developer claim (README or comment, not reproduced); **[inference]**; **[hypothesis]**. "Background" = hardware knowledge not re-verified (treated as inference).

## Summary

1. Three static PS2 recompilers were read at source/README level. Two (snuri00/ps2-web-recomp, MIT; exoteric33/ps2-native-recomp, MIT fork) claim real games running (GT4, GoW2, 55-61 titles) with one shared design: EE compiled to C++ in 16 KiB units, HLE EE kernel (no BIOS), game IRX interpreted on an R3000A interpreter with a reimplemented IOP kernel, VU1 microprograms recorded at runtime and AOT-compiled by hash, GS as WebGPU compute, one event-driven clock (1 cycle per instruction). All [dev claim]; nothing was run.
2. ran-j/PS2Recomp (GPL-3.0) HLEs Sony SDK calls on the EE side and has `ps2xIOP`, which also interprets real IRX; it dropped per-driver HLE profiles (TSNDDRV, CRI DTX, SDRDRV...) [dev claim].
3. Retail games load or overwrite code at runtime (overlays, KH2 module swap, GT4 packed executable): pure ahead-of-time recompilation is not enough; every project needs a runtime fallback [dev claim + inference].
4. Non-IEEE float is the biggest correctness trap: PCSX2's own FPU emulation is declared incorrect for MUL/DIV/SQRT/RSQRT [verified, source comment] and PCSX2 ships per-game clamp/round hacks [verified, counts].
5. Timing hacks affect a minority of titles (hundreds of 12,904 GameIndex entries) [verified, counts]; recompilers use "1 cycle/instruction + event queue" and list exact timing as not done [dev claim].
6. The only standalone, non-GPL, reusable GS renderer found is paraLLEl-GS (LGPL-3.0, Vulkan compute, GIF-level API) [verified]; Play! GS (BSD-style) is the permissive alternative; PCSX2 GS is GPL-3.0.
7. BIOS: Play!, web-recomp, native-recomp and PS2Recomp run without a BIOS dump (HLE kernel); PCSX2 needs one [background].
8. Tests: ps2autotests (ISC, last push 2019-11-16, 78 `.expected` files), GS dumps, differential interpreter-vs-compiled VU checks. The "54 of 55" claim from native-recomp does not match the 78 files (open inconsistency).
9. No reusable Rust PS2 emulator code was found (RustEE 3 stars, ps2rs 0, PS2e 1): reuse is C++ (bindable) or a from-spec rewrite.
10. Hardest problems: (a) runtime-generated or overlaid code, (b) VU microcode (runtime upload, pipelined flags, exact float), (c) EE/VU1/GS/DMA/IOP synchronisation without cycle accounting.

## Strategy table

| # | Subsystem | Realistic strategy | Reuse candidate (licence) | Complexity | Top risk |
|---|---|---|---|---|---|
| 1 | EE / R5900 | AOT to host code + interpreter/JIT for unseen code; 128-bit registers in a memory struct; exact soft-float FPU | Reference only: PCSX2 (GPL-3.0), Play! EE (BSD-style); ps2-web-recomp `recomp/` (MIT) | XL | Code discovery + exact FPU |
| 2 | GS + GIF | Hardware-faithful compute renderer or GIF-fed renderer; VRAM in GS layout | paraLLEl-GS (LGPL-3.0, Granite MIT); Play! GS (BSD-style); PCSX2 GS (GPL-3.0); web-recomp WebGPU GS (MIT) | XL | Framebuffer-as-texture, CLUT, channel shuffles, performance |
| 3 | VU0/VU1 + VIF | VU0 macro inline; VU1 hash-keyed AOT (recorded) + interpreter + background JIT; flag pipelines modelled at translation | web-recomp `vurecomp`/`vu_jit` (MIT); PCSX2 microVU (GPL-3.0) | XL | Exact float, flag/clip latency, unknown microcode |
| 4 | IOP / IRX / SIF | LLE: interpret game IRX on R3000A with HLE IOP kernel; HLE only stock Sony RPC servers | ps2xIOP (GPL-3.0), web-recomp IOP (MIT), Play! `Iop_*` (BSD-style) | L-XL | Long tail of kernel imports and custom sound drivers |
| 5 | CDVD | HLE below cdvdman (image read, RPC answered directly) | Play! `Iop_Cdvd*`, PCSX2 CDVD (GPL-3.0); web-recomp `disc.cpp` (MIT) | M | Streaming timing, DVD9, copy protection |
| 6 | SPU2 | Own implementation (48 ADPCM voices, ADSR, reverb, AutoDMA) behind libsd HLE or at register level | Play! Spu2 (BSD-style); PCSX2 SPU2 (GPL-3.0); web-recomp SPU2 (MIT) | L | Reverb/ADSR exactness, IOP-timer-driven drivers |
| 7a | DMAC | Own, event-queue driven; chain/MFIFO/stall | PCSX2 Dmac (GPL); web-recomp `dmac.cpp` (MIT) | L | Stall control, MFIFO, completion timing |
| 7b | IPU | Own MPEG2 macroblock decoder, or HLE of PSS libs | Play! IPU (BSD-style); PCSX2 IPU (GPL-3.0) | M | Bit-exactness, register polling |
| 7c | INTC/timers | Own, in the event queue | any | S | Count/Compare and gating quirks |
| 7d | Kernel/BIOS | HLE kernel in the runtime | Play! `PS2OS.cpp` (BSD-style); web-recomp `kernel.cpp` (MIT) | L | Scheduler order fidelity, unimplemented syscalls |
| 7e | Memory, memcard, pad | Own; host file/folder memcard; SIO2 pad HLE | PCSX2 MemoryCard*/Pad* (GPL); Play! McServ/PadMan (BSD-style) | M | Memcard format fidelity, DS2 pressure |
| X1 | Non-IEEE float | Exact soft-float for EE FPU; exact VU where games need it; host float + clamp elsewhere | PCSX2 iFPUd comments (GPL-3.0); native-recomp (MIT, claim) | L | Cost; unknown last-bit effects |
| X2 | Timing/sync | One virtual clock + event queue, run-until-event; quantum checks at loop back-edges | web-recomp design (MIT); N64ModernRuntime (MIT) as a conceptual model | XL | Busy-waits on HW registers, IOP-EE races |

For the compiler design see `compiler-architecture.md`; for project-by-project detail see `recompilers.md` and `emulators.md`; for licences see `licensing.md`.

## 0. Sources opened

| Source | Ref / SHA | Licence (as seen) |
|---|---|---|
| PCSX2/pcsx2 | master @ c8e5f56927539da604448e300e6f8ccba30c7514 | GPL-3.0 |
| jpd002/Play- | master @ 1f27232772e484bfb79364b751b84f41f4c87481 | BSD-style (`License.txt`; GitHub spdx NOASSERTION) |
| PSI-Rockin/DobieStation | metadata only; last push 2021-07-25 | GPL-3.0; source not read |
| ran-j/PS2Recomp | main @ ccc1655f4fe015b1615eb1a5d63e15acf6d69561 | GPL-3.0 |
| snuri00/ps2-web-recomp | main @ d8a0a452274447b8e1da984bba1a82f7716e3e8f | MIT |
| exoteric33/ps2-native-recomp | main @ 955a125621343c5dfbb08d3e9724fea4d6bfb299 | MIT (fork; author states large parts AI-assisted) |
| Arntzen-Software/parallel-gs | HEAD @ cc6184af7e0c03da603045ca371ffa5dae9b0655 | LGPL-3.0 |
| unknownbrackets/ps2autotests | master; last push 2019-11-16 | ISC |
| ps2dev/ps2sdk | metadata + LICENSE head | Academic Free License (mixed licensing likely) |
| N64Recomp, N64ModernRuntime | READMEs | MIT |
| ps2tek | <https://psi-rockin.github.io/ps2tek/> and <https://israpps.github.io/ps2tek/> | n/a (docs) |

Limits: ps2tek pages were read through a summariser, not verbatim, and are secondary documentation (not official manuals). PCSX2/Play! source was grepped/sampled. Official EE/VU/GS User's Manuals were not opened.

## 1. EE / R5900

**Function.** Main CPU, 294.912 MHz, MIPS III/IV subset plus Sony extensions, 32 128-bit GPRs, 16 KB I$ / 8 KB D$ / 16 KB scratchpad, COP0, COP1 (FPU), COP2 (= VU0 macro mode), MMI (SIMD on 128-bit registers).

- Claim: clock, caches, 48-entry TLB, single-precision-only FPU without NaN/Inf (exponent 255 is normal), denormals flushed, round toward zero, Count ticks every EE cycle, cache miss ~40 cycles, DMAC cannot read the cache, QFSRV uses SA.
  Class: verified (as relayed by ps2tek) | Confidence: high
  Source: <https://psi-rockin.github.io/ps2tek/> EE Core section, 2026-11-28
  Limits: LWL/LWR/LDL/LDR/branch-likely semantics, SA beyond QFSRV and CACHE details are background [inference].

**How others treat it.**

- PCSX2: interpreter + x86-64 dynarec; blocks under manual protection are integrity-checked, which fires when "dynamic modules" load or on self-modifying code (`dyna_block_discard`, `dyna_page_reset`) [verified]. The `pcsx2/arm64/` tree stubs `vtlb_DynBackpatchLoadStore` and warns "recompiler state is stubbed in arm64!": at this commit no EE/VU JIT on ARM64 [inference from file contents].
- Play!: interpreter + JIT; HLE kernel `PS2OS.cpp` [verified that it exists; JIT not read].
- web-recomp / native-recomp: EE code to C++ in 16 KiB blocks, each a function enterable at any jumpable address; 128-bit register struct; delay slots folded into branches; calls checked for expected return, stack unwound to a central loop on thread switch; jumps between units are tail calls; RAM as plain array, other addresses on a slow path; 1 cycle per instruction with slice checks at loop ends [dev claim].
- PS2Recomp: TOML-driven, one C++ operation per instruction, Ghidra-exported function map recommended for stripped retail games, stubs/skips/patches, `runtime->lookupFunction(addr)` fallback for unresolved J/JAL [dev claim].

**Static recompilation: yes for the bulk.** Failure modes reported by the projects themselves:

- Code unreachable statically: web-recomp runs the game headless, records unseen addresses and retranslates until a run finds nothing new; native-recomp does up to 8 iterations of up to 3,600 frames, then translates remaining misses while playing and validates them against a few original instructions [dev claim].
- Code that changes in the same address window (KH2 module swap, GT4 packed program): web-recomp captures each image written into an executable segment declared without file contents, translates one per distinct code, and dispatches by word-by-word match [dev claim]. This is strong evidence that runtime-loaded code must be first-class (an overlay manager keyed by content hash, like librecomp's overlay handling) [inference].
- A branch as the last instruction of a 16 KiB unit ran the delay slot twice or ran the instruction a branch-likely should skip [dev claim, web-recomp README]: unit boundaries must be part of the delay-slot model.
- Realistic design: AOT + interpreter fallback (never a hard stop) + content-hash dispatch for overlays + FlushCache/iFlushCache hooks to invalidate. Native-recomp admits that "patches written into memory while the game runs have no effect on translated code" [dev claim], which matters for `.pnach`-style patching.

**COP0, TLB, cache, SA.** [hypothesis/inference] Retail games use COP0 Status, Count/Compare, Config and Cause/EPC through kernel-installed handlers; direct TLB use is essentially absent (PCSX2 GameIndex has one `GoemonTlbHack` in 12,904 entries [verified count]; ps2autotests has only `cpu/ee_cop0/performance.expected`). Games call `FlushCache`/`iFlushCache` and the `CACHE` opcode before DMA; without a cache model these can be no-ops except I-cache flush after code load, which must invalidate translated blocks [inference, background]. Native-recomp models "no caches and no memory delays" [verified as stated]. SA is 32-bit CPU state used by QFSRV and variable shifts [background].

**MMI, COP1, COP2.** MMI is ~100+ operations (ps2autotests `cpu/ee_simd/*`); COP1 see X1; COP2 macro-mode instructions can be recompiled inline with the EE (see section 3).

**Reuse vs own.** PCSX2 `R5900OpcodeTables.cpp` (GPL-3.0) is behavioural reference only; web-recomp `recomp/r5900.cpp` + `codegen.cpp` (MIT) is the closest working analogue and can be ported with attribution. For a Rust-first project: own decoder/IR from the EE Core manual and ps2autotests. See `licensing.md`.

**Complexity: XL.** **Risks:** discovery completeness, unit/delay-slot handling, runtime code, FPU exactness, memory-mapped HW access classification, host stack depth with tail calls.

**Tests.** ps2autotests `cpu/ee/*`, `cpu/ee_fpu/*`, `cpu/ee_simd/*`, `cpu/vu0_macro/*` [verified: 78 `.expected` files, ISC, last commit 2019-11-16]. Instruction fuzzing against the PCSX2 interpreter is a [hypothesis], not found in any repository.

**Compatibility impact.** Foundation of everything.

## 2. GS

**Function.** Rasteriser with 4 MB eDRAM [dev claim; background], drawing/transfer registers (PRIM, RGBAQ, ST, UV, XYZ, TEX0/1, CLUT, FRAME, ZBUF, ALPHA, TEST, SCISSOR, TRXPOS/TRXREG/BITBLTBUF/TRXDIR), CRTC/PCRTC output and privileged registers (PMODE, CSR, IMR, SIGNAL/FINISH/LABEL). Front end: GIF (section 3).

- Claim: texture formats (TEX0 bits 20-25): PSMCT32 00h, CT24 01h, CT16 02h, CT16S 0Ah, CT8 13h, CT4 14h, CT8H 1Bh, CT4HL 24h, CT4HH 2Ch; Z 30h/31h/32h/3Ah; CLUT 00h/02h/0Ah; TEXFLUSH (3Fh) must follow new texture/CLUT data or framebuffer/Z used as texture.
  Class: verified | Confidence: high
  Source: <https://israpps.github.io/ps2tek/PS2/GS/Textures.html>, 2026-11-28
  Limits: local memory size, page size and swizzle not stated.

**What breaks hardware renderers** [inference/background + evidence]. Framebuffer-as-texture and palette-from-framebuffer (GT4 reads rendered images back as palettes [dev claim]), channel shuffles through format reinterpretation, depth-as-colour, destination alpha, feedback draws. PCSX2 GameIndex shows the scale of workarounds for not being GS-exact [verified counts, SHA c8e5f56]: 3,960 `gsHWFixes` blocks, 2,677 `halfPixelOffset`, 1,750 `nativeScaling`, 1,062 `autoFlush`, 602 `textureInsideRT`, 526 `roundSprite`, 318 `cpuSpriteRenderBW`, 195 `SoftwareRendererFMVHack`.

**How others treat it.**

- PCSX2: MTGS thread, software + HW renderers (DX11/12, Vulkan, OpenGL, Metal), dump support; GPL-3.0, tightly coupled.
- Play!: `GSHandler` with OpenGL, Vulkan, Direct3D9 and Null backends [verified listing].
- web/native-recomp: whole 4 MiB GS memory as a GPU buffer in native swizzled layout, 8x8 tile binning, one thread per pixel walking the tile's triangle list in draw order; software rasteriser kept as reference; experimental HW triangle path off by default and "slower and runs out of memory in some scenes"; native-recomp admits PCSX2 is faster in every measured scene [dev claim].
- PS2Recomp runtime: has `gs_backend.h`, `gs_cpu_backend.h`, `ps2_gif_arbiter.h`, per-format swizzle headers [verified names; unread].

**paraLLEl-GS.**

- Claim: standalone Vulkan-compute GS emulator written from scratch (not GSdx); SSAA 2x-16x, weave de-interlacer, FFMD auto-promotion, CRTC field blending; does not claim hardware bit-exactness for varying interpolation ("such tests don't exist, at least not publicly").
  Class: verified (README) | Confidence: high
  Source: <https://github.com/Arntzen-Software/parallel-gs> @ cc6184af7e0c03da603045ca371ffa5dae9b0655, 2026-11-28
  Limits: repository lives at Arntzen-Software (Themaister/parallel-gs returns 404); 180 stars; last push 2026-10-05.
- LGPL-3.0; Granite is an MIT submodule; CMake option `PARALLEL_GS_STANDALONE` builds it as a library [verified]. Needs Vulkan descriptorIndexing, timelineSemaphore, 8/16-bit storage, shaderInt16, scalarBlockLayout and full subgroup support with size control 16-64. Tested on RADV/AMDVLK/NVIDIA/Intel Arc/Steam Deck; Intel UHD 620 "too slow to be practical".
- API: `GSInterface::init`, `gif_transfer(path, data, size)`, `write_register`, `map_vram_write`, `SignalInterface` (`on_signal/on_finish/on_label`): **fed at GIF-packet level**, exactly where a runtime's PATH1/2/3 emitters sit [verified by header grep; bodies unread].
- Replays PCSX2 `.gs` dumps (version 8) and a raw `parallel-gs-stream` format; PCSX2 integration is "early days and very experimental / hacky".
- Options [inference]: FFI (LGPL obligations), port the ideas (derivative of LGPL code), or clean-room.

**Strategy.** The GIF packet stream is the clean boundary: the runtime produces packets (DMAC ch.2, VIF1 DIRECT, VU1 XGKICK) for a GS backend. Static recompilation does not touch the GS: it is register-level LLE, hardware-faithful through compute or approximate through a HW rasteriser.

| Option | Licence | Fit |
|---|---|---|
| paraLLEl-GS (FFI) | LGPL-3.0 (+ Granite MIT) | Best accuracy and prior art; Vulkan-only; C++ |
| Play! GSH_Vulkan/OpenGL | BSD-style | Permissive in-tree HW renderer; less accurate |
| PCSX2 GS | GPL-3.0 | Best compatibility; copyleft, deep coupling |
| web/native-recomp WebGPU compute GS | MIT | Closest to a wgpu design; claims only; slower than PCSX2 |
| Own wgpu renderer | project's own | Licence control; XL effort |

**Complexity: XL.** **Risks:** unknown exactness for AA1/interpolation, feedback hazards, no public hardware-exact GS test suite (ps2autotests has only `gs/label`, `gs/signal`), integrated-GPU performance.

**Tests.** (1) PCSX2 `.gs` dumps (v8, replayable by paraLLEl-GS) isolate the renderer from EE/VU/IOP; limits: no EE timing, no CPU readbacks beyond what was captured, format owned by PCSX2 (GPL, version-bumped). Verified that parallel-gs replays v8; [hypothesis] that it suffices as primary renderer test format (golden screenshots from the PCSX2 software renderer would complement). (2) ps2autotests `gs/label`, `gs/signal`. (3) Software rasteriser as reference, GPU-vs-CPU diff per frame [dev claim, native-recomp].

**Compatibility impact.** Visual correctness of nearly every game; accuracy limits decide which post-process-heavy games work.

## 3. GIF, VU0/VU1 and VIF0/VIF1

### GIF

**Function.** Tag with NLOOP, EOP, PRIM enable, FLG (PACKED/REGLIST/IMAGE), NREGS and register descriptors. **PATH1** = VU1 XGKICK (highest priority), **PATH2** = VIF1 DIRECT/DIRECTHL, **PATH3** = DMAC ch.2 (lowest, 16-quadword FIFO, maskable).

- Claim: tag layout (NLOOP 0-14, EOP 15, PRIM enable 46, FLG 58-59, NREGS 60-63 with 0=16, regs 64-127), path priorities, GIF_CTRL/GIF_MODE/GIF_STAT bits.
  Class: verified | Confidence: high
  Source: <https://psi-rockin.github.io/ps2tek/> GIF section; <https://israpps.github.io/ps2tek/PS2/GIF/Data_formats.html>, 2026-11-28
  Evidence: PACKED = NLOOP x NREGS quadwords; REGLIST = doublewords; IMAGE = NLOOP quadwords to HWREG; A+D descriptor 0xE; descriptors 0x0 PRIM, 0x1 RGBA, 0x2 STQ, 0x3 UV, 0x4 XYZ2F/3F, 0x5 XYZ2/3, 0xA FOG, 0xF NOP.
  Limits: A+D on PATH3 while PATH1 runs can hang the GS; not exhaustive.

Strategy: packet-level LLE with a path arbiter. Complexity M (part of the GS effort).

### VU0 / VU1

**Function.** Two 4-wide float vector processors: VU0 4 KB micro / 4 KB data, VU1 16 KB / 16 KB; 32 VF, 16 VI, ACC, Q, P, I, R; dual pipeline (upper FMAC, lower LSU/branch/EFU); VU0 also COP2 macro mode; VU1 feeds the GIF via XGKICK (PATH1).

- Claim: MAC flags O/U/S/Z per field with 4-cycle latency, 24-bit clip flag, FDIV/SQRT latency 7, RSQRT 13, EFU latencies (EATAN 54, EEXP 44, ESIN 29...), Q read mid-FDIV returns the old value, XGKICK transfer concurrent with VU execution and a second XGKICK stalls, VU0 M-bit ends interlock on QMTC2/CTC2.
  Class: verified (via ps2tek summary) | Confidence: medium-high
  Source: <https://psi-rockin.github.io/ps2tek/> VU section, 2026-11-28
  Limits: exact status/clip latencies and VCALLMS/CFC2/QMFC2 interlock semantics were not returned.

**Float.** No NaN/Inf, denormals flushed, overflow clamped to max [dev claim, web-recomp README; consistent with PCSX2 clamp code]; native-recomp: VU0 "uses the reference interpreter's truncating arithmetic".

**How others treat it.**

- PCSX2: microVU caches microprograms per start PC with partial-program hashing [verified in microVU.cpp]; interpreter; MTVU (67 `mtvu` speedHacks); `microVU_Clamp.inl` ("will not preserve NaN's sign"). Per-game keys [verified counts, SHA c8e5f56]: `vuClampMode` 418, `vu1ClampMode` 110, `vu0ClampMode` 54, `vu1RoundMode` 147, `vuRoundMode` 43, `vu0RoundMode` 14, `eeClampMode` 266, `eeRoundMode` 215, `eeDivRoundMode` 35. Game fixes: XGKickHack 115, IbitHack 34, VUSyncHack 25, VuAddSubHack 25, GIFFIFOHack 25, VIFFIFOHack 24, VIF1StallHack 24, OPHFlagHack 15, VUOverflowHack 7, FpuMulHack 7, FullVU0SyncHack 3; `instantVU1` 87, `mvuFlag` 77.
- web/native-recomp: every microprogram seen in test runs is recorded to a file named by code hash and entry address (4096 B VU0 / 16384 B VU1) and AOT-compiled to SIMD C++ by `vurecomp`; at runtime programs are identified by fingerprint; unknown VU1 programs are interpreted and compiled in the background (or to WebAssembly in a few milliseconds); flag/clip delays resolved at translation; VU1 on its own thread. Differential validation: `PS2_VU0_VERIFY=1` compares compiled vs reference interpreter from identical state and blacklists mismatches; a fuzz script runs 150 random programs [dev claim].
- Latency bug evidence: GoW2 microcode reads clip flags three instructions after CLIP; the model made them visible after four, producing giant polygons [dev claim]. Pipeline-latency modelling is mandatory.
- PS2Recomp: "MMI and VU0 macro support", "Basic GS/VU stubs"; VU1 maturity unknown.

**Are microprograms known ahead of time?** Evidence says not reliably: both recompilers had to record them at runtime, and unknown ones still appear in play [dev claim]. Whether many titles keep VU code in ELF sections (`.vutext`, `.vudata`, `.DVP.overlay`) is [inference/background]; no project reviewed reads them. No verified number of microprograms per game ([hypothesis]: tens to a few hundred).

### VIF0 / VIF1

DMA-fed packet interpreters: UNPACK (60h-7Fh), MPG 4Ah, MSCAL/MSCNT/MSCALF, STCYCL, STMOD, MASK, MSKPATH3, DIRECT 50h, OFFSET/BASE/ITOP double buffering, MARK, FLUSH*. Verified (ps2tek): ITOP 04h, OFFSET 02h clears DBF, BASE 03h, TOPS = BASE or BASE+OFST, UNPACK bit 14 zero-extend, bit 15 add TOPS, bit 31 raises a VIF interrupt.

**Strategy.** VU0 macro: recompile COP2 inline with the EE. VU0 micro and VU1: hash-keyed AOT + interpreter + optional background JIT (the only approach with working precedent); VU1 on its own host thread; XGKICK feeds the GIF arbiter. VIF: packet-level LLE.

**Reuse.** web-recomp `vurecomp`/`vu_jit`/`vu_micro` (MIT) as porting base; PCSX2 `VUops.cpp`/microVU (GPL-3.0) as reference only; own Rust implementation from the VU manual and ps2autotests.

**Complexity: XL.** **Risks:** last-bit float differences ("the console truncates where the host rounds, and its multiplier is not exact"), flag visibility off by one, unknown microprograms stutter, VU0 interlock semantics unverified.

**Tests.** ps2autotests `vu/lower/{branch,efu,fdivdelay,integer,random}`, `vu/upper/clip`, `vu/games/triace`, `cpu/vu0_macro/{integer,transfer}`, `dma/vif/{basic,intstall,mskpath3,stcycl,stmod,unpack}` [verified listing]; plus compiled-vs-interpreted differential testing.

**Compatibility impact.** Nearly all 3D games transform on VU1; errors show as missing geometry or exploded polygons.

## 4. DMA / DMAC

10 channels (VIF0, VIF1, GIF, IPU_FROM, IPU_TO, SIF0, SIF1, SIF2, SPR_FROM, SPR_TO), one quadword per bus cycle; CHCR MOD normal/chain/interleave; source chain tags (refe, cnt, next, ref, refs, call, ret, end) and destination tags (cnt, cnts, end); D_CTRL stall control + MFIFO (ring D_RBSR/D_RBOR; drain stalls when TADR == SPR_FROM MADR; REF/REFE/REFS do not stall); INT1 asserted when status&mask != 0 [verified, ps2tek].

- Strategy: own implementation with event-queue completion. Native-recomp: "Transfers, vector programs and drawing take no game time at all" (DMA effectively instant) [dev claim]. PCSX2 flags: `InstantDMAHack` 137, `DMABusyHack` 5, `GIFFIFOHack` 25, `VIFFIFOHack` 24, `VIF1StallHack` 24 [verified counts].
- Complexity L. Risks: stall control, MFIFO, completion timing. Tests: ps2autotests `dma/dmac/{cpcond,tagintr}`, `dma/spr/{chain,interleave,normal}`, `dma/vif/*`.

## 5. IPU

MPEG1/2 macroblock decoder used by PSS/FMV; commands BCLR, IDEC, BDEC, VDEC, FDEC, SETIQ, CSC, PACK, SETTH; FIFOs at 10007000h/10007010h; DMA ch.3/4 [verified]. Quirk: IPU_CMD returns the first 32 bits of the bitstream when data is present but no command (Theme Park Rollercoaster).

- Register-level IPU with a software MPEG2 decoder is what web-recomp does [dev claim]; HLE of per-game libmpeg calls (PS2Recomp has stubs) is fragile [inference]. Play! IPU has VLC tables (adapted by native-recomp under a BSD 2-clause notice); PCSX2 IPU is GPL-3.0.
- PCSX2 has 195 `SoftwareRendererFMVHack` entries: FMV interacts with GS readbacks/uploads. Complexity M. Tests: none public. Risks: bit-exactness against PS2 IDCT/CSC, register polling.

## 6. IOP / R3000A, IRX and SIF/RPC

**Function.** 2 MB RAM, R3000A at ~36.864 MHz (1/8 of EE), runs IRX modules (relocatable ELF) loaded by `LoadModule`/`SifLoadModule` and the IOPRP image at boot; provides CDVD, SPU2 (libsd), SIO2 (pad, memcard), USB/DEV9.

**SIF/RPC.** The EE talks to the IOP through SIF DMA (SIF0 IOP->EE ch5, SIF1 EE->IOP ch6, SIF2) and SIFCMD/SIFRPC; mailbox/flag registers MSCOM/SMCOM/MSFLAG/SMFLAG at 1000F2xxh [verified]. ps2tek lists IOP modules [verified]: THBASE, THEVENT, THSEMAP, THMSGBX, THFPOOL, THVPOOL, VBLANK, IOMAN, ROMDRV, STDIO, FILEIO, CDVDMAN, CDVDFSV, LOADFILE, MODLOAD, SIFMAN, SIFINIT, SIFCMD, REBOOT, IGREETING, SECRMAN, EESYNC, LIBSD, SIO2MAN, MCMAN, MCSERV, PADMAN (the last two marked todo there).

**How others treat it.**

- Play!: built-in high-level BIOS; per-module `Iop_*` HLE (Cdvdfsv, Cdvdman, Loadcore, Modload, Intrman, Ioman, Thbase, Thevent, Thsema, SifMan, SifCmd, Sio2, McServ, PadMan, Secrman, Spu2, LibSd, Dev9, Usbd...). README: "Using an external BIOS file is not necessary or possible."
- PCSX2: real BIOS ROM and real IRX on its IOP interpreter; its `IopBios.cpp` only HLEs the host filesystem [verified]. BIOS requirement is background.
- web/native-recomp: the IOP **interprets** the game's IRX (sound driver, disc streaming, pad, memcard) while the IOP kernel and libraries are reimplemented in C++; a few services answered directly. GoW2 needed an IOP hardware timer to tick the sound driver and loading a module from memory [dev claim].
- PS2Recomp `ps2xIOP` (README verified): runs original IRX on an R3000A interpreter with a virtual kernel and no BIOS; "A physical IRX RPC server is authoritative for its SID"; generic HLE only for MCSERV, LIBSD, DBCMAN when a recognised module loads; unknown modules fail to load; earlier per-driver profiles (TSNDDRV, CRI DTX, CLFILE, SOUND, SDRDRV) now require the real IRX. IOP RAM separate; `runEeCycles` drives the IOP from EE cycle accounting; CTest suites cover IRX execution, RPC, imports. The EE side separately HLEs SDK library calls (CD, DMA, FileIO, GS, IPU, MPEG, MemoryCard, Pad, RPC, SIF, Audio stubs).

**Strategy.** Three layers: (1) interpret the R3000A (cheap at 36.864 MHz); static recompilation of IRX is possible in principle but no project does it [inference]; (2) HLE IOP kernel (sysmem, loadcore, intrman, thbase/thsema/thevent, ioman...); (3) hardware models (SPU2, SIO2, CDVD, DMA, timers). Stock Sony RPC servers (cdvdfsv, mcserv, padman) may be HLE'd for speed; game-specific sound drivers (CRI ADX, Sony 989snd, TSNDDRV) are better run as real IRX: the conclusion reached by PS2Recomp [dev claim] and web-recomp. Per-driver HLE does not scale [inference]. Not verified: whether libsd/sdrdrv HLE alone suffices for most 989snd games.

**Reuse.** web-recomp IOP (MIT) / ps2xIOP (GPL-3.0) / Play! `Iop_*` (BSD-style); for Rust, an own R3000A interpreter plus own kernel imports, reading ps2sdk headers (AFL mix) for module APIs.

**Complexity: L** (CPU S; kernel imports and modules L-XL). **Risks:** import coverage, `sceSif*` RPC ABI variants (`selectRpcAbi` in ps2xIOP implies more than one), threading semantics, IOP-side DMA completion, IOP-EE races (see X2). **Tests:** ps2autotests `cpu/iop/*` and `kernel/iop/*` ("24+ tests" [verified listing]); ps2xIOP ctest (project-internal). **Impact:** without the IOP there is no sound, pad, memcard or disc streaming.

## 7. CDVD

**Function.** CD/DVD (incl. DVD9) reads, N commands (async: ReadCd, ReadDvd with 2064-byte blocks, Seek, Standby, Stop, Pause, GetToc) and S commands (sync: MechaconVersion, RTC, config blocks, ForbidDVD). Path: `sceCd*` -> cdvdfsv RPC on IOP -> cdvdman -> hardware.

- Claim: timings from ps2tek: Stop ~166 ms; spin-up ~333 ms; fast seek ~30 ms; full seek ~100 ms; contiguous reads follow a formula based on the ~36.864 MHz IOP clock; PCSX2 reports MechaconVersion 00020603h.
  Class: verified (via summariser) | Confidence: medium | Source: ps2tek CDVD section | Limits: formula not captured.

**Others.** PCSX2 `CDVD/` has a full drive state machine and ISO/CHD/CSO/block-dump readers [verified names]; Play! HLE `Iop_Cdvdman`/`Iop_Cdvdfsv`; web/native-recomp read the image directly with "end of a disc read" as a queue event (web build reads over HTTP Range); PS2Recomp has `iop_cdvd.cpp` plus EE-side CD stubs.

**Strategy.** HLE below cdvdman (answer ReadCd/ReadDvd/Seek/GetDiskType/GetToc from the image with modelled latency), or at libcdvd level for speed. DVD9 layer switch from the image's layer-1 LSN offset [inference, background]. **Reuse.** Own ISO9660 + `SYSTEM.CNF` parsing; CHD/CSO via permissive libraries (see `rust-ecosystem.md`). **Complexity: M.** **Risks:** streaming-timing sensitivity, protection or raw 2352/2064-byte reads, files outside the ISO table. **Tests:** none in ps2autotests; real-game boot tests and synthetic ISO fixtures.

## 8. SPU2

**Function.** Two cores x 24 voices = 48, ADPCM decode, ADSR, pitch, per-core reverb, 2 MB sound RAM, AutoDMA of PCM (control at 1F9001B0h + core*400h, 1024-byte blocks, 512 B per channel, double-buffered; ADMA and normal SPU DMA cannot be active together) [verified, ps2tek]. libsd drives it; sound drivers (989snd, CRI, TSNDDRV) sit on libsd or touch registers directly.

**Others.** PCSX2 `SPU2/` (ADSR, Mixer, Reverb, Dma...); Play! `Iop_Spu2`, `Iop_Spu2_Core`, `Iop_SpuBase`, `Iop_LibSd` [verified names]; web/native-recomp: 48 ADPCM voices, ADSR, streaming DMA, reverb, with audio time-stretched down to 1/5 speed when below real time [dev claim]; PS2Recomp: Audio stub, `iop_spu2.cpp`, generic LIBSD HLE.

**Strategy.** Register-level LLE with a sample-accurate 48 kHz mixer on the virtual clock (so real drivers work); optional libsd HLE shortcut. **Reuse.** Play! SPU2 (BSD-style) as permissive reference; PCSX2 (GPL) reference only. **Complexity: L.** **Risks:** reverb bit-exactness, ADSR curve details, drivers that sync to IOP timers and sample position (GoW2 stayed silent until an IOP timer existed). **Tests:** none in ps2autotests; driver traces and audio golden hashes [hypothesis].

## 9. Interrupts (INTC) and timers

INT0 = INTC (GS, SBUS, VBLANK start/end, VIF0/1, VU0/1, IPU, T0-T3, SFIFO, VU0 watchdog), INT1 = DMAC; vector 80000200h. EE timers T0-T3 are 16-bit with BUSCLK (~147 MHz)/16/256/HBLANK clocks; T3 is reserved by the BIOS for alarms; PAL 312 / NTSC 262 lines; IOP timers 0-5 [verified, ps2tek].

- Strategy: model in the event queue. Complexity S-M. PCSX2 has `eeCycleRate` 55 overrides and forces an event test on EE counter reads ("Namely ESPN Games", R5900OpcodeImpl.cpp) [verified]: polling counters requires servicing events. Tests: `kernel/ee/interrupt/{intc_order,dmac_order}`.

## 10. BIOS, kernel and syscalls

Needed: priority-based thread scheduler, semaphores, event flags, alarms (T3), INTC/DMAC handlers, `ExecPS2`/`LoadExecPS2`, `SifLoadModule`, `SetVSyncFlag`, `GsGetIMR/GsPutIMR`, `FlushCache`.

- HLE kernels: Play! `PS2OS.cpp`; web/native-recomp `kernel.cpp` (threads as saved registers, one runs at a time); PS2Recomp dispatches "encoded syscall ID first, then `$v1`" with per-SDK-function stubs.
- BIOS dump required: PCSX2 [background]. Not required: Play! ("not necessary or possible"), web-recomp, native-recomp ("no BIOS image is used"), PS2Recomp/ps2xIOP.
- Residual BIOS-dependent behaviour: ROM-resident functions called by address, boot-time state (web-recomp needed "a boot path like the BIOS gives"), OSD/config data (S-command config blocks, language/timezone).
- Complexity L (long tail). Tests: `kernel/ee/thread/*` (8 tests).

## 11. Memory map

EE: 32 MB RAM + 16 KB scratchpad (0x70000000) + KSEG0/1 mirrors + hardware registers 0x10000000-0x1FFFFFFF. IOP [verified]: RAM 2 MB, SIF 1D000000h, IO 1F800000h, SPU2 1F900000h, BIOS 1FC00000h.

- Strategy: one flat RAM array with masked mirrors; hardware regions on a slower classified path. Test: `memory/ee/default`. Complexity S-M. Risks: games probing mirrors/uncached aliases; recompilers offer no fault handling ("There is no memory protection or fault handling", native-recomp README).

## 12. Memory cards and gamepad

- Memory cards: mcman/mcserv RPC + SIO2/SIO0 protocol. PCSX2 supports file and folder cards [verified names]; web/native-recomp use a file in PCSX2 layout, check error bytes and replace atomically through a temp file [dev claim]. HLE to a host *folder* avoids format emulation but breaks games that parse the raw card format [inference].
- Gamepad: PCSX2 supports DualShock2, Guitar, Jogcon, Negcon, Popn and multitap [verified names]; native-recomp maps L2/R2 pressure from analog triggers and lists no multitap, USB, network, light-gun or camera support [dev claim].
- Strategy: host file/folder card; HLE of mcserv/padman is cheap (PS2Recomp, Play!). Complexity M. Risks: card format/filesystem fidelity, DS2 pressure. Tests: no public suite; synthetic card fixtures [hypothesis].

## 13. Overlays and secondary ELFs

`ExecPS2`/`LoadExecPS2`, custom loaders and packed executables are common (GT4 packed program, KH2 module swap) [dev claim]. The recompiler must treat the program image as content keyed by hash and support loading new ELFs at runtime (on-the-fly translation, or pre-scan of every executable on the disc; native-recomp discovers them dynamically). Complexity L. See section 1.

## X1. Non-IEEE floating point

**Exact differences (PCSX2 source comments and ps2tek).**

- EE FPU: single precision only; no NaN/Inf (exponent 255 is normal); denormals flushed; round toward zero; overflow clamps to +-FLT_MAX and sets O/SO; underflow sets U/SU; divide by zero returns +-FLT_MAX with D/SD (I/SI for 0/0); denormals count as 0 in the divide-by-zero check (`FPU.cpp`: `checkOverflow`, `checkUnderflow`, `checkDivideByZero`, posFmax 0x7F7FFFFF). Source: <https://github.com/PCSX2/pcsx2> `pcsx2/FPU.cpp` @ c8e5f56, 2026-11-28. Class: verified.
- PCSX2 dynarec FPU accuracy (`iFPUd.cpp` header): "ADD, SUB (incl. accumulation stage of MADD/MSUB) - no known problems. Mul (incl. multiplication stage of MADD/MSUB) - incorrect. PS2's result mantissa is sometimes smaller by 0x1 than IEEE's result (with round to zero). DIV, SQRT, RSQRT - incorrect. PS2's result varies between IEEE's result with round to zero and IEEE's result with round to +/-infinity." Class: verified (developer-stated limitation) | Confidence: high. At this commit PCSX2 has no bit-exact soft-float for EE FPU mul/div/sqrt (a grep for softfloat/ieee found only rapidjson's header); `ToPS2FPU_Full` converts via double and emulates exponent 0xFF and flags.
- VU: no NaN/Inf, denormals to zero, overflow clamped [dev claim]; per-field MAC/status flags with sticky status [verified, ps2tek]; multiplier "not exact" and truncating [dev claim]; PCSX2 `mVUclamp1-4` clamp results with MIN/MAX against 0x7F7FFFFF/0xFF7FFFFF and operands with PMIN SD/UD (NaN sign not preserved).
- PCSX2 modes (names from GameIndex/source comments): clamp None/Normal/Extra(+preserve sign)/Full (values 0-3, e.g. "vuClampMode: 3 # Fixes SPS", "eeClampMode: 3 # Fixes game hang after opening intro"); round modes `eeRoundMode` 0..3 = nearest/neg/pos/chop. The value-to-name mapping was not opened in the enum source [inference from comments].

**Cost of exact emulation.** SSE rounds to nearest by default; MXCSR round-toward-zero gets ADD/SUB right, MUL mantissa is sometimes off by one, division/sqrt differ. Exact emulation means integer soft-float (native-recomp claims it for the EE FPU: "The runtime does that maths with integer arithmetic, so the bits come out the same"; not verified, and its "54/55 ps2autotests" is also a claim). On ARM64, NEON `fmul` honours FPCR rounding (RZ) and flush-to-zero, so it is closer, but NaN/Inf handling still needs software [hypothesis]. No measured soft-float throughput found.

**Games that break.** From GameIndex comments (existence verified, games not reproduced): GT4 ("exact floating point behaviour for its replays and license tests", [dev claim]), "Yojimbo's flickering cloak issue caused by EE Full Clamping", "Fixes SPS" on ~100 entries with VU clamp/round settings, reversed controls/bosses facing the wrong way fixed by `eeClampMode: 3` (15 entries), "Missing geometry with microVU" (71 entries).

**Recommendation [inference].** Make FPU/VU arithmetic a pluggable layer: exact EE FPU soft-float by default; VU exact flush-to-zero/clamp with correct truncation by default; fast host float + clamp as a per-game opt-in mirroring PCSX2's modes. Validate with ps2autotests `cpu/ee_fpu/*` and `vu/*`.

## X2. Timing and synchronisation

**What games rely on.** Busy-waits on hardware registers (PCSX2: `EETimingHack` 289, `InstantDMAHack` 137, `XGKickHack` 115, `VUSyncHack` 25, `FullVU0SyncHack` 3, `DMABusyHack` 5, `GIFFIFOHack`/`VIFFIFOHack`/`VIF1StallHack` ~24 each, `eeCycleRate` 55, `SkipMPEGHack` 5; GameIndex counts [verified]). About 979 of 12,904 entries carry any `gameFixes` list, so timing fixes concentrate in a few hundred titles [inference]. Also vblank counting, `SetVSyncFlag`, DMA completion polling (CHCR STR, D_STAT), timer-based pacing, IOP-EE races over SIF (`sceSifCheckStatRpc`, mailbox registers [verified addresses]), VU1 completion polling (VPU_STAT, VIF STAT), GIF FIFO levels and kernel scheduler ordering.

**N64Recomp-style runtimes.** N64ModernRuntime (`ultramodern`, MIT, README verified) reimplements libultra threads, queues, timers, VI timing, RSP tasks, controllers and audio as a library; librecomp bridges recompiled code with overlay handling and PI DMA; the user supplies the renderer (RT64). Events therefore happen at OS-call boundaries. Class: verified (README); the per-guest-thread host-thread detail was not verified in source.

**Why the PS2 is harder [inference + evidence].** (1) No stable OS-call boundary: games poke DMAC, VIF, GIF, timers and INTC through memory-mapped registers and poll them, so every such access must be intercepted. (2) Many concurrent masters (EE, VU1, GS, IOP, DMAC, SPU2 timers, CDVD) share state with real-time races. (3) Games measure time and schedule around cycle-exact VU pipelines and DMA stalls. (4) Loaded or self-modifying code needs retranslation.

**What the PS2 recompilers do [dev claim, READMEs].**

- native-recomp/web-recomp: one master clock (EE 294.912 MHz) and a list of what is due next (next TV picture, a timer, end of a disc read); EE code runs until the next event; 1 cycle per instruction with slice checks at back-edges; IOP at 1/8 clock catching up on demand; SPU2 at 48,000 samples/s of game time; emulation thread (EE+kernel+IOP+SPU2), VU thread, window/GS thread joined by queues; game may run up to 2 frames ahead of drawing; the audio device paces the game (waits when >~80 ms queued); input sampled once per frame for deterministic replays (pad + machine fingerprint every 15 frames). Explicit non-goals: "Exact timing... caches and memory delays... Transfers, vector programs and drawing take no game time at all. A game that races two processors against each other or measures such things can go wrong."
- PS2Recomp: `ee_scheduler.h`/`EeScheduler.cpp` plus `runEeCycles` driving the IOP from EE cycle accounting (names verified; detail unread).
- PCSX2 contrast: cycle-ish scheduler with per-game EE cycle rate and hacks; Play! similarly approximate (not read).

**Design implication [inference].** Treat cycle counting as an approximate quantum (instruction count per basic block, checked at back-edges and before hardware-register reads); keep timing hacks data-driven per game (cycle rate, instant DMA, instant VU1) in the style of GameIndex; keep a deterministic record/replay harness (pad stream + machine hash) as the main regression guard, as native-recomp reports.

## Test strategy (cross-cut)

| Layer | Asset | Licence / state | Notes |
|---|---|---|---|
| CPU/FPU/MMI/VU0 macro/IOP CPU | ps2autotests | ISC; last commit 2019-11-16; 78 `.expected` verified | Hardware-recorded; native-recomp claims 54/55 pass (unverified; count mismatch) |
| DMA/VIF | ps2autotests `dma/*` (11 expected) | same | |
| Kernel EE/IOP | ps2autotests `kernel/*` (26) | same | Tests HLE kernel semantics |
| GS in isolation | PCSX2 `.gs` dumps (v8), `parallel-gs-replayer/-stream` | PCSX2 GPL; parallel-gs LGPL | Format owned by PCSX2 |
| VU compiled vs interpreted | differential verify (`PS2_VU0_VERIFY`, `test_vu0_codegen.py`) | MIT | Pattern worth copying |
| Recompiler codegen | web-recomp `tests/*.py` synthetic ELFs | MIT | Tail-call analysis, BSS, delay-slot fallthrough |
| Whole machine | pad record/replay + 15-frame fingerprints | native-recomp pattern | |
| IOP | ps2xIOP ctest | GPL-3.0 | |

Not found: a public cycle-accurate GS test suite, an SPU2 test suite, CDVD timing tests. See `testing.md`.

## Not verified

- Any claim that a recompiler "runs game X" (GT4, GoW2, 55-61 titles, 35 "out of the box"): developer claims only. native-recomp went public 2026-10-28, is largely AI-assisted per its own credits and states it is slower than PCSX2.
- ps2tek content only via summariser; VU0 interlock details (VCALLMS, CFC2, QMFC2), exact status/clip flag latencies, SPU2 reverb, GS memory size and page layout were not returned.
- Official EE/VU/GS manuals not opened; no official public mirror verified.
- Distinct VU microprograms per game; share of games keeping VU code in ELF sections; frequency of runtime-generated code beyond GT4, KH2 and PCSX2's comment.
- Whether anyone has statically recompiled IRX (none found); whether HLE of 989snd/CRI ADX is workable at scale.
- PCSX2 clamp/round mode names (read from GameIndex comments, not the enum); absence of exact soft-float in PCSX2 is absence of evidence.
- DobieStation source, Play! EE JIT/GS internals/SPU2 quality: not read. Performance numbers (ARM64 vs x86 exact float, GS renderer) not measured.
- ps2autotests pass-rate claims and the 55 vs 78 discrepancy.
- PCSX2's BIOS requirement: background knowledge only.
- Licence-compatibility conclusions are not legal advice; PS2Recomp and PCSX2 (GPL-3.0) cannot be copied into a permissively licensed project; Play! text is BSD-style (clause count unconfirmed); ps2sdk licensing is mixed (AFL).

## Open inconsistencies

- "54 of 55" ps2autotests (native-recomp claim) vs 78 `.expected` files in the tree: unexplained.
- The research summary cites "800 clampModes + 434 roundModes" entries, but per-key counts in the VU section sum to 848 (clamp: 266+418+110+54) and 454 (round: 215+43+147+14+35); the counting criterion (entries vs keys) is not stated.
- `kernel/*` is listed with 26 `.expected` files while the IOP section says "24+ tests" for `cpu/iop/*` plus `kernel/iop/*` and `kernel/ee/thread/*` has 8: partial counts not reconciled.
- Items relayed from ps2tek are tagged "verified" but were read through a summariser and ps2tek is secondary documentation, not an official manual: the class carries lower confidence than open source code.
- The WebGPU GS is described both as the renderer and as having an experimental, off-by-default HW triangle path: which part is default is not fully clear.
