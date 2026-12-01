# R72 : est-ce que j'attendrais moins cher que de relire le texte entier par le noyau ?
#
# Pourquoi cette course-la avant toute ligne de code. `main.rs:264` pose
# GTA6_TEXTURE_NO_WAIT=1 comme regne livree : quand le verrou de lecture de la memoire du
# titre n'est pas libre, le rafraichissement ne patiente pas, il relit le texture EN TIER par
# le noyau (`refresh_unlocked`, texture.rs:2218) et le hache en tier. r70 rend cela 202 fois
# par image, pour 126,4 Mio hachees, 32,2 ms de lecture et 30,9 ms de hachage — soit ~63 ms
# sur les ~111 ms de preparation d'une image. Ce commutateur n'a jamais ete juge en paire :
# aucune course de cache/perf-test ne le porte (`environment` de r70 : absent, donc le defaut).
#
# La variante 0 fait patience (`waited(2, title_memory_reading)`) : le temps deattente apparait
# alors dans la colonne `waiting for title memory to hold still` de la ligne
# `texture refreshes per frame`. Si attendre coute moins que relire, le gain est la sans rien
# ecrire. Si attendre coute plus — ou bloque le fil qui envoie — la faute est dans l'ordre des
# portes, pas dans le commutateur : voir r73 (remonter la porte du tour au-dessus du branchement
# sans-attente, texture.rs:2085 contre 2119).
#
# Meme binaire, meme graine, meme cache chaud, deux fraiches copies de sauvegarde : seule cette
# variable change. 300 s de chaque cote, juges sur les images a dessins > 2 000.
param(
    [int]$Seconds = 300,
    [string]$Label = 'sans-attente-r72',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$Off,
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    $Seconds = 150
    $Label = 'sans-attente-preflight-r72'
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$captures = if ($Preflight) { @(15) } else { @(60, 160, 260) }
$marker = Join-Path $PSScriptRoot 'sans-attente-r72.out.log'

$vars = @('GTA6_KEYS_STOP_AT_ENTRY=1')
if ($Off) {
    $vars += 'GTA6_TEXTURE_NO_WAIT=0'
    $Label = "$Label-attend"
} else {
    $Label = "$Label-relit"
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
        -RequireGameplayAfter ([Math]::Min(150, $Seconds - 30)) `
        -MinimumDraws 2000 `
        -KeysFrames ($EnterPresses -join ',') `
        -ExactCapture `
        -RelativeCapture `
        -CaptureFrames $captures `
        -Variables $vars
} catch {
    Add-Content -LiteralPath $marker -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
