---
name: reverse-engineering
description: Analyse a PS2 executable or IOP module with Ghidra (Emotion Engine extension, headless), producing aggregate or metadata outputs only. Use for a specific, written analysis question.
---

# Reverse engineering

## When to use

A task has a concrete question (for example, which functions an executable exposes, what an IOP module list contains). Read `.agents/rules/reverse-engineering.md` and `game-data.md` first. REA is not used because it lacks R5900 support.

## Steps

1. Write the question, the time limit and the expected output form before touching any binary.
2. Confirm Ghidra and the Emotion Engine extension are installed locally from the official source with version and checksum recorded; otherwise stop and ask (installation outside the project needs approval).
3. Run Ghidra headless on a local copy, with our own reviewed script; never run scripts from references.
4. Export aggregates and metadata: counts, addresses, sizes, segment layout, instruction-class statistics, module names, short strings.
5. If a short disassembly excerpt of an IOP middleware module is essential, apply the narrow exception in `game-data.md` and log it locally.
6. Record: question, tool version, command, input by serial, summary of output, limits, confidence.
7. Restate the result as a behaviour description or a test case in `docs/`.

## Verification

- Outputs contain no executable bytes, assets or long disassembly.
- The investigation log exists and matches what was run.

## Stop conditions

- The question needs game code rather than metadata or middleware: stop and ask the maintainers.
- The tool would send data to a remote service: stop.
- Time limit reached: record findings and unanswered questions.
