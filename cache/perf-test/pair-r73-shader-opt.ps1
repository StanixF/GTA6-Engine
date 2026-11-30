$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r73.progress.txt'
$startedAtUtc = (Get-Date).ToUniversalTime()
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$prior = $env:GTA6_SHADER_OPT
if (@(Get-Process GTA6 -ErrorAction SilentlyContinue).Count -ne 0) {
    throw 'Another GTA6 process is active; no concurrent measurement is allowed.'
}
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# One variable only: the exact DXIL clean-up passes. The shipped default is 0;
# 47 = DEAD | FOLD | REUSE | FACTS | FIRST. LOADS (16) stays off because
# reusing a UAV read across another thread's possible write is not exact.
# No resolution, texture, synchronization or title input setting changes.
# The candidate gets a solo preflight first so its cold shader
# and pipeline cache cannot be mistaken for steady-state performance.
$saveRoot = Join-Path $root 'saves-test'
$source = Join-Path $saveRoot 'saves-r59'
foreach ($side in @('preflight', 'a', 'b')) {
    $clone = Join-Path $saveRoot "saves-shader-opt-$stamp-$side"
    Copy-Item -LiteralPath $source -Destination $clone -Recurse
}

function Wait-Quiescent {
    $tries = 0
    while (@(Get-Process GTA6 -ErrorAction SilentlyContinue).Count -gt 0 -and $tries -lt 24) {
        Start-Sleep -Seconds 5; $tries += 1
    }
    Start-Sleep -Seconds 45
}

function Read-CheckedRun([string]$Label) {
    $dir = Get-ChildItem -LiteralPath (Join-Path $root 'cache\perf-test') -Directory |
        Where-Object { $_.Name -like "*-$Label" -and $_.CreationTimeUtc -ge $startedAtUtc } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($null -eq $dir) { throw "No summary directory for $Label" }
    $path = Join-Path $dir.FullName 'summary.json'
    if (-not (Test-Path -LiteralPath $path)) { throw "No summary for $Label" }
    $summary = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    $line = @($summary.displayLines | Where-Object { $_ -match 'presenting to a window' } | Select-Object -Last 1)
    $match = [regex]::Match([string]$line[0], 'source_width.*?=(\d+).*?source_height.*?=(\d+).*?output_width.*?=(\d+).*?output_height.*?=(\d+)')
    if (-not $match.Success) { throw "No measured presentation size for $Label" }
    if ([int]$match.Groups[1].Value -ne 3840 -or [int]$match.Groups[2].Value -ne 2160) {
        throw "$Label did not present a 3840x2160 source"
    }
    if (-not $summary.gameplayCheck.passed) { throw "$Label did not hold a gameplay scene" }
    if (@($summary.captures).Count -lt 2 -or @($summary.captures | Where-Object { -not $_.success }).Count -ne 0) {
        throw "$Label did not produce two successful captures"
    }
    [pscustomobject]@{
        Summary = $summary
        Engine = $summary.engineSha256
        Settings = $summary.settingsSha256
        Source = "$($match.Groups[1].Value)x$($match.Groups[2].Value)"
        Output = "$($match.Groups[3].Value)x$($match.Groups[4].Value)"
    }
}

try {
    $env:GTA6_SHADER_OPT = '47'
    & $harness -Seconds 180 -Label 'shader-opt-r73-preflight' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $saveRoot "saves-shader-opt-$stamp-preflight") -CaptureAt @(150, 170) `
        -DisplayMode '3840x2160' -RequireGameplayAfter 120 -MinimumDraws 2000
    $preflight = Read-CheckedRun 'shader-opt-r73-preflight'
    Add-Content -Path $marker -Value "preflight-done $(Get-Date -Format o) source=$($preflight.Source) output=$($preflight.Output)"
    Wait-Quiescent

    $env:GTA6_SHADER_OPT = '0'
    & $harness -Seconds 300 -Label 'shader-opt-r73a-off' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $saveRoot "saves-shader-opt-$stamp-a") -CaptureAt @(160, 250) `
        -DisplayMode '3840x2160' -RequireGameplayAfter 120 -MinimumDraws 2000
    $off = Read-CheckedRun 'shader-opt-r73a-off'
    if ($off.Engine -ne $preflight.Engine -or $off.Settings -ne $preflight.Settings -or $off.Output -ne $preflight.Output) {
        throw 'The control changed binary, settings or output size from the preflight'
    }
    Add-Content -Path $marker -Value "off-done $(Get-Date -Format o) source=$($off.Source) output=$($off.Output)"
    Wait-Quiescent

    $env:GTA6_SHADER_OPT = '47'
    & $harness -Seconds 300 -Label 'shader-opt-r73b-on' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $saveRoot "saves-shader-opt-$stamp-b") -CaptureAt @(160, 250) `
        -DisplayMode '3840x2160' -RequireGameplayAfter 120 -MinimumDraws 2000
    $on = Read-CheckedRun 'shader-opt-r73b-on'
    if ($on.Engine -ne $off.Engine -or $on.Settings -ne $off.Settings -or $on.Output -ne $off.Output) {
        throw 'The candidate changed binary, settings or output size from the control'
    }
    Add-Content -Path $marker -Value "on-done $(Get-Date -Format o) source=$($on.Source) output=$($on.Output)"
    Add-Content -Path $marker -Value 'pair-done'
}
finally {
    if ($null -eq $prior) { Remove-Item Env:GTA6_SHADER_OPT -ErrorAction SilentlyContinue }
    else { $env:GTA6_SHADER_OPT = $prior }
}
