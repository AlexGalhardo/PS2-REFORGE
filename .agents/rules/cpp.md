# C++

C++ exists only in the PlayStation 2 engine: today a separately maintained fork of an MIT-licensed recompiler, and after the import of EPIC-026 the `engine/` directory of this repository (ADR-0014). No hand-written C or C++ is added anywhere else; ADR-0017 is the register of exceptions. When `engine/` exists, "the fork" below means `engine/`.

- Touch the fork only through a task that names the fork commit it starts from; record the new commit and the reason in the engine pin.
- Fixes land in the fork first; upstream contributions need maintainer approval case by case.
- Keep fork changes minimal, isolated and documented. Preserve upstream license headers and attribution; add notices as required by `THIRD_PARTY_NOTICES.md`.
- Never port or paste copyleft code into the fork (ADR-0001).
- Do not enable the engine's GUI app or self-update; the adapter drives command-line scripts only.
- Build with the pinned toolchain only; no system-wide installs.
- Every fork change has a reproduction (a local run or a test) and a recorded result. Compiling is not proof of correctness.
- Fixture code built with third-party SDKs stays a separate artefact with its own licence notice.
