# Check of the data directory migration (EPIC-028 TASK-567)

## Summary

- A manual check, done by the maintainer on a machine that already has a real data directory from a version before the rename. No test can stand in for it: the automated tests use temporary directories only and never touch the real one.
- The new build renames the folder `ps2-reforge` to `reforgeon` on the first start of a command or of the launcher. It never copies and never deletes. This check proves that the library, the settings and the saves are all still there afterwards.
- The migration also sets aside the preparation record of every prepared engine, so the engine counts as not prepared and has to be prepared again (`reforgeon engine prepare`). Preparing replaces the whole engine folder. Step 7 checks this on real data.
- Nobody else runs this check. An agent must not run any program against the real data directory.
- Outcome: sign the table in section 6. Until it is signed, EPIC-028 acceptance criterion AC-7 is open.

## 1. Before you start

1. Close the launcher, any running game and any running command, above all those of the **old** version. An old launcher that is open but idle cannot be detected, and it would create a new, empty `ps2-reforge` folder.
2. Find the real data directory: on Windows `%LOCALAPPDATA%\ps2-reforge`. It must exist, and `%LOCALAPPDATA%\reforgeon` must not.
3. Look for a link in the engine area (read only, nothing is changed). A link, a junction or an entry that cannot be read inside `engine` stops the migration (section 4). In PowerShell:

    ```powershell
    Get-Item -Force "$env:LOCALAPPDATA\ps2-reforge\engine" | Format-List Name, Attributes, LinkType
    Get-ChildItem -Force "$env:LOCALAPPDATA\ps2-reforge\engine" | Format-Table Name, Attributes, LinkType
    Get-ChildItem -Force "$env:LOCALAPPDATA\ps2-reforge\engine\*\.reforge-prepared.json" | Format-Table FullName, Attributes, LinkType
    ```

    Every `Attributes` value must be plain (`Directory`, or `Archive` or `Hidden` for the record) and `LinkType` must be empty. "Cannot find path" for `engine` only means that no engine was ever prepared, which is fine. A `ReparsePoint` attribute, a `LinkType`, or an "access denied" message means that the migration will stop: read section 4 before going on.
4. Make a backup. Copy the folder `ps2-reforge` to a safe place outside it, on a drive with enough free space. This is the only safety net: the migration itself keeps everything, but a backup costs nothing. The `engine` folder holds about 1.75 GB that `engine prepare` makes again, so if the space is short you may leave it out:

    ```text
    robocopy "%LOCALAPPDATA%\ps2-reforge" "D:\backup-ps2-reforge" /E /R:1 /W:1 /XD "%LOCALAPPDATA%\ps2-reforge\engine"
    ```

    The `cache\downloads` folder (about 0.4 GB) is what lets the engine be prepared again without the network. Keep it in the backup. `robocopy` exit codes 0 to 7 are success.
5. With the **old** version, write down what you see:
   - `reforge library list` (how many games, their states);
   - `reforge config list` (the settings that are not the default);
   - `reforge saves list <serial>` for one game that has saves (names and sizes);
   - `reforge engine status` (the state, `prepared` or not) and `reforge config get network.allow_toolchain_download`.
6. Get the new build: the portable archive `reforgeon-X.Y.Z-windows-x64-portable.zip` of the release candidate, extracted to a new folder.

## 2. What can be undone

| Change | Undone by | Note |
| --- | --- | --- |
| The rename of the folder | Renaming it back (section 5) | Nothing was copied or deleted. |
| The paths stored in the library and in the settings | Not by itself | Only paths that point into the data folder are rewritten; the usual case has none (section 5). |
| The preparation record of each engine | Renaming the file back (section 5) | Only while the engine was not prepared again. |
| `reforgeon engine prepare` | Not undone | It replaces the engine folder. Downloads are kept in `cache\downloads`, saves and the library are not in that folder, so only the tools are made again. |
| Games already built | Untouched | Their folders are in `builds\`, outside the engine folder. |

## 3. Steps

| Step | What to do | What you must see |
| --- | --- | --- |
| 1 | Run `reforgeon --version` and `reforgeon --help` in the new folder | The version prints; the folder `ps2-reforge` is still there and `reforgeon` still does not exist (these two options never touch the data) |
| 2 | Run `reforgeon library list` | One line on stderr says the data directory was renamed to reforgeon. If an engine was prepared before, the line goes on: the engine must be prepared again before the next build (run `reforgeon engine prepare`, which replaces the engine folder), and games built before may have to be built again. The list is the same as the one you wrote down. The line appears once: later starts do not repeat it, unless a step is still pending (the line then says so) |
| 3 | Look at `%LOCALAPPDATA%` | `reforgeon` exists and `ps2-reforge` does not; no `.reforgeon-migration` file is left inside `reforgeon`, and no `.reforgeon-migration.lock` file next to it. In each engine folder that had a record, `.reforge-prepared.json` is gone and `.reforge-prepared.json.before-migration` is there (hidden files: use `dir /A`) |
| 4 | Run `reforgeon config list` | The settings you wrote down are unchanged |
| 5 | Run `reforgeon saves list <serial>` for the game with saves | The same save files and backups as before |
| 6 | Run `reforgeon doctor` | No failure; no check named `legacy-data-dir` (it appears only when both folders exist) |
| 7 | The engine, in the order below | See step 7 |
| 8 | Start `reforgeon-app.exe` | The library shows the same games; the settings screen shows the same values. If an engine was prepared before, the start message holds the same sentence as step 2, and the engine screen shows `partial`. This release has no Prepare button in the launcher: prepare from the command line (step 7) |
| 9 | If any game image was kept inside the data folder (unusual), run `reforgeon library show <serial>` | The image path points into `reforgeon`, not `ps2-reforge` |
| 10 | Close everything. Set `REFORGE_OFFLINE=1` in a terminal and run `reforgeon library list` | One warning on stderr names the old variable and the new one; the command still works |
| 11 | Run `reforgeon --data-dir <an empty temporary folder> library list` while a `ps2-reforge` folder exists next to it | Nothing is renamed: an explicit directory never migrates the default one |

Step 11 needs a `ps2-reforge` folder again: restore the backup under that name in a **different** temporary location, never on top of the real directory, and point `--data-dir` at a folder beside it named `reforgeon`.

### Step 7: the engine

Do not use the manual smoke steps of `docs/engine/smoke-without-disc.md` until the engine is prepared again: they call the tools directly and do not look at the record.

**If an engine was prepared before** (step 5 of section 1 said `prepared`):

| Sub-step | Command | What you must see |
| --- | --- | --- |
| 7a | `reforgeon engine status` | `state partial`, `tools_ok false`, exit code 0 |
| 7b | `reforgeon engine verify` | It fails with exit code 20, `RF-ENGINE-001`, and the hint `Run 'reforgeon engine prepare' first.` This is expected: a record that is set aside means not prepared |
| 7c | `reforgeon build <serial>` | The same refusal (exit code 20), before anything is changed |
| 7d | `reforgeon engine prepare` | It prints progress and ends with `state prepared`. The network is needed only if the archives are not all in `cache\downloads` (about 361 MB in 10 files); every archive is checked against its hash. It takes several minutes (the pin record shows about 6 minutes with the download). To make sure that no download happens, run `reforgeon --offline engine prepare` instead: if an archive is missing it stops with exit code 50 (`RF-NET-001`) and the engine folder is not touched; then run it again without `--offline` |
| 7e | `reforgeon engine status`, then `reforgeon engine verify` | `state prepared`, `tools_ok true`; then `ok true` and `mismatches []`. The engine folder is new: the old `.reforge-prepared.json.before-migration` file is gone with the rest of the old folder |
| 7f | `reforgeon build <serial>` for one game | The build ends successfully. Note how long it took |
| 7g | `reforgeon run <serial>` for a game that was **built before the migration** (do not build it again first) | The game window opens. Note: starts or not. A game built in place (a build whose output could not be moved) lost its runner when the engine folder was replaced: build it again. Games built normally do not need this, because their runner is in `builds\`, outside the engine folder |

**If no engine was prepared before:** the notice of step 2 does not mention the engine, `reforgeon engine status` says `not-prepared` (or `partial` when the folder holds leftovers) and nothing was changed. Run 7d to 7f. The network is needed unless the downloads are in the cache.

If 7d fails, do not delete anything: write down the code and the last lines, and keep the output (section 4 of this file, "If something is missing"). If a later start still says that an engine could not be marked as not prepared (step 2 line with "so do not build before that"), do not build: close every program and run any command again; the marker `.reforgeon-migration` then finishes the step. If it keeps saying so, report it.

## 4. If the migration stops

The migration refuses to rename when it cannot be sure that no engine would still count as prepared, or when the old folder is a link, is in use, or cannot be written. You see one line on stderr (or in the launcher's start message) that begins with `warning:`, ends with "the old directory keeps being used", and holds one of these reasons:

| Reason in the line | Meaning | What to do |
| --- | --- | --- |
| an engine folder in the old data directory is a link or cannot be read, so nothing was renamed | The engine area has a link, a junction, or an entry that cannot be read (section 1, item 3 finds it) | Close every program. Do not delete anything. The program keeps working on `ps2-reforge`, so nothing is lost. If you made the link yourself (for example to keep the engine on another drive), undo it the way you made it and start again; the engine is made again by `engine prepare`. If you did not, report which entry it is to the orchestrator before the release goes ahead |
| another program is using the old data directory | Something is open on it | Close every program, above all the old version, and start again |
| the old data directory is a link, or the new name is a link | A link in the way | Report it. Do not delete anything |
| the old data directory cannot be written, or could not be renamed | Permissions, or another program holds a file | Close every program and start again; if it repeats, report it |

While the old folder keeps being used, every command of the new version works on it as before, so you can finish the other steps there. The engine is not changed in that case.

## 5. Going back to the old version

The old version does not look for `reforgeon`. To return to it, close every program and rename the folder `%LOCALAPPDATA%\reforgeon` back to `ps2-reforge` by hand. The release notes of the renamed version say the same. Paths stored in the library that pointed into the data folder would need the same rename in the file; the usual case has none.

The engine stays not prepared after the rename back. Then, for each folder in `engine\`, one of two cases:

1. **You did not run `reforgeon engine prepare` with the new version.** The old record is still there under the name `.reforge-prepared.json.before-migration`. You can prepare again with the old version (`reforge engine prepare`, which replaces the folder), or, to save the time, rename that file back to `.reforge-prepared.json`: the tools name `ps2-reforge` again, so the old engine is valid as it was.
2. **You did run it with the new version.** The new engine folder holds tools whose paths name `reforgeon`, which no longer exists. The old version still reports it as prepared, because its check does not see those paths, and a build would fail. In each engine folder, rename `.reforge-prepared.json` to `.reforge-prepared.json.new-version` (do not delete it), then run `reforge engine prepare` with the old version. It replaces the folder.

Games built with the new version are in `builds\`. Their runner may hold the old compiler path of `reforgeon`; the runner then looks for the compiler on the `PATH` that the old version gives it, so they should run, but this was not checked on real data. If one does not run, build it again. Library records have the same schema version in both versions (1), so the old version reads them.

## 6. If something is missing

1. Close every program.
2. Do not delete anything. The backup of section 1 and the migrated folder together hold everything.
3. Write down the step, what you expected and what you saw, and keep the output.
4. Report it to the orchestrator before the release goes ahead.

## 7. Sign-off

| Item | Result | Date | Signed |
| --- | --- | --- | --- |
| Steps 1 to 6 as written | | | |
| Step 7 as written (engine: set aside, refused, prepared again, one build) | | | |
| Steps 8 to 9 as written (launcher) | | | |
| Steps 10 and 11 as written | | | |
| A game built before the migration still starts (7g) | | | |
| Nothing missing after the migration | | | |

References: [ADR-0019](../adrs/0019-technical-identifiers.md), [EPIC-028](../plans/028-rename-to-reforgeon.md), [SDD-040 section 4.1](../sdds/040-core.md).
