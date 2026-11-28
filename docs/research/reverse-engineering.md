# Reverse engineering: REA, Ghidra and AI-agent workflows

Sources: REA repository and documentation read on 2026-11-28; Ghidra installed and run locally on the same date. Evidence classes: verified fact / developer claim / inference / hypothesis / local result.

## Summary

- REA was not installed or used. It is an MCP/CLI orchestrator over Ghidra, IDA, Hopper, Rizin and objdump, with no decompiler of its own and no R5900/MMI/COP2 support. For a PS2 binary it adds nothing over Ghidra. Confidence: medium-high (documentation and tree read; code not audited in full).
- Ghidra 12.2 plus `ghidra-emotionengine-reloaded` v2.1.39 works on the retail executables analysed locally, in headless mode (local result; aggregates in section 3).
- Static analysis does not resolve indirect calls: only about 1-6% had a known target. A runtime dispatch table is mandatory (local result).
- Ghidra 12.2 requires JDK 25 and does not ship R5900 in its core (verified fact, checked locally).
- Privacy policy question: any RE tool wired to an AI agent through MCP or CLI hands pseudocode to a model that may run in the cloud. What game-derived data may enter an agent's context needs a project decision (section 6; P1 recommended, decision pending).
- Recommended integration: a `reverse-engineering` skill that runs `analyzeHeadless` with project scripts and returns **JSON metadata** (function boundaries, call graph, unresolved jumps), not code.
- Everything was installed in a project-local tools directory, without privileges and without changing the system.

## 1. REA

| Item | Finding | Class |
| --- | --- | --- |
| What it is | "Reverse Engineer Anything": MCP server and CLI that orchestrates analysis providers | Verified fact (README) |
| Repository | `morluto/rea` @ a91d9fa2, npm `rea-agents` 6.10.1 (2026-11-20), MIT, Node 22/24/26 | Verified fact |
| Installation | `npx rea-agents setup` or `npm install --global rea-agents` | Verified fact; **not executed** |
| Interface | MCP over stdio; optional MCP over HTTP "without TLS or client authentication"; `rea` CLI | Verified fact |
| Remote service | `package.json` has no LLM SDK; README: "Analysis runs locally"; the only network call seen is the npm update check | Verified fact, with a limit: source code not audited in full |
| MIPS | Only through Ghidra, fixed to `MIPS:<LE\|BE>:32:default` (o32, MIPS32/MIPS-I) | Verified fact (provider docs) |
| R5900 / PS2 | Nothing found (grep for `r5900`, `emotion`, `ps2`) | Negative search |
| Popularity | GitHub shows 481 thousand stars on a 7-month-old repository | Anomaly not investigated; not used as a quality signal |

**Decision:** do not install. Reasons: (a) it does not understand the R5900; using it would require forcing the EE extension's language ID through an environment variable, a path not documented for PS2; (b) it adds Node and an MCP server to what an `analyzeHeadless` script already does; (c) the only gain would be the MCP wrapper, which brings the risk in section 6.

Reassess if REA gains declared R5900 support, or if a single MCP over several RE back-ends becomes desirable.

## 2. Ghidra: local installation

| Component | Version | Origin | SHA-256 |
| --- | --- | --- | --- |
| Ghidra | 12.2 (`ghidra_12.2_PUBLIC_20261016.zip`, 2026-10-22), Apache-2.0 | Official release `NationalSecurityAgency/ghidra` | `2c2cd776db3c1f6a097ba418922378ac3649cadd5e844a6f5f088ae628a7be67`, matches the one published on the release |
| ghidra-emotionengine-reloaded | v2.1.39 for Ghidra 12.2 (2026-10-29), Apache-2.0 | Official release `chaoticgd/ghidra-emotionengine-reloaded` | `68a5657c54252ebd6075ebeb26d7bdec1881d18da4d053f62d9a040cb1de70c6`; the project publishes no checksum |
| Temurin JDK | 25.0.5.1+2 (portable zip) | Official release `adoptium/temurin25-binaries` | `849d380ab0a64d9098e7d3a2de28beb73841c3b255c8284f019ccd8748c5eb5b`, matches |

Procedure (everything inside a project-local `tools/` directory, about 1.9 GB):

```bash
# 1. Download and verify
curl -L -C - -o tools/ghidra/ghidra_12.2_PUBLIC_20261016.zip \
  https://github.com/NationalSecurityAgency/ghidra/releases/download/Ghidra_12.2_build/ghidra_12.2_PUBLIC_20261016.zip
sha256sum tools/ghidra/ghidra_12.2_PUBLIC_20261016.zip
# 2. Unzip Ghidra and the JDK; extract the extension into Ghidra/Extensions/
unzip -q tools/ghidra/ghidra_12.2_PUBLIC_20261016.zip -d tools/ghidra/
unzip -q tools/ghidra/ee-reloaded-v2.1.39-ghidra12.2.zip -d tools/ghidra/ghidra_12.2_PUBLIC/Ghidra/Extensions/
```

```powershell
# 3. Analyse (PowerShell; Git Bash converts paths and breaks the arguments)
$env:JAVA_HOME = '<path-to-jdk-25>'
& tools\ghidra\ghidra_12.2_PUBLIC\support\analyzeHeadless.bat tools\ghidra\projects analysis-project `
  -import <path-to-executable> -overwrite -processor 'r5900:LE:32:default' `
  -scriptPath tools\ghidra\scripts -postScript ReforgeStats.java
```

Operational notes (local result):

- Ghidra 12.2's `application.properties` declares `application.java.min=25`.
- The core's `Ghidra/Processors/` has no R5900; the extension adds the `r5900:LE:32:default` language (`r5900.slaspec`, `cop2.sinc`, `vuupper.sinc`, `mmio.sinc`).
- The 570 MB download failed once (curl 56); `-C -` with `--retry` fixed it.
- Three attempts to invoke the `.bat` from Git Bash failed because of backslash escaping and path conversion. Use PowerShell.

## 3. Local results on the retail executables

Local result, aggregate only. On the six retail executables analysed locally (about 2 to 9 MB of code each), headless analysis took roughly one minute each (about six minutes for the largest) and covered 84-95% of the executable segment. It found 5,700-25,000 functions and left 16-361 computed jumps per title without a destination. It resolved the target of only about 1-6% of indirect calls (for example 21 of 2,327 in one title and 299 of 34,374 in the largest). The statistics script prints aggregates only.

Reading:

- **Function discovery is good enough to start** (inference): 88-95% of the executable bytes become instructions with no symbols at all. In some executables the analysed segment also contains data, so coverage of the code proper is likely higher than the figure shows.
- **What is missing is exactly what a static recompiler cannot get wrong:** 16-37 computed jumps per title with no destination (unrecognised jump tables) and practically all indirect calls. Each is a point where the generated code must consult the dispatch table, and where an undiscovered function only appears at runtime.
- Ghidra's counts are lower than those of a naive linear sweep because the sweep also counts data and unreachable code.
- Not verified: quality of the boundaries (merged or split functions), and whether the extension disassembles VU microcode (`vuupper.sinc` exists, but the VU microcode sections were not tested).

## 4. Other relevant tools

| Tool | Licence | State | Use for the project |
| --- | --- | --- | --- |
| `chaoticgd/ccc` | MIT | Active | STABS/`.mdebug` parser; only helps with ELFs that have symbols (the retail executables analysed have none) |
| `ethteck/splat` | MIT | Active, PS2 platform | Split an ELF into decomp projects; of little use for recompilation |
| `LaurieWired/GhidraMCP` | Apache-2.0 | Targets Ghidra 12.1.4 (behind 12.2); HTTP on 127.0.0.1 | Local MCP alternative; same risk as section 6 |
| `rizin` / `radare2` | LGPL-3.0 / mixed | Generic MIPS; R5900 not found | Do not use |
| IDA | Commercial | Has `r5900l` | Outside the open pipeline |
| `rabbitizer` | MIT | 1.16.2 stable (C via `cc`); 2.0 in alpha | Decoding oracle in tests (`rust-ecosystem.md`) |

PS2Recomp consumes a "function map CSV exported from Ghidra" (README checked), so the output format of the project's script can be made compatible with it.

## 5. Integration proposal

1. **CLI first.** `reforge analyze <elf> --ghidra` runs `analyzeHeadless` with a project script and writes `analysis.json`: functions (start, size, callers), unresolved computed jumps, computed calls, recognised jump tables, VU microcode sections, syscall stubs. This is the artefact that takes a game from compatibility level C1 to C2 (see `game-compatibility.md`).
2. **A `reverse-engineering` skill:** describes when to run it, how to read the JSON, the output limits (section 6) and what never to do (send a binary or a listing to an external service).
3. **MCP later, if needed.** A thin project server over the same JSON, with answers limited to metadata. Do not expose "decompile function" by default.
4. **Ghidra does not enter the product.** It is a development tool. The end user does not need Java; the product's function discovery has to be the project's own, in Rust, and Ghidra serves as an oracle to test it.

## 6. Policy question: what game-derived data may enter an AI agent's context

Fact: an AI agent backed by a cloud model sends everything a tool prints, and the agent reads, off the machine as part of the conversation. This applies to any RE tool connected to an agent through MCP or CLI. Short metadata is inherent to doing inventory work with an agent; full-function pseudocode is not.

The project's rules forbid sending dumps, extracted executables or any proprietary content to external services, and extended disassembly excerpts. The open question is where the line sits for derived data. Options:

| Option | Effect |
| --- | --- |
| P1: metadata only (recommended) | Agents see addresses, sizes, counts, symbol names and short strings. Analysis of game code stays with local scripts |
| P2: short excerpts on demand | Up to N instructions per query, to debug a specific translation. Needs a limit and a log |
| P3: unrestricted | Maximum RE productivity; contradicts the current rule |
| P4: local model for game code | No data leaves the machine; infrastructure cost and lower quality |

Status: **decision pending.** Until it is made, work follows P1.

## 7. Not verified

- A full network audit of REA; whether its language override accepts `r5900:LE:32:default`.
- Support in the EE extension for VU microcode (VU1 micro mode).
- Quality of Ghidra's function boundaries against a reference with symbols.
- PyGhidra (Python scripts) in this installation; only Java was used.
