$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$engine = Join-Path $root 'sdk\Build\rust-diag\diag\GTA6.exe'
$source = Join-Path $root 'saves-test\saves-r59'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r70.progress.txt'
$expectedEngineHash = '7abc4cbe2539e344f8514450bd9dd2aa6204ac2eea425cd1a0db1db181e41ac6'
$expectedSettingsHash = '558c63ca0073281e52487c52238be017ced26837d62e49f896f00acf537a4d22'
if (-not (Test-Path -LiteralPath $engine -PathType Leaf)) { throw "Diagnostic engine missing: $engine" }
$engineHash = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.ToLowerInvariant()
if ($engineHash -ne $expectedEngineHash) { throw "Engine differs from r69: $engineHash" }
$engineText = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($engine))
foreach ($markerText in @('GTA6_UPLOAD_POOL', 'taken again from the idle pool')) {
    if (-not $engineText.Contains($markerText)) { throw "Engine is missing pool marker: $markerText" }
}
$sourceSettings = Join-Path $source '7952987A\storage\settings\settings.xml'
$settingsHash = (Get-FileHash -LiteralPath $sourceSettings -Algorithm SHA256).Hash.ToLowerInvariant()
if ($settingsHash -ne $expectedSettingsHash) { throw "Source settings differ from r69: $settingsHash" }
if (@(Get-Process GTA6 -ErrorAction SilentlyContinue).Count -gt 0) { throw 'GTA6 is already running' }
foreach ($side in @('a','b')) {
    $clone = Join-Path $root "saves-test\saves-r70$side"
    if (Test-Path -LiteralPath $clone) { throw "Refusing to replace an existing save clone: $clone" }
    Copy-Item -LiteralPath $source -Destination $clone -Recurse
    $cloneSettings = Join-Path $clone '7952987A\storage\settings\settings.xml'
    $cloneHash = (Get-FileHash -LiteralPath $cloneSettings -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($cloneHash -ne $settingsHash) { throw "Clone settings differ from source: $clone" }
}
foreach ($name in @('GTA6_FILL_PARALLEL','GTA6_JOURNAL_WROTE_FAST','GTA6_COPY_PLAIN','GTA6_SPREAD','GTA6_BIND_JUMP','GTA6_RT_SCALE','GTA6_RENDER_SCALE','GTA6_DESCRIPTOR_BATCH','GTA6_HOST_REAL','GTA6_SCRATCH_POOL','GTA6_LIST_POOL','GTA6_UPLOAD_POOL')) {
    Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}
function Wait-Quiescent {
    $tries = 0
    while (@(Get-Process GTA6 -ErrorAction SilentlyContinue).Count -gt 0 -and $tries -lt 24) {
        Start-Sleep -Seconds 5; $tries += 1
    }
    if (@(Get-Process GTA6 -ErrorAction SilentlyContinue).Count -gt 0) { throw 'GTA6 did not exit before the next run' }
    Start-Sleep -Seconds 45
}
Set-Content -Path $marker -Value "start $(Get-Date -Format o) engine=$engineHash settings=$settingsHash"
try {
    $env:GTA6_UPLOAD_POOL = '0'
    & $harness -Seconds 360 -Label 'upload-pool-off-r70a' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $root 'saves-test\saves-r70a') -CaptureAt @(250,330) `
        -RequireGameplayAfter 150 -MinimumDraws 2000
    Add-Content -Path $marker -Value "off-done $(Get-Date -Format o)"
    Wait-Quiescent
    $env:GTA6_UPLOAD_POOL = '1'
    & $harness -Seconds 360 -Label 'upload-pool-on-r70b' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $root 'saves-test\saves-r70b') -CaptureAt @(250,330) `
        -RequireGameplayAfter 150 -MinimumDraws 2000
    Add-Content -Path $marker -Value "on-done $(Get-Date -Format o)"
} finally {
    Remove-Item Env:GTA6_UPLOAD_POOL -ErrorAction SilentlyContinue
}
$finalHash = (Get-FileHash -LiteralPath $engine -Algorithm SHA256).Hash.ToLowerInvariant()
if ($finalHash -ne $engineHash) { throw "Engine changed during the pair: $finalHash" }
Add-Content -Path $marker -Value "pair-done $(Get-Date -Format o) engine=$finalHash"
