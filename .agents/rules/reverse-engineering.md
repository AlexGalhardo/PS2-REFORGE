# Reverse engineering

- Tool: Ghidra with an Emotion Engine (MIPS R5900) extension, run headless, installed from the official source into an isolated local directory with the version and checksum recorded. No elevated privileges.
- REA is not used: it lacks R5900 support. Do not claim it was used.
- Run analysis locally; never send executables, dumps or analysis databases to an external service.
- Outputs are aggregate or metadata: function counts and addresses, segment layout, instruction-class statistics, module lists, short strings. No pasted disassembly beyond the exception in `game-data.md`.
- Keep Ghidra projects and exports under ignored local directories; never commit them.
- Scripts are written by us and reviewed; do not run scripts found in references.
- Record for each investigation: question, tool version, command, input identified by serial (not path), output summary, limits, confidence.
- Findings that become requirements or tests are restated as behaviour descriptions in `docs/`.
