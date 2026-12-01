# Une seule course, horloge pilotee ET recensement allume : la porte qui dit si le
# titre passe encore par nos dix portes d'horloge, ou s'il obtient l'heure ailleurs.
#
# Pourquoi cette course : la paire pilotee du 1er decembre (01:14) a prouve le
# pilotage (la ligne « the title's clock now advances by frame » est gravee des deux
# cotes, pas=33333) et rendu un differentiel toujours non nul : 4,9 % des pixels
# different a l'ecart 5 contre 99,9 % sans pilotage, puis 87,5 % a l'ecart 25 et
# 88,9 % a l'ecart 60. Le pilotage retire donc presque tout l'ecart initial, pas la
# divergence qui se construit en vingt presentations. Restait a savoir ou le titre
# prend son temps quand nous croyons le lui donner : c'est le recensement.
#
# Le recensement ne se paye qu'a lui demande (GTA6_CLOCK_CENSUS=1) : sans lui, une
# course n'ecrit aucune ligne de recensement.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut',
    [string]$Label = 'census-steered'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'

$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root $BaseCache) -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

# Entrees toutes les 200 presentations : le menu attend un Entree, et la coupe a
# l'entree en jeu (GTA6_KEYS_STOP_AT_ENTRY) borne le script aux deux courses.
$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

& (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label $Label `
    -SceneId "census-$stamp" `
    -DataDir $data `
    -CacheMode 'warm' `
    -CacheDir $cache `
    -RequireGameplayAfter 150 `
    -MinimumDraws 2000 `
    -KeysFrames ($EnterPresses -join ',') `
    -ExactCapture `
    -RelativeCapture `
    -CaptureFrames @(5, 25) `
    -Variables @('GTA6_CLOCK_STEP=33333', 'GTA6_CLOCK_CENSUS=1', 'GTA6_KEYS_STOP_AT_ENTRY=1')
