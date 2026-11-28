# Game data

`games/` (discs) and `bios/` are local, read-only and never leave the machine. They are never committed, uploaded, attached to external services or pasted into prompts.

## Metadata only

Agents may see and record only metadata: addresses, sizes, counts, names, short strings, serials, region, and aggregate statistics. Not allowed: file contents, assets, hashes of discs in public docs, file listings of discs, extracted executables, full disassembly, generated game code.

## Narrow exception

Short disassembly excerpts of IOP middleware modules (for example audio streaming drivers) are allowed during a time-boxed investigation of a specific question, under all of these conditions:

- The investigation has a written question and a time limit before it starts.
- Only middleware modules, never the game's own code.
- Excerpts stay short and local; nothing goes to an external service.
- Each use is logged locally: date, module name, purpose, excerpt size, result.
- Findings are recorded as behaviour descriptions, not pasted code.

## Keys, firmware and decrypted executables

- Decryption keys, firmware and BIOS files always come from the user (ADR-0016). They are local-only like discs: never committed, logged, put in an event, a report, a prompt or a diagnostic bundle, and never downloaded by the project.
- A decrypted executable is game data. It stays in the build's working directory and follows every rule of this file.
- Tests use keys and encrypted modules that the project generates itself. A real key in a fixture is a release blocker.

## Handling

- Tests that need a game run locally only; CI never sees discs.
- Per-game work records the public title and serial, not paths or machine names.
- If unsure whether something counts as game data, treat it as game data and ask.
