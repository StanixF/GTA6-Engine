# Lanceur separe : la chaine r71 (regles, preflight, paire de 300 s, lecture) doit vivre
# sans le shell qui la lance — lecon du 01/12, ou je croyais l'avoir demarree alors que le
# log n'existait pas.
$ErrorActionPreference = 'Stop'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
# La forme liste perd les guillemets sur un chemin a espaces (lecon de ce matin) : une
# seule chaine, avec les guillemets internes echappes.
$p = Start-Process powershell -ArgumentList '-NoProfile -ExecutionPolicy Bypass -File "D:\Grand Theft Auto VI\cache\perf-test\r71-all.ps1"' -WindowStyle Hidden -PassThru
"$($p.Id) lance $(Get-Date -Format o)" | Set-Content -Path (Join-Path $perf 'r71-pid.txt')
Write-Output "pid $($p.Id)"
