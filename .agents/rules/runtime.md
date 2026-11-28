# Runtime and hardware

- Hardware behaviour is implemented from specifications and permissively licensed references, never from copyleft emulator source (ADR-0001).
- HLE versus LLE choices are recorded in an ADR with the reason and the compatibility impact.
- Timing, DMA, interrupt and floating-point semantics are explicit and tested; document each known deviation from real hardware.
- No BIOS dependency unless a decision says otherwise; BIOS files are never read by agents beyond metadata or committed.
- A game process is untrusted: run it in a dedicated working directory with resource limits and cancellation.
- The user's disc image is opened read-only and is never modified, renamed or moved; guard against engine behaviour (such as hard-linking) that could reach the original.
- Differential tests against an emulator oracle run as a separate process and compare state (CPU, memory, frames, audio), not source code.
- Record frame time and stability with a level C7 claim; a 30-minute run without a crash is the minimum.
