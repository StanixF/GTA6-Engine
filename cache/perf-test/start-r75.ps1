# Lanceur separe de la chaine r75 (preflight a double porte, paire de 300 s, captures).
# Le fichier r75-pid.txt ne contient que l'identifiant : la version precedente ecrivait
# "25684 lance 2026-12-01T08:46:44", ce qui faisait echouer `Get-Process -Id`.
param([switch]$SkipPreflight)
$ErrorActionPreference = 'Stop'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$arg = '-NoProfile -ExecutionPolicy Bypass -File "D:\Grand Theft Auto VI\cache\perf-test\chain-r75-pair.ps1"'
if ($SkipPreflight) { $arg += ' -SkipPreflight' }
$p = Start-Process powershell -ArgumentList $arg -WindowStyle Hidden -PassThru
Set-Content -Path (Join-Path $perf 'r75-pid.txt') -Value $p.Id -NoNewline
Write-Output "pid $($p.Id) lance $(Get-Date -Format o) skip=$SkipPreflight"
