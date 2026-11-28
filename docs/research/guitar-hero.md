# Guitar Hero III (PS2): ecosystem and optional extension

Guitar Hero III: Legends of Rock is one of the project's first test titles (see `game-compatibility.md`). The custom-song extension described here is a later, optional phase, and the first releases do not depend on the title working.

Sources: research notes consulted 2026-11-28; repository metadata via the GitHub API. Nothing was cloned, built or run. Licence statements are inferences, not legal advice.

Evidence classes: verified fact / developer claim / inference / hypothesis. The raw table has no per-row class: repository metadata (licence, push date, percentages) is treated as verified fact (via API), and descriptions of what a project does, taken from READMEs or wikis, as developer claims unless marked verified.

## Summary

- GH3 on PS2 is SLUS-21672 (USA, verified in the decomp README); the PS2 port was built by Budcat Creations (developer claim, gh3-decomp roadmap).
- A matching decompilation exists: `Ketbome/gh3-decomp` (AGPL-3.0), 28.78% of code matched (verified fact; high).
- Today's PS2 custom-song workflow is PC-side: Honeycomb-GUI (GPL-3.0) plus ISO and WAD/QB editing, with the song limit equal to the vanilla list (verified in a guide).
- Precedent: `noahbaxter/GHClassic` (GPL-3.0) is a Guitar Hero II (PS2) recompilation on a PS2Recomp fork with a Vulkan renderer and Clone Hero chart loading; the author discloses AI use (README, developer claim).
- Licence restrictions: Toolkit and Honeycomb GPL-3.0; gh3-decomp and FastGH3 AGPL-3.0; GHClassic GPL-3.0; the wiki and audio2chart have no licence; do not copy code into a permissive project; calling external CLIs is acceptable (inference).
- Loading song packs from a folder at runtime and removing the song limit are hypotheses that depend on a working GH3 recompilation first.
- Charts and songs are copyrighted: ship tools, not songs.
- Not verified: GH3 PS2 audio container, model-weight licences, regions other than SLUS-21672.

## 1. Referenced projects

| Repo | Licence | Last push | State and relevance |
| --- | --- | --- | --- |
| `noahbaxter/GHClassic` | GPL-3.0 | 2026-11-26 | RELEVANT. Recompilation of Guitar Hero II (PS2) for Windows/macOS/Linux with a custom Vulkan renderer; built on a fork of `ran-j/PS2Recomp` (branch `ghrecomp`); function names matched from debug builds of GH1/GH2/80s (Project Deluge, MiloHax); loads custom songs from Clone Hero charts; AI used for code (author discloses). HEAD `44321492918`. Not GH3 |
| `Ketbome/gh3-decomp` | AGPL-3.0 | 2026-10-25 | Matching decomp of SLUS-21672: 28.78% of code, 6,150 of 9,002 functions; ee-gcc 2.95.3 (SN Systems) via `decompme/compilers`; roadmap includes a shiftable build, mods, PC port. AGPL restricts reuse in non-AGPL code. HEAD `5f24db7eb69e` |
| `weezergh/GH3-PS2-Wiki` | none (all rights reserved by default) | 2025-12-13 | Custom-song and debug-menu guides for GH3 PS2; Windows only. HEAD `faaf91d125` |
| `AddyMills/GH-Toolkit-NET` | GPL-3.0 | 2026-11-16 | C# library: PAK/QB, PS2 `WAD`, `HED`, `HDP`, audio `FSB`, `MSV`. HEAD `9810d4fa408` |
| `AddyMills/Honeycomb-GUI` | GPL-3.0 | 2026-11-11 | WinForms GUI (Windows only); a CLI variant exists (Honeycomb-CLI) |
| `donnaken15/FastGH3` | AGPL-3.0 | 2026-07-05 | PC GH3 mod; low relevance to PS2 |
| `3podi/audio2chart` | none | 2026-07-19 | Audio-to-`.chart` generator with an arXiv paper and HF models; model-weight licence not checked |
| `ErnestSarna/chartgen` | MIT | 2026-09-17 | Clone Hero chart generation; uses Basic Pitch and BS-RoFormer separation |
| `spotify/basic-pitch` | Apache-2.0 | 2025-11-13 | Audio to MIDI |
| `facebookresearch/demucs` | MIT | 2024-04-24, ARCHIVED | Maintained fork `adefossez/demucs` (MIT, 2026-10-26); pretrained-weight licence not verified |

## 2. GH3 PS2 basics

- Developers: the gh3-decomp roadmap says Neversoft made the 360/PS3 versions, the PS2 version "was done with Budcat Creations", Wii by Vicarious Visions, PC/Mac by Aspyr (developer claim). The wiki says the debug menu was used by "Neversoft and Budcat".
- Engine/scripting: QB (Q Binary), the compiled form of Neversoft's Q script; almost all game logic, menus and chart metadata live in QB (verified fact, wiki). `qb.pak.ps2` and `qb.pab.ps2` inside `pak/` (verified fact, guide). Songlist entries use checksum names (for example `theseeker`) (verified fact).
- Containers: a single WAD holds all non-audio data (QB, charts, models) and must be rebuilt after QB edits (verified fact, wiki); PAK/PAB pairs; the toolkit source also handles HED/HDP and audio FSB/MSV. The PS2 audio container is not confirmed; the presence of `MSV.cs` and `MSVConversion.cs` suggests MSV (Sony multistream ADPCM) (inference).
- Serial: SLUS-21672 (USA, verified in the decomp README); other regions not verified.

## 3. Today's custom-song workflow on PS2

- Compile a Clone Hero chart with Honeycomb-GUI (PS2 option), replace a vanilla song's checksum, extract the ISO, extract the WAD with PS2 archive tools, merge the compiled files, extract and edit `songlist.q`, rebuild WAD/ISO, test in PCSX2 or on a modded console (verified fact, guide).
- Hard limit: the song limit equals the vanilla list (about 70 plus extras via the debug menu, +16 tutorial/calibration songs); more songs need multiple ISOs (verified fact, guide).

## 4. The GHClassic precedent

- GH2 (PS2) already runs as a recompilation with a custom Vulkan renderer, loading custom songs from Clone Hero charts (developer claim, README); function names came from debug builds (developer claim); `ghrecomp` fork of PS2Recomp; GPL-3.0; the author discloses AI use.
- Lesson (inference): the same pattern (recompiler fork + custom renderer + folder-based song packs) is plausible for GH3, but depends on symbols (the GH3 decomp is at 28.78%) and on a working recompilation of the game.

## 5. Hypotheses: what a recompiled build could make easier

All are hypotheses and depend on a working GH3 recompilation first:

- Load song packs from a folder at runtime instead of rebuilding an ISO (as GHClassic does for GH2).
- No song limit, by moving the song table to host memory.
- Hook QB script loading by function replacement.
- Easier audio replacement and PC-side chart import.

## 6. Licence restrictions

- Toolkit and Honeycomb: GPL-3.0; gh3-decomp and FastGH3: AGPL-3.0; GHClassic: GPL-3.0. Do not copy code into a permissive project; calling their CLIs as external tools is fine (inference). See `licensing.md`.
- The wiki and audio2chart have no licence (all rights reserved by default).
- Weights of chart-generation models and Demucs/Basic Pitch: verify before bundling.
- Charts and songs are copyrighted; ship tools, not songs.
- AI policy: the N64Recomp-family projects and OpenGOAL ban AI contributions; GHClassic discloses AI use. See `security.md`.

## Open inconsistencies

- "28.78% of code matched" and "6,150 of 9,002 functions in C++" (about 68%) are different metrics reported together in the raw notes without explanation; do not compare them directly.
- The raw table carries no per-row evidence class; classes here were assigned (see the note at the top).
- Honeycomb-GUI is "Windows only" while a Honeycomb-CLI exists; CLI portability was not verified.
- The wiki says the debug menu was used by "Neversoft and Budcat" while the roadmap says the PS2 port was made with Budcat (consistent, but from different sources).

## Not verified

- GH3 PS2 audio container (MSV is inference); regions other than SLUS-21672.
- Licences of model weights (audio2chart, Demucs, Basic Pitch).
- GHClassic's song-loading mechanism beyond its README; nothing was run.
- PS2Recomp syscall/IRX coverage for this game (see `recompilers.md`).
- Practical effect of a GH3 port (everything in section 5 is hypothesis).
