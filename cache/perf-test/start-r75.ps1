# Lanceur separe de la chaine r75 (preflight a double porte, paire de 300 s, captures).
$ErrorActionPreference = 'Stop'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$p = Start-Process powershell -ArgumentList '-NoProfile -ExecutionPolicy Bypass -File "D:\Grand Theft Auto VI\cache\perf-test\chain-r75-pair.ps1"' -WindowStyle Hidden -PassThru
"$($p.Id) lance $(Get-Date -Format o)" | Set-Content -Path (Join-Path $perf 'r75-pid.txt')
Write-Output "pid $($p.Id)"
