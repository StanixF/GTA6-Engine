$ErrorActionPreference = 'Continue'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$log = Join-Path $perf 'r70-all.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"

# Regles d'abord, mesure ensuite : aucune course ne tourne pendant qu'on compile
# (README, regle 5).
& (Join-Path $perf 'gates-r70.ps1')
$gates = $LASTEXITCODE
Add-Content -Path $log -Value "=== gates exit $gates $(Get-Date -Format o)"
if ($gates -ne 0) { Add-Content -Path $log -Value 'GATES-ROUGE : aucune course lancee'; exit 1 }

& (Join-Path $perf 'chain-r70-ceiling.ps1')
Add-Content -Path $log -Value "=== chain exit $LASTEXITCODE $(Get-Date -Format o)"
Add-Content -Path $log -Value "=== r70-all done $(Get-Date -Format o)"
