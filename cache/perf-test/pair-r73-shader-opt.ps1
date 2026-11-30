$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r73.progress.txt'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$prior = $env:GTA6_SHADER_OPT
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# One variable only: the exact DXIL clean-up passes. The shipped default is 0;
# 63 enables every pass. No resolution, texture, synchronization or title input
# setting changes. The candidate gets a solo preflight first so its cold shader
# and pipeline cache cannot be mistaken for steady-state performance.
foreach ($side in @('preflight', 'a', 'b')) {
    $clone = Join-Path $root "saves-shader-opt-$stamp-$side"
    Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
}

function Wait-Quiescent {
    $tries = 0
    while (@(Get-Process GTA6 -ErrorAction SilentlyContinue).Count -gt 0 -and $tries -lt 24) {
        Start-Sleep -Seconds 5; $tries += 1
    }
    Start-Sleep -Seconds 45
}

try {
    $env:GTA6_SHADER_OPT = '63'
    & $harness -Seconds 180 -Label 'shader-opt-r73-preflight' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $root "saves-shader-opt-$stamp-preflight") -CaptureAt @(150, 170) `
        -DisplayMode '3840x2160' -RequireGameplayAfter 120 -MinimumDraws 2000
    Add-Content -Path $marker -Value "preflight-done $(Get-Date -Format o)"
    Wait-Quiescent

    $env:GTA6_SHADER_OPT = '0'
    & $harness -Seconds 300 -Label 'shader-opt-r73a-off' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $root "saves-shader-opt-$stamp-a") -CaptureAt @(160, 250) `
        -DisplayMode '3840x2160' -RequireGameplayAfter 120 -MinimumDraws 2000
    Add-Content -Path $marker -Value "off-done $(Get-Date -Format o)"
    Wait-Quiescent

    $env:GTA6_SHADER_OPT = '63'
    & $harness -Seconds 300 -Label 'shader-opt-r73b-on' -Keys $keys -Engine $engine `
        -DataDir (Join-Path $root "saves-shader-opt-$stamp-b") -CaptureAt @(160, 250) `
        -DisplayMode '3840x2160' -RequireGameplayAfter 120 -MinimumDraws 2000
    Add-Content -Path $marker -Value "on-done $(Get-Date -Format o)"
    Add-Content -Path $marker -Value 'pair-done'
}
finally {
    if ($null -eq $prior) { Remove-Item Env:GTA6_SHADER_OPT -ErrorAction SilentlyContinue }
    else { $env:GTA6_SHADER_OPT = $prior }
}
