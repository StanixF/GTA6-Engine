# Lanceur separe de la chaine r73 (regles, preflight, deux paires de 300 s, lecture des
# captures) : elle doit vivre sans le shell qui la lance (lecon du 01/12).
$ErrorActionPreference = 'Stop'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$p = Start-Process powershell -ArgumentList '-NoProfile -ExecutionPolicy Bypass -File "D:\Grand Theft Auto VI\cache\perf-test\r73-all.ps1"' -WindowStyle Hidden -PassThru
"$($p.Id) lance $(Get-Date -Format o)" | Set-Content -Path (Join-Path $perf 'r73-pid.txt')
Write-Output "pid $($p.Id)"
