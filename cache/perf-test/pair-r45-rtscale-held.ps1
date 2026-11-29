$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r45.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# The 27/11 verdict that "pixel work does not bind" (24,7 us per record, four times
# fewer pixels bought 5,6 ms) was read while the submit thread was the spine: few
# draws, everything waiting on the CPU. In a held scene the card owns the frame
# (208,4 ms of 326,1 ms inside the title's lists, compute 52 % / mesh 41 %). Judge the
# divisor again where it can matter, on the binary the founder plays, one variable:
# GTA6_RT_SCALE. Captures at three moments so the 4K image can be compared, not just
# the millisecond.
foreach ($side in @('a', 'b')) {
    $clone = Join-Path $root "saves-r45$side"
    if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
    Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
}

if ($env:GTA6_RT_SCALE) { Remove-Item Env:GTA6_RT_SCALE }
& $harness -Seconds 360 -Label 'echelle-un-r45a-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r45a') -CaptureAt @(150, 240, 320)
Add-Content -Path $marker -Value "scale-1-done $(Get-Date -Format o)"

$env:GTA6_RT_SCALE = '2'
& $harness -Seconds 360 -Label 'echelle-deux-r45b-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r45b') -CaptureAt @(150, 240, 320)
Remove-Item Env:GTA6_RT_SCALE
Add-Content -Path $marker -Value "scale-2-done $(Get-Date -Format o)"
Add-Content -Path $marker -Value 'pair-done'
