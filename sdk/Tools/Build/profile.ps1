# Reproducible runtime profiling. The engine already emits one FPS/frame-time
# line every five seconds; this script pairs it with process CPU/RAM and NVIDIA
# GPU/VRAM samples, all stored outside the repository.
param(
    [string]$Game,
    [ValidateSet('debug', 'release', 'diag')][string]$Configuration = 'release',
    [string]$Profile = 'baseline',
    [string]$CompareProfile,
    [string]$Scenario = 'manual',
    [ValidateRange(5, 86400)][int]$Seconds = 300,
    [ValidateRange(0, 86400)][int]$WarmupSeconds = 30,
    [ValidateRange(1, 20)][int]$Pairs = 1,
    [string]$Exe,
    [string]$Cache,
    [string]$Data,
    [string]$Config,
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. (Join-Path $PSScriptRoot 'profiles.ps1')
. (Join-Path $PSScriptRoot 'runtime.ps1')
$root = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent
$invariant = [System.Globalization.CultureInfo]::InvariantCulture

function Resolve-GamePath {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) {
        foreach ($candidate in @((Join-Path $root 'cfg\game_path.txt'))) {
            if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                $Value = (Read-GTA6Utf8File -Path $candidate).Trim()
                if ($Value) { break }
            }
        }
    }
    if ([string]::IsNullOrWhiteSpace($Value)) { $Value = $env:GTA6_GAME_DIR }
    if ([string]::IsNullOrWhiteSpace($Value)) { throw 'No game selected. Pass -Game <folder-or-exe>.' }
    $full = Resolve-FullPath $Value
    if (Test-Path -LiteralPath $full -PathType Container) { $full = Join-Path $full 'game_scarlett_master.exe' }
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { throw "Game executable not found: $full" }
    $full
}

function Get-Numeric {
    param([string]$Value)
    $number = 0.0
    if ([double]::TryParse($Value, [System.Globalization.NumberStyles]::Float, $invariant, [ref]$number)) { return $number }
    return $null
}

function Get-GpuSample {
    $nvidiaSmi = Get-Command nvidia-smi -ErrorAction SilentlyContinue
    if (-not $nvidiaSmi) { return $null }
    # Select-Object -First on a native pipeline can stop the upstream process
    # and leave LASTEXITCODE at -1. Capture the complete (small) result first.
    $lines = @(& nvidia-smi --query-gpu=index,name,utilization.gpu,memory.used,memory.total,power.draw,temperature.gpu,clocks.current.graphics --format=csv,noheader,nounits 2>$null)
    if ($LASTEXITCODE -ne 0 -or $lines.Count -eq 0) { return $null }
    $line = $lines[0]
    $values = $line.Split(',') | ForEach-Object { $_.Trim() }
    if ($values.Count -lt 8) { return $null }
    [pscustomobject]@{
        GpuIndex = Get-Numeric $values[0]
        GpuName = $values[1]
        GpuUtilization = Get-Numeric $values[2]
        VramUsedMb = Get-Numeric $values[3]
        VramTotalMb = Get-Numeric $values[4]
        PowerW = Get-Numeric $values[5]
        TemperatureC = Get-Numeric $values[6]
        ClockMhz = Get-Numeric $values[7]
    }
}

function Get-Percentile {
    param([double[]]$Values, [double]$Percentile)
    if ($Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    $rank = ($sorted.Count - 1) * $Percentile
    $lower = [int][Math]::Floor($rank)
    $upper = [int][Math]::Ceiling($rank)
    if ($lower -eq $upper) { return $sorted[$lower] }
    return $sorted[$lower] + ($sorted[$upper] - $sorted[$lower]) * ($rank - $lower)
}

function Get-Median {
    param([double[]]$Values)
    Get-Percentile -Values $Values -Percentile 0.5
}

function Get-SupervisionSnapshot {
    param(
        [Parameter(Mandatory = $true)][string]$JournalPath,
        [Parameter(Mandatory = $true)][string]$GTA6Exe,
        [switch]$AllowPartialTail
    )
    $expected = (Get-CanonicalPath $GTA6Exe).ToLowerInvariant()
    $startedPids = [System.Collections.Generic.HashSet[int]]::new()
    $exitedPids = [System.Collections.Generic.HashSet[int]]::new()
    $exitCodes = [System.Collections.Generic.List[int]]::new()
    $generations = 0
    $closed = $false
    $endCode = $null
    if (Test-Path -LiteralPath $JournalPath -PathType Leaf) {
        $encoding = [System.Text.UTF8Encoding]::new($false, $true)
        # The supervisor keeps an append handle open for the whole run.
        # File.ReadAllText shares only readers, so it would collide with that
        # writer; request read/write/delete sharing explicitly instead.
        $stream = [System.IO.FileStream]::new(
            $JournalPath,
            [System.IO.FileMode]::Open,
            [System.IO.FileAccess]::Read,
            ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
        try {
            $reader = [System.IO.StreamReader]::new($stream, $encoding, $true)
            try { $text = $reader.ReadToEnd() } finally { $reader.Dispose() }
        } finally {
            $stream.Dispose()
        }
        if (-not $text.EndsWith("`n")) {
            if (-not $AllowPartialTail) { throw 'The supervision journal ends with an incomplete record.' }
            # A live sample may catch the supervisor between records. Only the
            # complete prefix is authoritative; the final snapshot requires a
            # newline-terminated file after the supervisor has closed it.
            $lastComplete = $text.LastIndexOf("`n")
            $text = if ($lastComplete -ge 0) { $text.Substring(0, $lastComplete + 1) } else { '' }
        }
        foreach ($line in ($text -split "\r?\n")) {
            if ([string]::IsNullOrWhiteSpace($line)) { continue }
            $fields = $line.Split("`t")
            if ($fields.Count -lt 3) { throw "Malformed supervision journal line: $line" }
            $kind = $fields[0]
            $journalPid = 0
            if (-not [int]::TryParse($fields[2], [ref]$journalPid)) { throw "Invalid supervision PID: $line" }
            if ($kind -eq 'start') {
                if ($fields.Count -lt 4) { throw "Malformed supervision start: $line" }
                $image = [string]::Join("`t", $fields[3..($fields.Count - 1)])
                if ((Get-CanonicalPath $image).ToLowerInvariant() -eq $expected) {
                    if (-not $startedPids.Add($journalPid)) { throw "Duplicate supervision start for PID $journalPid." }
                    $generations++
                }
            } elseif ($kind -eq 'exit') {
                if ($fields.Count -lt 4) { throw "Malformed supervision exit: $line" }
                $code = 0
                if (-not [int]::TryParse($fields[3], [ref]$code)) { throw "Invalid supervision exit code: $line" }
                if ($startedPids.Contains($journalPid) -and $exitedPids.Add($journalPid)) {
                    $exitCodes.Add($code)
                }
            } elseif ($kind -eq 'end') {
                if ($closed) { throw 'Duplicate supervision end event.' }
                $closed = $true
                $endCode = $journalPid
            } else {
                throw "Unknown supervision journal event: $line"
            }
        }
    }
    [pscustomobject]@{
        StartedPids = $startedPids
        Processes = @()
        Generations = $generations
        ExitCodes = $exitCodes.ToArray()
        Closed = $closed
        EndCode = $endCode
    }
}

function Get-SupervisedGTA6Processes {
    param(
        [Parameter(Mandatory = $true)][string]$JournalPath,
        [Parameter(Mandatory = $true)][string]$GTA6Exe,
        [Parameter(Mandatory = $true)][DateTime]$StartedUtc
    )
    $snapshot = Get-SupervisionSnapshot -JournalPath $JournalPath -GTA6Exe $GTA6Exe -AllowPartialTail
    $rows = @(Get-CimInstance Win32_Process -ErrorAction Stop)
    $expected = (Get-CanonicalPath $GTA6Exe).ToLowerInvariant()
    $expectedName = [System.IO.Path]::GetFileName($GTA6Exe)
    $matches = @($rows | Where-Object {
        $snapshot.StartedPids.Contains([int]$_.ProcessId) -and
        $_.Name -ieq $expectedName -and
        $null -ne $_.ExecutablePath -and
        (Get-CanonicalPath $_.ExecutablePath).ToLowerInvariant() -eq $expected -and
        $null -ne $_.CreationDate -and
        ([DateTime]$_.CreationDate).ToUniversalTime() -ge $StartedUtc.AddSeconds(-2)
    })
    $snapshot.Processes = $matches
    $snapshot
}

function Invoke-OneRun {
    param(
        [Parameter(Mandatory = $true)][string]$ProfileName,
        [Parameter(Mandatory = $true)][string]$Label,
        [Parameter(Mandatory = $true)][string]$OutputRoot,
        [Parameter(Mandatory = $true)][string]$GamePath,
        [Parameter(Mandatory = $true)][string]$GTA6Exe
    )
    $runDir = Join-Path $OutputRoot $Label
    New-Item -ItemType Directory -Force -Path $runDir | Out-Null
    $stdout = Join-Path $runDir 'stdout.log'
    $stderr = Join-Path $runDir 'stderr.log'
    $selected = Set-GTA6ProfileEnvironment -Name $ProfileName
    $runCache = if ($Cache) { $Cache } else { Join-Path $runDir 'cache' }
    $env:GTA6_CACHE_DIR = $runCache
    if ($Data) { $env:GTA6_DATA_DIR = $Data }
    if ($Config) { $env:GTA6_CONFIG = $Config }
    $working = Join-Path $runDir 'working'
    $runtimeDirectories = [System.Collections.Generic.List[string]]::new()
    $runtimeDirectories.Add($working)
    $runtimeDirectories.Add($runCache)
    if ($Data) { $runtimeDirectories.Add($Data) }
    New-Item -ItemType Directory -Force -Path $runtimeDirectories.ToArray() | Out-Null

    $start = [DateTime]::UtcNow
    $active = $null
    $cpuByPid = @{}
    $lastTime = $start
    $samples = [System.Collections.Generic.List[object]]::new()
    $exitCodes = [System.Collections.Generic.List[int]]::new()
    $engineExitCodes = [System.Collections.Generic.List[int]]::new()
    $generation = 1
    $timedOut = $false
    $completed = $false
    $engineObserved = $false
    $supervisionClosed = $false
    $supervisionEndCode = $null
    $treeStopAttempted = $false
    $runError = ''

    try {
        $active = Start-Process -FilePath $GTA6Exe -ArgumentList @('run', "`"$GamePath`"", '--execute') `
            -WorkingDirectory $working -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
        $null = $active.Handle
        $engineObserved = $true
        while ($true) {
            $active.Refresh()
            if ($active.HasExited) {
                $exitCodes.Add([int]$active.ExitCode)
                $completed = $true
                break
            }

            $now = [DateTime]::UtcNow
            $wall = ($now - $lastTime).TotalSeconds
            $engineRows = @(Get-CimInstance Win32_Process -Filter "ProcessId=$($active.Id)" -ErrorAction SilentlyContinue)
            $cpuDelta = 0.0
            $workingSet = 0.0
            $privateBytes = 0.0
            $threads = 0
            $processIds = [System.Collections.Generic.List[int]]::new()
            $nextCpuByPid = @{}
            foreach ($engine in $engineRows) {
                # $PID is a read-only PowerShell automatic variable.
                $enginePid = [int]$engine.ProcessId
                $cpu = ([double]$engine.KernelModeTime + [double]$engine.UserModeTime) / 10000000.0
                if ($cpuByPid.ContainsKey($enginePid)) {
                    $cpuDelta += [Math]::Max(0.0, $cpu - [double]$cpuByPid[$enginePid])
                }
                $nextCpuByPid[$enginePid] = $cpu
                $workingSet += [double]$engine.WorkingSetSize
                $privateBytes += [double]$engine.PrivatePageCount
                $threads += [int]$engine.ThreadCount
                $processIds.Add($enginePid)
            }
            $cpuByPid = $nextCpuByPid
            $cpuPercent = if ($wall -gt 0) { ($cpuDelta / $wall * 100.0 / [Environment]::ProcessorCount) } else { 0.0 }
            $gpu = Get-GpuSample
            $samples.Add([pscustomobject]@{
                TimestampUtc = $now.ToString('o')
                ElapsedSeconds = [Math]::Round(($now - $start).TotalSeconds, 3)
                Generation = $generation
                ProcessId = ($processIds -join ';')
                ProcessCpuPercent = [Math]::Round($cpuPercent, 2)
                WorkingSetMb = [Math]::Round($workingSet / 1MB, 2)
                PrivateMb = [Math]::Round($privateBytes / 1MB, 2)
                Threads = $threads
                GpuIndex = if ($null -ne $gpu) { $gpu.GpuIndex } else { $null }
                GpuName = if ($null -ne $gpu) { $gpu.GpuName } else { $null }
                GpuUtilization = if ($null -ne $gpu) { $gpu.GpuUtilization } else { $null }
                VramUsedMb = if ($null -ne $gpu) { $gpu.VramUsedMb } else { $null }
                VramTotalMb = if ($null -ne $gpu) { $gpu.VramTotalMb } else { $null }
                PowerW = if ($null -ne $gpu) { $gpu.PowerW } else { $null }
                TemperatureC = if ($null -ne $gpu) { $gpu.TemperatureC } else { $null }
                ClockMhz = if ($null -ne $gpu) { $gpu.ClockMhz } else { $null }
            })
            $lastTime = $now
            if (($now - $start).TotalSeconds -ge $Seconds) {
                $timedOut = $true
                $treeStopAttempted = $true
                Stop-ProcessTree -ProcessId $active.Id
                $null = $active.WaitForExit(5000)
                $completed = $active.HasExited
                if ($completed) {
                    $exitCodes.Add([int]$active.ExitCode)
                } else {
                    $runError = 'The process tree did not stop after the requested duration.'
                }
                break
            }
            Start-Sleep -Milliseconds 1000
        }
    } catch {
        $runError = $_.Exception.Message
        if ($null -ne $active -and -not $active.HasExited -and -not $treeStopAttempted) {
            try {
                Stop-ProcessTree -ProcessId $active.Id
                $null = $active.WaitForExit(5000)
                if (-not $active.HasExited) { $runError += ' The process tree did not stop.' }
            } catch {
                $runError += ' ' + $_.Exception.Message
            }
        }
    }

    $engineExitCodes = @($exitCodes)
    $supervisionClosed = $completed
    $supervisionEndCode = if ($completed -and $exitCodes.Count -gt 0) { $exitCodes[$exitCodes.Count - 1] } else { $null }
    if (-not $runError) {
        if (-not $engineObserved) { $runError = 'The GTA VI engine process was not observed.' }
        if (-not $timedOut -and -not $completed) { $runError = 'The GTA VI engine process did not exit cleanly.' }
    }

    $duration = ([DateTime]::UtcNow - $start).TotalSeconds
    $samples | Export-Csv -LiteralPath (Join-Path $runDir 'samples.csv') -NoTypeInformation -Encoding utf8

    $stdoutText = if (Test-Path -LiteralPath $stdout) { [System.IO.File]::ReadAllText($stdout) } else { '' }
    $stderrText = if (Test-Path -LiteralPath $stderr) { [System.IO.File]::ReadAllText($stderr) } else { '' }
    $log = $stdoutText + "`n" + $stderrText
    $matches = @([regex]::Matches($log, '(?m)^[^\r\n]*?(?<fps>[0-9]+(?:\.[0-9]+)?) fps, (?<ms>[0-9]+(?:\.[0-9]+)?) ms/frame.*?; (?<gpu>[0-9]+(?:\.[0-9]+)?) on the GPU'))
    $skip = [int][Math]::Ceiling($WarmupSeconds / 5.0)
    $kept = [System.Collections.Generic.List[object]]::new()
    $warmupMethod = 'line-count fallback (engine emits about every five seconds)'
    for ($i = 0; $i -lt $matches.Count; $i++) {
        $match = $matches[$i]
        $timestampText = [regex]::Match($match.Value, '^\s*(?<ts>\d{4}-\d{2}-\d{2}T\S+)').Groups['ts'].Value
        $timestamp = [DateTime]::MinValue
        if ($timestampText -and [DateTime]::TryParse($timestampText, $invariant, [System.Globalization.DateTimeStyles]::RoundtripKind, [ref]$timestamp)) {
            $warmupMethod = 'log timestamps'
            if ($timestamp.ToUniversalTime() -lt $start.AddSeconds($WarmupSeconds)) { continue }
        } elseif ($i -lt $skip) {
            continue
        }
        $kept.Add($match)
    }
    $fps = [double[]]@($kept | ForEach-Object { [double]::Parse($_.Groups['fps'].Value, $invariant) })
    $frameMs = [double[]]@($kept | ForEach-Object { [double]::Parse($_.Groups['ms'].Value, $invariant) })
    $engineGpuMs = [double[]]@($kept | ForEach-Object { [double]::Parse($_.Groups['gpu'].Value, $invariant) })
    $resourceSamples = @($samples | Where-Object { $_.ElapsedSeconds -ge $WarmupSeconds })
    $cpuSamples = [double[]]@($resourceSamples | ForEach-Object { [double]$_.ProcessCpuPercent })
    $gpuRows = @($resourceSamples | Where-Object { $null -ne $_.GpuUtilization })
    $gpuSamples = [double[]]@($gpuRows | ForEach-Object { [double]$_.GpuUtilization })
    $vramSamples = [double[]]@($resourceSamples | Where-Object { $null -ne $_.VramUsedMb } | ForEach-Object { [double]$_.VramUsedMb })
    $errorCount = [regex]::Matches($stderrText, '(?im)ERROR|panic|device removed|TDR|ACCESS_VIOLATION').Count
    $completedNormally = $completed -and [string]::IsNullOrWhiteSpace($runError)
    $stable = $completedNormally -and $engineObserved -and $fps.Count -gt 0 -and $errorCount -eq 0 -and
        ($timedOut -or ($supervisionClosed -and $engineExitCodes.Count -eq $generation -and
            @($engineExitCodes | Where-Object { $_ -ne 0 }).Count -eq 0))
    $rootExitCode = if ($exitCodes.Count -gt 0) { $exitCodes[0] } else { $null }
    $effectiveExitCode = if ($timedOut) { -1 } elseif ($exitCodes.Count -gt 0) { $exitCodes[$exitCodes.Count - 1] } else { $null }
    $firstWorkingSet = if ($resourceSamples.Count) { $resourceSamples[0].WorkingSetMb } else { $null }
    $lastWorkingSet = if ($resourceSamples.Count) { $resourceSamples[$resourceSamples.Count - 1].WorkingSetMb } else { $null }
    $firstVram = if ($vramSamples.Count) { $vramSamples[0] } else { $null }
    $lastVram = if ($vramSamples.Count) { $vramSamples[$vramSamples.Count - 1] } else { $null }

    $summary = [ordered]@{
        label = $Label
        profile = $ProfileName
        profileDescription = $selected.Description
        environment = $selected.Environment
        scenario = $Scenario
        startedUtc = $start.ToString('o')
        durationSeconds = [Math]::Round($duration, 3)
        requestedSeconds = $Seconds
        warmupSeconds = $WarmupSeconds
        warmupMethod = $warmupMethod
        timedOutAtRequestedDuration = $timedOut
        completedNormally = $completedNormally
        stable = $stable
        runError = $runError
        processGenerations = $generation
        processExitCodes = @($engineExitCodes)
        launcherExitCodes = @()
        rootProcess = 'GTA6.exe'
        supervision = 'direct engine process; no installer launcher'
        supervisionJournal = $null
        supervisionClosed = $completed
        cacheIsolation = if ($Cache) { 'user-supplied shared cache' } else { 'per-run cache' }
        engineObserved = $engineObserved
        rootExitCode = $rootExitCode
        effectiveExitCode = $effectiveExitCode
        binarySha256 = (Get-FileHash -LiteralPath $GTA6Exe -Algorithm SHA256).Hash.ToLowerInvariant()
        launcherSha256 = $null
        fps = [ordered]@{
            source = 'engine-one-second-windows-emitted-every-five-seconds'
            samples = $fps.Count
            values = $fps
            median = Get-Median $fps
            p05 = Get-Percentile $fps 0.05
            minimum = if ($fps.Count) { ($fps | Measure-Object -Minimum).Minimum } else { $null }
            maximum = if ($fps.Count) { ($fps | Measure-Object -Maximum).Maximum } else { $null }
        }
        frameTimeMs = [ordered]@{
            source = 'engine-one-second-windows-emitted-every-five-seconds'
            perFramePercentiles = $false
            windowPercentiles = $true
            values = $frameMs
            median = Get-Median $frameMs
            p95 = Get-Percentile $frameMs 0.95
        }
        engineGpuMs = [ordered]@{
            source = 'engine-one-second-windows-emitted-every-five-seconds'
            values = $engineGpuMs
            median = Get-Median $engineGpuMs
            p95 = Get-Percentile $engineGpuMs 0.95
        }
        resources = [ordered]@{
            warmupApplied = $true
            processCpuPercentMedian = Get-Median $cpuSamples
            workingSetPeakMb = if ($resourceSamples.Count) { ($resourceSamples.WorkingSetMb | Measure-Object -Maximum).Maximum } else { $null }
            workingSetDriftMb = if ($null -ne $firstWorkingSet -and $null -ne $lastWorkingSet) { [Math]::Round($lastWorkingSet - $firstWorkingSet, 2) } else { $null }
            privatePeakMb = if ($resourceSamples.Count) { ($resourceSamples.PrivateMb | Measure-Object -Maximum).Maximum } else { $null }
            gpuScope = 'whole device; first NVIDIA adapter; not process-attributed'
            gpuAdapterIndex = if ($gpuRows.Count) { $gpuRows[0].GpuIndex } else { $null }
            gpuAdapterName = if ($gpuRows.Count) { $gpuRows[0].GpuName } else { $null }
            gpuUtilizationMedian = Get-Median $gpuSamples
            vramUsedPeakMb = if ($vramSamples.Count) { ($vramSamples | Measure-Object -Maximum).Maximum } else { $null }
            vramDriftMb = if ($null -ne $firstVram -and $null -ne $lastVram) { [Math]::Round($lastVram - $firstVram, 2) } else { $null }
            gpuSampleCount = $gpuSamples.Count
        }
        stderrErrorSignals = $errorCount
        stdoutLog = $stdout
        stderrLog = $stderr
        samplesCsv = Join-Path $runDir 'samples.csv'
    }
    $summary | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $runDir 'summary.json') -Encoding utf8
    Write-Host ("{0}: {1} fps median, {2} ms median, window-p95 {3} ms, generations {4}, stable {5}, exit {6}, errors {7}" -f `
        $Label, $(if ($null -ne $summary.fps.median) { [Math]::Round($summary.fps.median, 1) } else { 'n/a' }), `
        $(if ($null -ne $summary.frameTimeMs.median) { [Math]::Round($summary.frameTimeMs.median, 1) } else { 'n/a' }), `
        $(if ($null -ne $summary.frameTimeMs.p95) { [Math]::Round($summary.frameTimeMs.p95, 1) } else { 'n/a' }), `
        $generation, $stable, $effectiveExitCode, $errorCount)
    [pscustomobject]$summary
}

if ([string]::IsNullOrWhiteSpace($Exe)) {
    $Exe = Join-Path $root "sdk\Build\package\$Configuration\GTA6.exe"
}
$Exe = Resolve-FullPath $Exe
$Config = Resolve-GTA6Config -Config $Config -Executable $Exe
if ($Config) { $env:GTA6_CONFIG = $Config }
if ([string]::IsNullOrWhiteSpace($Cache)) { $Cache = $env:GTA6_CACHE_DIR }
if ([string]::IsNullOrWhiteSpace($Data)) { $Data = $env:GTA6_DATA_DIR }
if ([string]::IsNullOrWhiteSpace($Data) -and -not $Config) { $Data = Join-Path $root 'saves' }
if ($Cache) { $Cache = Assert-OutsideWorkspace $Cache }
if ($Data) { $Data = Assert-OutsideWorkspace $Data }
$stamp = [DateTime]::Now.ToString('yyyyMMdd-HHmmss')
$safeScenario = ($Scenario -replace '[^A-Za-z0-9_.-]+', '_').Trim('_')
if (-not $safeScenario) { $safeScenario = 'manual' }
$outputRoot = Assert-OutsideWorkspace (Join-Path $root "cache\profiles\$stamp-$safeScenario")
$selected = Get-GTA6Profile -Name $Profile
$candidate = $null
if ($CompareProfile) {
    if ($Profile -ieq $CompareProfile) { throw 'Profile and CompareProfile must be different.' }
    if ($Pairs -lt 2) { throw 'A/B comparison requires at least two AB/BA pairs.' }
    $candidate = Get-GTA6Profile -Name $CompareProfile
}

if ($DryRun) {
    $displayGame = if ($Game) { $Game } elseif ($env:GTA6_GAME_DIR) { $env:GTA6_GAME_DIR } else { '<not selected>' }
    Write-Host "Game       : $displayGame"
    Write-Host "Executable: $Exe"
    Write-Host "Process   : GTA6.exe (direct)"
    Write-Host "Profile   : $($selected.Name)"
    Write-Host "Seconds   : $Seconds (warmup $WarmupSeconds)"
    Write-Host "Output    : $outputRoot"
    foreach ($entry in $selected.Environment.GetEnumerator()) { Write-Host "  $($entry.Key)=$($entry.Value)" }
    if ($candidate) { Write-Host "Compare   : $($candidate.Name), $Pairs AB/BA pairs" }
    $global:LASTEXITCODE = 0
    exit 0
}

$Game = Resolve-GamePath $Game
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "GTA VI engine not found: $Exe" }
New-Item -ItemType Directory -Force -Path $outputRoot | Out-Null
$runs = [System.Collections.Generic.List[object]]::new()

if ($candidate) {
    for ($pair = 1; $pair -le $Pairs; $pair++) {
        $order = if ($pair % 2 -eq 1) { @($Profile, $CompareProfile) } else { @($CompareProfile, $Profile) }
        for ($slot = 0; $slot -lt 2; $slot++) {
            $name = $order[$slot]
            $label = 'pair{0:D2}-{1}-{2}' -f $pair, $(if ($slot -eq 0) { 'A' } else { 'B' }), $name
            $runs.Add((Invoke-OneRun -ProfileName $name -Label $label -OutputRoot $outputRoot -GamePath $Game -GTA6Exe $Exe))
        }
    }
} else {
    $runs.Add((Invoke-OneRun -ProfileName $Profile -Label $Profile -OutputRoot $outputRoot -GamePath $Game -GTA6Exe $Exe))
}

$comparison = $null
if ($candidate) {
    $baselineRuns = @($runs | Where-Object { $_.profile -eq $Profile })
    $candidateRuns = @($runs | Where-Object { $_.profile -eq $CompareProfile })
    $baselineFps = [double[]]@($baselineRuns | Where-Object { $null -ne $_.fps.median } | ForEach-Object { [double]$_.fps.median })
    $candidateFps = [double[]]@($candidateRuns | Where-Object { $null -ne $_.fps.median } | ForEach-Object { [double]$_.fps.median })
    $baselineMs = [double[]]@($baselineRuns | Where-Object { $null -ne $_.frameTimeMs.median } | ForEach-Object { [double]$_.frameTimeMs.median })
    $candidateMs = [double[]]@($candidateRuns | Where-Object { $null -ne $_.frameTimeMs.median } | ForEach-Object { [double]$_.frameTimeMs.median })
    $baselineP95 = [double[]]@($baselineRuns | Where-Object { $null -ne $_.frameTimeMs.p95 } | ForEach-Object { [double]$_.frameTimeMs.p95 })
    $candidateP95 = [double[]]@($candidateRuns | Where-Object { $null -ne $_.frameTimeMs.p95 } | ForEach-Object { [double]$_.frameTimeMs.p95 })
    $baseMedianFps = Get-Median $baselineFps
    $candidateMedianFps = Get-Median $candidateFps
    $baseMedianMs = Get-Median $baselineMs
    $candidateMedianMs = Get-Median $candidateMs
    $baseMedianP95 = Get-Median $baselineP95
    $candidateMedianP95 = Get-Median $candidateP95
    $fpsGain = if ($baseMedianFps -gt 0) { ($candidateMedianFps / $baseMedianFps - 1.0) * 100.0 } else { $null }
    $frameTimeGain = if ($baseMedianMs -gt 0) { (1.0 - $candidateMedianMs / $baseMedianMs) * 100.0 } else { $null }
    $p95Change = if ($baseMedianP95 -gt 0 -and $null -ne $candidateMedianP95) { ($candidateMedianP95 / $baseMedianP95 - 1.0) * 100.0 } else { $null }
    $stable = @($runs | Where-Object { -not $_.stable }).Count -eq 0
    $noP95Regression = $null -eq $p95Change -or $p95Change -le 5.0
    $adopt = $stable -and $null -ne $frameTimeGain -and $frameTimeGain -ge 10.0 -and $noP95Regression
    $recommendation = if (-not $stable) {
        'keep baseline; at least one run was unstable'
    } elseif ($null -eq $frameTimeGain) {
        'keep baseline; no comparable frame-time samples'
    } elseif ($frameTimeGain -lt 10.0) {
        'keep baseline; candidate did not meet the 10% frame-time gate'
    } elseif (-not $noP95Regression) {
        'keep baseline; candidate regressed the one-second-window p95 by more than 5%'
    } else {
        'candidate meets the frame-time and window-p95 gates; run a one-hour stability soak before changing defaults'
    }
    $comparison = [ordered]@{
        baseline = $Profile
        candidate = $CompareProfile
        pairs = $Pairs
        baselineMedianFps = $baseMedianFps
        candidateMedianFps = $candidateMedianFps
        fpsGainPercent = $fpsGain
        frameTimeReductionPercent = $frameTimeGain
        baselineWindowP95Ms = $baseMedianP95
        candidateWindowP95Ms = $candidateMedianP95
        windowP95ChangePercent = $p95Change
        stableRuns = $stable
        recommendation = $recommendation
    }
    $comparison | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $outputRoot 'comparison.json') -Encoding utf8
    Write-Host ("Comparison: FPS {0:N1}%; frame time {1:N1}%; window-p95 {2:N1}%; {3}" -f $fpsGain, $frameTimeGain, $p95Change, $recommendation)
}

$campaign = [ordered]@{
    scenario = $Scenario
    outputRoot = $outputRoot
    runs = $runs
    comparison = $comparison
}
$campaign | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $outputRoot 'campaign.json') -Encoding utf8
$failed = @($runs | Where-Object { -not $_.stable }).Count -gt 0
$global:LASTEXITCODE = if ($failed) { 1 } else { 0 }
Write-Host "Profile report: $outputRoot\campaign.json"
if ($failed) { Write-Warning 'At least one run was unstable; Profile.bat exits with code 1.' }
exit $global:LASTEXITCODE
