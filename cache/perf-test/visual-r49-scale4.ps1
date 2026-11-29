$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\nretele-quatre-r49.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

# ÷2 paid -23,0 % on the played binary (pair 16:38-16:50) but costs the chain-link fence and the hair strands, and
# still leaves the settled frame at ~240 ms, 3,6 times above the 67 ms gate. The 27/11 archive claimed ~145 ms at a
# quarter divisor, never reproduced on this binary. This course plays ÷4 with the same key recipe and three captures,
# so the founder can be given the real price of the next step instead of an old number.
$clone = Join-Path $root 'saves-r49'
if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse

$env:GTA6_RT_SCALE = '4'
& $harness -Seconds 300 -Label 'echelle-quatre-netrete-r49' -Keys $keys -Engine $engine `
    -DataDir $clone -CaptureAt @(170, 250, 295)
Remove-Item Env:GTA6_RT_SCALE
Add-Content -Path $marker -Value "scale-4-captures-done $(Get-Date -Format o)"
Add-Content -Path $marker -Value 'run-done'
