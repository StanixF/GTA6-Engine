# Lanceur separe : la chaine r70 (regles, preflight, course, lecture) doit vivre sans
# le shell qui l'a lancee — lecon du 01/12, ou je croyais l'avoir demarree alors que le
# log n'existait pas.
$ErrorActionPreference = 'Stop'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
# La forme liste perd les guillemets sur un chemin a espaces (lecon de ce matin) : une
# seule chaine, avec les guillemets internes echappes.
$p = Start-Process powershell -ArgumentList '-NoProfile -ExecutionPolicy Bypass -File "D:\Grand Theft Auto VI\cache\perf-test\r70-all.ps1"' -WindowStyle Hidden -PassThru
"$($p.Id) lance $(Get-Date -Format o)" | Set-Content -Path (Join-Path $perf 'r70-pid.txt')
