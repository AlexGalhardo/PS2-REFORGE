# Check of the data directory migration (EPIC-028 TASK-567)

## Summary

- A manual check, done by the maintainer on a machine that already has a real data directory from a version before the rename. No test can stand in for it: the automated tests use temporary directories only and never touch the real one. An agent must not run any of it.
- The new build renames the folder `ps2-reforge` to `reforgeon` on its first start, never copying or deleting. It also sets aside the preparation record of every prepared engine, so the engine has to be prepared again (`reforgeon engine prepare`), which replaces the whole engine folder.
- The check proves that the library, the settings and the saves are still there, that the engine is prepared again, and that one game built before still starts.
- Outcome: sign the table in section 10. Until it is signed, EPIC-028 acceptance criterion AC-7 is open.

## 0. How to use this file

- Use **Windows PowerShell 5.1** (`powershell.exe`, the blue window; not PowerShell 7, not the ISE), with normal rights. Never run as administrator. The messages of Windows tools are in the language of the system.
- Paste one block at a time and read its result. A block stops at its first error and prints `STOP:` in red. After a `STOP:` every later block refuses to run: do not go on, and do not work around it. Report it (section 8). Close the window only at the end: it keeps the verified-backup flag. If you must close it, paste the set-up of section 1 again and run `Run-Block { Compare-Tree $Data $Backup; $global:RfBackupOk = $true }`, which repeats the full comparison with the same backup folder.
- Each block says what it needs and what it does not change. Read-only blocks say so.
- Every program is started by its full path from a variable, never by its name. Nothing is ever removed or overwritten by this file. The backup and restore folders must be new.
- Text in `<...>` is a placeholder: the block fails until you replace it.
- Reports to the orchestrator hold only kinds and numbers: no names, paths or contents.

## 1. Set up

Fill the placeholders. `$Old` is `reforge.exe` of the version 0.6.0, `$New` is `reforgeon.exe` of the new portable archive `reforgeon-X.Y.Z-windows-x64-portable.zip` extracted to a new folder, `$App` is `reforgeon-app.exe` beside it. `$Serial` is one game that was built normally and has saves. `$Backup` is a folder that does not exist yet, on a local drive (another drive is better), outside the data folder, not inside OneDrive or another synchronised folder (this file can test OneDrive only; check any other sync tool yourself): it will hold saves and a private copy of each disc image.

```powershell
if ($PSVersionTable.PSVersion.Major -ne 5) { throw 'Open Windows PowerShell 5.1 (powershell.exe).' }
$Data   = Join-Path $env:LOCALAPPDATA 'ps2-reforge'
$Target = Join-Path $env:LOCALAPPDATA 'reforgeon'
$Old    = '<FULL PATH of reforge.exe, version 0.6.0>'
$New    = '<FULL PATH of reforgeon.exe, new build>'
$App    = '<FULL PATH of reforgeon-app.exe, new build>'
$Serial = '<SERIAL of one game, built normally, with saves>'
$Backup = '<NEW backup folder: a path that does not exist yet>'
```

Then paste the helpers once. They only read and compare, except `Copy-Tree`, which creates the new backup folder.

```powershell
$ErrorActionPreference = 'Stop'
$global:RfStop = $false
function Run-Block([scriptblock]$Body) {
    if ($global:RfStop) { Write-Host 'STOP: an earlier block failed. Do not go on.' -ForegroundColor Red; return }
    try { & $Body } catch { $global:RfStop = $true; Write-Host "STOP: $($_.Exception.Message)" -ForegroundColor Red }
}
function Rf {
    $exe = $args[0]
    $rest = @($args | Select-Object -Skip 1)
    & $exe @rest
    Write-Host "exit code: $LASTEXITCODE"
}
function Test-IsLink($Item) { [bool]($Item.Attributes -band [IO.FileAttributes]::ReparsePoint) }
function Get-Inventory([string]$Root) {
    $prefix = '\\?\' + $Root
    $top = New-Object IO.DirectoryInfo($prefix)
    if (-not $top.Exists) { throw 'The folder does not exist.' }
    if (Test-IsLink $top) { throw 'The folder itself is a link.' }
    $found = New-Object Collections.Generic.List[object]
    $stack = New-Object Collections.Generic.Stack[IO.DirectoryInfo]
    $stack.Push($top)
    while ($stack.Count) {
        $dir = $stack.Pop()
        foreach ($e in $dir.GetFileSystemInfos()) {
            $rel = $e.FullName.Substring($prefix.Length + 1)
            if (Test-IsLink $e) { throw "A link or junction is inside: $rel" }
            if ($e -is [IO.DirectoryInfo]) {
                $stack.Push($e)
                $found.Add([pscustomobject]@{ Rel = $rel; Dir = $true; Len = 0L })
            } else {
                $found.Add([pscustomobject]@{ Rel = $rel; Dir = $false; Len = [int64]$e.Length })
            }
        }
    }
    , $found.ToArray()
}
function Get-Summary($Inv) {
    $files = @($Inv | Where-Object { -not $_.Dir })
    $bytes = 0L; foreach ($f in $files) { $bytes += $f.Len }
    [pscustomobject]@{ Files = $files.Count; Folders = @($Inv | Where-Object { $_.Dir }).Count; Bytes = $bytes }
}
function Get-Sha([string]$Path) {
    $sha = [Security.Cryptography.SHA256]::Create()
    $s = [IO.File]::OpenRead('\\?\' + $Path)
    try { [BitConverter]::ToString($sha.ComputeHash($s)) } finally { $s.Dispose(); $sha.Dispose() }
}
function Compare-Tree([string]$A, [string]$B, [string[]]$Only = @('*'), [string[]]$Skip = @()) {
    $keep = {
        param($r)
        foreach ($p in $Skip) { if ($r -like $p) { return $false } }
        foreach ($p in $Only) { if ($r -like $p) { return $true } }
        $false
    }
    $ia = @((Get-Inventory $A) | Where-Object { & $keep $_.Rel })
    $ib = @((Get-Inventory $B) | Where-Object { & $keep $_.Rel })
    $sa = Get-Summary $ia; $sb = Get-Summary $ib
    Write-Host ("first : {0} files, {1} folders, {2} bytes" -f $sa.Files, $sa.Folders, $sa.Bytes)
    Write-Host ("second: {0} files, {1} folders, {2} bytes" -f $sb.Files, $sb.Folders, $sb.Bytes)
    $map = @{}; foreach ($i in $ib) { $map[$i.Rel.ToLowerInvariant()] = $i }
    $diff = New-Object Collections.Generic.List[string]
    foreach ($i in $ia) {
        $o = $map[$i.Rel.ToLowerInvariant()]
        $map.Remove($i.Rel.ToLowerInvariant())
        if ($null -eq $o) { $diff.Add("missing in second: $($i.Rel)"); continue }
        if ($i.Dir -ne $o.Dir -or $i.Len -ne $o.Len) { $diff.Add("kind or size differs: $($i.Rel)"); continue }
        if (-not $i.Dir -and (Get-Sha (Join-Path $A $i.Rel)) -ne (Get-Sha (Join-Path $B $i.Rel))) { $diff.Add("content differs: $($i.Rel)") }
    }
    foreach ($k in $map.Keys) { $diff.Add("only in second: $($map[$k].Rel)") }
    $diff | Select-Object -First 10 | ForEach-Object { Write-Host $_ }
    if ($diff.Count) { throw "$($diff.Count) difference(s) found." }
    Write-Host 'Identical (names, sizes and SHA-256 of every file).'
}
function Test-NewFolder([string]$Path) {
    if ($Path -notmatch '^[A-Za-z]:\\') { throw 'Replace the placeholder with a full path on a local drive.' }
    if (Test-Path -LiteralPath $Path) { throw 'That folder exists already. Use a new name.' }
    $parent = [IO.Path]::GetDirectoryName($Path)
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) { throw 'The parent folder does not exist.' }
    foreach ($bad in $Data, $Target) {
        if (($Path + '\').StartsWith($bad + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'It must be outside the data folder.' }
    }
    $root = [IO.Path]::GetPathRoot($Path)
    if ((New-Object IO.DriveInfo($root)).DriveType -notin 'Fixed', 'Removable') { throw 'It must be on a local or removable drive.' }
    for ($d = New-Object IO.DirectoryInfo($parent); $null -ne $d; $d = $d.Parent) {
        if (Test-IsLink $d) { throw 'A folder on its path is a link or junction.' }
    }
    foreach ($v in 'OneDrive', 'OneDriveConsumer', 'OneDriveCommercial') {
        $o = [Environment]::GetEnvironmentVariable($v)
        if ($o -and ($Path + '\').StartsWith($o.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'It is inside OneDrive.' }
    }
}
function Copy-Tree([string]$From, [string]$To) {
    Test-NewFolder $To
    $robo = Join-Path $env:SystemRoot 'System32\robocopy.exe'
    & $robo $From $To /E /COPY:DAT /DCOPY:DAT /R:1 /W:1 /XJ /NP "/LOG:$To.robocopy.log"
    $code = $LASTEXITCODE
    Write-Host "robocopy exit code: $code (the log is next to the new folder)"
    if ($code -ne 1) { throw 'Only exit code 1 (files copied, nothing else) is accepted.' }
}
$global:Rb = @{}
function Save-Out {
    param($Name, $Exe)
    $global:Rb[$Name] = @(& $Exe @args)
    if ($LASTEXITCODE -ne 0) { throw "$Name failed with exit code $LASTEXITCODE" }
    Write-Host "$Name saved ($($global:Rb[$Name].Count) lines)"
}
function Show-Diff {
    param($Name, $Exe)
    $now = @(& $Exe @args)
    if ($LASTEXITCODE -ne 0) { throw "$Name failed with exit code $LASTEXITCODE" }
    $d = @(Compare-Object $global:Rb[$Name] $now)
    if ($d.Count) { Write-Host "$Name : DIFFERENT, read it:"; $d | Format-Table -AutoSize | Out-String | Write-Host } else { Write-Host "$Name : same as before" }
}
```

## 2. Look around (read only)

Nothing here changes any file.

First, close the launcher, any running game and any running command, above all those of the **old** version. An old launcher that is open but idle cannot be detected, and it would create a new, empty `ps2-reforge` folder.
Then paste the preflight block. It checks the program paths, that no program of the project runs, and that the variables that choose a folder or the offline mode are not set (it shows only `SET` or `not set`, never a value; if the launcher is started from a shortcut or from Explorer, it inherits the same variables). It then walks the whole data folder **without following links**, and stops at the first link, junction, cloud placeholder or unreadable entry. It prints the size and file count, checks the free space on the data drive (the engine preparation needs about 3 GB: the old engine folder is removed only after the new one is staged, so both exist for a while; the real peak was not measured) and checks the backup target: new, outside the data folder, not a link, not on a network drive, not in OneDrive, and with enough space.

```powershell
Run-Block {
    foreach ($p in $Old, $New) {
        if ($p -notmatch '^[A-Za-z]:\\' -or -not (Test-Path -LiteralPath $p -PathType Leaf)) { throw 'Replace the placeholder with the full path of the program file.' }
    }
    if ($Serial -notmatch '^[A-Z]{4}-[0-9]{5}$') { throw 'Replace the serial placeholder (four capital letters, a hyphen, five digits).' }
    $running = @(Get-Process -Name reforge, reforgeon, reforgeon-app, ps2run -ErrorAction SilentlyContinue)
    if ($running.Count) { throw "$($running.Count) program(s) of the project are running. Close them." }
    $names = 'REFORGEON_DATA_DIR', 'REFORGE_DATA_DIR', 'REFORGEON_OFFLINE', 'REFORGE_OFFLINE', 'REFORGEON_LOG', 'REFORGE_LOG'
    $set = @($names | Where-Object { Test-Path -LiteralPath "Env:$_" })
    foreach ($n in $names) { Write-Host ("{0}: {1}" -f $n, $(if ($set -contains $n) { 'SET' } else { 'not set' })) }
    if ($set.Count) { throw 'Remove each SET variable (Remove-Item -LiteralPath Env:NAME), also from the system settings, then open a new window.' }
    if (-not (Test-Path -LiteralPath $Data -PathType Container)) { throw 'The old data folder does not exist.' }
    if (Test-Path -LiteralPath $Target) { throw 'The new data folder exists already: this is not a first start.' }
    $inv = Get-Inventory $Data
    $s = Get-Summary $inv
    '{0} files, {1} folders, {2:N0} bytes in the data folder; no link or junction in it.' -f $s.Files, $s.Folders, $s.Bytes
    $free = (New-Object IO.DriveInfo([IO.Path]::GetPathRoot($Data))).AvailableFreeSpace
    '{0:N0} bytes are free on the drive of the data folder (engine prepare wants at least 3 GB).' -f $free
    if ($free -lt 3GB) { throw 'Less than 3 GB free on the data drive.' }
    Test-NewFolder $Backup
    $free = (New-Object IO.DriveInfo([IO.Path]::GetPathRoot($Backup))).AvailableFreeSpace
    $need = [int64]($s.Bytes * 1.05) + 256MB
    '{0:N0} bytes are free on the backup drive; the backup needs about {1:N0}.' -f $free, $need
    if ($free -lt $need) { throw 'Not enough space for the backup. Stop here; free space or use another drive.' }
    if ([IO.Path]::GetPathRoot($Backup) -eq [IO.Path]::GetPathRoot($Data) -and $free -lt $need + 3GB) { throw 'The backup drive is the data drive: it must also keep 3 GB free after the backup.' }
}
```

If it stops on the space, stop the whole check here, before anything is started.

Last, paste the engine block. It looks, inside the engine folders, for what preparing, building or playing does not make: memory cards and save states (`*.ps2`, from `host/main.cpp:941` and `runtime/src/quick_keys.inc:76-89` of the pinned engine, which put them next to the card, or in the game folder or the runner's folder when the runner was started by hand without `--memcard`), recordings (`*.inputs`), `keys.ini` and `switches.txt` (`host/window.cpp:1850`, `host/main.cpp:608`), files in `states`, `reports` and `logs` folders, and any file outside the snapshot listed in the engine's own record and outside its generated folders. It also counts the builds made in place. It does not follow links and prints only counts.

```powershell
Run-Block {
    $inv = Get-Inventory $Data
    $generated = 'tools', 'build', 'downloads', 'third_party', 'generated', 'games', 'Microsoft'
    $own = '.reforge-prepared.json', '.reforge-prepared.json.tmp', '.reforge-drifted', '.reforge-prepared.json.before-migration'
    $count = [ordered]@{ 'memory cards or save states (*.ps2)' = 0; 'input recordings (*.inputs)' = 0; 'key or switch files (keys.ini, switches.txt)' = 0; 'files in a states, reports or logs folder' = 0; 'other files outside the engine snapshot and its generated folders' = 0 }
    $engines = @($inv | Where-Object { $_.Dir -and $_.Rel -match '^engine\\[^\\]+$' })
    foreach ($eng in $engines) {
        $set = New-Object Collections.Generic.HashSet[string]([StringComparer]::OrdinalIgnoreCase)
        $recFile = '\\?\' + (Join-Path $Data ($eng.Rel + '\.reforge-prepared.json'))
        $hasRecord = [IO.File]::Exists($recFile)
        if ($hasRecord) {
            $rec = [IO.File]::ReadAllText($recFile) | ConvertFrom-Json
            foreach ($t in $rec.snapshot.tree) { [void]$set.Add(($t.path -replace '/', '\')) }
        }
        $pre = $eng.Rel + '\'
        foreach ($f in $inv) {
            if ($f.Dir -or -not $f.Rel.StartsWith($pre, [StringComparison]::OrdinalIgnoreCase)) { continue }
            $rel = $f.Rel.Substring($pre.Length)
            $name = Split-Path -Leaf $rel
            if ($own -contains $name -and $rel -eq $name) { continue }
            if ($set.Contains($rel)) { continue }
            if ($name -like '*.ps2') { $count['memory cards or save states (*.ps2)']++ }
            elseif ($name -like '*.inputs') { $count['input recordings (*.inputs)']++ }
            elseif ($name -in 'keys.ini', 'switches.txt') { $count['key or switch files (keys.ini, switches.txt)']++ }
            elseif ($rel -match '(^|\\)(states|reports|logs)\\') { $count['files in a states, reports or logs folder']++ }
            elseif ($hasRecord -and ($generated -notcontains ($rel -split '\\')[0])) { $count['other files outside the engine snapshot and its generated folders']++ }
        }
    }
    "engine folders: $($engines.Count)"
    $count.GetEnumerator() | ForEach-Object { '{0}: {1}' -f $_.Key, $_.Value }
    $manifests = @($inv | Where-Object { -not $_.Dir -and $_.Rel -match '^builds\\([^\\]+)\\[^\\]+\\build-manifest\.json$' })
    $inPlace = @($manifests | Where-Object { [IO.File]::ReadAllText('\\?\' + (Join-Path $Data $_.Rel)) -match '"in_place"\s*:\s*true' })
    "builds: $($manifests.Count); built in place: $($inPlace.Count)"
    $inPlace | ForEach-Object { '  in place: ' + ($_.Rel -split '\\')[1] }
    Write-Host 'A result of 0 only means that none of these names were found. It does not prove that no file of yours is in the engine folder.'
    if (($count.Values | Measure-Object -Sum).Sum -gt 0) { throw 'Stop. Report only the kinds and the numbers above (no names, paths or contents).' }
}
```

If it stops, report only the kinds and numbers, and wait. Do not delete or move anything. A result of 0 is not a proof that nothing of yours is there: the check knows only these names.

## 3. Use the old version once (this writes)

These commands run the old version on the real data: they write small things (a probe file, clean-up of stale temporary files, recovery of interrupted jobs) and, for `run`, saves. They are what you do every day, so they come before the backup: the backup then holds the state that the migration will see, and nothing else runs between the backup and the migration. The game you run should be one whose saves you accept to change; a normal run also makes a backup of its saves first. Skip the `run` block if the engine was never prepared.

```powershell
Run-Block { Rf $Old run $Serial }
```

Write down whether the game started, then close the game window. This shows that the build works with the old engine; section 6 then shows what the migration changed. Then save what the old version shows (the run may have changed the saves, so this comes after it):

```powershell
Run-Block {
    Save-Out 'library' $Old library list
    Save-Out 'config' $Old config list
    Save-Out 'saves' $Old saves list $Serial
    Save-Out 'engine' $Old engine status
    Rf $Old config get network.allow_toolchain_download
}
```

## 4. Backup and check

Needs: section 2 passed, no program running. The copy uses `robocopy` from the system folder with `/E` (everything, including empty folders and hidden files), `/COPY:DAT /DCOPY:DAT`, `/XJ` (no junction is followed; there is none, section 2 checked) and one retry. It never uses `/MIR`, `/PURGE` or `/MOVE`, so nothing is deleted or moved in the source or in the target. Its log is written next to the new folder.

`robocopy` exit codes are bit flags: 1 files were copied; 2 extra files or folders in the target; 4 mismatches; 8 some files could not be copied; 16 a serious error. Codes 8 and above are failures. This file accepts **only 1** for a new, empty target: 0 would mean that nothing was copied, and 2 to 7 mean that something is not as expected.

The exit code is not trusted alone. The check then compares both trees: the number of folders and files, the total size, every name, every size and the SHA-256 of every file. It reads both sides completely, which takes minutes for several GB. It proves that the backup is byte-identical to the live data at that time. It does not compare file ownership and security settings, alternate data streams, creation times or folder times, and it cannot see a change made after it ran.

```powershell
Run-Block {
    Copy-Tree $Data $Backup
    Compare-Tree $Data $Backup
    $global:RfBackupOk = $true
    Write-Host 'The backup is a complete, byte-identical copy of the data folder as of now.'
}
```

If it stops, delete nothing: the target folder may be incomplete, so do not use it; fix the cause and make a **new** one with another name (set `$Backup` again). No later step may start without `The backup is a complete, byte-identical copy`.

A restore test of the backup is not needed: a byte-identical backup is the data, and a second full copy would test only the file system. The restore procedure of section 9 checks its own copy the same way.

Keep the window open. Close every program. Do not start any program of the project until section 5, step 1, except the commands named there.

## 5. Steps

The migration happens at step 2. Do not start the launcher before step 9.

| Step | What to do | What you must see |
| --- | --- | --- |
| 1 | Paste the block "before the migration" below, then `Rf $New --version` and `Rf $New --help` | The block compares the data and the backup again and finds no difference. The version prints; the folder `ps2-reforge` is still there and `reforgeon` still does not exist (these two options never touch the data) |
| 2 | `Run-Block { Rf $New library list }` | One line on stderr says the data directory was renamed to reforgeon (nothing was copied or deleted). If an engine was prepared before, the line goes on: the engine must be prepared again before the next build (run `reforgeon engine prepare`, which replaces the engine folder), and games built before may have to be built again. Exit code 0. The line appears once; later starts do not repeat it, unless a step is still pending (the line then says so) |
| 3 | The "after the migration" block below | No `STOP:`. The old folder is gone, the new one is there, no marker or lock file is left, every engine that had a record has it set aside (hidden file `.reforge-prepared.json.before-migration`), and the saves, the disc copies, the downloads and the builds are identical to the backup |
| 4 | The "same as before" block below | `library`, `config` and `saves` print `same as before`. If one is `DIFFERENT`, read the difference: a changed layout of the output is not a failure; a missing game, setting or save is |
| 5 | `Run-Block { Rf $New doctor }` | No failure; no check named `legacy-data-dir` (it appears only when both folders exist) |
| 6 | The engine block of section 6 | The engine is prepared again and one game builds |
| 7 | The old build of `$Serial` runs (inside section 6, before the build) | The game window opens. Note: starts or not |
| 8 | If any game image was kept inside the data folder (unusual): `Rf $New library show $Serial` | The image path points into `reforgeon`, not `ps2-reforge` |
| 9 | Only now, the launcher block below | The library shows the same games; the settings screen shows the same values; the engine screen shows `prepared` (this release has no Prepare button, which is why the engine is prepared from the command line). Close the launcher |
| 10 | The offline-variable block below | One warning on stderr names the old variable and the new one; the command still works; the variable is gone afterwards |
| 11 | The explicit-folder block below | The explicit folder was used and the empty `ps2-reforge` beside it was left alone |

Stop rules: if step 1 finds a difference or a program runs, do not migrate: nothing was changed. If step 2 prints a line that begins with `warning:`, or exits with a code other than 0, the migration did not happen: stop the check and go to section 7. Do not run steps 3 to 11 then. If step 3 stops, do not run anything else of the new version; report it.

Step 1, before the migration (stops if the data changed or a program runs):

```powershell
Run-Block {
    if (-not $global:RfBackupOk) { throw 'There is no verified backup in this window. Run the backup block first.' }
    if (@(Get-Process -Name reforge, reforgeon, reforgeon-app, ps2run -ErrorAction SilentlyContinue).Count) { throw 'A program of the project is running.' }
    Compare-Tree $Data $Backup
}
```

Step 3, after the migration:

```powershell
Run-Block {
    if (Test-Path -LiteralPath $Data) { throw 'The old folder still exists.' }
    if (-not (Test-Path -LiteralPath $Target -PathType Container)) { throw 'The new folder does not exist.' }
    foreach ($p in (Join-Path $Target '.reforgeon-migration'), (Join-Path $env:LOCALAPPDATA '.reforgeon-migration.lock')) {
        if (Test-Path -LiteralPath $p) { throw 'A migration marker or lock file is still there: a step is pending. Stop and report it.' }
    }
    $had = @(Get-ChildItem -LiteralPath (Join-Path $Backup 'engine') -Directory -Force -ErrorAction SilentlyContinue | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName '.reforge-prepared.json') -PathType Leaf })
    foreach ($e in $had) {
        $dir = Join-Path (Join-Path $Target 'engine') $e.Name
        $rec = Test-Path -LiteralPath (Join-Path $dir '.reforge-prepared.json')
        $aside = Test-Path -LiteralPath (Join-Path $dir '.reforge-prepared.json.before-migration')
        '{0}: record present = {1}; record set aside = {2}' -f $e.Name, $rec, $aside
        if ($rec -or -not $aside) { throw 'The record of this engine was not set aside.' }
    }
    "engines that had a record: $($had.Count)"
    Compare-Tree $Backup $Target -Only 'games\*\saves\*', 'cache\disc\*', 'cache\downloads\*', 'builds\*'
}
```

Step 4, same as before:

```powershell
Run-Block {
    Show-Diff 'library' $New library list
    Show-Diff 'config' $New config list
    Show-Diff 'saves' $New saves list $Serial
}
```

Step 9, the launcher (it needs steps 1 to 7 passed):

```powershell
Run-Block {
    if (-not (Test-Path -LiteralPath $App -PathType Leaf)) { throw 'Replace the placeholder of $App with the full path of reforgeon-app.exe.' }
    Start-Process -FilePath $App
}
```

Step 10 sets the old offline variable for that one command and removes it afterwards, also when the command fails:

```powershell
Run-Block {
    $env:REFORGE_OFFLINE = '1'
    try { Rf $New library list } finally { Remove-Item -LiteralPath Env:REFORGE_OFFLINE -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath Env:REFORGE_OFFLINE) { throw 'The variable is still set.' }
}
```

Step 11 needs no real data. It makes a new temporary folder with one empty folder named `ps2-reforge` and runs the command with `--data-dir` pointing to a `reforgeon` folder beside it that does not exist yet. Without the rule, the program would rename the empty `ps2-reforge` to `reforgeon`. (If both folders existed, nothing could be renamed whatever the rule, so that setup would prove nothing.) It also checks that neither folder is the default one. The temporary folder can be deleted by hand afterwards.

```powershell
Run-Block {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('rf-check-' + [guid]::NewGuid().ToString('N'))
    $legacy = Join-Path $tmp 'ps2-reforge'
    $fresh = Join-Path $tmp 'reforgeon'
    $null = New-Item -ItemType Directory -Path $legacy
    foreach ($p in $legacy, $fresh) { if ($p -eq $Data -or $p -eq $Target) { throw 'That is the default folder.' } }
    Rf $New --data-dir $fresh library list
    if (-not (Test-Path -LiteralPath $legacy -PathType Container)) { throw 'The empty ps2-reforge folder was renamed: an explicit folder must not migrate.' }
    if (@(Get-ChildItem -LiteralPath $legacy -Force).Count) { throw 'The empty ps2-reforge folder was changed.' }
    if (-not (Test-Path -LiteralPath $fresh -PathType Container)) { throw 'The explicit folder was not used.' }
    Write-Host 'The explicit folder was used and the empty ps2-reforge next to it was left alone.'
}
```

## 6. The engine

Needs: step 3 passed. The commands below change only the engine folder (and add files to `cache\downloads` if a download is needed), except `run`, which writes saves: it runs only after the backup was verified, and what it writes is lost if you restore the backup (section 9).

Network: `engine prepare` downloads only if `network.allow_toolchain_download` is `true` (the default) and no offline switch (`--offline`, `REFORGEON_OFFLINE`, `REFORGE_OFFLINE`) is on. It needs no network when all 10 archives (360,947,417 bytes together) are already in `cache\downloads`; each archive is checked against its hash before use. If an archive is missing and downloads are off or offline, it stops with exit code 50 (`RF-NET-001`, hint "Run without --offline, or prepare the engine on a connected machine.") and the engine folder is **not** touched. If the hint does not fit because the setting is `false`, run `Rf $New config set network.allow_toolchain_download true`. The pin record shows about 6 minutes for a first preparation with the download. The engine folder is about 1.75 GB and the cache about 0.4 GB; the staging folder with the seeded archives adds about 0.4 GB while the old folder still exists (not measured).

**If an engine was prepared before** (the baseline of section 3 said `prepared`):

```powershell
Run-Block { Rf $New engine status }
```

Expected: `state partial`, `tools_ok false`, exit code 0.

```powershell
Run-Block { Rf $New engine verify; Rf $New build $Serial }
```

Expected: both refuse with exit code 20, code `RF-ENGINE-001` and the hint `Run 'reforgeon engine prepare' first.` This is expected, not a failure: a record that is set aside means not prepared. The build changes nothing.

```powershell
Run-Block { Rf $New config get network.allow_toolchain_download }
Run-Block { Rf $New engine prepare }
```

Expected: `true`; then progress and a result with `state prepared`, exit code 0. To be sure that nothing is downloaded, use `Rf $New --offline engine prepare` instead; if it stops with exit code 50, run the first form.

```powershell
Run-Block { Rf $New engine status; Rf $New engine verify }
```

Expected: `state prepared`, `tools_ok true`; then `ok true` and `mismatches []`. The engine folder is new: the old `.before-migration` file went with the old folder.

```powershell
Run-Block { Rf $New run $Serial }
```

Expected (step 7): the window of the game opens. This is the build made **before** the migration; do not build it first. Close the window. A game built in place (section 2 counted them) lost its runner when the engine folder was replaced; if you picked such a game it fails here, which is expected: build it again. Note the result.

```powershell
Run-Block { Rf $New build $Serial }
```

Expected: the build ends successfully (exit code 0). Note how long it took.

**If no engine was prepared before:** the notice of step 2 does not mention the engine, `engine status` says `not-prepared` (or `partial` when the folder holds leftovers), and nothing was changed. Run `engine prepare`, `engine status`, `engine verify` and `build` as above; skip `run`.

If `engine prepare` fails, do not delete anything: write down the code and the last lines. If a later start still says that an engine could not be marked as not prepared ("so do not build before that"), do not build: close every program and run `Rf $New library list` again; if it repeats, report it. Do not use the manual steps of `docs/engine/smoke-without-disc.md` before the engine is prepared again: they call the tools directly and do not look at the record.

## 7. If the migration stops

The check stops here: the other steps expect a finished migration. Report the result. While the old folder keeps being used, every command of the new version works on it as before, so nothing is lost; the engine is not changed in that case.

The migration refuses to rename when it cannot be sure that no engine would still count as prepared, or when the old folder is a link, is in use, or cannot be written. You see one line on stderr (or in the launcher's start message) that begins with `warning:` and ends with "the old directory keeps being used".

| Reason in the line | Meaning | What to do |
| --- | --- | --- |
| an engine folder in the old data directory is a link or cannot be read, so nothing was renamed | A link, a junction, a cloud placeholder or an unreadable entry in the engine area | Close every program. Do not delete anything. Run `Run-Block { $null = Get-Inventory $Data }`: it names the first one. If you made the link yourself (for example to keep the engine on another drive), undo it the way you made it and repeat section 4 and the steps from step 1; the engine is made again by `engine prepare`. If you did not, report which kind of entry it is before the release goes ahead |
| another program is using the old data directory | Something is open on it | Close every program, above all the old version, and start again from step 1 |
| the old data directory is a link, or the new name is a link | A link in the way | Report it. Do not delete anything |
| the old data directory cannot be written, or could not be renamed | Permissions, or another program holds a file | Close every program and start again from step 1; if it repeats, report it |

## 8. If something is missing

1. Close every program.
2. Do not delete anything. The backup of section 4 and the migrated folder together hold everything that was there before the migration, the engine included; what the new version wrote after it (builds, saves, library changes) is only in the migrated folder.
3. Write down the step, what you expected and what you saw, and keep the output.
4. Report it to the orchestrator before the release goes ahead.

## 9. Going back, and what can be undone

| Change | Undone by | Note |
| --- | --- | --- |
| The rename of the folder | Renaming it back | Keeps everything the new version wrote since |
| The paths stored in the library and in the settings | Not by itself | Only paths that point into the data folder are rewritten (an image kept inside the data folder, a library folder inside it); the usual case has none. A rewritten path would point to `reforgeon` after the rename back |
| The record of each engine | Renaming the file back, only while the engine folder is unchanged (below) | |
| `engine prepare` | Not undone | It replaced the engine folder. Downloads, saves, the library and the builds are outside it, so only the tools are made again. The backup still holds the old engine |
| Games already built | Untouched | Their folders are in `builds\`, outside the engine folder |

What the new version adds after the migration: the changes of every start (a probe file, logs, job and lock files, game states in the library), new builds, new saves and save backups from a run, and a new engine. The old version reads the same record files (schema version 1 for the library); this was not tried on real data. A `.bak` copy of a file appears only when a damaged file is recovered.

**Going back by renaming (keeps everything).** Close every program, then:

```powershell
Run-Block {
    if (@(Get-Process -Name reforge, reforgeon, reforgeon-app, ps2run -ErrorAction SilentlyContinue).Count) { throw 'A program of the project is running.' }
    if (Test-Path -LiteralPath $Data) { throw 'ps2-reforge exists already. Do not go on.' }
    Rename-Item -LiteralPath $Target -NewName 'ps2-reforge'
}
```

The engine stays not prepared. For each engine folder there are two cases. Decide by the next block: it first compares the engine folders with the backup, ignoring the record files. If they are identical, the engine was not changed since the reset and its tools name `ps2-reforge` again, so the old record is put back and the old engine is valid as it was. If they differ (the new version prepared the engine again), nothing is renamed and the block stops.

```powershell
Run-Block {
    Compare-Tree (Join-Path $Backup 'engine') (Join-Path $Data 'engine') -Skip '*\.reforge-prepared.json*'
    foreach ($d in Get-ChildItem -LiteralPath (Join-Path $Data 'engine') -Directory -Force) {
        $aside = Join-Path $d.FullName '.reforge-prepared.json.before-migration'
        $rec = Join-Path $d.FullName '.reforge-prepared.json'
        if ((Test-Path -LiteralPath $aside) -and -not (Test-Path -LiteralPath $rec)) {
            Rename-Item -LiteralPath $aside -NewName '.reforge-prepared.json'
            "$($d.Name): the old record is back"
        }
    }
}
```

If it stopped, the engine folder was replaced by the new version and its tools name `reforgeon`, which no longer exists. The old version would still report it as prepared, because its check does not see those paths, and a build would fail. For each engine folder, rename `.reforge-prepared.json` to `.reforge-prepared.json.new-version` (`Rename-Item -LiteralPath <the file> -NewName '.reforge-prepared.json.new-version'`; do not delete it), then run `Rf $Old engine prepare`: the old version replaces the folder.

Games built with the new version are in `builds\`. Their runner may hold the compiler path of `reforgeon`; the runner then looks for the compiler on the `PATH` that the old version gives it, so they should run, but this was not checked on real data. If one does not run, build it again.

**Restoring the backup instead** loses everything made after it: the saves and builds made by the new version, the changes of the library. Use it only if the data is damaged. Never restore on top of existing data. Make a new folder from the backup and check it, then set the current folder aside under another name and keep both:

```powershell
Run-Block {
    $Restore = Join-Path $env:LOCALAPPDATA 'ps2-reforge-restored'
    Copy-Tree $Backup $Restore
    Compare-Tree $Backup $Restore
}
```

Only if that passes: close every program, `Rename-Item -LiteralPath $Target -NewName 'reforgeon-set-aside'` (or `$Data`, whichever exists), then `Rename-Item -LiteralPath (Join-Path $env:LOCALAPPDATA 'ps2-reforge-restored') -NewName 'ps2-reforge'`. Both folders stay. Delete nothing.

## 10. Sign-off

| Item | Result | Date | Signed |
| --- | --- | --- | --- |
| Sections 2 to 4: read-only checks, old version, backup verified | | | |
| Steps 1 to 5 as written | | | |
| Section 6 and step 7: engine refused, prepared again, one old game starts, one build | | | |
| Steps 8 and 9 as written (launcher) | | | |
| Steps 10 and 11 as written | | | |
| Nothing missing after the migration | | | |

References: [ADR-0019](../adrs/0019-technical-identifiers.md), [EPIC-028](../plans/028-rename-to-reforgeon.md), [SDD-040 section 4.1](../sdds/040-core.md).
