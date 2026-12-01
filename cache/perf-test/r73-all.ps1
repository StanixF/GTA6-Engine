$ErrorActionPreference = 'Continue'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$log = Join-Path $perf 'r73-all.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"

# Regles d'abord, mesure ensuite : aucune course ne tourne pendant qu'on compile (README,
# regle 5). Le patch r73 est dans la source AVANT ce lanceur — c'est lui qui re-batit le diag.
& (Join-Path $perf 'gates-r73.ps1')
$gates = $LASTEXITCODE
Add-Content -Path $log -Value "=== gates exit $gates $(Get-Date -Format o)"
if ($gates -ne 0) { Add-Content -Path $log -Value 'GATES-ROUGE : aucune course lancee'; exit 1 }

& (Join-Path $perf 'chain-r73-pair.ps1')
Add-Content -Path $log -Value "=== chain exit $LASTEXITCODE $(Get-Date -Format o)"
Add-Content -Path $log -Value "=== r73-all done $(Get-Date -Format o)"
