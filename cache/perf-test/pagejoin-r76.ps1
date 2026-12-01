# R76 : juger enfin le regroupage des pieces de fetch en une seule commande de copie.
#
# `GTA6_CARD_JOIN_FETCH=1` (host.rs:2053) soude les pieces adjacentes d'un meme fetch en une
# seule commande de copie carte, a condition que les deux bouts se touchent COTE SOURCE et COTE
# ARRIVEE (host.rs:2029-2032 : sinon des octets d'une autre plage partiraient). Eteint par defaut,
# grave « off until an in-game A/B proves it » depuis sa writing : aucune course de
# cache/perf-test ne le porte.
#
# Pas de compteur propre a lui : la porte d'activation lit donc `environment` du summary.json de
# chaque course (preuve que la variable a atteint le moteur), et le jugement se fait sur les
# compteurs que le regroupage est cense bouger — `submissions` et `title copies` de la ligne
# `copies per frame`, `carte ms`, `retour ms` — plus les trois captures.
param(
    [int]$Seconds = 300,
    [string]$Label = 'regroupement-fetch-r76',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$With
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$marker = Join-Path $PSScriptRoot 'regroupement-fetch-r76.out.log'

$vars = @('GTA6_KEYS_STOP_AT_ENTRY=1')
if ($With) {
    $vars += 'GTA6_CARD_JOIN_FETCH=1'
    $Label = "$Label-avec"
} else {
    $Label = "$Label-sans"
}

try {
    & (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
        -Seconds $Seconds `
        -Label $Label `
        -SceneId "$Label-$stamp" `
        -Engine (Join-Path $root $Engine) `
        -DataDir $data `
        -CacheMode 'warm' `
        -CacheDir $cache `
        -RequireGameplayAfter 120 `
        -MinimumDraws 2000 `
        -KeysFrames ($EnterPresses -join ',') `
        -ExactCapture `
        -RelativeCapture `
        -CaptureFrames @(60, 160, 260) `
        -Variables $vars
} catch {
    Add-Content -LiteralPath $marker -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
