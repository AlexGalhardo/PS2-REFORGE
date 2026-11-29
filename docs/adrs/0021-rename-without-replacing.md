# ADR-0021: A rename that never replaces, in one small crate

## Summary

- The export of a game gives a finished folder its final name with one rename. On Windows, `std::fs::rename` can replace a file or an empty folder that takes that name at the last moment.
- A new crate, `reforgeon-fs`, offers one safe function: a rename that fails if the new name exists.
- The crate has **one `unsafe` block, only on Windows**: the call to `MoveFileExW` with no flags. On Linux and macOS it uses a safe function of `rustix`.
- **If the rename fails or is not supported, the export stops.** It never falls back to `std::fs::rename`, to a check followed by a rename, or to a copy into the final name.
- The solution is used only if its Windows tests pass. If they fail, the decision goes back to the maintainer.

## Status

**Accepted** on 2026-11-29. The maintainer accepted the text of commit `193e8b4`, after its independent review. This does not replace the open conditions below.

Approved by the maintainer on 2026-11-29 (D-074 a, D-075 a, D-076 c, D-078 a, D-079 a):

- One small crate with one safe function; one `unsafe` block on Windows with generated `windows-sys` bindings; `rustix` on Linux and macOS.
- Direct use of `windows-sys` `=0.61.2` and `rustix` `=1.1.6`, **only in that crate and only after a review of each one**.
- Plain `RF-IO-001` text when the disk does not support the operation.
- On Windows, the cleanup removes nothing that it cannot identify for certain, so a cancelled or failed export may leave a staging folder. This changes part of `FR-FLOW-003` and of plan 025 section 6.3.

- The refusals of section 1 stay in the function (D-078).
- The clippy lint `undocumented_unsafe_blocks` is set to `deny` in the new crate (D-079).

**Still open.** Items 1 and 2 come before any code. Item 3 comes before the solution is used:

1. **Done on 2026-11-29:** the dependency review of `windows-sys` and of `rustix`. Both are approved with conditions (section 5.1). The conditions stay open until the code meets them.
2. The security review of the cleanup on Windows (D-076). **Its result was recorded on 2026-11-29:** with only the stable standard library, the cleanup cannot identify an item and everything in it for certain, so **on Windows it removes nothing** (plan 025 section 6.3.1). These parts come before the code that depends on them and are still open: `specialist-runtime` checks these limits on its own, and the maintainer decides how to limit the number of leftover folders, when they are checked, what text the user sees, and whether the marker stays in a finished folder on Windows. The Linux and macOS cleanup at `0f958e5` can still remove another empty folder that has the same device and inode number, so it needs a fix or a decision too. D-076 does not decide that. **Answered by the maintainer on 2026-11-29 (agreed, not implemented):** the limit is 3 marked temporary folders and the refusal deletes nothing (D-094 b); the folder is searched when it is chosen and again before the staging folder is made, and a search that cannot finish stops the export (D-095 c); the texts that name a leftover folder (D-096 b); the name of a leftover folder in the result of a failed or cancelled job (D-097 a); the marker stays in the finished folder on Windows (D-098 a); on Linux and macOS the job keeps each folder it created open and compares it with its path before a removal, with two accepted limits (D-099 a); and the reason `not this job's folder` (D-100 a). The exact text is in section 6.3.2 of [plan 025](../plans/025-simple-build-flow.md), together with the points that are still open (the reason of the limit, the limits of the search, how a failed or cancelled job carries the name, whether files need handles too, and what the export does when a folder cannot be opened). D-080 stays open. This does not change the decision of this ADR.
3. The Windows tests of section 7. Nobody has run them. If they show no "not supported" signal, the maintainer decides what an unknown error means (D-080, open).

Nothing else is approved: no other `unsafe`, dependency or public contract change.

**Deciders:** the maintainers.

## Context

- `FR-FLOW-003` says that the output step never overwrites, replaces or deletes an existing file or folder. Plan 025 section 6.3 expected that a rename onto an existing name fails on Windows.
- The test `open_decision_windows_replaces_a_file_or_an_empty_folder_at_the_last_moment` (`output_hostile.rs` at `0f958e5`) records that on NTFS `std::fs::rename` replaced an empty folder, an empty file and a file with content, and reported success. A full folder and directory links were kept. This review did not run it.
- The source of `std::fs::rename` on Windows (Rust 1.100.1) calls `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`. After `ERROR_ACCESS_DENIED` it tries again with `FileRenameInfoEx` and flags that also replace and ignore the read-only attribute. This fits the test. Nobody traced which call handled each case.
- On Linux and macOS, a plain rename replaces an **empty** folder (the same test file records it).
- The documentation of `MoveFileW` says that the new name must not already exist. `MoveFileExW` documents replacing only for the replace flag. That `MoveFileExW` with no flags refuses every kind of existing entry **has not been tested**.
- `renameat2` with `RENAME_NOREPLACE` (Linux) and `renameatx_np` with `RENAME_EXCL` (macOS 10.12 and later) refuse an existing name on file systems that support them. Which error each system gives on a file system that does not is **not documented well enough and has not been tested**.
- The standard library has no safe rename that refuses to replace.

## Decision

### 1. The function

`reforgeon-fs` exports `rename_noreplace(from, to) -> std::io::Result<()>`. It moves a file or a folder to a new name in the same folder.

- **Windows:** `MoveFileExW` with flags `0`, through the generated bindings of `windows-sys` (feature `Win32_Storage_FileSystem`). No hand-written declaration. Never `MOVEFILE_REPLACE_EXISTING` or `MOVEFILE_COPY_ALLOWED`. The names are converted with `encode_wide`, which is lossless.
- **Linux and macOS:** `rustix::fs::renameat_with` with `RenameFlags::NOREPLACE`. Where `renameatx_np` is missing (macOS before 10.12), `rustix` returns an error. It does not rename without the flag, and this crate does not either.
- **Other systems** (including Android, iOS and the BSDs): `ErrorKind::Unsupported`. A system is added only by a new decision.
- The function never retries and never uses another way to move the entry.

The function refuses these inputs before any system call. They are its own checks, and the export's screening already stops most of them:

| Input | Rule |
| --- | --- |
| Not absolute | Refused. On Windows only a drive path (`C:\...`) is accepted: no UNC, verbatim (`\\?\`), device or drive-relative form |
| `.` or `..` component | Refused |
| Different parent, or same name | Refused. The comparison is of text. It does not prove that both paths reach the same folder (links, short names, case) |
| NUL | Refused. Windows would cut the name at the NUL and move another entry |
| Windows: last component ends with a dot or a space | Refused. Win32 removes them, so the name moved to is not the name asked for |
| Windows: longer than 259 UTF-16 units | Refused, so the result does not depend on the long-path setting of the machine |
| Not Unicode | Accepted, with no lossy conversion (UTF-16 units on Windows, bytes elsewhere) |

What the platform does for the accepted inputs, and what is **not promised**:

| Case | Behaviour |
| --- | --- |
| Source is a link | The link is moved, not its target (documented on the three systems). A test confirms it |
| Parent folder is a link | The system resolves it at the call. The function does not look. The export checks again before each try |
| Another volume | A folder cannot move to another drive on Windows (documented), and the function never copies. On Unix the system gives an error. The same-parent rule makes it rare |
| Names that differ only by case | Not a use of this function. The export compares names without case and never asks for it. A test records what each system does, and the function promises nothing |
| Swap of a path between the last check and the call | Not closed (see Trade-offs) |

### 2. Errors

The function returns the error of the system, with `raw_os_error` kept. It sets `ErrorKind::Unsupported` only for the codes that the tests of section 7 show for "this file system cannot refuse an existing name" on that system. On Linux that is probably `EINVAL` or `ENOSYS`, and it is safe to read as "unsupported" because two sibling names cannot cause the other meaning of `EINVAL`. This is **a guess until a test on a real file system shows it**.

The caller must tell these apart. It never trusts the code alone, because `ERROR_ACCESS_DENIED` can mean an existing folder:

| Case | Windows | Linux and macOS |
| --- | --- | --- |
| The new name exists | `ERROR_ALREADY_EXISTS`, `ERROR_FILE_EXISTS`, or `ERROR_ACCESS_DENIED` for a folder | `EEXIST` |
| Not supported | not known to exist; a test decides | see above |
| Busy (scanner, sync client, open file) | `ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`, `ERROR_ACCESS_DENIED` | `EBUSY`, `EACCES` |
| Access denied | `ERROR_ACCESS_DENIED` | `EACCES`, `EPERM` |
| Source or parent missing | `ERROR_FILE_NOT_FOUND`, `ERROR_PATH_NOT_FOUND` | `ENOENT` |
| Moved although the call failed | not documented to happen; checked, never assumed | the same |

### 3. Where `unsafe` is allowed, and how each rule is checked

1. `reforgeon-fs` has its own `[lints.rust] unsafe_code = "deny"` and a copy of the workspace clippy table plus `undocumented_unsafe_blocks = "deny"`. It cannot use `forbid`: `#[expect(unsafe_code)]` is an error under `forbid`. A test compares the tables, as `reforgeon-app/tests/layering.rs` does (ADR-0010).
2. One function in the Windows module has `#[expect(unsafe_code, reason = "...")]`. It holds one `unsafe` block, only the call. A `// SAFETY:` comment says that both pointers are valid, end with NUL, and live until the call returns. The compiler checks the `expect` (an unused one is a warning, and CI uses `-D warnings`) and the SAFETY comment (clippy).
3. Every other crate keeps `unsafe_code = "forbid"` or, for `reforgeon-app`, ADR-0010. `reforgeon-core` keeps `forbid`. A test checks that every crate except these two has `[lints] workspace = true`, because a crate with no lint table has no rule at all.
4. A test reads the source of all crates (without comments and strings) and fails on `unsafe`, `extern`, `allow(unsafe_code`, `no_mangle` or `link_section` outside the one place, and on more than one `unsafe` in `reforgeon-fs`.
5. Another system call, or a second `unsafe` block, needs a new ADR.

What the compiler and these tests **cannot** cover, and what covers it instead:

- `expect` on a function covers every `unsafe` in it, and the lint does not count blocks. Only the scan counts them.
- `unsafe` made by a macro of another crate is not reported by the lint, and the scan does not see it. The crate therefore has no `build.rs`, no `include!`, no procedural macro and no dependency other than the two of section 5. A test reads the manifest and the source for this. Dependencies may contain `unsafe` (ADR-0006 rule 2); their review is the control.
- The `unsafe` of the generated Slint code stays under ADR-0010.

### 4. FFI rules

The Windows part is an FFI crate: it calls a function of `kernel32.dll` through a C interface. The `rustix` part is not: it adds no `unsafe` of ours. The rules of `.agents/rules/ffi.md` apply as follows:

| Rule | How it is met |
| --- | --- |
| Process boundary first | Not used. The boundary protects against foreign code that handles untrusted data. This call runs no such code. A helper program would have to make the same call, or use `cmd /c ren`, which is a shell string and cannot take a full new path. Neither was tested |
| Generated bindings, one crate | `windows-sys`, in `reforgeon-fs` only |
| `unsafe` only there, with a SAFETY comment and a test | Section 3 and section 7 |
| Validate what crosses | Section 1: NUL, length, form of the path, end with NUL |
| Who allocates and frees | The Rust side owns the two UTF-16 buffers and keeps them until the call returns. Windows keeps no pointer |
| No panic across the boundary | There is no callback. The code between the check and the call has no `unwrap`, `expect` or `panic` (the workspace lints deny them) |
| Maintainer approval of the crate | D-074 approves the two crates after a review of each one |

ADR-0017 allows two C libraries in the new console runtime and says that any other needs a new ADR. This ADR is that decision for one Win32 function. ADR-0006 rule 1 is not changed for the crates it lists; the Proposed rule 3 of ADR-0006 stays Proposed, and this ADR does not depend on it. It copies the parts that fit: a narrow exception, a SAFETY comment, a small safe API, tests and a specialist review. Miri does not apply to a Win32 call.

### 5. Layers and dependencies

1. Only `reforgeon-core` depends on `reforgeon-fs`, and `reforgeon-fs` depends on no crate of this repository. A test reads `cargo metadata`, as `layering.rs` does.
2. The only direct dependencies are `windows-sys` `=0.61.2` (Windows) and `rustix` `=1.1.6` (Linux and macOS, feature `fs`), each with `default-features = false` and the features that the call needs.
3. Each one passes its own review before it is added: exact version and checksum, licence, source, features, build script (`rustix` has one), its own `unsafe`, maintenance, advisories, and the changes in `Cargo.lock`, `THIRD_PARTY_NOTICES.md` and `deny.toml`. Both versions are already in the lock file through other crates. **That is not an approval.**

#### 5.1 Result of the dependency reviews (2026-11-29, `specialist-security`)

Both crates are **approved with conditions**, only for the call in section 1. No BLOCKER, CRITICAL or HIGH finding is open. The reviewer read the packages and the registry index, and ran no cargo command.

| Checked | `windows-sys` 0.61.2 | `rustix` 1.1.6 |
| --- | --- | --- |
| SHA-256, the same in `Cargo.lock`, the registry index and the cached package | `ae137229bcbd6cdf0f7b80a31df61766145077ddf49416a728b02cb3921ff3fc` | `e5e76742e5294153d4dde1207dbec5bdd81eef6fabdc0d2118babadabfd858aa` |
| Published, yanked, minimum Rust | 2025-10-06, no, 1.71 | 2026-10-27, no, 1.65 |
| Licence, with its files in the package | `MIT OR Apache-2.0` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| Source | Every file of the package that cargo did not write is the same as in the commit that the package names (`32c3144`). That commit was not found in `master`, but its whole tree is the same as tag `71` (`2670070`), which is in `master` | The same check passes for commit `4a563ad`, which is tag `v1.1.6` |
| Build script | None, also none in `windows-link` 0.2.1 | `build.rs` runs `rustc` (through `RUSTC_WRAPPER` if it is set) on small test code to detect features, and removes its test file. It uses no network |
| Also used | `windows-link` 0.2.1 (a macro; no build script and no procedural macro) | Linux: `bitflags`, `linux-raw-sys`. macOS: `bitflags`, `errno`, `libc` (which has a build script). All are already in `Cargo.lock` |
| Advisories | No RustSec page for the crate or for `windows-link`. The GitHub result was for another project | RUSTSEC-2026-0486 (GHSA-jh2m-fhpj-3vr7) affects `xattr` functions before 1.1.6. RustSec says that 1.1.6 is fixed, and the source of `getxattr` shows the fix. The GitHub page still says "None" for the fixed version. GHSA-c827-hfw6-qwvm affects older directory listing code, and its fixes are in 0.35.15 to 0.38.19. This crate uses neither function |

What the sources show:

- **`windows-sys`:** `MoveFileExW(PCWSTR, PCWSTR, MOVE_FILE_FLAGS) -> BOOL` uses `*const u16`, `*const u16`, `u32` and `i32`, with the `system` ABI. `windows-link` links `kernel32.dll` with `raw-dylib`, so no import library comes with the crate. `Win32_Storage_FileSystem` also turns on `Win32_Storage`, `Win32` and `Win32_Foundation`. The feature makes many other functions available, but the crate calls only this one.
- **`rustix`, Linux (x86_64 and aarch64):** the default back end makes the `renameat2` system call itself, with the flags that it is given. `NOREPLACE` is `1`. A kernel without the call returns an error. A build that selects the `libc` back end passes the same flags on. The code for other C libraries uses plain `renameat` **only when the flags are empty**.
- **`rustix`, macOS:** it calls `renameatx_np` with `RENAME_EXCL` (`4`). If the system does not have the function and the flags are not empty, it returns `ENOSYS`. It uses plain `rename` **only when the flags are empty**, so the flag must never be empty.
- **Features:** `reforgeon-core` already reaches both crates through `fs4`. On Windows, `fs4` also turns on `Win32_Storage_FileSystem`. On Linux and macOS, it turns on the default features of `rustix` (`std`, which turns on `alloc`) and `fs`. Cargo can combine these features in a workspace build, so a workspace build does not prove that `reforgeon-fs` builds with only its own features.

Conditions, which the review of the code checks:

1. The manifest has exactly the versions and features of the table in `.agents/rules/dependencies.md`. `windows-sys` is only under `cfg(windows)`, and `rustix` only under `cfg(any(target_os = "linux", target_os = "macos"))`. No other direct dependency or feature is added.
2. On Windows, the error is read with `std::io::Error::last_os_error()` right after the call, before any other call. It needs no `windows-sys` function. The flags are the number `0`.
3. On Linux and macOS, the paths are made with `CString` and passed as `&CStr`, and the error is made with `std::io::Error::from_raw_os_error(error.raw_os_error())`. Without its `std` feature, `rustix` does not take a `&Path` or convert its error to `std::io::Error`. The directory is `rustix::fs::CWD`, and the flag is exactly `RenameFlags::NOREPLACE`. Neither a build flag nor a feature may select the `libc` back end on Linux without a new review.
4. `reforgeon-fs` is also built **alone**, for each released target, so that the features of other crates cannot hide a missing one. The exact feature graph for each target is recorded before the merge. `Cargo.lock` gains no package except `reforgeon-fs`.
5. `cargo deny check` and `check_notices.py` pass on the commit that adds the dependencies. The notices and `deny.toml` are checked again then.
6. A change of version, feature, back end or function needs a new review.

**Not verified:** the owners and publisher of each package (the crates.io API refused a generic client with HTTP 403, and this was not worked around), all the code of both crates and their dependencies, the exact feature graph from cargo, and how each call behaves on a real file system.

Sources, read on 2026-11-29: `index.crates.io` for both crates and for `windows-link`, `linux-raw-sys`, `bitflags`, `errno` and `libc`; `rustsec.org/packages/rustix.html` and `rustsec.org/advisories/RUSTSEC-2026-0486.html`; the security advisory pages of `github.com/bytecodealliance/rustix` and `github.com/microsoft/windows-rs`, and `github.com/advisories`; and the commits and tags named above in those two repositories.

### 6. Use in the export

1. The export keeps its staging folder and all the checks before each try. It calls `rename_noreplace` where it calls `std::fs::rename` today. The test seam of the export stays for injected faults, and its real implementation calls only `rename_noreplace`. A test fails if `fs::rename` appears in `crates/reforgeon-core/src/output/`.
2. After a failed call, the export looks at both paths before it decides, whatever the error code says:
   - If the final name exists, and the staging folder still exists, the name is taken: the next number once, then `RF-OUT-001` (name taken). It is never retried under the same name.
   - If the staging folder is gone and the final folder holds this job's marker (plan 025 section 6.3), the move happened although the call failed. The export counts it as done and reports it. If the staging folder is gone and the marker is not there, the export fails and removes nothing.
   - If the call says "not supported", the result is `RF-IO-001`, with a plain text that tells the user to choose another folder or drive. It is not treated as busy, and it is not retried.
   - If the final name is free and the error is busy or access denied, the retries of section 6.3 apply (5 times, 400 ms apart), then `RF-IO-002`. An access denied that comes from an existing folder is caught by the first rule, so it never waits.
3. The no-flags call has no second attempt like the standard library. Some renames that work today may fail with a busy error. A lock test measures this (section 7).
4. The cleanup removes only what the export can identify for certain. On Windows that may leave the staging folder, which the result names (D-076). The limits of this are decided in the security review before code.

**Addition of 2026-11-29 (D-117 b; the maintainer approved this stricter rule).** It changes only the second bullet of item 2 on Linux and macOS, and no other rule of this ADR. On Linux and macOS, a success after an uncertain rename needs more than this job's marker at the final name: the final folder must also match the staging folder that the job kept open (the device and the inode number of the final folder, read without following a link, equal those of the open handle, and both are not 0). If they differ, or one is 0, or the handle is missing, the export fails with `RF-OUT-001` (reason `not this job's folder`), removes nothing and names no folder. On Windows the marker stays the only evidence. The risk that a program of the same user forges it is **accepted in writing for the first version**, as D-068 accepts a swap between a check and the next call, and it must be reviewed before the first publicly announced release. Plan 025 section 6.3.2 has the full rule and its tests. Nothing here is implemented.

### 7. Conditions for use on Windows

All of these run the real call, `rename_noreplace` and then the export with its real implementation, never a fake. A test that skips because it could not make a link counts as **not run**. The solution may be used only if all pass on NTFS, in a temporary folder, with synthetic data:

1. A full folder is renamed to a free name.
2. A full folder is not renamed onto an empty folder, a full folder, an empty file, a file with content, a read-only file, a live directory symbolic link, a broken one or a junction. The junction case always runs. The symbolic link cases run where the machine can make a link, and a person runs them once where CI cannot. The existing entry and the source stay unchanged, and the test fixes the error code of each case.
3. The same holds when the entry appears after the last check, through the hook of the export test. The test that records the defect today must change: `open_decision_windows_replaces_a_file_or_an_empty_folder_at_the_last_moment` must expect that nothing is replaced, for all the kinds above, and on Linux and macOS `only_an_empty_folder_is_replaced_at_the_last_moment` must expect the same. A control test on Windows runs `std::fs::rename` on the same scenario and shows that it still replaces, so the new test is meaningful.
4. Long paths up to the limit of the plan, a non-ASCII name, a name that differs only by case, and the refusals of section 1 behave as section 1 says.
5. The error codes of section 2 are the ones the tests show. The "not supported" case on Windows is searched for and, if not found, recorded as unknown.
6. A lock test, with a program holding a file open inside the staging folder, compares the result with the standard library's rename and records how many more renames fail.

Linux and macOS have their own native tests of items 1, 2 (without links as targets that cannot be made), 3 and 5. The "not supported" mapping needs a file system without `NOREPLACE` support (a FAT volume may be one; nobody has checked), which CI does not provide: **a person runs it** and records the result.

If an item in 2 or 3 shows a replaced entry, **the solution is rejected** and the maintainer decides again. A failure is reported, never hidden or skipped. exFAT, FAT32, network shares, synced folders and antivirus products need a person and stay "not verified" until then. A race test is evidence, and it does not prove that the call is one step.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| `std::fs::rename` after a last check | This is the defect |
| Create the final folder first, then move the entries into it | Each move can replace something that another program puts there |
| Write directly into the final folder | An unfinished game is visible under its final name. `FR-FLOW-003` would change |
| `renamest` 0.1.3 | New. Its package was made from a working tree with uncommitted changes, which must be explained. It also offers a fallback that can replace |
| `renamore` 0.3.2 | No release since 2023; its build needs a C compiler check |
| `tempfile` as a normal dependency | Its no-replace calls are made for files; it changes file attributes, and its cleanup can act on the staging path |
| `cap-std` | Its rename on Windows calls `std::fs::rename` |
| A helper process | See section 4 |
| Accept the defect | The user could lose data |

## Trade-offs and consequences

- The project gets its first hand-written `unsafe` block. It is small, but every change and every update of the bindings needs a new review.
- A new crate and two direct dependencies, which are already in the lock file.
- Plan 025 changes: section 6.3 (the Name and Staging rows, which say that Windows refuses a rename onto an existing entry, the cleanup rows, and the matrix), `FR-FLOW-003` and AC-10 ("nothing left"), section 10, section 17 and AC-24 (dependencies), the scope of `TASK-474`, and the error text catalogue for `RF-IO-001`.
- The crate does not solve the swap of a path between a check and the next call. That risk is accepted only for the first version and must be reviewed before the first publicly announced release.

## Risks

| Risk | Mitigation |
| --- | --- |
| The no-flags call replaces something in a case that was not tested | The tests of section 7 before use, and a person on other file systems. A failure rejects the solution |
| Scanners or sync programs make more renames fail | The retries of section 6.3 and the lock test. Never a replacing fallback |
| Someone adds a fallback later | The `fs::rename` scan in the output module; a test that makes the call fail as "not supported" and checks that the export stops and the final name is not used; a mutation that brings back `std::fs::rename` must fail a test |
| The `unsafe` grows | The scan of section 3, and a new ADR for anything more |
| The mapping to "not supported" is wrong | It stays a guess until the person's test; an unknown error follows the safe path of section 6 |

## Validation strategy

- The tests of section 7, the scan, the lint tables, the layering test, `cargo deny check` and `check_notices.py` in CI.
- `specialist-security` reviews the crate and its use, and a reviewer who wrote none of the code reviews the final commit.

## Conditions for reconsidering

- The standard library gets a safe rename that never replaces.
- A test shows that the no-flags call can replace an entry, or that locks make the export much less reliable than today.
- The export needs operations on an already open folder.

## References

- ADR-0001, ADR-0002, ADR-0006, ADR-0010 and ADR-0017
- `FR-FLOW-003` and the [plan of EPIC-025](../plans/025-simple-build-flow.md), sections 6.3, 9, 10, 13 and 17
- `.agents/rules/ffi.md`, `architecture.md` and `dependencies.md`
- Microsoft Learn: `MoveFileExW` and `MoveFileW`. Linux manual page: `renameat2(2)`. macOS manual page: `rename(2)`
