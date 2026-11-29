$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'

# Tache #35 : sur le binaire livre (sha 5fa9ee8e, 8 989 696 octets) la frame posee est a 310,8 ms en /1, dont
# ~88,8 ms de carte et ~209 ms de preparation. Le binaire livre ne porte PAS les jauges de trafic (verifie ce
# 29/11 : « copied whole » et « guard faults » sont absents de ses octets, presents dans le build diag), donc
# l'anatomie par image ne peut venir que du build diag. Les 295 courses qui portent « copied whole » sont toutes
# anterieures au binaire livre (sha 6cfad2c8, 7b766d9b...) et ne disent rien du regime actuel : fenetres d'indirect
# allumees par defaut depuis 926d02a et /1. Cette course rejoue donc le regime livre exact sur le binaire diag,
# sans toucher a la resolution, pour decomposer les ~209 ms : copies, refreshes, watches, attentes carte,
# enregistrement de listes.

$diag = 'D:\Grand Theft Auto VI\sdk\Build\rust-diag\diag\GTA6.exe'
if (-not (Test-Path -LiteralPath $diag -PathType Leaf)) { throw "diag exe missing: $diag" }
$size = (Get-Item -LiteralPath $diag).Length
if ($size -ne 10331136) { throw "diag exe is $size bytes, expected 10331136 (the one measured after the build)" }
$sha = (Get-FileHash -LiteralPath $diag -Algorithm SHA256).Hash.ToLower()
if ($sha -notlike '8dc29adb210c06b1*') { throw "diag exe sha $sha is not the 8dc29adb210c06b1 measured after the build" }
Write-Host "DIAG-OK $size $sha"

$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\trafic-par-image-r50.progress.txt'
Set-Content -Path $marker -Value "start $(Get-Date -Format o)"

$clone = Join-Path $root 'saves-r50'
if (Test-Path -LiteralPath $clone) { Remove-Item -LiteralPath $clone -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse

# Les jauges de trafic tournent seules dans un build diag; celle-ci ajoute le partage du poste « copies » en
# huit (demander la surveillance d'ecriture, decider, lire, marquer, lectures, avance, direct, notes), donc la
# course de 16:10 a ete arretee a ~45 s et relancee avec, plutot que de payer une deuxieme course de 300 s.
$env:GTA6_REFRESH_SPLIT = '1'
& $harness -Seconds 300 -Label 'anatomie-trafic-diag-r50' -Keys $keys -Engine $diag `
    -DataDir $clone -CaptureAt @(160, 250)
Remove-Item Env:GTA6_REFRESH_SPLIT
Add-Content -Path $marker -Value 'run-done'
