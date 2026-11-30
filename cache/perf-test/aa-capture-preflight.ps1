# Preflight court de la capture exacte RELATIVE : verifie que le binaire joue
# ecrit bien un PNG source 4K + son manifeste avec entry_frame et play_offset,
# et que l'entree en jeu est detectee. 150 s, une seule course, avant la porte
# A/A complete (deux courses de 200 s).
param(
    [string]$BaseCache = 'cache\perf-test\cache-aa-20261130-205947',
    [int]$Seconds = 150,
    # Variables du moteur a transmettre au harness (GTA6_CLOCK_STEP=33333 pour
    # la porte A/A horloge pilotee).
    [string[]]$Variables = @()
)
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$seed = Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight'
$seedDir = Join-Path $root "cache\perf-test\saves-aa-preflight-$stamp"
$cacheProbe = Join-Path $root "cache\perf-test\cache-aa-probe-$stamp"
Copy-Item -LiteralPath $seed -Destination $seedDir -Recurse
# Son propre cache : le cache chauffe de reference ne doit pas recevoir les
# ecritures d'une course de verification.
$cacheSrc = if ([System.IO.Path]::IsPathRooted($BaseCache)) { $BaseCache } else { Join-Path $root $BaseCache }
if (-not (Test-Path -LiteralPath $cacheSrc)) { throw "Cache de reference absent: $cacheSrc" }
Copy-Item -LiteralPath $cacheSrc -Destination $cacheProbe -Recurse
$presses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
& (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label 'aa-capture-preflight' `
    -SceneId "aa-preflight-$stamp" `
    -DataDir $seedDir `
    -CacheMode 'warm' `
    -CacheDir $cacheProbe `
    -RequireGameplayAfter ($Seconds - 10) `
    -MinimumDraws 2000 `
    -ExactCapture -RelativeCapture `
    -CaptureFrames @(5, 25) `
    -KeysFrames ($presses -join ',') `
    -Variables @($Variables)
Write-Host ('PREFLIGHT_EXIT=' + $LASTEXITCODE)
$dir = Get-ChildItem -LiteralPath (Join-Path $root 'cache\perf-test') -Directory -Filter '*-aa-capture-preflight' |
    Sort-Object Name | Select-Object -Last 1
Write-Host ('RUN_DIR=' + $dir.FullName)
Get-ChildItem -LiteralPath (Join-Path $dir.FullName 'exact-capture') -File |
    ForEach-Object { Write-Host ('  ' + $_.Name + ' ' + $_.Length) }
