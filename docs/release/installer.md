# Per-user installer

## Summary

- A per-user Windows installer built with Inno Setup 7.1.1 (ADR-0011), as a second way to get the files of the portable archive. It installs under the user's own folder, needs no administrator rights and never touches the data directory.
- Status: **built only as a test artefact, never run by a person, not a release asset.** The installer script has never been compiled and the installer has never been run by its author. The first compile is the `installer` job of the `release-check` workflow on the GitHub runner; the manual test is `TASK-326`.
- `release.yml` does not mention the installer, and the workflow lint fails if it ever does, until the manual test passed and the owner decides.
- The installer is unsigned and says so on its first page.

## What it installs

| Item | Value |
| --- | --- |
| Folder | `%LOCALAPPDATA%\Programs\ps2-reforge` (the user may pick another folder) |
| Files | Exactly the files of the portable archive, one by one: `reforge.exe`, `reforge-app.exe`, `README-PORTABLE.txt`, the licence files, `THIRD_PARTY_NOTICES.md`, `THIRD_PARTY_LICENSES.txt`, `SBOM.cdx.json`, `MANIFEST.json`, plus the uninstaller `unins000.exe` and `unins000.dat` that Inno Setup writes |
| Start menu | One entry for `reforge-app.exe` |
| Uninstall entry | Per user (`HKCU`), written by Inno Setup |
| Rights | `PrivilegesRequired=lowest`, no override allowed, so there is no elevation prompt and no machine-wide change |
| Not included | The engine snapshot and the toolchain archives (downloaded at prepare time, ADR-0005), game data, BIOS, keys, a network step |
| Data directory | `%LOCALAPPDATA%\ps2-reforge` by default. Install and uninstall never create, change or remove it. The earlier idea of an uninstall box that deletes it was dropped: the data directory can be moved with `--data-dir`, and the installer cannot know where it is |
| Updates | An installed copy reports "updates are not available for this installation" (ADR-0012, D-14). Install a newer release to update |

## How it is built

`tools/release/build_installer.py`:

1. `plan` (safe anywhere, executes nothing but the content check): checks the portable zip with `check_content.py`, writes exactly its layout to a payload folder, checks the payload against `MANIFEST.json` and with `check_content.py` again, verifies a given Inno Setup download against the pin and prints the commands.
2. `build` (refuses unless `GITHUB_ACTIONS=true`): downloads the pinned Inno Setup installer, verifies the size and SHA-256 before use and again right before running it, installs the compiler per user into a work folder, then compiles `tools/release/installer/ps2-reforge.iss`. The compiler runs as a list of arguments, never through a shell.

`tools/release/verify_installer.py` (also refuses outside the runner) installs the built setup silently per user, compares the installed tree with the payload (names, sizes, SHA-256, only the uninstaller files may be extra), checks the per-user uninstall entry and the absence of a machine-wide one, checks a sentinel file in the data directory, uninstalls, and checks that everything it wrote is gone and the sentinel is intact.

The pin is `tools/release/installer/inno-pin.toml` and equals ADR-0011:

| Field | Value |
| --- | --- |
| Version | 7.1.1 |
| File | `innosetup-7.1.1-x64.exe` |
| URL | `https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe` |
| Size | 14336568 bytes |
| SHA-256 | `8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0` |

Silent install flags, also used by the manual test: `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /SP- /DIR=<folder> /LOG=<file>`.

## What is verified and what is not

| Item | State |
| --- | --- |
| Payload equals the portable layout and passes `check_content.py` | Unit tested |
| Pin matches ADR-0011, download verified before use, a bad size, hash or redirect leaves nothing behind | Unit tested with synthetic bytes |
| Commands are built as lists, per user, no machine-wide flag | Unit tested |
| The script is per user, lists exactly the layout files, has no code section, no delete rule and no data-directory path | Unit tested (text checks) |
| The script compiles | **Not verified.** Never compiled |
| The installer installs, compares and uninstalls correctly | **Not verified.** Never run. First run: the `installer` job on the GitHub runner |
| No elevation prompt for a standard user | **Not verified.** The runner user is an administrator; only the manual test can show it |
| SmartScreen behaviour, Defender, a user without write access to the folder | **Not verified** |
| Reproducible installer bytes | Not claimed |
| Windows 10, ARM64, Linux, macOS | Not tested and not claimed |

An installer that has not passed both the runner job and the manual test is never attached to a release.

## Manual test (TASK-326), for the owner

Do this on a **clean standard-user profile of Windows 11 x64** (a new local standard account, or a clean virtual machine), never on a profile that holds real data. Nothing here needs a game.

1. Get the installer: open the latest green `release-check` run of the branch and download the artefact `release-check-installer`. Record the SHA-256 of the setup file (`Get-FileHash <file> -Algorithm SHA256`) in the test record.
2. Before installing, as the standard user:
   - Create `%LOCALAPPDATA%\ps2-reforge\sentinel.txt` with the text `sentinel` and note its SHA-256.
   - Export the registry: `reg export HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall before-hkcu.reg` and `reg export HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall before-hklm.reg`.
3. Double-click the setup. Check, and record pass or fail for each:
   - No elevation (UAC) prompt appears. A SmartScreen warning is expected because the file is unsigned; choose "More info", then "Run anyway".
   - The first page says the installer is unsigned and per user, and shows the non-affiliation sentence.
   - The default folder is `%LOCALAPPDATA%\Programs\ps2-reforge`. Finish with the defaults.
4. After installing:
   - The folder holds the 11 files of the portable archive plus `unins000.exe` and `unins000.dat`. Compare each file with `MANIFEST.json` (`Get-FileHash`).
   - A Start menu entry "PS2-REFORGE" exists and starts `reforge-app.exe`.
   - `reforge.exe --version` prints the release version; `reforge.exe --help` works.
   - Settings, then Apps, then Installed apps lists PS2-REFORGE for this user only.
   - Export both registry keys again (`after-hkcu.reg`, `after-hklm.reg`). Only the HKCU file may differ from its `before` file, by one `_is1` key. The HKLM files must be identical.
   - `sentinel.txt` is unchanged.
5. Uninstall from Settings, then Apps. Check that the folder is gone, the Start menu entry is gone, the HKCU entry is gone (export again and compare with `before`), and `sentinel.txt` is still there and unchanged.
6. Silent install and uninstall: run the setup from a terminal with a folder that contains a space, `setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /SP- /DIR="<folder with space>" /LOG=install.log`; check the same points as in step 4, then run `unins000.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART` from that folder and check the same points as in step 5.
7. Write `docs/release/test-records/<version>-windows-x64-installer.md` with aggregates only: pass or fail per item above, the Windows build number, the tool used for the registry comparison, what was not run. No personal path, no game, no screenshot of a personal desktop. Delete the test account or virtual machine.

If every item passes, the owner decides whether the installer becomes a release asset. That needs a new task: removing the workflow lint rule, adding the build to `release.yml` with the same hash check and least privilege, listing the file in `SHA256SUMS` and the attestation, and an update of the notes tables. If any item fails, the installer stays a test artefact.

## References

- [ADR-0011](../adrs/0011-distribution-and-updates.md)
- [ADR-0012](../adrs/0012-launcher-auto-update.md)
- [`../plans/017-distribution-and-installer.md`](../plans/017-distribution-and-installer.md)
