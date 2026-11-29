$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\nretele-deux-r48.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# The 29/11 pair (16:38-16:50) settled the divisor on milliseconds only: side B never
# got a capture, because the harness needs the game window foreground and did not get
# it. This course re-plays the same held scene at GTA6_RT_SCALE=2 on the delivered
# binary with captures at three moments, so the 4K image can be looked at - the
# acceptance says the divisor is free, but "without hurting quality" has to be seen.
$clone = Join-Path $root 'saves-r48'
if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse

$env:GTA6_RT_SCALE = '2'
& $harness -Seconds 300 -Label 'echelle-deux-netrete-r48' -Keys $keys -Engine $engine `
    -DataDir $clone -CaptureAt @(170, 250, 295)
Remove-Item Env:GTA6_RT_SCALE
Add-Content -Path $marker -Value "scale-2-captures-done $(Get-Date -Format o)"
Add-Content -Path $marker -Value 'run-done'
