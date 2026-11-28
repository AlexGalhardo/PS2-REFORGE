# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0] - 2026-11-28

### Added

- `reforge-oracle` (EPIC-014, developer tooling, never shipped): a read-only PINE client with bounded replies and timeouts, checkpoint files with caps, memory snapshot files, a byte-level diff with masks and bounded runs, and a harness that steps two state sources to each checkpoint and reports the first divergence as metadata only. Tested against an in-process fake PINE server, including hostile replies. Uses `serde`, `serde_json` and `toml` (exact pins).
- **oracle:** Create the reforge-oracle crate with OracleError ([13ba179](https://github.com/AlexGalhardo/ps2-reforge/commit/13ba17910b6baa35424b2c1be3f36f639d149f21))
- **oracle:** Add the PINE wire codec with documented opcode table ([f1dc323](https://github.com/AlexGalhardo/ps2-reforge/commit/f1dc323577ff1bdd3e4b9eb1c151c5880215409a))
- **oracle:** Add loopback transports and endpoint resolution ([87c5148](https://github.com/AlexGalhardo/ps2-reforge/commit/87c51480456df5b8a15a2c702385d813e5ea62c8))
- **oracle:** Add the read-only PINE client with method-name guard ([a5a6d6e](https://github.com/AlexGalhardo/ps2-reforge/commit/a5a6d6efeeca5691594a34c21a4b2b1f462d5237))
- **oracle:** Defend the client against hostile replies ([83f5521](https://github.com/AlexGalhardo/ps2-reforge/commit/83f55219e9b4761948affea1af32557712ab362a))
- **oracle:** Add checkpoint definitions and the checkpoint file parser ([76af1b2](https://github.com/AlexGalhardo/ps2-reforge/commit/76af1b2ee1eaa4c06b08b74fe7a65de6157a66eb))
- **oracle:** Add state sources and the RFSNAP1 snapshot format ([c92328a](https://github.com/AlexGalhardo/ps2-reforge/commit/c92328acfe3063dca8512d8b33b3515146f16e29))
- **oracle:** Add the bounded range diff engine ([672ce96](https://github.com/AlexGalhardo/ps2-reforge/commit/672ce9600d17f9487d551fedb459ae0c133de75b))
- **oracle:** Add the checkpoint differential harness ([3bc200c](https://github.com/AlexGalhardo/ps2-reforge/commit/3bc200ce7f90025e820566796394849a24c93733))
- **oracle:** Add the metadata-only JSON report and privacy test ([980a4c8](https://github.com/AlexGalhardo/ps2-reforge/commit/980a4c87c3be231902f76d9f5002f535aab0ee85))
- **oracle:** Record the checkpoint name in snapshot files ([8aab978](https://github.com/AlexGalhardo/ps2-reforge/commit/8aab9789e0c3091686823c8978d62f011f691598))
- **core:** Expose the settings key registry ([73d3367](https://github.com/AlexGalhardo/ps2-reforge/commit/73d3367ebe3e73b39fa6f13d98a967acd430f9aa))
- **core:** Accept the high-contrast ui theme ([c282f80](https://github.com/AlexGalhardo/ps2-reforge/commit/c282f80833f3aac9860d90e87e67edb4872c3b53))
- **core:** Add SettingsStore::unset to reset a stored value ([56cc79e](https://github.com/AlexGalhardo/ps2-reforge/commit/56cc79e30818a27fb262a8bc30cdd221e7ee6cbf))
- **cli:** Add config unset ([f983bb8](https://github.com/AlexGalhardo/ps2-reforge/commit/f983bb8d20ec38a24f7a6a6cbf280436d75dde15))
- **core:** Refuse a backend this platform cannot use when running ([b3aaa71](https://github.com/AlexGalhardo/ps2-reforge/commit/b3aaa71c63e89810d43c8839f5a129b00a37f9dc))
- **core:** Add the bounded directory listing for library scan ([2dd2c44](https://github.com/AlexGalhardo/ps2-reforge/commit/2dd2c440dbc01e4e9d414d5cb176e99ced75f870))
- **core:** Add the scan job and Core::scan_library ([25616cb](https://github.com/AlexGalhardo/ps2-reforge/commit/25616cb33da5d7a0d0fba7d4cda2f03a9d030c52))
- **cli:** Add library scan ([31a5a83](https://github.com/AlexGalhardo/ps2-reforge/commit/31a5a83b9075a828d1145ffbcea2974ed9d612f5))
- **cli:** Print identify as the SDD-050 section 6.1 rows ([8bf8756](https://github.com/AlexGalhardo/ps2-reforge/commit/8bf87562b6bca7c2240752ced5bee2046bda86cd))
- **cli:** Print library list as a table and library add as the 6.3 rows ([90358aa](https://github.com/AlexGalhardo/ps2-reforge/commit/90358aa568df3b6f135e516de1c2f077aba4c53b))
- **cli:** Print analyze as the SDD-050 section 6.2 summary ([5b6b979](https://github.com/AlexGalhardo/ps2-reforge/commit/5b6b979723d1e427abf0f66f3c792308a0bc3f5e))
- **analysis:** Accept daddi and daddiu from zero as syscall number loads ([adc9bcb](https://github.com/AlexGalhardo/ps2-reforge/commit/adc9bcb75b1e7c9ff16c33830b3943b0a4efc096))
- **cli:** Print library show as the SDD-050 section 6.3 rows ([1e3a8c7](https://github.com/AlexGalhardo/ps2-reforge/commit/1e3a8c767df0401e3b26553936e1495a56d94988))
- **cli:** Print library remove as the SDD-050 section 6.3 line ([fb7498d](https://github.com/AlexGalhardo/ps2-reforge/commit/fb7498d5dc0f3a4492c478423203c12e01cbbba8))

### Changed

- The human output of `identify`, `analyze`, `library list` and `library add` follows the layouts of SDD-050 sections 6.1 to 6.3 (rows, a summary block and a table) instead of aligned JSON values; JSON output is unchanged.
- Human output writes every escaped character as `\u{hex}` (a real line feed shows as `\u{a}`) and doubles a run of backslashes before `u{` or before an escaped character, so typed text can no longer pass for an escaped character; more invisible characters are escaped.
- Human output escapes bidirectional controls, zero-width and other invisible format characters (including the byte order mark and the soft hyphen) in the same `\u{..}` form as control characters, so a hostile title or path cannot reorder a row; column widths count the escaped text.
- The human output of `library show` and `library remove` follows SDD-050 section 6.3 (rows and one summary line); JSON output is unchanged.
- `reforge --json --help` prints one JSON document; an empty image argument or a directory given as an image is `RF-DISC-001` (exit 10) with a clear message instead of an I/O error (exit 30).
- Library updates made inside jobs honour the configured lock timeout instead of always waiting 10 seconds; so does the index recovery when a data directory is opened.
- `RF-LIB-008` (exit 10): `analyze` and `build` of a library entry with no recorded image, for example after an index rebuild, ask to add the image again with `reforge library add <image>` instead of failing with `RF-DISC-001`; SDD-000 section 8.1 registers the code.
- The library index, its backup, process records and report inputs are read only as regular files of at most 8 MiB, without following links or reparse points; a linked or oversized `library.json` is moved aside and the index restored or rebuilt; an oversized report input is refused instead of truncated.
- Executable analysis treats a `SHT_NOBITS` section-name table as empty instead of reading file bytes for it.
- The index rebuild reads each game's identity and analysis files only as regular files of at most 8 MiB and never writes a migration back; a refused identity is skipped and counted, a refused analysis gives no level C2.
- A library index rebuilt from the per-game files keeps level C2 for a game whose analysis matches the recorded image and has satisfied evidence.
- Tests: the oracle privacy guard's source walk has unit tests for its error paths, bounds and links; the analysis tests state what the rejected IOP candidate test guards and pin the cut of an unterminated module name; the fake engine replaces its heartbeat marker atomically, which removes an intermittent failure of the cancellation test.
- Executable analysis also accepts `daddi` and `daddiu` from `$zero` as a syscall number load, and reports an unterminated section-name table once, at the table's index.
- `reforge_core::CoreError` is `#[non_exhaustive]`; code outside the crate must match it with a wildcard arm.
- Settings of a game that is not in the library are refused with `RF-LIB-001` instead of showing global values; `RF-CFG-003` names the settings file relative to the data directory; `config set` accepts a negative number as its value.
- **oracle:** Add the in-process fake PINE server with scripted faults ([0bac705](https://github.com/AlexGalhardo/ps2-reforge/commit/0bac705aba92ab9f4972ad8609e9ac04d5666b1e))
- **oracle:** Add property tests for the codec, diff and parsers ([eaf4556](https://github.com/AlexGalhardo/ps2-reforge/commit/eaf455615a11042960bdbc375812a7ee64f47b67))
- **oracle:** Freeze the public contract with an end-to-end test ([321b0bd](https://github.com/AlexGalhardo/ps2-reforge/commit/321b0bd66bc241ce15d8b3afb741e44403c0e2cc))
- **plans:** Integrate EPIC-014 ([245f226](https://github.com/AlexGalhardo/ps2-reforge/commit/245f226c98419ed36d7f475310a3c232c692f252))
- **plans:** Detail EPIC-009 ([26a7f49](https://github.com/AlexGalhardo/ps2-reforge/commit/26a7f497141cb15a85c49771e811203d0d995eb7))
- **plans:** Revise EPIC-009 after plan review ([cbc0dea](https://github.com/AlexGalhardo/ps2-reforge/commit/cbc0dea6b8fd5d509db9fcabd384c28b74d15de9))
- **plans:** Correct the scan scheduling rationale and counters of EPIC-009 ([1b7f24f](https://github.com/AlexGalhardo/ps2-reforge/commit/1b7f24fdc5399abb6b7791f07788d8bcb30ddae2))
- **plans:** Define the scan counters of EPIC-009 with their invariants ([814f931](https://github.com/AlexGalhardo/ps2-reforge/commit/814f931d4f68bab25ceb75b473fc247eba259a80))
- **plans:** Say where the EPIC-009 scan drops non-file names ([e10b829](https://github.com/AlexGalhardo/ps2-reforge/commit/e10b82944f14c28125d6a2c4b5ab30d15eabad8a))
- **sdds:** Add the shared definitions EPIC-009 needs ([1cc8377](https://github.com/AlexGalhardo/ps2-reforge/commit/1cc8377f47305467f761d21978f5b1c992ba210a))
- **disc:** Pin the writer policy in the modified-during-copy test ([a966a7e](https://github.com/AlexGalhardo/ps2-reforge/commit/a966a7ee04511c90285d632c2eff54435539b84c))
- **plans:** Integrate the TD-017 disc fixes ([9906398](https://github.com/AlexGalhardo/ps2-reforge/commit/9906398d18e4013ffc4c227cd26bc6d7fc7f0451))
- **analysis:** Bound hostile-input cost against a measured baseline ([ef62078](https://github.com/AlexGalhardo/ps2-reforge/commit/ef620782908437f21fc039edbc85346ebb6ee385))
- **plans:** Integrate the TD-020 analysis fixes ([1d12802](https://github.com/AlexGalhardo/ps2-reforge/commit/1d1280251a497ecf9ccd5ab11ba87d2e6d2eff34))
- **engine:** Build the launcher with an absolute bash path in two tests ([2476740](https://github.com/AlexGalhardo/ps2-reforge/commit/2476740dffe0f90249f536d2e2a8d4bcc511acf0))
- **engine:** Fix the Windows bash path literal in the launcher tests ([72df2f1](https://github.com/AlexGalhardo/ps2-reforge/commit/72df2f12bd21ed48e952aaddc9275903cb82bf42))
- **engine:** Restore the Git for Windows bash path in the launcher tests ([1c2b191](https://github.com/AlexGalhardo/ps2-reforge/commit/1c2b191da1129afd859275253b9ce35e14beb599))
- **engine:** Run cmd.exe from the system directory and fail skipped link tests under CI ([c39bd31](https://github.com/AlexGalhardo/ps2-reforge/commit/c39bd317a22a51a8e07f7c5199a776efd18c9ded))
- **engine:** Use a non-system drive in the synthetic path fixtures ([c2636e8](https://github.com/AlexGalhardo/ps2-reforge/commit/c2636e8681413fca32eea994f0f7a7cbee7364eb))
- **plans:** Integrate the TD-019 and TD-026 engine fixes ([496539c](https://github.com/AlexGalhardo/ps2-reforge/commit/496539c33fff0354d58f247f84e938d4cde20bc2))
- **oracle:** Scan every source file in the privacy guards ([cea2989](https://github.com/AlexGalhardo/ps2-reforge/commit/cea298933f7f503c958a5f0517992830cf9a5ff5))
- **oracle:** Derive the hostile-reply time limit from the deadlines ([3f6f2f4](https://github.com/AlexGalhardo/ps2-reforge/commit/3f6f2f4f7d1c995b5f1a808828ffc90345a745b1))
- **plans:** Integrate the TD-027 oracle fixes ([a2af569](https://github.com/AlexGalhardo/ps2-reforge/commit/a2af569562d474891735945e66049f2946c4af4a))
- **core:** Check the key registry against the shared definitions ([5423e1d](https://github.com/AlexGalhardo/ps2-reforge/commit/5423e1d66a40aff3763b402cbf1c49f3a03573fe))
- **core:** Pin that settings reach the engine requests ([d82f138](https://github.com/AlexGalhardo/ps2-reforge/commit/d82f1386468da3e6cde77597b55b6bf7efdba536))
- **cli:** Cover the settings flow through the dispatcher ([ffca64d](https://github.com/AlexGalhardo/ps2-reforge/commit/ffca64d6fcfbc57c8b61629867fbb69a382b5e38))
- **core:** Keep the scan listing helpers crate-private ([c776b60](https://github.com/AlexGalhardo/ps2-reforge/commit/c776b6008d0cb9e5355c3e750342fcba96de6d7e))
- **plans:** Integrate EPIC-009 ([a4915ea](https://github.com/AlexGalhardo/ps2-reforge/commit/a4915eaf8b9f7ce7d4d62955307e2e76f35191f6))
- **cli:** Choose the job result text by a typed value, not the command string ([fca25a9](https://github.com/AlexGalhardo/ps2-reforge/commit/fca25a9ee03f3e524744a3e0db06ed029c82e67a))
- **cli:** Exempt only the exact RF-DISC-003 message from the privacy scan ([1b4a7c4](https://github.com/AlexGalhardo/ps2-reforge/commit/1b4a7c4fc5fc16da6fa97b5cbd67b477b7368f83))
- **plans:** Integrate the TD-025, TD-024 and TD-028 CLI fixes ([d8932f1](https://github.com/AlexGalhardo/ps2-reforge/commit/d8932f1e777568f2149d6fa78d0a585375b50b36))
- **core:** Run the system cmd.exe for junctions and fail link skips under CI ([3803e4d](https://github.com/AlexGalhardo/ps2-reforge/commit/3803e4d0f6e08290ad5a65c63a287e9f257c94e4))
- **core:** Prove analyze holds the game lock for its write ([783d8e5](https://github.com/AlexGalhardo/ps2-reforge/commit/783d8e556b1bdd5b9051f0d39d870d7bec4ed7ba))
- **core:** Mark CoreError non-exhaustive ([b111f78](https://github.com/AlexGalhardo/ps2-reforge/commit/b111f78ad72ee742b81363c25305d84b153d5a96))
- **plans:** Integrate the TD-021 and TD-026 core fixes ([3141788](https://github.com/AlexGalhardo/ps2-reforge/commit/314178855428592ac14586b6fba3c1890000d3bb))
- **plans:** Integrate the TD-019 engine follow-up ([ac2b276](https://github.com/AlexGalhardo/ps2-reforge/commit/ac2b27694a1eebe3a707a2710cec1de6c58137c4))
- **plans:** Integrate the TD-025 human layouts ([3aab35f](https://github.com/AlexGalhardo/ps2-reforge/commit/3aab35fdac0f14b8a2aa4855b662b0e6b1b3f604))
- **core:** Add a CHD staging hook so the swap and cancel tests are deterministic ([3687940](https://github.com/AlexGalhardo/ps2-reforge/commit/3687940daaddfd5a46aa576019da69d7ee80bdef))
- **plans:** Integrate the TD-021 lock timeout and CHD seam ([9d288df](https://github.com/AlexGalhardo/ps2-reforge/commit/9d288dff28082b6778e0ec982a94fc819dc06cad))
- **oracle:** Build the bad snapshot fixture from a real header and assert the error kinds ([aa7632d](https://github.com/AlexGalhardo/ps2-reforge/commit/aa7632dccf2c7fdabb69563486f6d8326aeda1b6))
- **oracle:** Fail the guard walk on read errors and symlinks and compare it with lib.rs modules ([dfcac09](https://github.com/AlexGalhardo/ps2-reforge/commit/dfcac09560d7a2627fab195b46731f194dc129df))
- **plans:** Integrate the TD-027 review residuals ([9e109d2](https://github.com/AlexGalhardo/ps2-reforge/commit/9e109d2fc64d42ed07a61317c35f266dd5929684))
- **analysis:** Tighten the hostile time bound to 5x baseline plus 1 s ([36433c0](https://github.com/AlexGalhardo/ps2-reforge/commit/36433c0addef62c0b00d18a726de3e4ce1767e4e))
- **plans:** Integrate the TD-020 review residuals ([8f9bb72](https://github.com/AlexGalhardo/ps2-reforge/commit/8f9bb72b7daf4c499df5324ed46f725455dcf7e2))
- **cli:** Assert one document, no job and no path for refused images ([bf6a17e](https://github.com/AlexGalhardo/ps2-reforge/commit/bf6a17e1b784aeec59a2b34e08bf7489bf22a142))
- **cli:** Fix the escaped expectations of the show and remove unit test ([5c1153d](https://github.com/AlexGalhardo/ps2-reforge/commit/5c1153d16df6fc51b5a4ab4bd3d6bfef45336a65))
- **plans:** Integrate the TD-025 show and remove layouts ([477987c](https://github.com/AlexGalhardo/ps2-reforge/commit/477987c22f39599a91ea7d6351c60c6e764e65ee))
- **plans:** Integrate the TD-029 scrubber residuals and register TD-030 ([4d9dd39](https://github.com/AlexGalhardo/ps2-reforge/commit/4d9dd395d51a773c558770599950fb567fff07b0))
- **plans:** Integrate the core start-up lock timeout and index rebuild level ([ce65070](https://github.com/AlexGalhardo/ps2-reforge/commit/ce650703a0d19229971c43330d1701986d6f513a))
- **plans:** Integrate the TD-025 format character escaping ([04962a5](https://github.com/AlexGalhardo/ps2-reforge/commit/04962a56d34e161ad7363d159b021633965cd993))
- **oracle:** Cover the privacy-guard source walk's error paths and bounds ([74e9d28](https://github.com/AlexGalhardo/ps2-reforge/commit/74e9d289230fd67b2035d33386816c4a7a441bc9))
- **analysis:** State what the rejected IOP candidates test guards ([56d756b](https://github.com/AlexGalhardo/ps2-reforge/commit/56d756b17c2c575d78f0445934e6e954732210f5))
- **analysis:** Cap an unterminated kilobyte IOP module name ([99a9720](https://github.com/AlexGalhardo/ps2-reforge/commit/99a97206325b083db2bf5d4ac9e5627609d9c4a1))
- **analysis:** Document empty and NOBITS section name tables ([f4ab382](https://github.com/AlexGalhardo/ps2-reforge/commit/f4ab3829d50054d056d62181ad25a7ceb7adf719))
- **plans:** Integrate the TD-020, TD-025, TD-027 and TD-030 residual batches ([95e996e](https://github.com/AlexGalhardo/ps2-reforge/commit/95e996e98a61884eeeb24199177828292a470a59))
- **analysis:** Cap an unterminated IOP name of max_name_len + 1 bytes ([220564f](https://github.com/AlexGalhardo/ps2-reforge/commit/220564fffd7a3337fb19d7c15bdd8a78aa686062))
- **plans:** Integrate the TD-020 NOBITS, TD-025 bounded reads and escaping batches ([ea7073d](https://github.com/AlexGalhardo/ps2-reforge/commit/ea7073d074e0180a3d7bead1a687c6debe91fd37))
- **engine:** Retry the fake heartbeat write before reporting failure ([d84e66a](https://github.com/AlexGalhardo/ps2-reforge/commit/d84e66afaf7a1ed19c31bd3c4eb9252353d3feea))
- **plans:** Integrate the TD-027 reparse points and TD-029 scrubber forms ([3921848](https://github.com/AlexGalhardo/ps2-reforge/commit/39218486d86e0c807dea93a849c5d2b51497a221))
- **core:** Size the over-cap read fixtures one byte past the cap ([d13ca65](https://github.com/AlexGalhardo/ps2-reforge/commit/d13ca651fb0fa5f85606eaaf719a4ddb626d60fa))
- **plans:** Integrate D-036 and register TD-031 ([b93a8a0](https://github.com/AlexGalhardo/ps2-reforge/commit/b93a8a0ded210a2a4148ec2c9f6ed4b2faf2861b))

### Fixed

- Settings (EPIC-009, library and CLI parts): `reforge config unset` resets a stored value, `reforge library scan` adds the disc images found in `paths.library_dirs` as a job of kind `scan` (bounded, never relocates an existing entry, refuses links and network or NT-namespace paths), the public key registry (`KeyInfo`, `registry()`) is checked against the shared definitions, `ui.theme` accepts `high-contrast`, and `run` refuses a graphics backend the platform cannot use with `RF-CFG-002`.
- TD-027 (oracle): snapshot files use the `RFSNAP2` format, which records the checkpoint name and is checked against the requested checkpoint; `RFSNAP1` files are refused with a message asking for regeneration.
- The engine's curl failure scrubber also ends a URL before a path after `*`, a backtick, `!` and an unopened `]` or `}`, removes a UNC path inside a URL and `\Users/alice/x` and `\Data$\alice` forms; a failure to create its scratch directory is reported as an I/O error (`RF-IO-003` on a full disk) instead of a transfer error.
- The oracle privacy guard's source walk refuses any Windows reparse point.
- The engine's curl failure scrubber also removes root-relative Windows paths (`\Data\x`) and paths joined to a URL by a closing bracket, `<`, `>`, `+`, `:` or `@`, bounds its own input per line, and the curl scratch directory is created exclusively under a unique name.
- The engine's curl failure scrubber also removes paths glued to punctuation, bracketed path components and paths in URL queries, works per line within 2 KiB, and the tar scratch directory is created exclusively; `reforge-disc` and `reforge-engine` share one list of Windows device names.
- TD-019 and TD-026 (engine): archive members named like Windows devices with superscript digits or padded stems are refused, the tar scratch directory no longer sits inside the extraction destination, and curl failure messages drop any remaining absolute path and are capped at 8 lines and 2 KiB.
- TD-020: `reforge-analysis` rejects a section-name table that does not end with NUL (`RF-ELF-004`) and accepts `addi` from `$zero` as a syscall number load; the hostile-input tests no longer depend on a fixed wall-clock limit.
- TD-017: `reforge-disc` clamps caller-supplied byte-size limits to hard ceilings before parsing, and skips Windows reserved device names (`CON`, `NUL`, `COM1` and similar) in directory listings on every platform.
- **oracle:** Issue naturally aligned reads in read_block ([4e361b7](https://github.com/AlexGalhardo/ps2-reforge/commit/4e361b7064135569b25d817488c08c7d24dd4562))
- **oracle:** Keep raw protocol writes out of the public API ([a775c98](https://github.com/AlexGalhardo/ps2-reforge/commit/a775c98d4e36bf6e87e0a7ffe9a16165d835d778))
- **oracle:** Report runs omitted by the diff cap ([9239852](https://github.com/AlexGalhardo/ps2-reforge/commit/9239852c846fd3e037b4e9b3a456801f9a13d4db))
- **oracle:** Validate checkpoints when the harness runs ([f4508b5](https://github.com/AlexGalhardo/ps2-reforge/commit/f4508b504ba6e7a4e75eb6c634eed9859d41a652))
- **oracle:** Run the test-support tests under the plain workspace commands ([6789e1d](https://github.com/AlexGalhardo/ps2-reforge/commit/6789e1dd410b58924a73d4a26f5348bd54ba805e))
- **disc:** Clamp byte-size limits to hard ceilings before parsing ([ceacb97](https://github.com/AlexGalhardo/ps2-reforge/commit/ceacb97e2fa44050bfb9fd8d69479aba084ad0d3))
- **disc:** Skip Windows reserved device names in directory listings ([a37d6f0](https://github.com/AlexGalhardo/ps2-reforge/commit/a37d6f0d69a1652b9fc63aa9d96e406f8533e7cc))
- **analysis:** Reject a section name table whose last byte is not NUL ([77bc070](https://github.com/AlexGalhardo/ps2-reforge/commit/77bc0708a8356074913b97140cf98dd0ec1dce6c))
- **analysis:** Accept addi from zero as a syscall number load ([5f933e3](https://github.com/AlexGalhardo/ps2-reforge/commit/5f933e306ee4f5fef810b830292071f7e8d75bc4))
- **engine:** Refuse superscript-digit and space-padded Windows device names in archives ([4e06fd4](https://github.com/AlexGalhardo/ps2-reforge/commit/4e06fd4d83cce03c1dfaa0a44d4a5d59246b2f7e))
- **engine:** Keep the tar scratch directory outside the extraction destination ([e2d3c2a](https://github.com/AlexGalhardo/ps2-reforge/commit/e2d3c2a9dd621f605f0c4d2b2e7c00b2a61205fc))
- **engine:** Scrub leftover absolute paths from curl failures and cap the detail ([ec621fb](https://github.com/AlexGalhardo/ps2-reforge/commit/ec621fb51cb2140adfc46b3e6ecfa9dd7850f620))
- **core:** Refuse settings of a game that is not in the library ([b420229](https://github.com/AlexGalhardo/ps2-reforge/commit/b4202295e3a8d0b7ba986b3ee24573191d092137))
- **core:** Name the settings file in RF-CFG-003 ([7a0ea3b](https://github.com/AlexGalhardo/ps2-reforge/commit/7a0ea3b2cacb5cadd1a36df0be9b0660e313b3e5))
- **cli:** Let config set take a negative number as its value ([6749035](https://github.com/AlexGalhardo/ps2-reforge/commit/6749035685254ed2815548ae00c4b1acfec47d17))
- **cli:** Print --help as one JSON document in JSON mode ([67e1135](https://github.com/AlexGalhardo/ps2-reforge/commit/67e113541d1ccf862bb939647ba0d814f9300c3b))
- **cli:** Report an empty or directory image argument as RF-DISC-001 ([e4e179b](https://github.com/AlexGalhardo/ps2-reforge/commit/e4e179bc4e9d8ef4845a0809c7c0f3ca7ab19b95))
- **engine:** Scrub host paths glued to punctuation and keep neighbouring diagnostics ([da30993](https://github.com/AlexGalhardo/ps2-reforge/commit/da30993233654ffdb97602d2fd8943a15eea1190))
- **engine:** Create the tar scratch exclusively and refuse a destination without a parent ([e35f3f6](https://github.com/AlexGalhardo/ps2-reforge/commit/e35f3f61322bf960daa87f38d9d39f2551b7aba2))
- **engine:** One Windows device-name list in engine and disc, with a parity table test ([7b8000a](https://github.com/AlexGalhardo/ps2-reforge/commit/7b8000a3c816dcd7f6f868e9a79c14c04ad31499))
- **engine:** Keep bracketed path components, scrub paths in URL queries, bound the scrub per line ([68fad9f](https://github.com/AlexGalhardo/ps2-reforge/commit/68fad9fd0c1e6b3a9bce8475088921defe231076))
- **core:** Give the job library store the configured lock timeout ([52abc06](https://github.com/AlexGalhardo/ps2-reforge/commit/52abc06ae97ea2fe85ce9dfec9190c96ebbea3e0))
- **analysis:** Check the section name table terminator once and test the long-name scenario ([397dbb2](https://github.com/AlexGalhardo/ps2-reforge/commit/397dbb253eda83f190a6e261045e1a7768da8764))
- **engine:** Scrub root-relative Windows paths with one backslash ([3ef3c54](https://github.com/AlexGalhardo/ps2-reforge/commit/3ef3c5450f6b4dd0d854496bd2a383705617baa8))
- **engine:** End a URL at a joiner before a path and leave URL mode after a query token ([50ae6ce](https://github.com/AlexGalhardo/ps2-reforge/commit/50ae6ce02cce5b62e3f3fd3c28ba91c85d25af5c))
- **engine:** Bound the path scrubber's own input per line ([3aa4c08](https://github.com/AlexGalhardo/ps2-reforge/commit/3aa4c08ab1a0f10c80b423dbd83e99a566abf606))
- **engine:** Create the curl scratch exclusively under a unique name ([e45f06c](https://github.com/AlexGalhardo/ps2-reforge/commit/e45f06c68981de8f41c66ef77f808c421f2dba67))
- **core:** Honour the configured lock timeout in the start-up index recovery ([91832ed](https://github.com/AlexGalhardo/ps2-reforge/commit/91832ed70ac794218d19693752c5675ff19e4168))
- **core:** Derive C2 for rebuilt index entries from a matching analysis ([8b25b4e](https://github.com/AlexGalhardo/ps2-reforge/commit/8b25b4e3b513516cb2f3995d394d76f21e3e373b))
- **cli:** Escape bidi and invisible format characters in human output ([4fb06f9](https://github.com/AlexGalhardo/ps2-reforge/commit/4fb06f985dceb5bf68680ac39224307b0235eed7))
- **engine:** Replace the fake heartbeat marker atomically ([e406df0](https://github.com/AlexGalhardo/ps2-reforge/commit/e406df08e5a97af9257d472dbf0f88d4b2e55020))
- **core:** Read identity and analysis bounded and read-only during index rebuild ([cce8372](https://github.com/AlexGalhardo/ps2-reforge/commit/cce83729ceb2804e7c9eb9ad034707370ee24921))
- **analysis:** Treat a NOBITS section name table as empty ([96bd9d6](https://github.com/AlexGalhardo/ps2-reforge/commit/96bd9d64700f1900aaf4ad55b6135574aa8ed954))
- **core:** Check the opened handle in the bounded read and count broken identity links ([96d8c81](https://github.com/AlexGalhardo/ps2-reforge/commit/96d8c81a8e5f9dd1d70533695a4b01062639e572))
- **core:** Read stored index, backup, identity and pid files through the bounded helper ([d125278](https://github.com/AlexGalhardo/ps2-reforge/commit/d125278c22efd3b475b7cfd974762b3652a3f697))
- **cli:** Escape residual invisible characters and disambiguate typed escapes ([1308c3e](https://github.com/AlexGalhardo/ps2-reforge/commit/1308c3eeb6011b894dd046a9c3032b1206bc86f4))
- **cli:** Make sanitize injective over backslash runs and escape LF uniformly ([30524f9](https://github.com/AlexGalhardo/ps2-reforge/commit/30524f963e9d9bb85d50f15637bbec105284718e))
- **oracle:** Refuse any Windows reparse point in the privacy-guard source walk ([66dbfbc](https://github.com/AlexGalhardo/ps2-reforge/commit/66dbfbc8aff3b175527821f3bba3d5af955bcbbe))
- **engine:** Scrub more URL ends, UNC in URLs and root-relative forms; keep scratch I/O errors ([9c60cbc](https://github.com/AlexGalhardo/ps2-reforge/commit/9c60cbc9c8fa287788b9d6fb827f504db48c6da3))
- **core:** Report an entry with no recorded image as RF-LIB-008 instead of RF-DISC-001 ([b8dd232](https://github.com/AlexGalhardo/ps2-reforge/commit/b8dd2320057b7a053e31a5b731ad169e79312c89))

## [0.2.0] - 2026-11-28

### Added

- `reforge-analysis` executable analysis (EPIC-003): bounded ELF32 parsing of the boot program with segment, overlap and size checks, R5900 instruction classification and statistics, syscall stub detection, IOP module inventory with SHA-256 fingerprints, VU microcode candidates, `analyze_boot_executable` with limits, cancellation and warnings, the SDD-020 `analysis.json` blocks with a privacy test that keeps code bytes out, and linear-time defences against hostile inputs (bounded name scans, executable segments sharing file bytes rejected, distinct call targets in bounded memory). Adds `sha2`, `serde` and `serde_json` to the crate (exact pins).
- `reforge-core` orchestration (EPIC-007 delivery 2): `identify`, `library_add` and `analyze` over the disc and analysis crates with a hash cache and `analysis.json`; the engine service (`engine_status`, `engine_prepare`, `engine_verify`) and the `build` job with a private read-only disc copy verified against the recorded image hash from the exported bytes, the per-game and engine locks, and the build manifest read back; the `run` job with `runs.jsonl`; start-up recovery of interrupted jobs (game state restored, stale presence and cancel markers cleared, survivors terminated on Linux only when their boot-scoped start token matches). Lower-crate error codes pass through unchanged as `CoreError::Lower`.
- `reforge` commands wired to the core (EPIC-005 delivery 2, first part): `identify`, `analyze` (admitting an image path first), `library add|list|show|remove`, `engine status|prepare|verify`, `build`, `run`, `config` and `doctor` stream the core's events as JSON Lines or human text and exit with the codes of the shared definitions; usage errors are reported before the data directory is created. `report` still answers with the interim `RF-CLI-001` marker.
- `reforge-core` compatibility report (EPIC-006): levels C1 to C9 as evidence-backed records (C1 to C3 measured from identity, analysis and build; C4 to C9 only from attested evidence validated against the level table), cumulative evaluation that names the first failing level, `Core::report` and `Core::attest`, `compat-report.json` with a deterministic Markdown rendering built from an allow-list (no host paths, hashes or names of the user or machine), and the game-state transitions a report causes. An emulator fallback never counts as a static recompilation.
- `reforge report` wired to the core and the interim not-wired backend removed (EPIC-005 delivery 2): every command now reaches the core. The command line is covered by an exit-code matrix cross-checked against the SDD-000 registry, an end-to-end slice on the fake engine, golden outputs in both modes and a privacy scan of every output.
- SDD-000 section 8.3 registers the analysis warning codes `RF-ELF-W01` to `RF-ELF-W06`.
- **analysis:** Add error codes, limits and bounds-checked reader ([4ee9290](https://github.com/AlexGalhardo/ps2-reforge/commit/4ee929032beb93dcfebc474f93039ee0e74b0165))
- **analysis:** Parse ELF segments and sections with bounds checks ([ece567a](https://github.com/AlexGalhardo/ps2-reforge/commit/ece567a26ff8049d4ef0906e2e1aff7adfeb5fd9))
- **analysis:** Classify R5900 instruction words into coarse classes ([ff5083e](https://github.com/AlexGalhardo/ps2-reforge/commit/ff5083e087d3d0da54839d6728e9168886a2a062))
- **analysis:** Sweep executable ranges into instruction statistics ([4b8a30b](https://github.com/AlexGalhardo/ps2-reforge/commit/4b8a30bd064250ec0724bdf2331ffe34d48355f3))
- **analysis:** Detect kernel-call stubs during the sweep ([54d935b](https://github.com/AlexGalhardo/ps2-reforge/commit/54d935b3372c92e32e0e3e5aea9a34e421169b7c))
- **analysis:** Inspect IOP modules and add IopModuleBuilder ([010c97d](https://github.com/AlexGalhardo/ps2-reforge/commit/010c97db6f249ffd2f2f4fc2a047e318c55d6980))
- **analysis:** Scan embedded IOP modules and fingerprint them with SHA-256 ([19fd473](https://github.com/AlexGalhardo/ps2-reforge/commit/19fd4734ba10907c8d7f1b5d9fd99d7b657dde4b))
- **analysis:** Report candidate vector-unit microcode regions ([a2b83b7](https://github.com/AlexGalhardo/ps2-reforge/commit/a2b83b771cf0ab57e92fd9b25a46f4af50c6af75))
- **analysis:** Assemble analyze_boot_executable with C2 evidence ([7aa8a3f](https://github.com/AlexGalhardo/ps2-reforge/commit/7aa8a3f563e5dc6198be46eb381c7fbcbc032749))
- **analysis:** Serialise the analysis to the SDD-020 JSON blocks ([d309a94](https://github.com/AlexGalhardo/ps2-reforge/commit/d309a940aaa4df16185ceb0666368f19338f117d))
- **core:** Identify, admit and analyze library games ([7cfaef0](https://github.com/AlexGalhardo/ps2-reforge/commit/7cfaef057ae800ac03a4f1a60944d6e60932d996))
- **core:** Add the engine service and the build job ([e38f4ea](https://github.com/AlexGalhardo/ps2-reforge/commit/e38f4eaf86604f39c1ddefb3bdf25e2a9060597d))
- **core:** Add the run job and recovery of orphaned jobs ([abc8127](https://github.com/AlexGalhardo/ps2-reforge/commit/abc8127d4b1b48e2dd63c29f4fd8d66e8e38b8f0))
- **cli:** Wire identify, analyze, library, config and doctor to the core ([6d48f60](https://github.com/AlexGalhardo/ps2-reforge/commit/6d48f6071618da2ebca0eb60727909bfc53a7d3c))
- **cli:** Wire engine, build, run to the core with event streaming ([fd43cd4](https://github.com/AlexGalhardo/ps2-reforge/commit/fd43cd4be0e2697ccf410f686d6752cb6b7637d1))
- **core:** Add compatibility report types ([b308af5](https://github.com/AlexGalhardo/ps2-reforge/commit/b308af5cf465adb9e5d77955c3fed4d95a858ea3))
- **core:** Add the compatibility evidence store ([54d48ae](https://github.com/AlexGalhardo/ps2-reforge/commit/54d48ae93cb35a3d64218f641e69d28091853d49))
- **core:** Evaluate the measured levels C1 to C3 ([4a1c7fc](https://github.com/AlexGalhardo/ps2-reforge/commit/4a1c7fc5f7ea1455f911579c951f54960690fd70))
- **core:** Validate attested levels C4 to C9 ([5a3bd2b](https://github.com/AlexGalhardo/ps2-reforge/commit/5a3bd2b01cca894015e5c5d7f5796872c800ba2b))
- **core:** Add the cumulative level evaluation ([a360aa3](https://github.com/AlexGalhardo/ps2-reforge/commit/a360aa348a4cb101966448724a148ffe79c37f1f))
- **core:** Map report levels to game-state events ([5671c87](https://github.com/AlexGalhardo/ps2-reforge/commit/5671c87385c2e89e7c99f21b8d1d6bd166924fd1))
- **core:** Render the compatibility report as Markdown ([2bb2650](https://github.com/AlexGalhardo/ps2-reforge/commit/2bb2650b03eed38e8adff7a4b283110a7662088c))
- **core:** Build reports from an allow-list and test privacy ([7910d7d](https://github.com/AlexGalhardo/ps2-reforge/commit/7910d7d290f2ee3125d51070b9037e6350d15da5))
- **core:** Add Core::report and Core::attest ([d5f71ea](https://github.com/AlexGalhardo/ps2-reforge/commit/d5f71eaba2be1f67aa497445a9fa113354a0a49c))
- **cli:** Wire report and remove the interim not-wired backend ([c0505be](https://github.com/AlexGalhardo/ps2-reforge/commit/c0505be86b092848597ce85e43f541c5a7bc01f6))

### Changed

- `engine verify` with a hash mismatch now fails the job with `RF-ENGINE-002` and exit 20 instead of finishing as succeeded with `ok: false`.
- **analysis:** Add test-support ElfBuilder and instruction encoders ([e1014d7](https://github.com/AlexGalhardo/ps2-reforge/commit/e1014d7b34addb2a4b27503f5c177d429ef73dea))
- **analysis:** Add schema privacy test for the serialised output ([a6230a5](https://github.com/AlexGalhardo/ps2-reforge/commit/a6230a5a0a5468fc9efdc2ab6d363a7cd0756ec9))
- **analysis:** Add hostile-input matrix and limit boundary tests ([f9713d6](https://github.com/AlexGalhardo/ps2-reforge/commit/f9713d6abd619f3f916f0e3980f463887f730d24))
- **analysis:** Add property tests for totality, bounds and additivity ([a758140](https://github.com/AlexGalhardo/ps2-reforge/commit/a7581403d58f40c9fc7c5b9db334e110f0c50146))
- **analysis:** Freeze the public contract with docs and a contract test ([8d90aff](https://github.com/AlexGalhardo/ps2-reforge/commit/8d90aff49928480f61219b0992cad2b42e3fa2b6))
- **analysis:** Run integration tests under the workspace test command ([25b8093](https://github.com/AlexGalhardo/ps2-reforge/commit/25b8093bab20b69a41917d589fb908e6070274ca))
- **analysis:** Count distinct call targets in bounded memory ([882d185](https://github.com/AlexGalhardo/ps2-reforge/commit/882d185b110508ccf36675eae0f490e2850c8a28))
- **plans:** Integrate EPIC-003 ([e12fa76](https://github.com/AlexGalhardo/ps2-reforge/commit/e12fa763bb799d00a61fd4aeddb4dba6d791e0a4))
- **core:** Check build manifests in the engine's own shape ([d8b8ab0](https://github.com/AlexGalhardo/ps2-reforge/commit/d8b8ab08e64180fe3a4f9397f2ca2717d9802d4e))
- **core:** Assert settle runs once on announce and spawn failure ([0941c2b](https://github.com/AlexGalhardo/ps2-reforge/commit/0941c2bf3e7462e7958cf9eae3516ff776025e79))
- **plans:** Integrate EPIC-007 delivery 2 ([b7a090f](https://github.com/AlexGalhardo/ps2-reforge/commit/b7a090f0722874fdb9aa0649ebdd9e9dc83df1c0))
- **cli:** Name the offline precedence test after what it checks ([0d4951f](https://github.com/AlexGalhardo/ps2-reforge/commit/0d4951f3dd557c409ef0ded1392ba90f995c45cf))
- **cli:** Cover analyze admission and a failed engine verify ([194155c](https://github.com/AlexGalhardo/ps2-reforge/commit/194155cc4f2a6a722226ee99bee1d36409814e4d))
- **cli:** Drop the crate-wide lint expectation ([87525fb](https://github.com/AlexGalhardo/ps2-reforge/commit/87525fb73e5dff51b5fc126699b19b5127ceafa1))
- **plans:** Integrate EPIC-005 delivery 2 first part ([924c29a](https://github.com/AlexGalhardo/ps2-reforge/commit/924c29a4c0375e9986c69469a273c39caa2893bf))
- **bugs:** Record BUG-002 core test suite hang under load ([5341822](https://github.com/AlexGalhardo/ps2-reforge/commit/5341822fb5d4c6fc16d769e34cef3a21820507c3))
- **core:** Freeze the report contract and document it ([3c81599](https://github.com/AlexGalhardo/ps2-reforge/commit/3c815999327e78668da254cbe27df2600a9a0497))
- **core:** Wait for the terminal report event instead of a fixed gap ([585dbe4](https://github.com/AlexGalhardo/ps2-reforge/commit/585dbe473dd2a79f544a695bfaa893bbe959225c))
- **core:** Never pass a golden test while blessing ([e946358](https://github.com/AlexGalhardo/ps2-reforge/commit/e946358627a0d79655937a15fdb1450db2320c86))
- **core:** Pin the report outcome for an experimental game reaching C6 ([ab4f290](https://github.com/AlexGalhardo/ps2-reforge/commit/ab4f290ed2a98770f1a16581fe11f2fb2e7394f0))
- **core:** Note the report write order and crash recovery ([c5fdf75](https://github.com/AlexGalhardo/ps2-reforge/commit/c5fdf75f22d686348a41c01ecb91ff462e35c7ed))
- **plans:** Integrate EPIC-006 ([feaf411](https://github.com/AlexGalhardo/ps2-reforge/commit/feaf411d3b9c2a2bbd591573bc3ecdfbaea5d512))
- **bugs:** Mark BUG-002 fixed ([60c8445](https://github.com/AlexGalhardo/ps2-reforge/commit/60c844555d0960cceca659f9237781a0b1d5a237))
- **cli:** Add the exit-code matrix, the fake-engine slice, goldens and the privacy scan ([eea6ea5](https://github.com/AlexGalhardo/ps2-reforge/commit/eea6ea54eb45cfd75258bf9a4b7f8d02625f8b6e))
- **cli:** Drop the verify mismatch special case ([44fc9f0](https://github.com/AlexGalhardo/ps2-reforge/commit/44fc9f0d950a367782e2b318639cd528f0158b20))
- **cli:** Pin exact codes for exits 30 and 40, scan failures, cross-check SDD ([629fee5](https://github.com/AlexGalhardo/ps2-reforge/commit/629fee55d2471c9d9c879bd742e762218a3eefcf))
- **plans:** Integrate EPIC-005 ([90f4c4a](https://github.com/AlexGalhardo/ps2-reforge/commit/90f4c4a559f44344a8f8c357b4b76ba493a9fdfd))
- **bugs:** Record BUG-003 to BUG-007 from the release security review ([34216e9](https://github.com/AlexGalhardo/ps2-reforge/commit/34216e9a7bf5b513d42f74a1e12bc5db33010fd7))
- **bugs:** Record BUG-008 to BUG-013 and reconcile SDDs after the QA campaign ([5e65967](https://github.com/AlexGalhardo/ps2-reforge/commit/5e65967d60c8199bda54687d748adde555ebedba))
- **bugs:** Mark BUG-003, BUG-004, BUG-007 fixed and the CHD bound of TD-021 resolved ([5878342](https://github.com/AlexGalhardo/ps2-reforge/commit/587834204b739da6a08914c1d23a319efe1018bf))
- **bugs:** Record the BUG-005 fix and regression tests ([dafc2e4](https://github.com/AlexGalhardo/ps2-reforge/commit/dafc2e409b254ad4ec2c67fa7b20b6c3870071ae))
- **bugs:** Mark BUG-013 fixed ([6b2288b](https://github.com/AlexGalhardo/ps2-reforge/commit/6b2288bbd61f57c11209aea93a605a4eca8fdfcb))
- **plans:** Integrate the R2 fixes for BUG-003, BUG-004, BUG-005, BUG-007 and BUG-013 ([dd120f3](https://github.com/AlexGalhardo/ps2-reforge/commit/dd120f3a8576d8b8102b26da7a42558be2e2660a))
- **bugs:** Mark BUG-006, BUG-008 and BUG-009 fixed ([81a0c2b](https://github.com/AlexGalhardo/ps2-reforge/commit/81a0c2b963ec0e3bcd29fc5297f4bfac28ea6389))
- **bugs:** Record the BUG-009 review follow-up ([2a1c9dc](https://github.com/AlexGalhardo/ps2-reforge/commit/2a1c9dcfc169174b798eb98766de168b473dde96))
- **plans:** Integrate the R2 CLI fixes for BUG-006, BUG-008 and BUG-009 ([533d748](https://github.com/AlexGalhardo/ps2-reforge/commit/533d748fc0f88cf8f9753342bd7f45d479956f21))
- **core:** Prove build, run and verify honour network.allow_toolchain_download ([f554456](https://github.com/AlexGalhardo/ps2-reforge/commit/f554456c48877fac14b8a72ef347b0df495dd5da))
- **bugs:** Record the fixes for BUG-010, BUG-011 and BUG-012 ([8b8669e](https://github.com/AlexGalhardo/ps2-reforge/commit/8b8669e9323664b26e24f9d23ef78523f1de9127))
- **bugs:** Record the review follow-up for BUG-010 and BUG-011 ([f9efde9](https://github.com/AlexGalhardo/ps2-reforge/commit/f9efde9b09639dbcf153fbdc76e26d8f89a9c925))
- **bugs:** Record the CLI wiring for BUG-010 and BUG-012 ([8ef2770](https://github.com/AlexGalhardo/ps2-reforge/commit/8ef2770a9a814d746da2895ed8ca3a6bb8f9c3f6))
- **plans:** Integrate the R2 fixes for BUG-010, BUG-011 and BUG-012 ([f09436f](https://github.com/AlexGalhardo/ps2-reforge/commit/f09436f2eea0e55ce512026ded1384d91d741314))

### Fixed

- BUG-003: `network.allow_toolchain_download = false` now blocks engine downloads with `RF-NET-001` (exit 50); before, only `--offline` and `REFORGE_OFFLINE` did. A corrupt configuration file now also fails `engine prepare`, `engine verify`, `build` and `run`.
- BUG-004: a symlink or junction planted in place of a fixed data-directory subdirectory is refused with `RF-IO-004` instead of being followed out of the tree; the data-directory root itself may still be a link.
- BUG-005: engine error messages no longer carry absolute host paths (build output refusals, curl failures, process start and termination errors).
- BUG-007: the test-only `lock_holder` helper is built only with the `test-support` feature, so release builds and `cargo install` no longer produce it.
- BUG-013: `SYSTEM.CNF` `VER` is kept only as short printable ASCII and `VMODE` only as `NTSC` or `PAL`; other values are recorded as absent instead of being stored raw.
- BUG-006: a command-line argument that is not valid Unicode is a usage error (`RF-CFG-004`, exit 2) instead of a panic.
- BUG-008: an empty `--data-dir` value is a usage error instead of turning the working directory into the data directory.
- BUG-009: for `analyze`, an existing file named like a `GameId` now wins over the library game, and the output says which reading was used.
- BUG-010: `doctor` now checks per-game `settings.toml` files and the `analysis.json` version, and runs on a readable but unwritable data directory, reporting `data-dir-writable` as failed (exit 1) instead of aborting with exit 30. A layout problem in the data directory (a link or a file in place of a fixed directory) keeps its own code instead of `RF-IO-006`.
- BUG-011: `analyze` refuses to replace a newer `analysis.json` (`RF-LIB-003`) and leaves it untouched; the version check and the write now happen under the game lock.
- BUG-012: an empty `REFORGE_OFFLINE` counts as unset, and offline mode from the variable is reported with source `env`.
- The CHD private copy is bounded to the size seen when the image was opened and refuses a file that grows, shrinks or is not a regular file (`RF-LIB-007`).
- BUG-002: a `reforge-core` stress test could turn a failure into an endless hang under heavy load; every wait in the core tests now has a deadline that fails with context, and the test-only shortened presence-lock wait is gone.
- **analysis:** Reject overlapping loadable segments ([e563a27](https://github.com/AlexGalhardo/ps2-reforge/commit/e563a272268b4b3f5135e805a2369648889828cb))
- **analysis:** Name the exceeded limit for skipped IOP modules ([0b573ca](https://github.com/AlexGalhardo/ps2-reforge/commit/0b573cae84c575854da422d8b87dabfbf0ec8981))
- **analysis:** Require an executable ELF type for boot evidence ([09ba5cd](https://github.com/AlexGalhardo/ps2-reforge/commit/09ba5cd7a1f54e433fd9d9d1f9aea842bd412f11))
- **analysis:** Require an aligned entry point ([6cc8b63](https://github.com/AlexGalhardo/ps2-reforge/commit/6cc8b6349c74829e2e96db79e987f13f886ad44a))
- **analysis:** Bound section and module name scans ([c6156ca](https://github.com/AlexGalhardo/ps2-reforge/commit/c6156ca8d697e4370e34eabf06654d89d1afeadf))
- **analysis:** Reject executable segments that share file bytes ([6b283db](https://github.com/AlexGalhardo/ps2-reforge/commit/6b283db503c2703bec2ffa4309947947c559e521))
- **engine:** Reject drive prefixes in the built executable path on Unix ([5aebb8d](https://github.com/AlexGalhardo/ps2-reforge/commit/5aebb8d0f37ccd325a1a8c7b14a4c654b3c6ca4a))
- **core:** Return cancelled analyses to imported ([7cfd15c](https://github.com/AlexGalhardo/ps2-reforge/commit/7cfd15c2adead2cc8be79325bfe1ca4129199b2b))
- **core:** Return interrupted analyses to imported ([b3e1303](https://github.com/AlexGalhardo/ps2-reforge/commit/b3e1303f1d64cc1ebc8186f07f5f9345bfcdfcb8))
- **core:** Serialise job presence with orphan recovery ([18089b1](https://github.com/AlexGalhardo/ps2-reforge/commit/18089b1a30de3162770bb3bddee6a8d9ee52b388))
- **core:** Verify the private disc copy against the recorded hash ([7a7290c](https://github.com/AlexGalhardo/ps2-reforge/commit/7a7290c6cfb4180da1709ff1549928d07b0c3b94))
- **core:** Harden sealed-copy removal, manifest path, log reads and run records ([4349eff](https://github.com/AlexGalhardo/ps2-reforge/commit/4349eff0632ea08477caaaae7c0e61f72a19e91a))
- **core:** Verify CHD bytes through a private copy before export ([9ba27ad](https://github.com/AlexGalhardo/ps2-reforge/commit/9ba27add10e43b3f3af47ab67707db837ae55c58))
- **core:** Undo only what announce created ([d4e92cc](https://github.com/AlexGalhardo/ps2-reforge/commit/d4e92ccb089ed06ad0f82583c1bee3da1afad800))
- **cli:** Validate usage before opening the data directory ([68f20a5](https://github.com/AlexGalhardo/ps2-reforge/commit/68f20a5e18f0b6c773acd7ccba47dc50a557a8bc))
- **core:** Stop the recovery stress test from spinning forever after a failed assertion ([0da2445](https://github.com/AlexGalhardo/ps2-reforge/commit/0da2445a28ccab8ff9f95825c99ca6b79dbb4a09))
- **core:** Bound every wait in the core tests ([5975a4f](https://github.com/AlexGalhardo/ps2-reforge/commit/5975a4f3a9fb78438834bd29c86bab4a13074cfd))
- **core:** Fail engine verification on a hash mismatch ([eb9825b](https://github.com/AlexGalhardo/ps2-reforge/commit/eb9825b267cdd4e91a983a475ac11eef3a7622e7))
- **core:** Honour network.allow_toolchain_download when the engine prepares ([a8800ca](https://github.com/AlexGalhardo/ps2-reforge/commit/a8800cabfdd8b47007c3d0c607edad604cb8c14d))
- **core:** Refuse links in place of the fixed data directories ([fa57281](https://github.com/AlexGalhardo/ps2-reforge/commit/fa57281aeb131dbc5ef3abba83a9f76294505d42))
- **core:** Build the lock_holder helper only with test-support ([bcd03d3](https://github.com/AlexGalhardo/ps2-reforge/commit/bcd03d3816c77b279614ffb09a6213c25c24fc96))
- **core:** Bound the CHD staging copy to the size seen at open ([1bca134](https://github.com/AlexGalhardo/ps2-reforge/commit/1bca1340e9a4faddae14101e4c7c830df03c9470))
- **engine:** Keep host paths out of engine error details ([f098b8f](https://github.com/AlexGalhardo/ps2-reforge/commit/f098b8fa7b139b3ed76782fab392bffd18720b7f))
- **disc:** Validate SYSTEM.CNF VER and VMODE values ([8809031](https://github.com/AlexGalhardo/ps2-reforge/commit/8809031ee8729654de35dc93b1bbd76f0403d194))
- **cli:** Reject non-Unicode arguments with RF-CFG-004 instead of panicking ([ebb8728](https://github.com/AlexGalhardo/ps2-reforge/commit/ebb8728827895c3c17e029e42131c6097930effc))
- **cli:** Reject an empty --data-dir value before anything is created ([a7236f3](https://github.com/AlexGalhardo/ps2-reforge/commit/a7236f3b470484895a6c55aca8d3cd59ed03cb52))
- **cli:** Let an existing file win over a GameId reading and say so ([6c971da](https://github.com/AlexGalhardo/ps2-reforge/commit/6c971da5215c7c4c4eef3c07a1deb437a57d1b4c))
- **cli:** Keep the interpretation note when a same-named file is not an image ([ade7093](https://github.com/AlexGalhardo/ps2-reforge/commit/ade709326e08b232df9f2c6f87510d12e9afab6a))
- **settings:** Treat an empty REFORGE_OFFLINE as unset ([7224699](https://github.com/AlexGalhardo/ps2-reforge/commit/7224699afe5cef4acc93bed17ff512d9dd405dcf))
- **analyze:** Refuse to replace a newer analysis.json ([b507cdf](https://github.com/AlexGalhardo/ps2-reforge/commit/b507cdf9bc61a150c796df70940929d4dc1815c3))
- **doctor:** Check per-game settings, analysis.json version and read-only directories ([548af5a](https://github.com/AlexGalhardo/ps2-reforge/commit/548af5a5014f0047a555cc4d2c5f7bcd40c3c81b))
- **core:** Propagate layout errors in open_for_doctor and prove the diagnostic Core writes nothing ([bdd029c](https://github.com/AlexGalhardo/ps2-reforge/commit/bdd029cde195acc4f901676854c0040f08c6ece7))
- **core:** Hold the game lock across the analysis version check and write ([296cefd](https://github.com/AlexGalhardo/ps2-reforge/commit/296cefd921154b338a808a46e605a9939cf1057d))
- **cli:** Open the core with open_for_doctor for the doctor command ([02f7dc8](https://github.com/AlexGalhardo/ps2-reforge/commit/02f7dc83319dde63d3a71556dbddce2d5a606221))
- **cli:** Pass only --offline to the core so REFORGE_OFFLINE reports source env ([30a550b](https://github.com/AlexGalhardo/ps2-reforge/commit/30a550bbf38e11d476e370ab8ca4382eefda4b56))
- **core:** Report an unwritable data directory as RF-IO-006 again ([2af89e2](https://github.com/AlexGalhardo/ps2-reforge/commit/2af89e214757bddaa5a2edfac279200667e5e1e1))

## [0.1.0] - 2026-11-28

### Added

- Stage 1 research documents in `docs/research/`: feasibility verdict and comparison of compilation back-ends, state of existing PS2 recompilers and emulators, hardware subsystems, game compatibility and initial test titles, reverse-engineering tooling, licensing, testing, Rust ecosystem, C++ interop, cross-platform tooling, Slint, FigCraft, security, release engineering and the Guitar Hero III ecosystem.
- `docs/research/spike-s1.md`: results of running an existing MIT-licensed recompiler on three test titles.
- `docs/references.md`: inventory of reference projects with licence, commit, restrictions and integration decision, plus the reuse policy.
- `docs/adrs/0001-project-license.md`: project licence (`MIT OR Apache-2.0` crates, GPL-3.0 application) and code provenance rule.
- `THIRD_PARTY_NOTICES.md`.
- Specification documents: shared definitions and SDDs for the disc, analysis, engine-adapter, core and CLI crates (`docs/sdds/`); architecture overview with diagrams (`docs/architecture/`); ADRs 0002–0009 (`docs/adrs/`); product requirements with stable IDs and a traceability table (`docs/prds/`); compatibility matrix and one page per test title (`docs/compatibility/`); test strategy and benchmark protocol (`docs/testing/`); threat model (`docs/security/`); policies, definitions of ready and done, agent protocol and technical-debt register (`docs/development/`); glossary.
- Roadmap, epic template and one plan per epic (`docs/plans/`).
- Rust workspace skeleton with five crates (`reforge-disc`, `reforge-analysis`, `reforge-engine`, `reforge-core`, `reforge-cli`), no third-party dependencies, pinned toolchain, strict lints and 28 tests. The `reforge` binary answers `--version` and `--help`; every other command reports `RF-CLI-001: command not implemented yet`.
- Agent engineering infrastructure: `AGENTS.md`, `CLAUDE.md`, rules in `.agents/rules/`, skills in `.agents/skills/`, agent definitions in `.claude/agents/`.
- Governance and CI: `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `REVIEW.md`, `CODE_OF_CONDUCT.md`, licence files, issue and pull-request templates, Dependabot configuration, Git hooks, and workflows for formatting, linting, tests on Linux and Windows, Markdown lint, dependency checks and pull-request titles, with actions pinned by commit.
- `.gitignore` excluding local-only content (disc images, BIOS dumps, private notes, reference clones, build output).
- `reforge-cli` infrastructure (EPIC-005 delivery 1): help and parsing derived from a command table covering every command and flag of the shared definitions, data directory, offline mode and `REFORGE_LOG` resolution, JSON document and JSON Lines event writers, human renderer, typed exit status, a `Backend` seam with `config` and `doctor` handlers proven against a fake backend. Commands are not wired to the core yet and still report `RF-CLI-001`; usage errors now report `RF-CFG-004`. Adds `serde` and `serde_json` (exact pins).
- `reforge-disc` disc identification (EPIC-002): read-only opening of ISO and CHD images (DVD-style and single-track CD-style, uncompressed codec verified), bounded ISO 9660 directory walking, capped `SYSTEM.CNF` parsing into `Identity` (`GameId`, region, disc version, media), streaming SHA-256 with progress and cancellation, bounded ISO export for the engine's private copy, configurable `DiscLimits`, stable `RF-DISC-001` to `RF-DISC-008` codes, CHD header and map validation before the `chd` crate allocates, and a `test-support` feature with synthetic `IsoBuilder` and `ChdWriter` fixtures. Adds `chd` and `sha2` (exact pins).
- `THIRD_PARTY_NOTICES.md` lists the compiled-in third-party crates and their licences.
- `reforge-core` foundation (EPIC-007 delivery 1): the error registry and code-to-exit table, the data directory layout with path confinement, crash-safe atomic writes with recovery, versioned JSON files, ordered advisory locks safe across processes, the library store with index recovery, the game state machine of the shared definitions, events with a JSON Lines log and an event bus, a job scheduler with classes, exclusion and cancellation, the settings store and resolver (`config.toml`, per-game settings, precedence), `Core::open` and `doctor` with a directory diagnostic bundle that holds no paths or user text. Adds `toml` and `ulid` (exact pins).
- `reforge-engine` adapter (EPIC-004): the `Engine` contract of SDD-030 with typed errors and stage events, engine pins and toolchain manifest hashing, supervised child processes (absolute program paths from trusted locations only, scrubbed environment, no shell, output and wall-clock budgets, cancellation and process-tree termination), the private read-only disc copy and its invariants, the port-script launcher, build and run through the launcher with `build-manifest.json`, and `status`, `verify` and `prepare` from verified local artifacts (SHA-256 before use, archive members checked for links, special files, unsafe and Windows device names). Tested end to end against a fake engine binary built only with `test-support`; no real engine pin exists yet. Adds `sha2`, `serde`, `serde_json` and `toml` to the crate (exact pins).
- **cli:** Derive help and parsing from a command table ([848d778](https://github.com/AlexGalhardo/ps2-reforge/commit/848d7786f86076470b7926f24a6976f116bccf82))
- **cli:** Complete the argument parser ([210989a](https://github.com/AlexGalhardo/ps2-reforge/commit/210989a11d3df0d75138cb45e639ed256e3ef115))
- **cli:** Resolve data directory, offline mode and log filter ([8e51455](https://github.com/AlexGalhardo/ps2-reforge/commit/8e51455138d01b242aea302b90bb1b84f0547aaf))
- **cli:** Add the JSON document writer ([932fff8](https://github.com/AlexGalhardo/ps2-reforge/commit/932fff8b50c2fd1b6131531d7498763b635c2652))
- **cli:** Add the JSON Lines event writer ([817a6cc](https://github.com/AlexGalhardo/ps2-reforge/commit/817a6ccc85a1acddf73ff676a0b46f65fd7902ef))
- **cli:** Add the human renderer ([3c93517](https://github.com/AlexGalhardo/ps2-reforge/commit/3c9351791ecbb17fdd2cba701eeb8e37fa7bcc13))
- **cli:** Add exit status, backend seam and dispatcher ([ed6be92](https://github.com/AlexGalhardo/ps2-reforge/commit/ed6be92541be221f6d493488d0cfbc05c817cc2a))
- **cli:** Implement the config command handlers ([79410b3](https://github.com/AlexGalhardo/ps2-reforge/commit/79410b335410f597e6f0f0c62ff3bbec878ae8b2))
- **cli:** Implement the doctor command handler ([e354d01](https://github.com/AlexGalhardo/ps2-reforge/commit/e354d01b1232e40e5de927b1c8b1ebba2941c668))
- **disc:** Add DiscError with stable RF-DISC codes ([006dffa](https://github.com/AlexGalhardo/ps2-reforge/commit/006dffa9b3420c1933214c4361302fa604500e6e))
- **disc:** Add test-support feature and IsoBuilder ([3774547](https://github.com/AlexGalhardo/ps2-reforge/commit/3774547601a1a5c22a3bf893c6d6fc5544d690d5))
- **disc:** Add DiscLimits, sector sources and DiscImage::open for ISO ([1d826a0](https://github.com/AlexGalhardo/ps2-reforge/commit/1d826a073ec4c4fd3316d8d2457a56862eee8ba4))
- **disc:** Parse ISO 9660 volume descriptors and the primary descriptor ([94c8729](https://github.com/AlexGalhardo/ps2-reforge/commit/94c8729a740e417c991cf5ce2fbedd2c1e8e4427))
- **disc:** Add bounded directory walking, list_dir and read_file ([3fde0b5](https://github.com/AlexGalhardo/ps2-reforge/commit/3fde0b5d800e09debd110b7f844e9773723f1c7b))
- **disc:** Add parse_system_cnf on bytes with caps and RF-DISC mapping ([700de59](https://github.com/AlexGalhardo/ps2-reforge/commit/700de59df9f446c30472d0bf3afcc0afd5d80e17))
- **disc:** Add Identity, Region and DiscImage::identify for ISO ([7862e1f](https://github.com/AlexGalhardo/ps2-reforge/commit/7862e1fb01fbaf14061135c33595fe98411f0924))
- **disc:** Add Sha256Hex and streaming DiscImage::sha256 ([064f0b9](https://github.com/AlexGalhardo/ps2-reforge/commit/064f0b9065b7b167a96768a63954e565497ea3cb))
- **disc:** Add export_iso with hashed output, cancellation and change detection ([529a3bb](https://github.com/AlexGalhardo/ps2-reforge/commit/529a3bb1cbc6af8a72620ede76f8ee293fc68ae2))
- **disc:** Read DVD-style CHD through the chd crate with ChdWriter fixtures ([09a0a6f](https://github.com/AlexGalhardo/ps2-reforge/commit/09a0a6fe518aad3307fce7f511109346a1afcabd))
- **disc:** Support CD-style CHD frames, bounded hunk cache and CHD export ([a8c3673](https://github.com/AlexGalhardo/ps2-reforge/commit/a8c367330072c77bb8b7ab9045f77ba3a50947e5))
- **core:** Add the error registry, exit-code table and CoreError ([af61542](https://github.com/AlexGalhardo/ps2-reforge/commit/af6154266d05406596924640db35102e90776b0e))
- **core:** Add the data directory layout, job ids and UTC time ([8e81228](https://github.com/AlexGalhardo/ps2-reforge/commit/8e8122840ff7df09ab3c3bcfe2423bfc1b5b65b5))
- **core:** Add the atomic file writer with fault injection ([3e52da1](https://github.com/AlexGalhardo/ps2-reforge/commit/3e52da12bbda545eaa49a37b61acdb01b80efd48))
- **core:** Add versioned JSON file IO with migrations ([e8db11a](https://github.com/AlexGalhardo/ps2-reforge/commit/e8db11a0ab2263b08c908f615b98b43b39610ff8))
- **core:** Add advisory locks with ordering and two-process tests ([02bb135](https://github.com/AlexGalhardo/ps2-reforge/commit/02bb1359f631dd6619e6ca15c8bcc9bc59e1e119))
- **core:** Add identity and library records and the library store ([c909860](https://github.com/AlexGalhardo/ps2-reforge/commit/c9098602abeea7bc3bdbac18e25d6be6ba1c4003))
- **core:** Recover a corrupt library index ([9b13d9c](https://github.com/AlexGalhardo/ps2-reforge/commit/9b13d9cc355c2b49f663cba326fbd8eeb5d89bbe))
- **core:** Add game events, the transition table and derived states ([5373170](https://github.com/AlexGalhardo/ps2-reforge/commit/5373170d0dc99d070e0c762802db0e627cd7584b))
- **core:** Add event types, JSON Lines output and the event bus ([2dbb0f4](https://github.com/AlexGalhardo/ps2-reforge/commit/2dbb0f4d6fb536ab247fad512f278680984c0d10))
- **core:** Add the job scheduler with classes, exclusion and cancellation ([8cbfe88](https://github.com/AlexGalhardo/ps2-reforge/commit/8cbfe884830605384795489f0a897c410d75164c))
- **core:** Add the settings store and resolver ([029b36f](https://github.com/AlexGalhardo/ps2-reforge/commit/029b36fd90f65d7850d41a044c53f4cf615293d5))
- **core:** Add Core::open and doctor with a directory bundle ([21970bd](https://github.com/AlexGalhardo/ps2-reforge/commit/21970bd5d3a357848031fa03240e957fb6cf5020))
- **engine:** Replace the skeleton with the SDD-030 error and event types ([98fefd0](https://github.com/AlexGalhardo/ps2-reforge/commit/98fefd063387856254e07a97f90a4bab2d6a150f))
- **engine:** Add request, outcome and BuildId types and the Engine trait ([7b5568c](https://github.com/AlexGalhardo/ps2-reforge/commit/7b5568c9249ffbc860faffc7d45ab32eb4b7cedc))
- **engine:** Add engine pins, toolchain manifest hash and pin lookup ([a3a4e34](https://github.com/AlexGalhardo/ps2-reforge/commit/a3a4e34c89d46d5d382edd4ada7b0e5d2a9be5e4))
- **engine:** Add the output line assembler and classifier ([2699e54](https://github.com/AlexGalhardo/ps2-reforge/commit/2699e54e54936f507c5845f2ca28c20e93e78460))
- **engine:** Add supervised child processes and the fake engine binary ([cfbd8fe](https://github.com/AlexGalhardo/ps2-reforge/commit/cfbd8fe5ca4b7ab9ad7a1c5363db95aaeeadc10e))
- **engine:** Add cancellation, timeouts and process-tree termination ([e68cf67](https://github.com/AlexGalhardo/ps2-reforge/commit/e68cf67984e1bc0505669ecb1cc173e4e1b9412f))
- **engine:** Add the private disc copy and disc-protection invariants ([711bc50](https://github.com/AlexGalhardo/ps2-reforge/commit/711bc505a35197c2f7d59c8a10ecc041d1402daa))
- **engine:** Add the launcher abstraction and the port script command lines ([0090ea8](https://github.com/AlexGalhardo/ps2-reforge/commit/0090ea85915e25ca72ddf6c3e2e9f1de1b38c71a))
- **engine:** Build a game through the launcher with stage events ([7e716e8](https://github.com/AlexGalhardo/ps2-reforge/commit/7e716e8a6d1ecaade4052f7c1f5cf8e475d263d8))
- **engine:** Relocate build outputs and write build-manifest.json ([fa18450](https://github.com/AlexGalhardo/ps2-reforge/commit/fa184508f4a5e73fe10853ddfe00b86c7cebc32a))
- **engine:** Run a built game with confinement and cancellation ([9eb4e0f](https://github.com/AlexGalhardo/ps2-reforge/commit/9eb4e0fc2d32ea914015e728e9e14e4acc003974))
- **engine:** Add the preparation record, status and verify ([6303990](https://github.com/AlexGalhardo/ps2-reforge/commit/6303990e81b46b80b6fcedadddc1cf09f2b780a4))
- **engine:** Prepare the engine from verified local artifacts ([a43ba9f](https://github.com/AlexGalhardo/ps2-reforge/commit/a43ba9ff1131d7c683818e350aca00a4a3ed305e))

### Changed

- SDD-010 section 7 now lists the SDD-000 disc error codes the implementation raises.
- **plans:** Record the Wave A assignment as dispatched ([d513fcd](https://github.com/AlexGalhardo/ps2-reforge/commit/d513fcd93074f351074b05d5badd2d346fc41b67))
- **cli:** Add real-binary stream and environment tests ([01ec224](https://github.com/AlexGalhardo/ps2-reforge/commit/01ec22426aa794b7ad1ecf04a7e3a4ba5795ecf4))
- **plans:** Integrate EPIC-005 delivery 1 ([ee5bffb](https://github.com/AlexGalhardo/ps2-reforge/commit/ee5bffb0195fa4d91ebb2a2fbd229d2529aaa3af))
- **disc:** Prove the source image is never modified by any public call ([fe0b5cf](https://github.com/AlexGalhardo/ps2-reforge/commit/fe0b5cfb58d98abd94ea91eaeb8e07aef16c3266))
- **disc:** Count export_iso among the read-only successes ([a7adadf](https://github.com/AlexGalhardo/ps2-reforge/commit/a7adadf25e1943002f52bfb45765c9b7f022afdd))
- **disc:** Add the limits matrix, storm, truncation and sparse-size cases ([980c9c2](https://github.com/AlexGalhardo/ps2-reforge/commit/980c9c295806ce7002d17f63f2e014863dd0e6ff))
- **disc:** Add property tests for serials, round trips and totality ([7f4e2fb](https://github.com/AlexGalhardo/ps2-reforge/commit/7f4e2fb3f79a6c69721a418af06a08d8b7ecb261))
- **disc:** Document the public API and freeze it with a contract test ([60475d3](https://github.com/AlexGalhardo/ps2-reforge/commit/60475d3141c6289968fbb736b12eec79a7291935))
- **disc:** Fuzz the CHD header and map with properties ([108c308](https://github.com/AlexGalhardo/ps2-reforge/commit/108c3089eeb5bb7df741b59b7af10fb314420226))
- **plans:** Integrate EPIC-002 ([4346c24](https://github.com/AlexGalhardo/ps2-reforge/commit/4346c24879556c16e94db973636972e2f17e6d19))
- **plans:** Integrate EPIC-007 delivery 1 ([1ad4922](https://github.com/AlexGalhardo/ps2-reforge/commit/1ad4922ca7120249e69b8b18120ce449608c3bf4))
- **bugs:** Record BUG-001 CHD self-reference recursion ([0dcd173](https://github.com/AlexGalhardo/ps2-reforge/commit/0dcd17387296bc0294dec33926b675c57c27215a))
- **bugs:** Mark BUG-001 fixed ([2029bc4](https://github.com/AlexGalhardo/ps2-reforge/commit/2029bc4c41c686370f381ae8702056cdce7cbb1c))
- **engine:** Add the generic engine conformance suite ([03ba1cb](https://github.com/AlexGalhardo/ps2-reforge/commit/03ba1cb1908b38394e42f39a857f9d72415b372f))
- **engine:** Freeze the contract with an end-to-end test and crate docs ([adbf4be](https://github.com/AlexGalhardo/ps2-reforge/commit/adbf4bef91f277674b6be737eec5efcbc3eb20d9))
- **engine:** Make supervision timing tests robust under load ([c72d010](https://github.com/AlexGalhardo/ps2-reforge/commit/c72d01045318da4bad9ee5cfff997d9e752228b3))
- **engine:** Wait for the lingering descendant before cleanup ([a83d39a](https://github.com/AlexGalhardo/ps2-reforge/commit/a83d39afca7a38581de5bde4dae05e307bedddf9))
- **engine:** Build the fake engine only with test-support ([30b1a75](https://github.com/AlexGalhardo/ps2-reforge/commit/30b1a75306f2920d54f5eb42a9faf7a1e7bc5f53))
- **plans:** Integrate EPIC-004 ([6d83d92](https://github.com/AlexGalhardo/ps2-reforge/commit/6d83d9224a75a7d85d476e0f394e34b842e20584))

### Fixed

- BUG-001: a crafted CHD whose map has a self-compressed hunk pointing to itself, forwards or through a chain no longer overflows the stack inside the `chd` crate; such images are rejected with `RF-DISC-005`.
- **disc:** Validate CHD header and map sizes before opening ([99fabc1](https://github.com/AlexGalhardo/ps2-reforge/commit/99fabc1a441a1e07a799086f6e3d282bee824fae))
- **disc:** Reject dot and drive-like names in directory records ([d6695a6](https://github.com/AlexGalhardo/ps2-reforge/commit/d6695a6e09aa4906801ea677cc2e1836baf07184))
- **disc:** Parse SYSTEM.CNF once and use the validated boot entry ([c784cb5](https://github.com/AlexGalhardo/ps2-reforge/commit/c784cb52899600ceaaaa285aa344ae2003dfa401))
- **disc:** Bound export and hashing by the size recorded at open ([620460b](https://github.com/AlexGalhardo/ps2-reforge/commit/620460b8672d78693ab8e2b4d7698e48075949da))
- **core:** Delete game records before dropping the index entry ([7e0bef2](https://github.com/AlexGalhardo/ps2-reforge/commit/7e0bef2bdefbb780828e5aa1a6b14515adb4904e))
- **core:** Keep user text out of doctor messages ([b95e607](https://github.com/AlexGalhardo/ps2-reforge/commit/b95e607e762a507a9d74a9d2faa1cba200061e3d))
- **core:** Report the real job kind when a worker fails to start ([975c164](https://github.com/AlexGalhardo/ps2-reforge/commit/975c164d0dce4bb4fae6f2e3d6b27b1abf3911ab))
- **disc:** Reject CHD self references that do not point backwards ([78d60e2](https://github.com/AlexGalhardo/ps2-reforge/commit/78d60e29da0cd26beb62fe7f985bfc8081762d52))
- **disc:** Allow a single backward hop for CHD self references ([8f4db3e](https://github.com/AlexGalhardo/ps2-reforge/commit/8f4db3efa707c7ef065a2866d1f146187b26ee40))
- **engine:** Signal the process group only before reaping the leader ([913fdda](https://github.com/AlexGalhardo/ps2-reforge/commit/913fddac75e274bb55398374fe7b0cb6fef56dc6))
- **engine:** Enforce the environment allow-list from one constant ([b9c8cc5](https://github.com/AlexGalhardo/ps2-reforge/commit/b9c8cc5de429d7afa7a49cd5ba0d3c4b16c9a90a))
- **engine:** Reject link and special members in toolchain archives ([e4f171a](https://github.com/AlexGalhardo/ps2-reforge/commit/e4f171a444090516fe314c3faf2522a7ba661e5f))
- **engine:** Terminate lingering descendants after the pipe drain ([0cbfa14](https://github.com/AlexGalhardo/ps2-reforge/commit/0cbfa141b36f3b3dc7321096eee8a447633b4635))
- **engine:** Run only programs given by absolute path ([c29a5c6](https://github.com/AlexGalhardo/ps2-reforge/commit/c29a5c6980279dd2fb072ccbda210f14f21e91f9))
- **engine:** Confine the built executable path ([a921a04](https://github.com/AlexGalhardo/ps2-reforge/commit/a921a0455104c3409da7744ef792b152544dbfb6))
- **engine:** Reject Windows device names in archive members ([68d2d39](https://github.com/AlexGalhardo/ps2-reforge/commit/68d2d3999ac87f524362035b6852b6f9744a5f83))
- **engine:** Confine paths read from the preparation record ([e8a7bad](https://github.com/AlexGalhardo/ps2-reforge/commit/e8a7bad1b95d2871ab487233d4ed1f3273c7e45c))
- **engine:** Refuse links in build outputs ([f7abb4d](https://github.com/AlexGalhardo/ps2-reforge/commit/f7abb4daf74faf3b03414f012f276f26a72d8811))
- **engine:** Require a bounded size for downloaded artifacts ([57908f4](https://github.com/AlexGalhardo/ps2-reforge/commit/57908f4aa955a987768f623cda09ca975b52121d))
- **engine:** Refuse a helper tool with no trusted location ([30dac87](https://github.com/AlexGalhardo/ps2-reforge/commit/30dac8714aac47f46be38b07d55efd7dbf593b41))
- **engine:** Keep the error when the kill utility cannot be located ([38564c4](https://github.com/AlexGalhardo/ps2-reforge/commit/38564c4e44e7ffde19833b2d53eeb02c03707c9a))

[Unreleased]: https://github.com/AlexGalhardo/ps2-reforge/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/AlexGalhardo/ps2-reforge/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/AlexGalhardo/ps2-reforge/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/AlexGalhardo/ps2-reforge/releases/tag/v0.1.0
