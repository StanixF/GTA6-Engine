# R73 : la porte du tour avant la relecture entiere, pas apres.
#
# Constat joue (r70, `20261201-064448-plafond-flux-r70/stderr.log`, 133 lignes de
# rafraichissements en jeu) : `202.0 read through the kernel` par image, pour
# `textures 0.3 MB watched and changed, 126.4 MB hashed, 0.9 MB of them changed` et
# `32.2 ms reading, 30.9 ms hashing` sur `72.8 ms` de rafraichissements. Ces 126 Mio ne
# passent dans AUCUNE des trois colonnes `hashed MB by path` : ils passent par
# `refresh_unlocked` (texture.rs:2218), qui relit le texture EN TIER par le noyau quand le
# verrou de lecture de la memoire du titre n'est pas libre.
#
# Et la porte qui economise ce hachage — `GTA6_TEX_TURN=1`, adoptee le 29/11 en r53 — est ONZE
# LIGNES PLUS BAS (texture.rs:2119) : elle n'est jamais atteinte quand le verou est pris. Donc
# le regne livree (main.rs:254 pose TEX_TURN=1, main.rs:264 pose TEXTURE_NO_WAIT=1) demande une
# relecture entiere ~202 fois par image pour des octets qui ne changeront pas avant son tour.
#
# L'Interrupteur `GTA6_TEX_TURN_FIRST=1` remonte SEULEMENT ce test au-dessus du branchement
# sans-attente. Il ne lit aucune memoire du titre : il compare `crate::frame::current() +
# (start >> 16)` a `hash_every()`. Un texture non surveille qui n'est pas du revient inchange —
# ce que fait deja le chemin livre quand le verou est libre. Rien n'est supprime : la porte du
# bas reste en place pour les courses sans l'interrupteur.
#
# Attendu : les relectures noyau tombent de ~209 a ~26 par image (un huitieme), soit ~55 ms
# d'image sur ~282. Juge en DEUX paires de 300 s, ordre inverse, meme binaire, captures exactes
# a 60/160/260 s ; `nowait-r72.py` rend la colonne qui prouve que la porte a agi.
param(
    [int]$Seconds = 300,
    [string]$Label = 'tour-avant-relecture-r73',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$With,
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    $Seconds = 120
    $Label = 'tour-avant-relecture-preflight-r73'
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$captures = if ($Preflight) { @(15) } else { @(60, 160, 260) }
$marker = Join-Path $PSScriptRoot 'tour-avant-relecture-r73.out.log'

$vars = @('GTA6_KEYS_STOP_AT_ENTRY=1')
if ($With) {
    $vars += 'GTA6_TEX_TURN_FIRST=1'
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
