param(
    [Parameter(Mandatory = $true)][string]$Launcher,
    [Parameter(Mandatory = $true)][string]$Engine,
    [Parameter(Mandatory = $true)][string]$Work
)
$ErrorActionPreference = 'Stop'
Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Work | Out-Null

$launcherCopy = Join-Path $Work 'Launcher.exe'
$engineCopy = Join-Path $Work 'GTA6.exe'
$gameCopy = Join-Path $Work 'game_scarlett_master.exe'
$localAppData = Join-Path $Work 'localapp'
Copy-Item -LiteralPath $Launcher -Destination $launcherCopy
Copy-Item -LiteralPath $Engine -Destination $engineCopy
[System.IO.File]::WriteAllText($gameCopy, 'stand-in game image; the launcher only checks that it exists')
New-Item -ItemType Directory -Force -Path $localAppData | Out-Null

$previousLocalAppData = $env:LOCALAPPDATA
$env:LOCALAPPDATA = $localAppData
$fakeNames = @(
    'FAKE_SECONDS', 'FAKE_CHILD', 'FAKE_SPAWN_CHILD', 'FAKE_ROOT_EXIT',
    'FAKE_CHILD_EXIT', 'GTA6_SUPERVISION_JOURNAL'
)

function Clear-FakeEnvironment {
    foreach ($name in $fakeNames) {
        Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue
    }
}

function Read-Journal {
    param([string]$Path)
    $text = [System.IO.File]::ReadAllText($Path, [System.Text.UTF8Encoding]::new($false, $true))
    if (-not $text.EndsWith("`n")) { throw "Journal does not end with a complete record: $Path" }
    $lines = @($text -split "\r?\n" | Where-Object { $_ -ne '' })
    $starts = [System.Collections.Generic.List[object]]::new()
    $exits = [System.Collections.Generic.List[object]]::new()
    $end = $null
    foreach ($line in $lines) {
        $fields = $line.Split("`t")
        switch ($fields[0]) {
            'start' {
                if ($fields.Count -lt 4) { throw "Malformed start event: $line" }
                $starts.Add([pscustomobject]@{
                    Pid = [int]$fields[2]
                    Image = [string]::Join("`t", $fields[3..($fields.Count - 1)])
                })
            }
            'exit' {
                if ($fields.Count -lt 4) { throw "Malformed exit event: $line" }
                $exits.Add([pscustomobject]@{ Pid = [int]$fields[2]; Code = [int]$fields[3] })
            }
            'end' {
                if ($fields.Count -lt 3 -or $null -ne $end) { throw "Malformed or duplicate end event: $line" }
                $end = [int]$fields[2]
            }
            default { throw "Unknown journal event: $line" }
        }
    }
    [pscustomobject]@{ Starts = $starts.ToArray(); Exits = $exits.ToArray(); End = $end }
}

function Invoke-Case {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][hashtable]$Environment,
        [int[]]$ExpectedExits = @(),
        [int]$ExpectedLauncherExit = 0,
        [switch]$ExpectJournalFailure
    )
    Clear-FakeEnvironment
    foreach ($entry in $Environment.GetEnumerator()) {
        Set-Item -LiteralPath "Env:$($entry.Key)" -Value $entry.Value
    }
    $journal = if ($ExpectJournalFailure) { $Work } else { Join-Path $Work "${Name}.tsv" }
    $env:GTA6_SUPERVISION_JOURNAL = $journal
    $stdout = Join-Path $Work "${Name}.stdout.log"
    $stderr = Join-Path $Work "${Name}.stderr.log"
    $process = Start-Process -FilePath $launcherCopy -ArgumentList @("`"$gameCopy`"") `
        -WorkingDirectory $Work -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
    $null = $process.Handle
    if (-not $process.WaitForExit(60000)) {
        & taskkill.exe /PID $process.Id /T /F 2>&1 | Out-Null
        throw "$Name did not finish within 60 seconds."
    }
    if ($process.ExitCode -ne $ExpectedLauncherExit) {
        throw "${Name}: launcher exit $($process.ExitCode), expected $ExpectedLauncherExit."
    }
    if ($ExpectJournalFailure) {
        $errorText = [System.IO.File]::ReadAllText($stderr)
        if ($errorText -notmatch 'ERROR supervision journal') {
            throw "${Name}: journal failure was not reported on stderr."
        }
        return
    }
    $snapshot = Read-Journal $journal
    if ($null -eq $snapshot.End) { throw "${Name}: journal has no end event." }
    if ($snapshot.End -ne $ExpectedLauncherExit) {
        throw "${Name}: journal end $($snapshot.End), expected $ExpectedLauncherExit."
    }
    $engineStarts = @($snapshot.Starts | Where-Object {
        $_.Image.Equals($engineCopy, [System.StringComparison]::OrdinalIgnoreCase)
    })
    if ($engineStarts.Count -ne $ExpectedExits.Count) {
        throw "${Name}: $($engineStarts.Count) engine starts, expected $($ExpectedExits.Count)."
    }
    foreach ($start in $snapshot.Starts) {
        if (-not $start.Image.Equals($engineCopy, [System.StringComparison]::OrdinalIgnoreCase) -and
            -not ([System.IO.Path]::GetFileName($start.Image) -ieq 'conhost.exe')) {
            throw "${Name}: unexpected started image: $($start.Image)"
        }
    }
    $enginePids = [System.Collections.Generic.HashSet[int]]::new()
    foreach ($start in $engineStarts) { $enginePids.Add($start.Pid) | Out-Null }
    $engineExits = @($snapshot.Exits | Where-Object { $enginePids.Contains($_.Pid) })
    if ($engineExits.Count -ne $engineStarts.Count) {
        throw "${Name}: $($engineExits.Count) engine exits for $($engineStarts.Count) starts."
    }
    $expectedSorted = @($ExpectedExits | Sort-Object)
    $actualSorted = @($engineExits | ForEach-Object { $_.Code } | Sort-Object)
    if (($actualSorted -join ',') -ne ($expectedSorted -join ',')) {
        throw "${Name}: journal exits $($actualSorted -join ','), expected $($expectedSorted -join ',')."
    }
}

try {
    Invoke-Case 'normal' @{ FAKE_SECONDS = '1'; FAKE_CHILD_EXIT = '0' } @(0)
    Invoke-Case 'root-failure' @{
        FAKE_SECONDS = '1'; FAKE_SPAWN_CHILD = '1'; FAKE_ROOT_EXIT = '23'; FAKE_CHILD_EXIT = '0'
    } @(0, 23) -ExpectedLauncherExit 23
    Invoke-Case 'child-failure' @{
        FAKE_SECONDS = '1'; FAKE_SPAWN_CHILD = '1'; FAKE_ROOT_EXIT = '0'; FAKE_CHILD_EXIT = '7'
    } @(0, 7) -ExpectedLauncherExit 7
    Invoke-Case 'journal-failure' @{ FAKE_SECONDS = '1' } @() -ExpectedLauncherExit 1 -ExpectJournalFailure
    Write-Host 'Launcher supervision journal tests passed.'
} finally {
    Clear-FakeEnvironment
    $env:LOCALAPPDATA = $previousLocalAppData
}
