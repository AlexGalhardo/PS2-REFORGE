# Smoke run of the test set

## Summary

- `tools/smoke/run_test_set.py` drives the `reforgeon` program over the disc images the maintainer names and writes one metadata record per title: the level the program reports, the first stage that failed, the durations, the exit statuses and the engine reference.
- It is a tool of the compatibility lab (layer 6 of the [test strategy](strategy.md)) and of EPIC-029 `TASK-573`. It runs only on the maintainer's machine, never in CI. Its unit tests run in CI with a fake program and no disc.
- The script never claims a level, never attests one and never calls a title playable. The level in a record is copied from the program's own `report`; a person attests levels C5 and C6.
- Records hold no path, hash, file name, disc text or machine name. They stay in a local folder; a row goes into the [compatibility matrix](../compatibility/matrix.md) only when the maintainer copies it there.
- The run limit is a time limit. The command line has no frame limit (section 6).

## 1. What it does

For each image, in the order given:

| Step | Command (global flags `--json --offline --data-dir <folder>` come first) | Why |
| --- | --- | --- |
| identify | `reforgeon identify <image>` | reads the disc and gives the `GameId` |
| add | `reforgeon library add <image>` | puts the game in the library of the smoke data folder; a game that is already there is accepted (`RF-LIB-002`) |
| build | `reforgeon build <GameId>` | recompiles through the prepared engine |
| run | `reforgeon run <GameId>` | starts the built game; the script stops it when the time limit ends |
| report | `reforgeon report <GameId>` | writes the compatibility report; the level comes from here |

- Before the first title it runs `reforgeon --version` and `reforgeon engine status`. If the engine is not prepared or not configured it stops with exit status 3, before any record or folder is created.
- A failed step is recorded as the first failing stage and the titles that follow still run. After a failed identify or add, the later steps are `skipped`; after a failed build the run is `skipped` and the report is still asked for, because the report states what evidence exists.
- Every command gets `--offline`, so the script cannot download. It never prepares the engine and never changes a setting.
- The images are given to `reforgeon` as plain arguments, never through a shell. The script does not open, list, search or check an image: only `reforgeon` reads it. Everything the program prints is treated as untrusted text and is parsed, not copied.
- Ctrl+C ends the running child process tree and writes the record of the interrupted title with `completed` false and the step `interrupted`. Records of finished titles are already on disk. The exit status is 130.

## 2. What it needs

- Windows x64 with the project's `reforgeon` program built (or a release archive extracted), and Python 3. Nothing is installed; the script uses the standard library only.
- A **separate data folder** for the smoke run, given with `--data-dir`. The script refuses to run without one and refuses the default folders of the program, so a smoke run never touches the data of the launcher.
- An engine prepared in that folder (section 3). The script stops early if it is not.
- Free space on the drive of the data folder: the prepared engine folder held about 1.75 GB and the download cache about 0.4 GB in the first real run recorded in [the pin record](../engine/pin-record.md). The program also keeps a private copy of each image it builds (SDD-030), and every build writes its own folder; the size of a build is not measured yet. Check the free space with `reforgeon --data-dir <folder> doctor` before a six-title run and leave a margin.
- The six disc images of the test set, owned by the maintainer, on a local disk. They are named on the command line or in a local list file.
- A free output folder for the records: it must be new or empty. The script never overwrites.

## 3. Before you start: prepare the engine (a separate, manual step)

The script never downloads. Do this once, yourself, with a network connection:

1. Pick an empty data folder for the smoke run, for example one next to your other project folders. It is not the folder the launcher uses.
2. Set the engine commit of the pin: `reforgeon --data-dir <folder> config set engine.commit <the commit of the pin>`. The commit is in `crates/reforgeon-engine/src/builtin_pin.toml` and in [the pin record](../engine/pin-record.md). At the commit these instructions were written for, no default exists yet (EPIC-029 `TASK-570`), so an unset commit makes `engine status` fail and the script stops with exit status 3.
3. Run `reforgeon --data-dir <folder> engine prepare`, then `reforgeon --data-dir <folder> engine status`. The state shall read `prepared`.

## 4. Running it: the steps for `TASK-574` (maintainer only)

This part is manual and is not done by an agent: it needs the real discs, a prepared engine and a person to read the result.

1. Close the launcher and any running game. Check the free space (section 2).
2. Write a local list file with one image per line (blank lines and lines that start with `#` are ignored). Keep it outside the repository; it is never committed.
3. Run, from the repository root, with the placeholders replaced:

   ```text
   python -I tools/smoke/run_test_set.py --data-dir <smoke data folder> --out <new records folder> --list <local list file> --reforgeon <path to reforgeon.exe>
   ```

   Useful limits: `--run-seconds` (default 120), `--build-seconds` (default 10800), `--step-seconds` (default 600, for identify, add, report and the checks) and `--max-output-mib` (default 64). A build can take long; do not interrupt it unless you mean to.
4. Watch the screen: one line per title with the game id, the level and the first failing stage. When a run starts, a game window opens and is closed when the time limit ends; check that no game window or `ps2run` process is left behind afterwards and close it by hand if one is.
5. For each title, read its `title-NNN.json` (section 5). For the titles that reached a level, also run `reforgeon --data-dir <smoke data folder> report <GameId>` yourself and read the report, as the plan's verify step says.
6. Update [the compatibility matrix](../compatibility/matrix.md) and the title pages by hand, in one change per title, using the rules in "Updating the matrix": level, evidence, first failure and next step together, with the engine reference. Copy only the allow-listed fields. Add the changelog entry the matrix asks for.
7. Keep the records folder local. Delete it when you no longer need it.

## 5. How to read a record

A record is one JSON file with only these fields. Each comes from one place; none is copied from free text.

| Field | Value | Comes from |
| --- | --- | --- |
| `schema_version` | `1` | the script |
| `index` | position of the image in the run | the script |
| `started_at` | UTC time when the title started | the script's clock |
| `reforgeon_version` | `X.Y.Z` or `null` | `reforgeon --version`, only if it matches `reforgeon X.Y.Z` |
| `engine_commit` | first 12 hex digits of the engine commit, or `null` | `engine status`, `data.engine.commit`, only if it is 40 hex digits |
| `game_id` | the serial, for example `SLUS-21672`, or `null` | `identify`, `result.game_id`, only if it matches four capitals, a hyphen and five digits |
| `level` | `C0` to `C9`, or `null` | `report`, `result.level`. `null` when the report step did not succeed |
| `first_failing_level` | `C0` to `C9`, or `null` | `report`, `result.first_failing.level`. The reason text is never copied |
| `first_failing_stage` | `identify`, `add`, `build`, `run`, `report`, or `null` | the script's own order of steps: the first step whose outcome is a failure |
| `build_stage` | `disc`, `executable`, `translate`, `explore`, `vector-units`, `build`, or `null` | the last `build.stage` event with status `failed` of the build step |
| `error_code` | `RF-AAAA-NNN` or `null` | `job.failed.code` (or the error document's code) of the first failing step |
| `completed` | `true`, or `false` when interrupted | the script |
| `run.limit_seconds` | the time limit used | the options |
| `run.ended_by` | `limit`, `exited`, `failed` or `not-run` | the run step: `limit` means the game was still running when the limit ended |
| `steps[]` | `name`, `outcome`, `exit_status`, `duration_ms` per step | the script's clock and the process exit status |

Step outcomes: `ok`; `failed` (non-zero exit status); `timeout` (the time limit of a step other than run ended and the process tree was ended); `limit-reached` (run only: not a failure); `invalid-output` (exit status 0 but no valid final event, or output that could not be read); `output-limit` (more output than `--max-output-mib`); `not-started` (the program could not be started); `interrupted`; `skipped`. `exit_status` is `null` when the script ended the process.

A value that does not match its pattern becomes `null`; the script never repairs or shortens text to fit. A `null` level means "no level was reported", not "level zero".

## 6. Difference from the plan: a time limit, not a frame limit

The plan asks for a run "for a fixed number of frames". At the commit this was written for, the command line has no such option: `--frames` is a flag that the parser rejects as unknown, and a test keeps it that way (`proposed_flags_are_unknown` in `crates/reforgeon-cli/src/args.rs`). The build options carry a `frames` field (`null` in the golden output), but `run` has no option to set it. The script therefore limits the run by **time** (`--run-seconds`) and ends the process tree when the time is up. A time limit says how long the game ran, not how many frames it drew. A frame-limited run needs a change to the command line, which this task does not make.

## 7. What it does not prove

- A record is not a compatibility report. The only evidence for a level is the program's own report and, for C5 and C6, a play session attested by a person (`TASK-585`).
- A run that reaches the time limit shows that the process was still running; it shows nothing about the picture, the sound or the controls.
- A level of `null` or a missing field is not a failure of the game; it can be a failed step or a program that printed something the script could not read.
- The fallback share of the executed code is not measured by this script.
- A pass of the unit tests proves the script against a fake program built from the program's documented output; it does not prove the script against the real program, which only a run on the maintainer's machine shows.

## 8. Limits and safety

| Item | Limit |
| --- | --- |
| Titles per run | 64 |
| List file | 256 KiB, UTF-8, no control characters, no line that starts with a dash |
| One output line read | 64 KiB; a longer line is dropped and counted as unreadable |
| All output of one step | 64 MiB by default, then the process tree is ended |
| One record | 8 KiB; built from the allow-list above |
| Time of a step | the options of section 4 |
| Program environment | variables that start with the program's prefix `REFORGEON_`, or with its deprecated older prefix, are removed, so that only `--data-dir` and `--offline` decide |

- Messages on the screen are fixed sentences plus the serial, the level and the stage name. No argument and no text from the program is repeated, including in usage errors.
- Output of the program on its error stream is read and discarded.
- If the script itself fails unexpectedly it prints one fixed line and no traceback.

## 9. Tests

`python -I -m unittest discover -s tools/smoke/tests` runs the tests with `tools/smoke/tests/fake_reforgeon.py`, a fake program that prints synthetic JSON and is started in the same way as the real one (a list of arguments, no shell). The structure of its documents is taken from `crates/reforgeon-core/src/events.rs` and the golden files `crates/reforgeon-cli/tests/golden/*.json.txt` at the commit of this work, and a test compares the fake's event names and keys with those goldens. The tests cover every step failing, a timeout, invalid and oversized output, hostile strings in every field, an interruption, two titles where the first fails, a missing engine, the refusals, and a scan of the whole output against a list of forbidden content.

## References

- [EPIC-029](../plans/029-first-playable-ps2-title.md) `TASK-573` and `TASK-574`
- [Test strategy](strategy.md), [compatibility matrix](../compatibility/matrix.md), [benchmark protocol](benchmark-protocol.md)
- [SDD-050](../sdds/050-cli.md), [SDD-000](../sdds/000-shared-definitions.md)
