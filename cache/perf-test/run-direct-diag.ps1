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
    [string]$KeysFrames = '',
    [string]$DataDir = '',
    [string]$CacheDir = '',
    [ValidateSet('cold', 'warm')][string]$CacheMode = 'cold',
    [string]$SharedCacheDir = '',
    [string]$SceneId = '',
    [string]$GameDir = '',
    [string]$Engine = '',
    [int[]]$CaptureAt = @(),
    [int[]]$CaptureFrames = @(),
    [switch]$ExactCapture,
    [switch]$RelativeCapture,
    [int]$EntryDraws = 1500,
    [int]$RequireGameplayAfter = 0,
    [int]$MinimumDraws = 2000,
    # Variables du moteur en plus des reglages structures, sous la forme
    # NOM=valeur. Appliquees en dernier : un A/B ne se joue qu'en changeant
    # LA, et chaque valeur atterrit dans environment/ du summary.json.
    [string[]]$Variables = @()
)

$ErrorActionPreference = 'Stop'
$CaptureAt = @($CaptureAt | ForEach-Object { "$_" -split '[,\s]+' } | Where-Object { $_ } | ForEach-Object { [int]$_ })
$CaptureFrames = @($CaptureFrames | ForEach-Object { "$_" -split '[,\s]+' } | Where-Object { $_ } | ForEach-Object { [int]$_ })
if ($ExactCapture -and $CaptureFrames.Count -eq 0) {
    throw 'ExactCapture requires explicit CaptureFrames (presentation ordinals).'
}
if ($CacheMode -eq 'warm' -and -not $SharedCacheDir -and -not $CacheDir) {
    throw 'Warm cache requires CacheDir or SharedCacheDir.'
}
if (-not $SceneId) { $SceneId = $Label }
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
# Un binaire plus ancien que la source ne mesure pas le depot. Le 1er decembre,
# une porte A/A a joue le GTA6.exe de la veille au soir : il ne contenait ni la
# porte du recensement d'horloge ni la coupe d'entree, et ses chiffres ne
# decrivaient aucune version du depot. La course est refusee avant la depense.
if (-not (Test-Path -LiteralPath $engine -PathType Leaf)) {
    throw "Diagnostics engine missing: $engine"
}
$engineItem = Get-Item -LiteralPath $engine
$newestSource = @(Get-ChildItem -LiteralPath (Join-Path $root 'sdk\Engine') -Recurse -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Extension -in '.rs', '.toml', '.cpp', '.h', '.hlsl' -and $_.FullName -notmatch '\\Build\\' } |
    Sort-Object LastWriteTime -Descending)[0]
if ($newestSource -and $newestSource.LastWriteTime -gt $engineItem.LastWriteTime) {
    throw ("Binaire plus vieux que la source : {0} ({1:yyyy-MM-dd HH:mm:ss}) contre {2} ({3:yyyy-MM-dd HH:mm:ss}). Reconstruire le diagnostic ou passer -Engine." -f
        $engine, $engineItem.LastWriteTime, $newestSource.FullName, $newestSource.LastWriteTime)
}
Write-Host ("ENGINE=$engine SIZE={0} MODIFIE={1:yyyy-MM-dd HH:mm:ss} SHA256={2}" -f
    $engineItem.Length, $engineItem.LastWriteTime,
    (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash)
$gameDir = if ($GameDir) { $GameDir } else { Join-Path $root 'content\Game' }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$outDir = Join-Path $root ("cache\perf-test\$stamp-$Label")
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
if ($CacheDir) {
    $cacheDir = if ([System.IO.Path]::IsPathRooted($CacheDir)) { $CacheDir } else { Join-Path $root $CacheDir }
} elseif ($CacheMode -eq 'warm') {
    $cacheDir = if ([System.IO.Path]::IsPathRooted($SharedCacheDir)) { $SharedCacheDir } else { Join-Path $root $SharedCacheDir }
    if (-not (Test-Path -LiteralPath $cacheDir)) { throw "Warm cache directory missing: $cacheDir" }
} else {
    $cacheDir = Join-Path $outDir 'cache'
}
New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
$dataDir = if ($DataDir) {
    if ([System.IO.Path]::IsPathRooted($DataDir)) { $DataDir } else { Join-Path $root $DataDir }
} else {
    Join-Path $root 'saves'
}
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

function Write-FolderManifest {
    param(
        [string]$Folder,
        [string]$Name,
        [string]$Kind,
        [string]$State = ''
    )
    $directory = if ([System.IO.Path]::IsPathRooted($Folder)) { $Folder } else { Join-Path $root $Folder }
    if (-not (Test-Path -LiteralPath $directory)) {
        return [pscustomobject]@{
            kind = $Kind
            state = $State
            path = $directory
            exists = $false
            files = 0
            bytes = 0
            fingerprint = ''
        }
    }
    $items = @(Get-ChildItem -LiteralPath $directory -File -Recurse -Force -ErrorAction SilentlyContinue |
        Sort-Object FullName)
    $lines = [System.Collections.Generic.List[string]]::new()
    $bytes = 0L
    foreach ($item in $items) {
        $relative = $item.FullName.Substring($directory.Length).TrimStart('\', '/')
        $sha = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        $lines.Add("$relative|$($item.Length)|$($item.LastWriteTimeUtc.ToString('o'))|$sha")
        $bytes += $item.Length
    }
    $fingerprint = if ($lines.Count) {
        $temp = Join-Path ([System.IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N') + '.manifest')
        [System.IO.File]::WriteAllLines($temp, $lines)
        (Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash.ToLowerInvariant()
        Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
    } else { '' }
    $outFile = Join-Path $outDir "$Name.json"
    $manifest = [pscustomobject]@{
        kind = $Kind
        state = $State
        path = $directory
        exists = $true
        files = $items.Count
        bytes = $bytes
        fingerprint = $fingerprint
        entries = @($lines)
    }
    $manifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $outFile -Encoding utf8
    $manifest.PSObject.Copy()
}

$source = [ordered]@{}
try {
    $gitHead = (& git -C $root rev-parse HEAD).Trim()
    $gitBranch = (& git -C $root rev-parse --abbrev-ref HEAD).Trim()
    $gitDirty = @(& git -C $root status --porcelain -unormal)
    $patchFile = Join-Path $outDir 'source.patch'
    & git -C $root diff --binary | Set-Content -LiteralPath $patchFile -Encoding utf8
    $patchSize = if (Test-Path -LiteralPath $patchFile) { (Get-Item -LiteralPath $patchFile).Length } else { 0 }
    $patchHash = if ($patchSize) {
        (Get-FileHash -LiteralPath $patchFile -Algorithm SHA256).Hash.ToLowerInvariant()
    } else { '' }
    $trackedHash = (& git -C $root ls-files -s).Trim() | Sort-Object | Out-String
    $trackedDigest = if ($trackedHash) {
        $temp = Join-Path ([System.IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N') + '.tracked')
        Set-Content -LiteralPath $temp -Value $trackedHash -Encoding utf8
        (Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash.ToLowerInvariant()
        Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
    } else { '' }
    $source = [ordered]@{
        commit = $gitHead
        branch = $gitBranch
        dirtyEntries = $gitDirty.Count
        dirty = @($gitDirty)
        trackedFingerprint = $trackedDigest
        patchSha256 = $patchHash
        patchBytes = $patchSize
    }
    $source | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $outDir 'source.json') -Encoding utf8
} catch {
    $source = [ordered]@{ error = $_.Exception.Message }
}

$initialCache = Write-FolderManifest $cacheDir 'cache-before-run' 'cache' $CacheMode
$scene = Write-FolderManifest $dataDir 'scene' 'data-directory' ''

# Clear the whole engine namespace first. An inherited variable is otherwise
# silently accepted by a later default and breaks both A/A and A/B isolation.
foreach ($name in @([Environment]::GetEnvironmentVariables().Keys |
    Where-Object { $_ -like 'GTA6_*' } | Sort-Object)) {
    [Environment]::SetEnvironmentVariable($name, $null)
}
$setEnvironment = [ordered]@{}
function Set-Gta6Environment([string]$Name, $Value) {
    $text = "$Value"
    [Environment]::SetEnvironmentVariable($Name, $text)
    $setEnvironment[$Name] = $text
}

$engineSize = (Get-Item -LiteralPath $engine).Length
Set-Gta6Environment 'GTA6_GAME_DIR' $gameDir
Set-Gta6Environment 'GTA6_CACHE_DIR' $cacheDir
Set-Gta6Environment 'GTA6_DATA_DIR' $dataDir
Set-Gta6Environment 'GTA6_FRAME_LOG' '1'
Set-Gta6Environment 'GTA6_LOG' $LogFilter
Set-Gta6Environment 'GTA6_FULLSCREEN' '1'
Set-Gta6Environment 'GTA6_SCENE_ID' $SceneId
if ($DisplayMode) { Set-Gta6Environment 'GTA6_DISPLAY_MODE' $DisplayMode }
if ($Keys) { Set-Gta6Environment 'GTA6_KEYS' $Keys }
if ($KeysFrames) { Set-Gta6Environment 'GTA6_KEYS_FRAMES' $KeysFrames }
if ($ExactCapture) {
    $captureDir = Join-Path $outDir 'exact-capture'
    New-Item -ItemType Directory -Force -Path $captureDir | Out-Null
    Set-Gta6Environment 'GTA6_CAPTURE' $captureDir
    Set-Gta6Environment 'GTA6_CAPTURE_FRAMES' ($CaptureFrames -join ',')
    Set-Gta6Environment 'GTA6_CAPTURE_EXACT' '1'
    if ($RelativeCapture) {
        Set-Gta6Environment 'GTA6_CAPTURE_RELATIVE' '1'
        Set-Gta6Environment 'GTA6_CAPTURE_ENTRY_DRAWS' "$EntryDraws"
    }
}
if ($Profile) {
    Set-Gta6Environment 'GTA6_PROFILE' '1'
    Set-Gta6Environment 'GTA6_PROFILE_HZ' "$ProfileHz"
    Set-Gta6Environment 'GTA6_PROFILE_AFTER' "$ProfileAfter"
    Set-Gta6Environment 'GTA6_PROFILE_FOR' "$ProfileFor"
    Set-Gta6Environment 'GTA6_PROFILE_EVERY' "$ProfileEvery"
    Set-Gta6Environment 'GTA6_PROFILE_OUT' (Join-Path $outDir 'cpu-profile.txt')
}
foreach ($pair in @($Variables)) {
    $name, $value = "$pair" -split '=', 2
    if (-not $name) { throw "Variable mal formee (attendu NOM=valeur): $pair" }
    if ($name -notlike 'GTA6_*') { throw "Hors namespace du moteur: $name" }
    Set-Gta6Environment $name $value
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
$optiscalerLines = @()
$detileLines = @()
$displayLines = @()
foreach ($file in @($stdout, $stderr)) {
    if (Test-Path -LiteralPath $file) {
        $text = Get-Content -LiteralPath $file
        $fpsLines += @($text | Where-Object { $_ -match '\d+(\.\d+)? fps, \d+(\.\d+)? ms/frame' } | ForEach-Object { [string]$_ })
        $frameLines += @($text | Where-Object { $_ -match 'frame times|usual frame|long frame' } | ForEach-Object { [string]$_ })
        $pipelineLines += @($text | Where-Object { $_ -match 'pipeline library|host pipelines all made|roots_made' } | ForEach-Object { [string]$_ })
        $shaderLines += @($text | Where-Object { $_ -match 'shader containers|shader cache|shader from the cache|translated and cached' } | ForEach-Object { [string]$_ })
        $optiscalerLines += @($text | Where-Object { $_ -match 'OptiScaler|FidelityFX' } | ForEach-Object { [string]$_ })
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
$finalCache = Write-FolderManifest $cacheDir 'cache-after-run' 'cache' $CacheMode
$exactCaptures = @()
if ($ExactCapture) {
    $captureDir = Join-Path $outDir 'exact-capture'
    foreach ($manifestFile in @(Get-ChildItem -LiteralPath $captureDir -Filter 'frame-*-exact.json' -File -ErrorAction SilentlyContinue |
        Sort-Object Name)) {
        $manifest = Get-Content -LiteralPath $manifestFile.FullName -Raw | ConvertFrom-Json
        $png = Join-Path $captureDir "frame-$($manifest.frame).png"
        $exactCaptures += [pscustomobject]@{
            frame = $manifest.frame
            playOffset = $manifest.play_offset
            entryFrame = $manifest.entry_frame
            manifest = $manifestFile.FullName
            png = $png
            pngSha256 = if (Test-Path -LiteralPath $png) {
                (Get-FileHash -LiteralPath $png -Algorithm SHA256).Hash.ToLowerInvariant()
            } else { '' }
            sceneId = $manifest.scene_id
            sourceWidth = $manifest.source_width
            sourceHeight = $manifest.source_height
            outputWidth = $manifest.output_width
            outputHeight = $manifest.output_height
            width = $manifest.width
            height = $manifest.height
            format = $manifest.format
            pixelsBlake3 = $manifest.pixels_blake3
        }
    }
    if ($RelativeCapture) {
        # En mode relatif, les numeros demandes sont des ecarts a l'entree en
        # jeu ; le manifeste porte play_offset, et le numero absolu varie.
        $missing = @($CaptureFrames | Where-Object { $f = $_; -not ($exactCaptures | Where-Object { $_.playOffset -eq $f }) })
        if ($missing.Count) {
            throw "Exact capture missing for play offset(s): $($missing -join ', '). Evidence: $outDir"
        }
        $noEntry = @($exactCaptures | Where-Object { -not $_.entryFrame })
        if ($noEntry.Count) {
            throw "Play entry was never seen; relative captures are meaningless. Evidence: $outDir"
        }
    } else {
        $missing = @($CaptureFrames | Where-Object { $f = $_; -not ($exactCaptures | Where-Object { $_.frame -eq $f }) })
        if ($missing.Count) {
            throw "Exact capture missing for frame(s): $($missing -join ', '). Evidence: $outDir"
        }
    }
    $wrongScene = @($exactCaptures | Where-Object { $_.sceneId -ne $SceneId })
    if ($wrongScene.Count) { throw "Exact capture scene id mismatch: $outDir" }
    $noPng = @($exactCaptures | Where-Object { -not $_.pngSha256 })
    if ($noPng.Count) {
        throw "Exact capture manifest without its PNG for frame(s): $(@($noPng | ForEach-Object { $_.frame }) -join ', '). Evidence: $outDir"
    }
    $wrongSize = @($exactCaptures | Where-Object { $_.format -ne 'RGBA8' })
    if ($wrongSize.Count) { throw "Exact capture is not RGBA8: $outDir" }
}
$environment = [ordered]@{}
foreach ($name in @([Environment]::GetEnvironmentVariables().Keys |
    Where-Object { $_ -like 'GTA6_*' } | Sort-Object)) {
    $environment[$name] = [Environment]::GetEnvironmentVariable($name)
}
$summary = [ordered]@{
    label = $Label
    profile = [bool]$Profile
    requestedSeconds = $Seconds
    gameplayCheck = [ordered]@{
        required = [bool]($RequireGameplayAfter -gt 0)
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
    cacheMode = $CacheMode
    sceneId = $SceneId
    source = $source
    engine = $engine
    engineSha256 = $engineHash
    engineBytes = $engineSize
    gameDir = $gameDir
    cacheDir = $cacheDir
    cacheBeforeRun = $initialCache
    cacheAfterRun = $finalCache
    dataDir = $dataDir
    sceneManifest = $scene
    settingsFile = if ($settingsFile) { $settingsFile.FullName } else { '' }
    settingsSha256 = $settingsHash
    displayMode = $DisplayMode
    scriptedKeys = $Keys
    scriptedKeysFrames = $KeysFrames
    exactCapture = [bool]$ExactCapture
    captureFrames = @($CaptureFrames)
    exactCaptures = @($exactCaptures)
    captures = @($captures)
    environment = $environment
    environmentSetByHarness = @($setEnvironment)
    profileAfter = if ($Profile) { $ProfileAfter } else { $null }
    profileFor = if ($Profile) { $ProfileFor } else { $null }
    profileEvery = if ($Profile) { $ProfileEvery } else { $null }
    exitCode = $(if ($p.HasExited) { $p.ExitCode } else { $null })
    window = $window
    displayLines = $displayLines
    pipelineLineCount = $pipelineLines.Count
    shaderLineCount = $shaderLines.Count
    optiscalerLineCount = $optiscalerLines.Count
    optiscalerTail = @($optiscalerLines | Select-Object -Last 40 | ForEach-Object { $s = [string]$_; if ($s.Length -gt 800) { $s.Substring(0, 800) } else { $s } })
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
if ($stopReason -eq 'process-exited') {
    throw "GTA6 exited at $($p.ExitCode) before the requested duration. Evidence: $outDir"
}
Write-Host "Output: $outDir"
Write-Host "Engine SHA256: $engineHash"
Write-Host "FPS lines: $($fpsLines.Count)"
Write-Host "GPU detile lines: $($detileLines.Count)"
Write-Host "OptiScaler/FidelityFX lines: $($optiscalerLines.Count)"
foreach ($line in ($detileLines | Select-Object -Last 24)) { Write-Host $line }
foreach ($line in ($optiscalerLines | Select-Object -Last 24)) { Write-Host $line }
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
