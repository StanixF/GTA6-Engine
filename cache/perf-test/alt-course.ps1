# Une course qui ALTERNIE un seul commutateur dans la meme marche (GTA6_x=alt).
#
# Pourquoi : la porte A/A entre deux courses ne tombe pas a zero (scene en pause : 21,4
# millions d'octets differents sur 33,2, et 174 dessins d'un cote contre 156/136 de l'autre).
# Le mode « alt » tourne vingt secondes avec, vingt sans, dans LE MEME process sur la MEME
# marche : le comparatif ne depend plus du determinisme inter-courses. Huit commutateurs le
# portent (grep Ok("alt") dans les Modules/Graphics) : GTA6_WINDOW_JUMP, GTA6_CARD_REHASH_RUNS,
# GTA6_REFRESH_ONCE, GTA6_BACK_OWN_VIEW, GTA6_ASYNC_PRESENT, GTA6_JOIN_PARTS, GTA6_SPREAD,
# GTA6_VIEW_KNOWN.
#
# Reglages volontaires : pas de grille d'horloge (piloter coute 619,2 contre 441,3 ms, mesure
# du 30/11, et fausserait les fenetres) ; captures exactes aux ecarts 60 et 160.
#
# Lecture : python alt-summary.py <dossier> -- elle rend le temps d'image, le temps normalise
# par 1 000 dessins (la scene se charge pendant la course), et l'anatomie copie/textures/carte/
# GPU par fenetre.
param(
    [Parameter(Mandatory = $true)][string]$Var,
    [string]$Label = '',
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut',
    [string[]]$Extra = @(),
    [int]$GateAfter = 150
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if (-not $Label) { $Label = 'alt-' + ($Var -replace '^GTA6_', '').ToLower() }

$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root $BaseCache) -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

& (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label $Label `
    -SceneId "$Label-$stamp" `
    -DataDir $data `
    -CacheMode 'warm' `
    -CacheDir $cache `
    -RequireGameplayAfter ([Math]::Min($GateAfter, $Seconds - 30)) `
    -MinimumDraws 2000 `
    -KeysFrames ($EnterPresses -join ',') `
    -ExactCapture `
    -RelativeCapture `
    -CaptureFrames @(60, 160) `
    -Variables (@("$Var=alt", 'GTA6_KEYS_STOP_AT_ENTRY=1') + $Extra)
