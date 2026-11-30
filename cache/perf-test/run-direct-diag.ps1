param(
    [int]$Seconds = 360,
    [string]$Label = 'direct-diag',
    [switch]$Profile,
    [string]$LogFilter = 'info',
    [int]$ProfileHz = 500,
    [int]$ProfileAfter = 0,
    [int]$ProfileFor = 300,
    [int]$ProfileEvery = 30,
    [string]$DisplayMode = '',
    [string]$Keys = '',
    [string]$DataDir = '',
    [string]$GameDir = '',
    [string]$Engine = '',
    [int[]]$CaptureAt = @(),
    [int]$RequireGameplayAfter = 0,
    [int]$MinimumDraws = 2000
)

$ErrorActionPreference = 'Stop'
$CaptureAt = @($CaptureAt | ForEach-Object { "$_" -split '[,\s]+' } | Where-Object { $_ } | ForEach-Object { [int]$_ })
if ($RequireGameplayAfter -lt 0 -or $RequireGameplayAfter -gt $Seconds) {
    throw 'RequireGameplayAfter must be between zero and Seconds.'
}
if ($MinimumDraws -le 0) {
    throw 'MinimumDraws must be positive.'
}
foreach ($second in $CaptureAt) {
    if ($second -lt 0 -or $second -gt $Seconds) {
        throw "CaptureAt $second must be between zero and Seconds ($Seconds). Quote comma-separated values on a French locale."
    }
}
if ($RequireGameplayAfter -gt 0) {
    $CaptureAt = @($CaptureAt + $RequireGameplayAfter | Sort-Object -Unique)
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
function Get-LogElapsedSeconds([string]$line, [datetime]$startedUtc) {
    $stamp = [regex]::Match($line, '(?<utc>\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z)')
    if (-not $stamp.Success) { return $null }
    try {
        $at = [datetimeoffset]::Parse(
            $stamp.Groups['utc'].Value,
            [cultureinfo]::InvariantCulture,
            [System.Globalization.DateTimeStyles]::AssumeUniversal)
        return ($at.UtcDateTime - $startedUtc).TotalSeconds
    } catch {
        return $null
    }
}

# A redirected tracing stream can stay buffered until the process closes. A
# window title already reporting enough draws proves that the run is in play;
# it only prevents a premature timeout. The full journal read below still has
# to find a timestamped qualified line or the saved verdict fails.
function Test-GameplayTimeout {
    param(
        [double]$Elapsed,
        [int]$RequireAfter,
        [bool]$QualifiedLine,
        [int]$WindowDraws,
        [int]$MinimumDraws
    )
    return ($RequireAfter -gt 0 -and $Elapsed -ge $RequireAfter -and
        -not $QualifiedLine -and $WindowDraws -lt $MinimumDraws)
}
$engine = if ($Engine) { $Engine } else { Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe' }
$gameDir = if ($GameDir) { $GameDir } else { Join-Path $root 'content\Game' }
$cacheDir = Join-Path $root 'cache'
$dataDir = if ($DataDir) { $DataDir } else { Join-Path $root 'saves' }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$outDir = Join-Path $root ("cache\perf-test\$stamp-$Label")
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$stdout = Join-Path $outDir 'stdout.log'
$stderr = Join-Path $outDir 'stderr.log'
$stdin = Join-Path $outDir 'stdin.empty'
New-Item -ItemType File -Force -Path $stdin | Out-Null

if (-not (Test-Path -LiteralPath $engine -PathType Leaf)) {
    throw "Diagnostics engine missing: $engine"
}
if (-not (Test-Path -LiteralPath (Join-Path $gameDir 'game_scarlett_master.exe') -PathType Leaf)) {
    throw "Configured title missing under $gameDir"
}
if (Get-Process -Name GTA6 -ErrorAction SilentlyContinue) {
    throw 'A GTA6 process is already running; refusing a concurrent session.'
}

$env:GTA6_GAME_DIR = $gameDir
$env:GTA6_CACHE_DIR = $cacheDir
$env:GTA6_DATA_DIR = $dataDir
$env:GTA6_FRAME_LOG = '1'
$env:GTA6_LOG = $LogFilter
$env:GTA6_FULLSCREEN = '1'
if ($DisplayMode) {
    $env:GTA6_DISPLAY_MODE = $DisplayMode
} else {
    Remove-Item Env:GTA6_DISPLAY_MODE -ErrorAction SilentlyContinue
}
if ($Keys) {
    $env:GTA6_KEYS = $Keys
} else {
    Remove-Item Env:GTA6_KEYS -ErrorAction SilentlyContinue
}
Remove-Item Env:GTA6_SHADER_CACHE_KEY -ErrorAction SilentlyContinue
if ($Profile) {
    $env:GTA6_PROFILE = '1'
    $env:GTA6_PROFILE_HZ = "$ProfileHz"
    $env:GTA6_PROFILE_AFTER = "$ProfileAfter"
    $env:GTA6_PROFILE_FOR = "$ProfileFor"
    $env:GTA6_PROFILE_EVERY = "$ProfileEvery"
    $env:GTA6_PROFILE_OUT = Join-Path $outDir 'cpu-profile.txt'
} else {
    Remove-Item Env:GTA6_PROFILE -ErrorAction SilentlyContinue
    Remove-Item Env:GTA6_PROFILE_HZ -ErrorAction SilentlyContinue
    Remove-Item Env:GTA6_PROFILE_AFTER -ErrorAction SilentlyContinue
    Remove-Item Env:GTA6_PROFILE_FOR -ErrorAction SilentlyContinue
    Remove-Item Env:GTA6_PROFILE_EVERY -ErrorAction SilentlyContinue
    Remove-Item Env:GTA6_PROFILE_OUT -ErrorAction SilentlyContinue
}

$captures = [System.Collections.Generic.List[object]]::new()
if ($CaptureAt.Count -gt 0) {
    Add-Type -AssemblyName System.Drawing
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Gta6ScreenCapture {
    [DllImport("user32.dll")]
    public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")]
    public static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")]
    private static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
    [DllImport("user32.dll")]
    private static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")]
    private static extern void SwitchToThisWindow(IntPtr hWnd, bool fAltTab);
    [DllImport("user32.dll")]
    private static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);

    // CopyFromScreen grabs the desktop, so the title must be the window the
    // desktop shows. Windows refuses SetForegroundWindow to a process whose
    // thread is not the one holding the focus lock (r53b/r53c lost both
    // captures that way, r44/r45/r51/r52 all five). The documented way round is
    // to join the foreground thread's input queue, which lets the call through,
    // and an ALT tap on its own releases the lock for the next call.
    public static bool TryForeground(IntPtr handle) {
        if (GetForegroundWindow() == handle) {
            return true;
        }
        uint own = GetCurrentThreadId();
        for (int tryRound = 0; tryRound < 3; tryRound++) {
            IntPtr fg = GetForegroundWindow();
            uint other = 0;
            uint fgThread = GetWindowThreadProcessId(fg, out other);
            bool attached = fgThread != 0 && fgThread != own &&
                AttachThreadInput(fgThread, own, true);
            keybd_event(0x12, 0, 0, UIntPtr.Zero);          // ALT down
            keybd_event(0x12, 0, 2, UIntPtr.Zero);          // ALT up
            ShowWindow(handle, 9);                          // SW_RESTORE
            BringWindowToTop(handle);
            SetForegroundWindow(handle);
            SwitchToThisWindow(handle, true);
            if (attached) {
                AttachThreadInput(fgThread, own, false);
            }
            for (int attempt = 0; attempt < 40; attempt++) {
                if (GetForegroundWindow() == handle) {
                    return true;
                }
                System.Threading.Thread.Sleep(25);
            }
        }
        return GetForegroundWindow() == handle;
    }
}
'@
    [Gta6ScreenCapture]::SetProcessDpiAwarenessContext([IntPtr]::new(-4)) | Out-Null
}
$captureIndex = 0
$engineHash = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.ToLowerInvariant()
# The title's own saved settings belong to the environment: `fsrQuality` moves
# the grid the scene is shaded on, so two runs with different `saves` are not an
# A/B. Stamped here so a difference shows up before a number gets compared.
$settingsFile = Get-ChildItem -LiteralPath $dataDir -Recurse -Filter settings.xml -ErrorAction SilentlyContinue |
    Select-Object -First 1
$settingsHash = if ($settingsFile) {
    (Get-FileHash -LiteralPath $settingsFile.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
} else { '' }
$started = Get-Date
$startedUtc = $started.ToUniversalTime()
$p = Start-Process -FilePath $engine -WorkingDirectory $root `
    -RedirectStandardOutput $stdout -RedirectStandardError $stderr -RedirectStandardInput $stdin -PassThru
$samples = [System.Collections.Generic.List[object]]::new()
$window = $null
$stopReason = ''
$firstGameplaySecond = $null
$liveMaxDraws = 0
$windowMaxDraws = 0
$fpsDrawPattern = '([\d.]+) fps, [\d.]+ ms/frame .*?(\d+) draws/frame, dropped (\d+)'
$windowDrawPattern = '(\d+) draws/frame'

try {
    while (((Get-Date) - $started).TotalSeconds -lt $Seconds) {
        $p.Refresh()
        $gpu = ''
        try {
            $gpu = (& nvidia-smi --query-gpu=utilization.gpu,utilization.memory,memory.used,power.draw,clocks.current.graphics,temperature.gpu --format=csv,noheader,nounits 2>$null) -join ' '
        } catch { }
        $gp = Get-Process -Id $p.Id -ErrorAction SilentlyContinue | Select-Object -First 1
        $w = $null
        if ($gp -and $gp.MainWindowHandle -ne 0) {
            $w = [pscustomobject]@{
                title = $gp.MainWindowTitle
                clientW = $gp.MainWindowHandle
            }
            $window = $gp.MainWindowTitle
            $windowMatch = [regex]::Match($window, $windowDrawPattern)
            if ($windowMatch.Success) {
                $windowDraws = [int]$windowMatch.Groups[1].Value
                if ($windowDraws -gt $windowMaxDraws) { $windowMaxDraws = $windowDraws }
            }
        }
        $samples.Add([pscustomobject]@{
            seconds = [Math]::Round(((Get-Date) - $started).TotalSeconds, 1)
            gpu = $gpu
            cpuSeconds = if ($gp) { [Math]::Round($gp.CPU, 2) } else { $null }
            workingSetMB = if ($gp) { [Math]::Round($gp.WorkingSet64 / 1MB, 1) } else { $null }
            privateMB = if ($gp) { [Math]::Round($gp.PrivateMemorySize64 / 1MB, 1) } else { $null }
            window = $window
            responding = if ($gp) { $gp.Responding } else { $null }
        })
        if ($p.HasExited) {
            $stopReason = 'process-exited'
            break
        }
        $elapsed = ((Get-Date) - $started).TotalSeconds
        foreach ($log in @($stdout, $stderr)) {
            if (-not (Test-Path -LiteralPath $log)) { continue }
            foreach ($line in (Get-Content -LiteralPath $log -Tail 80)) {
                $match = [regex]::Match($line, $fpsDrawPattern)
                if (-not $match.Success) { continue }
                $draws = [int]$match.Groups[2].Value
                if ($draws -gt $liveMaxDraws) { $liveMaxDraws = $draws }
                if ($RequireGameplayAfter -eq 0 -or $draws -lt $MinimumDraws) { continue }
                $lineElapsed = Get-LogElapsedSeconds $line $startedUtc
                if ($null -eq $lineElapsed) { $lineElapsed = $elapsed }
                if ($lineElapsed -ge 0 -and $lineElapsed -le $RequireGameplayAfter) {
                    $candidate = [Math]::Floor($lineElapsed)
                    if ($null -eq $firstGameplaySecond -or $candidate -lt $firstGameplaySecond) {
                        $firstGameplaySecond = $candidate
                    }
                }
            }
        }
        if (Test-GameplayTimeout -Elapsed $elapsed -RequireAfter $RequireGameplayAfter `
            -QualifiedLine ($null -ne $firstGameplaySecond) -WindowDraws $windowMaxDraws `
            -MinimumDraws $MinimumDraws) {
            $stopReason = 'gameplay-timeout'
        }
        while ($captureIndex -lt $CaptureAt.Count -and $elapsed -ge $CaptureAt[$captureIndex]) {
            [int]$captureSecond = [int]$CaptureAt[$captureIndex]
            $captureFile = Join-Path $outDir ("screen-{0:000}s.png" -f $captureSecond)
            $width = [Gta6ScreenCapture]::GetSystemMetrics(0)
            $height = [Gta6ScreenCapture]::GetSystemMetrics(1)
            $gp = Get-Process -Id $p.Id -ErrorAction SilentlyContinue | Select-Object -First 1
            $foreground = $false
            $failure = 'GTA6 window unavailable'
            if ($gp -and $gp.MainWindowHandle -ne 0) {
                $foreground = [Gta6ScreenCapture]::TryForeground($gp.MainWindowHandle)
                if (-not $foreground) { $failure = 'GTA6 could not be brought to the foreground' }
            }
            if ($foreground) {
                $bitmap = [System.Drawing.Bitmap]::new($width, $height)
                $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
                try {
                    $graphics.CopyFromScreen(0, 0, 0, 0, [System.Drawing.Size]::new($width, $height))
                    $bitmap.Save($captureFile, [System.Drawing.Imaging.ImageFormat]::Png)
                    $captures.Add([pscustomobject]@{
                        seconds = $captureSecond
                        path = $captureFile
                        width = $width
                        height = $height
                        success = $true
                        window = $gp.MainWindowTitle
                        failure = $null
                    })
                } finally {
                    $graphics.Dispose()
                    $bitmap.Dispose()
                }
            } else {
                $captures.Add([pscustomobject]@{
                    seconds = $captureSecond
                    path = $null
                    width = $width
                    height = $height
                    success = $false
                    window = $null
                    failure = $failure
                })
            }
            $captureIndex++
        }
        if ($stopReason) { break }
        Start-Sleep -Seconds 2
    }
    if (-not $stopReason) { $stopReason = 'duration-complete' }
} finally {
    $p.Refresh()
    if (-not $p.HasExited) {
        & taskkill.exe /PID $p.Id /T /F 2>$null | Out-Null
        try {
            $null = $p.WaitForExit(15000)
        } catch {
            throw "GTA6 did not close after taskkill: $($_.Exception.Message)"
        }
        if (-not $p.HasExited) {
            throw 'GTA6 is still running 15 seconds after taskkill.'
        }
    }
}

$fpsLines = @()
$frameLines = @()
$pipelineLines = @()
$shaderLines = @()
$detileLines = @()
$displayLines = @()
foreach ($file in @($stdout, $stderr)) {
    if (Test-Path -LiteralPath $file) {
        $text = Get-Content -LiteralPath $file
        $fpsLines += @($text | Where-Object { $_ -match '\d+(\.\d+)? fps, \d+(\.\d+)? ms/frame' } | ForEach-Object { [string]$_ })
        $frameLines += @($text | Where-Object { $_ -match 'frame times|usual frame|long frame' } | ForEach-Object { [string]$_ })
        $pipelineLines += @($text | Where-Object { $_ -match 'pipeline library|host pipelines all made|roots_made' } | ForEach-Object { [string]$_ })
        $shaderLines += @($text | Where-Object { $_ -match 'shader containers|shader cache|shader from the cache|translated and cached' } | ForEach-Object { [string]$_ })
        $detileLines += @($text | Where-Object { $_ -match 'GPU detile stage|GPU texture detile setup|texture detile compute' } | ForEach-Object { [string]$_ })
        $displayLines += @($text | Where-Object { $_ -match 'display mode reported|presenting to a window|title window fitted|viewport|fullscreen' } | ForEach-Object { [string]$_ })
    }
}
$maxDraws = $liveMaxDraws
foreach ($line in $fpsLines) {
    $match = [regex]::Match($line, $fpsDrawPattern)
    if ($match.Success -and [int]$match.Groups[2].Value -gt $maxDraws) {
        $maxDraws = [int]$match.Groups[2].Value
    }
}
if ($RequireGameplayAfter -gt 0 -and $null -eq $firstGameplaySecond) {
    $firstQualifiedElapsed = $null
    foreach ($line in $fpsLines) {
        $match = [regex]::Match($line, $fpsDrawPattern)
        if (-not $match.Success -or [int]$match.Groups[2].Value -lt $MinimumDraws) { continue }
        $lineElapsed = Get-LogElapsedSeconds $line $startedUtc
        if ($null -eq $lineElapsed -or $lineElapsed -lt 0 -or $lineElapsed -gt $RequireGameplayAfter) { continue }
        if ($null -eq $firstQualifiedElapsed -or $lineElapsed -lt $firstQualifiedElapsed) {
            $firstQualifiedElapsed = $lineElapsed
        }
    }
    if ($null -ne $firstQualifiedElapsed) {
        $firstGameplaySecond = [Math]::Floor($firstQualifiedElapsed)
        if ($stopReason -eq 'gameplay-timeout') {
            $stopReason = 'gameplay-confirmed-after-log-flush'
        }
    }
}
$environment = [ordered]@{}
foreach ($name in @('GTA6_LATE_WAIT', 'GTA6_ASYNC_PRESENT', 'GTA6_ASYNC_SUBMIT', 'GTA6_QUEUE_WAIT', 'GTA6_SPLIT_WAITS', 'GTA6_CUT_WAITS', 'GTA6_JOIN_PARTS', 'GTA6_RELAY', 'GTA6_GPU_TIMING', 'GTA6_GPU_DETILE', 'GTA6_GPU_DETILE_SETUP_TEST', 'GTA6_GPU_DETILE_COMPUTE_TEST', 'GTA6_GPU_DETILE_SOURCE_REFRESH_TEST', 'GTA6_GPU_DETILE_DISPATCH_TEST', 'GTA6_GPU_DETILE_PLANS_TEST', 'GTA6_GPU_DETILE_SHARED_BUFFER_TEST', 'GTA6_GPU_DETILE_ASYNC_TEST', 'GTA6_GPU_DETILE_VERIFY_TEST', 'GTA6_D3D12_DEBUG', 'GTA6_DROP_DETAIL', 'GTA6_CLAMP_REPORT', 'GTA6_RT_SCALE', 'GTA6_RT_SCALE_WIDTH', 'GTA6_RT_SCALE_HEIGHT', 'GTA6_COPY_CENSUS', 'GTA6_BIND_JUMP', 'GTA6_INDIRECT_WINDOW', 'GTA6_TEXTURE_STAGE_MB', 'GTA6_HEAP_TEXTURES', 'GTA6_COPY_PLAIN', 'GTA6_SCRATCH_POOL', 'GTA6_UPLOAD_POOL', 'GTA6_LIST_POOL', 'GTA6_REFRESH_ONCE', 'GTA6_WIDE_REFRESH', 'GTA6_VIEW_KNOWN', 'GTA6_JOURNAL_SHARED', 'GTA6_WAVE_ATOMIC_ADD', 'GTA6_COMPUTE_GROUP64', 'GTA6_CARD_FETCH_INFLIGHT', 'GTA6_CARD_FETCH_INFLIGHT_MB', 'GTA6_CARD_PIECE_KB', 'GTA6_CARD_BUFFERS', 'GTA6_CARD_REHASH_RUNS', 'GTA6_QUEUE2', 'GTA6_QUEUE2_REFETCH', 'GTA6_QUEUE2_LANDING_MB', 'GTA6_THREAD_CACHE', 'GTA6_DISPATCH_SCALE_REPORT', 'GTA6_HOST_WAVE', 'GTA6_FSR_NATIVE', 'GTA6_VIEW_LIMIT', 'GTA6_SHADER_OPT', 'GTA6_FULLSCREEN', 'GTA6_CARD_METER', 'GTA6_CARD_METER_PIPELINES', 'GTA6_CARD_METER_LIST_DETAIL', 'GTA6_CARD_METER_FRAMES', 'GTA6_CARD_METER_ROWS', 'GTA6_REFRESH_ONCE', 'GTA6_MESH_TEST', 'GTA6_WIDE_REFRESH', 'GTA6_REFRESH_SPLIT', 'GTA6_DROPPED_NAMES', 'GTA6_TEXTURE_NO_WAIT', 'GTA6_FFX_TITLE_DLL', 'GTA6_HOST_REAL', 'GTA6_RENDER_SCALE', 'GTA6_TEX_TURN', 'GTA6_FILL_PARALLEL', 'GTA6_JOURNAL_WROTE_FAST', 'GTA6_DESCRIPTOR_BATCH', 'GTA6_COPY_PLAIN', 'GTA6_SPREAD', 'GTA6_FSR_NATIVE_RATIO', 'GTA6_FSR_NATIVE_SCALE', 'GTA6_FSR_NATIVE_POOL', 'GTA6_FSR_NATIVE_TEXTURE')) {
    $environment[$name] = [Environment]::GetEnvironmentVariable($name)
}
$summary = [ordered]@{
    label = $Label
    profile = [bool]$Profile
    requestedSeconds = $Seconds
    gameplayCheck = [ordered]@{
        requireAfterSeconds = $RequireGameplayAfter
        minimumDraws = $MinimumDraws
        firstQualifiedSecond = $firstGameplaySecond
        observedMaxDraws = $maxDraws
        observedMaxWindowDraws = $windowMaxDraws
        passed = $(($RequireGameplayAfter -eq 0) -or ($null -ne $firstGameplaySecond))
        stopReason = $stopReason
    }
    startedUtc = $started.ToUniversalTime().ToString('o')
    endedUtc = (Get-Date).ToUniversalTime().ToString('o')
    engine = $engine
    engineSha256 = $engineHash
    gameDir = $gameDir
    cacheDir = $cacheDir
    dataDir = $dataDir
    settingsFile = if ($settingsFile) { $settingsFile.FullName } else { '' }
    settingsSha256 = $settingsHash
    displayMode = $DisplayMode
    scriptedKeys = $Keys
    captures = @($captures)
    environment = $environment
    profileAfter = if ($Profile) { $ProfileAfter } else { $null }
    profileFor = if ($Profile) { $ProfileFor } else { $null }
    profileEvery = if ($Profile) { $ProfileEvery } else { $null }
    exitCode = $(if ($p.HasExited) { $p.ExitCode } else { $null })
    window = $window
    displayLines = $displayLines
    pipelineLineCount = $pipelineLines.Count
    shaderLineCount = $shaderLines.Count
    detileLineCount = $detileLines.Count
    detileTail = @($detileLines | Select-Object -Last 32 | ForEach-Object { $s = [string]$_; if ($s.Length -gt 600) { $s.Substring(0, 600) } else { $s } })
    pipelineTail = @($pipelineLines | Select-Object -Last 8 | ForEach-Object { $s = [string]$_; if ($s.Length -gt 600) { $s.Substring(0, 600) } else { $s } })
    shaderTail = @($shaderLines | Select-Object -Last 8 | ForEach-Object { $s = [string]$_; if ($s.Length -gt 600) { $s.Substring(0, 600) } else { $s } })
    fpsTail = @($fpsLines | Select-Object -Last 12 | ForEach-Object { $s = [string]$_; if ($s.Length -gt 600) { $s.Substring(0, 600) } else { $s } })
    frameTail = @($frameLines | Select-Object -Last 20)
    fpsCount = $fpsLines.Count
    lastGpuSamples = @($samples | Select-Object -Last 12)
}
$summary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $outDir 'summary.json') -Encoding utf8
$samples | Export-Csv -LiteralPath (Join-Path $outDir 'samples.csv') -NoTypeInformation -Encoding utf8
Write-Host "Output: $outDir"
Write-Host "Engine SHA256: $engineHash"
Write-Host "FPS lines: $($fpsLines.Count)"
Write-Host "GPU detile lines: $($detileLines.Count)"
foreach ($line in ($detileLines | Select-Object -Last 24)) { Write-Host $line }
foreach ($line in ($fpsLines | Select-Object -Last 4)) { Write-Host $line }
foreach ($line in ($pipelineLines | Select-Object -Last 4)) { Write-Host $line }
foreach ($line in ($shaderLines | Select-Object -Last 2)) { Write-Host $line }
foreach ($s in ($samples | Select-Object -Last 3)) { Write-Host ("t=" + $s.seconds + "s gpu=" + $s.gpu + " rss=" + $s.workingSetMB + "MB") }
if ($RequireGameplayAfter -gt 0) {
    Write-Host ("Gameplay gate: {0}; first qualified={1}; max draws={2}; stop={3}" -f `
        $(if ($null -ne $firstGameplaySecond) { 'PASS' } else { 'FAIL' }), `
        $(if ($null -eq $firstGameplaySecond) { 'none' } else { $firstGameplaySecond }), `
        $maxDraws, $stopReason)
    if ($null -eq $firstGameplaySecond) {
        throw "No reading reached $MinimumDraws draws/frame within $RequireGameplayAfter seconds. Evidence saved in $outDir"
    }
}
