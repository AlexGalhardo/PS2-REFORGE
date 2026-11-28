# ADR-0018: Android is a build target, not a launcher platform

## Summary

- The launcher does not run on Android. Android is a **target**: the desktop launcher builds a game for Android and exports an installable package for the user's own device.
- Compilation happens on the desktop host with the Android NDK. Nothing is compiled, downloaded as code or generated on the device.
- On Android the runtime is a library inside the package, and the only fallback for code the analysis did not find is an interpreter.
- PlayStation 2 comes first on Android by the maintainer's choice. EPIC-034 therefore starts with a measured go or no-go on a real phone before the export pipeline is built.
- The project never distributes a built package and does not publish game packages to any store.
- Nothing here is implemented.

## Status

**Accepted** on 2026-11-28 (maintainer, planning interview and an earlier instruction of the same day: "Android does not download the launcher; it is a platform the output is built for").

**Deciders:** the maintainers.

## Context

Platform rules read on 2026-11-28:

| Fact | Source |
| --- | --- |
| "Untrusted apps that target Android 10 cannot invoke `execve()` directly on files within the app's home directory", and "Apps should load only the binary code that's embedded within an app's APK file" | [Android 10 behaviour changes](https://developer.android.com/about/versions/10/behavior-changes-10) |
| "an app may not download executable code (such as dex, JAR, .so files) from a source other than Google Play" | [Google Play policy, Device and Network Abuse](https://support.google.com/googleplay/android-developer/answer/9888379) |
| Apps that target Android 15 or higher must support 16 KB memory pages on Google Play; "NDK version r28 and higher compile 16 KB-aligned by default" | [Support 16 KB page sizes](https://developer.android.com/guide/practices/page-sizes) |
| The current NDK is r30, with clang for Windows, Linux and macOS hosts | [NDK downloads](https://developer.android.com/ndk/downloads) |
| `aarch64-linux-android` is a Tier 2 Rust target without host tools | [rustc platform support](https://doc.rust-lang.org/rustc/platform-support.html) |
| SDL3 supports Android from API level 21 | [SDL README-android](https://github.com/libsdl-org/SDL/blob/main/docs/README-android.md) |

Project facts: today's engine downloads a compiler to the user's machine and can compile code it first meets during play (`live_build.cpp`). It also has an interpreter for the main CPU and for the vector units (`interp.cpp`, verified in the pinned source). Its renderer uses compute shaders through WebGPU. The speed of the interpreter path and of that renderer on a phone GPU has never been measured.

Not verified: an official statement that in-memory code generation is allowed for ordinary apps; whether prebuilt WebGPU libraries exist for Android in the form the engine uses.

## Decision

1. **Target, not host.** Android appears only as a build target in the launcher and the command line. There is no Android download of the launcher.
2. **Cross-build on the desktop.** The host downloads a pinned NDK like any other toolchain (ADR-0005) and compiles the generated code and the runtime for `arm64-v8a`. Other ABIs are not planned.
3. **Package layout.** The package holds a small native activity, the runtime and the game's code as shared libraries, aligned for 16 KB pages. The disc image is not inside the package: the user copies it to the device, and the package reads it from app-specific storage.
4. **No code after install.** The package never downloads or generates executable code. Unknown guest code runs in the interpreter. Run-time compilation is disabled on this target.
5. **Signing.** The launcher signs the package with a key generated on the user's machine and kept in the data directory. The project ships no signing key.
6. **Install.** Through the platform's debug bridge from the launcher, or by copying the file. The project documents both and automates the first.
7. **Go or no-go first.** Before the export pipeline is built for PlayStation 2, a manual build of the control title is measured on the maintainer's phone. The criterion, fixed in EPIC-034, is a frame rate and a fallback share on a defined scene. A no-go is a recorded result, not a failure of the epic; Android then starts with PlayStation Portable (EPIC-039).
8. **Not distributed.** Built packages are for the user's own device. The project hosts none, and no document says that sharing one is acceptable.
9. **"Supported"** follows ADR-0015: only after a recorded real test on a real device.

## Decision drivers

- The platform forbids the desktop model (download a compiler, compile on the machine, start child processes).
- The legality rule: a built game contains the game's code and data.
- A wrong bet on the hardest combination must cost days, not months.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Compile on the device | Forbidden for files the app writes; no toolchain; store policy |
| Launcher on Android | Not wanted by the maintainer; would need the first alternative |
| In-memory JIT as the fallback | No official rule found that guarantees it; adds a second code generator. May be revisited after measurement |
| Android through a store | Game packages cannot be published; a store listing would only carry the launcher, which does not run there |
| PlayStation Portable first on Android | Recommended by the research because phone hardware has headroom for it; the maintainer chose PlayStation 2 first, with the go or no-go |

## Trade-offs and consequences

- The engine contract needs "export" beside "run" and a target that differs from the host (ADR-0015, EPIC-031).
- A second toolchain set (NDK, Gradle or an equivalent packager, signing tool) is downloaded only when the user first builds for Android.
- Touch controls, storage access and the activity life cycle are new work with no desktop equivalent.
- Testing needs real devices; an emulator does not represent GPU drivers or heat.

## Risks

| Risk | Mitigation |
| --- | --- |
| The compute-shader renderer is too slow on phone GPUs | The go or no-go; a renderer decision ADR if the measurement points there |
| The interpreter share is high and slow | Measure the fallback share in the go or no-go; add exploration runs on the desktop to find more code before export |
| Driver fragmentation | State the tested device and driver in every report; no general claim |
| A user shares a built package | The launcher and the documents state the own-use rule at export time |

## Validation strategy

- The go or no-go record of EPIC-034, with device, scene, frame rate and fallback share.
- A package check: alignment for 16 KB pages, no executable code outside the package, signature valid.
- The real-test record on the maintainer's phone before any text says "supported".

## Conditions for reconsidering

- The platform rules on executable code change.
- Measurement shows that an in-memory code generator is needed and allowed.
- The go or no-go fails for PlayStation 2 and passes for PlayStation Portable; the order in ADR-0015 is then updated.

## References

- `docs/research/01-viabilidade-por-plataforma.md` section 2.4
- ADR-0005, ADR-0011, ADR-0015, ADR-0016, ADR-0017
- EPIC-031, EPIC-034, EPIC-039
