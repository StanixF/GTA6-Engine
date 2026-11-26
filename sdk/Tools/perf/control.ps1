<#
  Le controle de la frame : meme scene, memes touches, memes reglages, plus les
  metadonnees qui rendent une mesure comparable a la suivante : empreinte du
  binaire, empreinte des reglages du titre, compte de pipelines hotes crees,
  octets lus sur disque et defauts de page.

  Usage : powershell -File control.ps1 -Seconds 360 -Label ctrl-01
#>
param(
    [int]$Seconds = 360,
    [string]$Label = 'ctrl',
    [string]$Root = 'D:\Grand Theft Auto VI',
    [string]$Keys = '150:Enter:1.5,180:Enter:1.5,210:Enter:1.5,240:Enter:1.5',
    [string]$DisplayMode = '',
    [switch]$Profile
)
$ErrorActionPreference = 'Stop'
$engine = Join-Path $Root 'sdk\Build\rust-diag\diag\GTA6.exe'
$gameDir = Join-Path $Root 'content\Game'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$outDir = Join-Path $Root "cache\perf-test\$stamp-$Label"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
foreach ($f in @($engine, (Join-Path $gameDir 'game_scarlett_master.exe'))) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { throw "manquant: $f" }
}
if (Get-Process -Name GTA6 -ErrorAction SilentlyContinue) { throw 'un GTA6 tourne deja' }
$saves = Get-ChildItem -LiteralPath (Join-Path $Root 'saves') -Recurse -Filter settings.xml | Select-Object -First 1
$env:GTA6_GAME_DIR = $gameDir
$env:GTA6_CACHE_DIR = Join-Path $Root 'cache'
$env:GTA6_DATA_DIR = Join-Path $Root 'saves'
$env:GTA6_FRAME_LOG = '1'
$env:GTA6_LOG = 'info'
$env:GTA6_FULLSCREEN = '1'
if ($DisplayMode) { $env:GTA6_DISPLAY_MODE = $DisplayMode } else { Remove-Item Env:GTA6_DISPLAY_MODE -ErrorAction SilentlyContinue }
if ($Keys) { $env:GTA6_KEYS = $Keys } else { Remove-Item Env:GTA6_KEYS -ErrorAction SilentlyContinue }
if ($Profile) { $env:GTA6_CARD_METER = '1' } else { Remove-Item Env:GTA6_CARD_METER -ErrorAction SilentlyContinue }
foreach ($n in @('GTA6_GPU_DETILE', 'GTA6_RT_SCALE', 'GTA6_INPLACE', 'GTA6_SHADER_CACHE_KEY', 'GTA6_D3D12_DEBUG', 'GTA6_CARD_REHASH_RUNS', 'GTA6_LEVELS_ON_DEMAND')) {
    Remove-Item "Env:$n" -ErrorAction SilentlyContinue
}
$engineSha = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.ToLowerInvariant()
$settingsSha = if ($saves) { (Get-FileHash -LiteralPath $saves.FullName -Algorithm SHA256).Hash.ToLowerInvariant() } else { '' }
$stdout = Join-Path $outDir 'stdout.log'
$stderr = Join-Path $outDir 'stderr.log'
$stdin = Join-Path $outDir 'stdin.empty'
New-Item -ItemType File -Force -Path $stdin | Out-Null
$started = Get-Date
$p = Start-Process -FilePath $engine -WorkingDirectory $Root -RedirectStandardOutput $stdout -RedirectStandardError $stderr -RedirectStandardInput $stdin -PassThru
$samples = [System.Collections.Generic.List[object]]::new()
$prev = $null
try {
    while (((Get-Date) - $started).TotalSeconds -lt $Seconds) {
        $p.Refresh()
        $io = $null
        try {
            $io = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "Name='GTA6'" | Select-Object -First 1
        } catch { }
        $row = [ordered]@{ seconds = [Math]::Round(((Get-Date) - $started).TotalSeconds, 1) }
        if ($io) {
            $row.ioReadMB = [Math]::Round($io.IOReadBytesPersec / 1MB, 1)
            $row.ioWriteMBps = $io.IOWriteBytesPersec
            $row.softFaultsPerSec = $io.PageFaultsPersec`n            $row.hardFaultsPerSec = $io.PageReadsPersec
            $row.workingSetMB = [Math]::Round($io.WorkingSet / 1MB, 1)
        }
        try {
            $row.gpu = (& nvidia-smi --query-gpu=utilization.gpu,memory.used,power.draw,clocks.current.graphics --format=csv,noheader,nounits) -join ' '
        } catch { $row.gpu = '' }
        if ($io) {
            $row.ioReadMB = [Math]::Round($io.IOReadBytes / 1MB, 1)
            if ($prev -and $null -ne $prev.ioReadMB) {
                $dt = $row.seconds - $prev.seconds
                if ($dt -gt 0) { $row.ioReadMBdelta = [Math]::Round(($row.ioReadMB - $prev.ioReadMB) / $dt, 2) }
            }
        }
        $samples.Add([pscustomobject]$row) | Out-Null
        if ($io) { $prev = $row }
        if ($p.HasExited) { break }
        Start-Sleep -Seconds 2
    }
} finally {
    $p.Refresh()
    if (-not $p.HasExited) { & taskkill.exe /PID $p.Id /T /F 2>$null | Out-Null }
}
$text = @()
foreach ($f in @($stderr, $stdout)) { if (Test-Path -LiteralPath $f) { $text += @(Get-Content -LiteralPath $f) } }
$frames = @($text | Where-Object { $_ -match 'fps, [0-9.]+ ms/frame' } | ForEach-Object { [string]$_ })
$pipelines = @($text | Where-Object { $_ -match 'host pipeline' } | ForEach-Object { [string]$_ })
function Get-Stamp($line) {
    $m = [regex]::Match($line, '(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})')
    if (-not $m.Success) { return $null }
    return [DateTime]::ParseExact($m.Groups[1].Value, 'yyyy-MM-ddTHH:mm:ss', [System.Globalization.CultureInfo]::InvariantCulture)
}
$first = if ($frames.Count) { Get-Stamp $frames[0] } else { $null }
$mid = 0
$late = 0
$psosMid = 0
$psosLate = 0
$tail = @()
if ($first) {
    foreach ($l in $frames) {
        $s = Get-Stamp $l
        if (-not $s) { continue }
        $d = ($s - $first).TotalSeconds
        if ($d -ge 120) { $late++ }
        if ($d -ge 240 -and $d -le 350) {
            $mid++
            if ($tail.Count -lt 6) {
                $t = $l -replace '\x1b\[[0-9;]*[A-Za-z]', ''
                $tail += $(if ($t.Length -gt 300) { $t.Substring(0, 300) } else { $t })
            }
        }
    }
    foreach ($l in $pipelines) {
        $s = Get-Stamp $l
        if (-not $s) { continue }
        $d = ($s - $first).TotalSeconds
        if ($d -ge 120) { $psosLate++ }
        if ($d -ge 240 -and $d -le 350) { $psosMid++ }
    }
}
$io = @($samples | Where-Object { $null -ne $_.ioReadMB -and $_.seconds -ge 240 } | Select-Object -Last 25)
$report = [ordered]@{
    label           = $Label
    startedUtc      = $started.ToUniversalTime().ToString('o')
    seconds         = $Seconds
    engine          = $engine
    engineSha256    = $engineSha
    settingsFile    = if ($saves) { $saves.FullName } else { '' }
    settingsSha256  = $settingsSha
    displayMode     = $DisplayMode
    scriptedKeys    = $Keys
    profile         = [bool]$Profile
    environment     = [ordered]@{
        GTA6_RT_SCALE        = $env:GTA6_RT_SCALE
        GTA6_GPU_DETILE      = $env:GTA6_GPU_DETILE
        GTA6_INPLACE         = $env:GTA6_INPLACE
        GTA6_LEVELS_ON_DEMAND = $env:GTA6_LEVELS_ON_DEMAND
        GTA6_CARD_REHASH_RUNS = $env:GTA6_CARD_REHASH_RUNS
    }
    frameLinesTotal = $frames.Count
    window240to350  = [ordered]@{ frameLines = $mid; hostPipelinesMade = $psosMid }
    after120s       = [ordered]@{ frameLines = $late; hostPipelinesMade = $psosLate }
    frameTail       = $tail
    diskAndFaults   = [ordered]@{
        ioReadMBpsLate   = @($io | ForEach-Object { $_.ioReadMBdelta })
        faultsPerSecLate = @($io | ForEach-Object { $_.softFaultsPerSec })`n        hardFaultsPerSecLate = @($io | ForEach-Object { $_.hardFaultsPerSec })
        workingSetMBLate = @($samples | Select-Object -Last 3 | ForEach-Object { $_.workingSetMB })
        gpuLate          = @($samples | Select-Object -Last 3 | ForEach-Object { $_.gpu })
    }
}
$report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $outDir 'control.json') -Encoding utf8
$samples | Export-Csv -LiteralPath (Join-Path $outDir 'samples.csv') -NoTypeInformation -Encoding utf8
Write-Host "controle: $outDir"
Write-Host "binaire: $engineSha"
Write-Host "reglages: $settingsSha"
Write-Host "frames 240-350s: $mid   pipelines hotes dans la fenetre: $psosMid   apres 120s: $psosLate   (total: $($frames.Count))"
