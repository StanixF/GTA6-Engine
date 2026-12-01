$ErrorActionPreference = 'Continue'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$log = Join-Path $perf 'night-r7172.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"

# Une seule mesure active a la fois (regle du projet) : les deux chaines se suivent, elles ne
# se chevauchent pas. Les portes r71 sont deja vertes (gates-r71.log, 07:44) et AUCUNE source
# n'a ete touchee depuis — le binaire joue reste dbf9b35a... 10 486 784 octets.
& (Join-Path $perf 'chain-r71-pair.ps1')
Add-Content -Path $log -Value "=== r71 exit $LASTEXITCODE $(Get-Date -Format o)"

& (Join-Path $perf 'chain-r72-pair.ps1')
Add-Content -Path $log -Value "=== r72 exit $LASTEXITCODE $(Get-Date -Format o)"
Add-Content -Path $log -Value "=== night done $(Get-Date -Format o)"
