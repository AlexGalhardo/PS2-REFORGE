# ADR-0021: A rename that never replaces, in one small crate

## Summary

- The export of a game gives a finished folder its final name with one rename. On Windows, `std::fs::rename` can replace a file or an empty folder that takes that name at the last moment.
- A new crate, `reforgeon-fs`, offers one safe function: a rename that fails if the new name exists.
- The crate has **one `unsafe` block, only on Windows**: the call to `MoveFileExW` with no flags. On Linux and macOS it uses a safe function of `rustix`.
- **If the rename fails or is not supported, the export stops.** It never falls back to `std::fs::rename`, to a check followed by a rename, or to a copy into the final name.
- The solution is used only if its Windows tests pass.

## Status

**Proposed** on 2026-11-29. The maintainer approved this solution on that day, with one condition: the text of this ADR is shown to them before any code is written. It becomes Accepted after its independent review and after it has been shown. No code of this crate, and no new direct dependency, is added before that.

**Deciders:** the maintainers.

## Context

- `FR-FLOW-003` says that the output step never overwrites, replaces or deletes an existing file or folder. The plan of EPIC-025 (section 6.3) expected that a rename onto an existing name fails on Windows.
- In a test on Windows, an entry was created after the last check of the final name. `std::fs::rename` then replaced an empty folder, an empty file and a file with content, and reported success. A full folder and directory links were kept.
- In the source of Rust 1.100.1, `std::fs::rename` calls `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`. If that fails with `ERROR_ACCESS_DENIED`, it tries again with `FileRenameInfoEx` and flags that also allow replacing. This fits the test. Nobody has traced which of the two calls handled each case.
- On Linux and macOS, a plain rename can replace an **empty** folder.
- The documentation of `MoveFileW` says that the new name must not already exist. `MoveFileExW` documents replacing only for the replace flag. That `MoveFileExW` with no flags refuses every kind of existing entry, in one step, **has not been tested**.
- The standard library has no safe rename that refuses to replace.

## Decision

### 1. The crate

1. `reforgeon-fs` exports one safe function, `rename_noreplace(from, to) -> std::io::Result<()>`. It moves a file or a folder to a new name in the same folder. It accepts only absolute paths with the same parent folder, and it refuses a path that contains a NUL.
2. **Windows:** the function calls `MoveFileExW` with flags `0`, through the generated bindings of `windows-sys`. There are no hand-written declarations. It does not use `MOVEFILE_REPLACE_EXISTING` or `MOVEFILE_COPY_ALLOWED`.
3. **Linux and macOS:** it calls `rustix::fs::renameat_with` with `RenameFlags::NOREPLACE`.
4. **Other systems:** it returns `ErrorKind::Unsupported`.
5. The function never retries, and it never uses another way to move the entry. It returns the error of the system. An entry that already exists gives an error that the caller can recognise, and the tests fix which error that is on each system.

### 2. Where `unsafe` is allowed

1. `reforgeon-fs` sets `unsafe_code = "deny"` in its own lint tables, with the same clippy table as the workspace. A test fails if the clippy tables become different.
2. Exactly one function, in the Windows module, has `#[expect(unsafe_code)]` with a reason. It holds exactly one `unsafe` block, which contains only the call to `MoveFileExW`. A `// SAFETY:` comment states why both pointers are valid, end with a NUL, and live until the call returns.
3. Nothing else in this repository gets an exception. All the other crates keep their current rule, and `reforgeon-core` keeps `forbid(unsafe_code)`.
4. A test scans all the crates of the workspace. It fails if `unsafe` appears in another place, or more than once in this crate. The generated code of Slint keeps the rule of ADR-0010.
5. Another system call, or a second `unsafe` block, needs a new ADR. This ADR cannot be used to add one.

### 3. Layers and dependencies

1. Only `reforgeon-core` depends on `reforgeon-fs`. `reforgeon-fs` depends on no other crate of this repository.
2. The direct dependencies are pinned, and only this crate uses them directly: `windows-sys` `=0.61.2` on Windows, and `rustix` `=1.1.6` on Linux and macOS. Each one has only the features that the call needs.
3. Each dependency passes its own review before it is added: exact version and checksum, licence, source, features, build script, its own `unsafe`, maintenance, advisories, and changes in the lockfile and the notices. Both versions are already in the lockfile through other crates. **That does not count as approval.**
4. The process boundary of `ffi.md` does not help here. The call does not involve the engine or run foreign code that handles untrusted data. A helper program would need the same safe rename itself.

### 4. Use in the export

1. The export keeps its staging folder and all the checks before each try. It calls `rename_noreplace` in place of `std::fs::rename`.
2. If the name exists, the rules of section 6.3 apply: the next number once, and then `RF-OUT-001` (name taken).
3. If the operation is not supported, the result is `RF-IO-001`, with a plain text that tells the user to choose another folder or drive. It is not treated as a busy file, and it is not retried. The final name is not used, and the cleanup follows its rules.
4. After any other error, the export checks both paths. It never assumes that the move did not happen, and it never removes an entry that it is not sure about.
5. The busy errors and the retries of section 6.3 stay. The no-flags call does not have the second attempt of the standard library, so some renames that work today may fail. A lock test measures this.

### 5. Conditions for use on Windows

The solution may be used only after these tests pass on NTFS, with synthetic data in a temporary folder:

1. A full folder is renamed to a free name.
2. A full folder is not renamed onto an empty folder, a full folder, an empty file, a file with content, a read-only file, a live link, a broken link or a junction. Each existing entry and the source stay unchanged, and the error is the one that the tests fix.
3. The same holds when the entry appears after the last check. The test that records the defect today must expect that nothing is replaced, and it must fail with `std::fs::rename`.
4. Names that differ only by case, long paths up to the limit of the plan, and non-ASCII names work or fail as the plan says.

If one of the cases in items 2 or 3 is replaced, **the solution is rejected**, and the maintainer decides again. exFAT, FAT32, network shares and synced folders need a person and stay "not verified" until then. A race test is evidence. It does not prove that the call is one step.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| `std::fs::rename` after a last check | This is the defect |
| Create the final folder first, then move the entries into it with `std::fs::rename` | Each move can replace something that another program puts into that folder |
| Write directly into the final folder | It replaces nothing, but an unfinished game is visible under its final name during the whole copy. `FR-FLOW-003` would have to change |
| The `renamest` crate, 0.1.3 | It needs no `unsafe` of our own, but it is new. Its package was made from a working tree with uncommitted changes, which does not prove a problem but must be explained. It also offers a fallback that can replace |
| `renamore`, 0.3.2 | No release since 2023, and it needs a C compiler check to build |
| `tempfile` as a normal dependency | Its no-replace calls are made for files. It changes file attributes, and its cleanup can act on the staging path |
| `cap-std` | Its rename on Windows calls `std::fs::rename` |
| Accept the defect | The user could lose data |

## Trade-offs and consequences

- The project gets its first hand-written `unsafe` block. It is small, but it must be reviewed again at every change and at every update of the bindings.
- ADR-0006 rule 1 gets a status note: it does not apply to `reforgeon-fs`, where this ADR applies. The ADR index, the layering rule and the dependency rules are updated in the same change as the crate.
- Plan 025 changes: section 6.3 (the false claim about Windows, the accepted empty folder, and the cases where the operation is not supported), its matrix, sections 10 and 17, its acceptance criterion about new packages, and the scope of `TASK-474`.
- `FR-FLOW-003` keeps the atomic rename and the rule against replacing, and one part of it changes. On Windows, the cleanup may leave a staging folder, because it removes only what it can identify for certain. That change was approved separately. It is made in plan 025, and not in this ADR.
- The crate does not solve the swap of a path between a check and the next call. That risk is accepted only for the first version and must be reviewed before the first publicly announced release.

## Risks

| Risk | Mitigation |
| --- | --- |
| The no-flags call replaces something in a case that was not tested | The tests of section 5 before use, and tests by a person on other file systems. A failure rejects the solution |
| Virus scanners or sync programs make more renames fail | The current retries, and a lock test that compares both calls. Never a replacing fallback |
| Someone adds a fallback later | A test makes the operation fail as "not supported" and checks that the export stops and that the final name is not used. A mutation that brings back `std::fs::rename` must fail a test |
| The `unsafe` grows | The scan of section 2, and a new ADR for anything more |

## Validation strategy

- The tests of section 5 on Windows, and native tests of the function on Linux and macOS, also for a folder onto an empty folder.
- The scan for `unsafe`, the lint tables, the exact dependencies and `cargo deny` in CI.
- `specialist-security` reviews the crate and its use. Another reviewer, who wrote none of the code, reviews the final commit.

## Conditions for reconsidering

- The standard library gets a safe rename that never replaces.
- A test shows that the no-flags call can replace an entry, or that locks make the export much less reliable than today.
- The export needs operations on an already open folder.

## References

- ADR-0001, ADR-0002, ADR-0006, ADR-0010 and ADR-0017
- `FR-FLOW-003` and the [plan of EPIC-025](../plans/025-simple-build-flow.md), sections 6.3, 10 and 17
- `.agents/rules/ffi.md`, `architecture.md` and `dependencies.md`
- Microsoft Learn: `MoveFileExW` and `MoveFileW`. Linux manual page: `rename(2)`. macOS manual page: `rename(2)`
