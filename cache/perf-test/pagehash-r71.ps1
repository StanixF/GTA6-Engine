# R71 : est-ce que hacher les unites nommees, au lieu du texte entier, me rend mes
# 30,9 ms de hachage par image ?
#
# Pourquoi cet interrupteur-la avant d'ecrire le chemin par faute. La course r70
# (`20261201-064448-plafond-flux-r70`) rend, par image : `textures 0.3 MB watched and
# changed, 126.4 MB hashed, 0.9 MB of them changed` et `32.2 ms reading, 30.9 ms hashing`
# sur 64,2 ms de rafraichissements. Le noyau me dit QUELLES unites de 64 KiB le titre a
# ecrites ; je hache quand meme le texte entier pour savoir si ces unites avaient vraiment
# change. `GTA6_TEX_PAGEHASH=1` (texture.rs) fait exactement l'inverse : il hache les unites
# nommees contre la carte que la derniere lecture entiere a enregistree, et si elles sont
# toutes telles qu'enregistrees il passe la lecture entiere, le hachage, le detile et l'envoi.
#
# L'interrupteur est dans le code depuis le 30 novembre et n'a JAMAIS ete joue : aucune
# course de cache/perf-test ne le porte, et le journal de r70 dit `maps filled 0` et
# `named-pages check skipped 0 MB` — le chemin n'a jamais tourne.
#
# Sa securite est mesuree avant la course, pas apres : le banc ignore
# `the_write_watch_granularity_by_commit_size` (watch.rs) rend la largeur reelle du
# surveillant du noyau. Sur ce poste, pour des commits de 16 KiB a 2 GiB, elle est de
# 4 096 octets et l'adresse rapportee est la page ecrite (ecart 0). Mon unite etant de
# 64 KiB, une ecrite nomme toujours l'unite ou elle tombe : la carte par unite ne peut pas
# manquer ce que le surveillant a vu.
#
# Ce que la porte de refus est ici : `maps filled` et `skipped MB` qui ne bougent pas malgre
# l'interrupteur (chemin mort), ou des captures qui changent de facon que l'instrument ne
# explique pas. Cette course-la ne juge pas le decoupage du flux (r70, tache 15) : elle juge
# un hachage.
param(
    [int]$Seconds = 300,
    [string]$Label = 'hachage-par-unite-r71',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$With,
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    # 90 s seulement : la porte est que le chemin par nomme sorte et que le titre entre en
    # jeu (dessins > 2 000), pas la mediane du hachage.
    $Seconds = 150
    $Label = 'hachage-par-unite-preflight-r71'
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$captures = if ($Preflight) { @(15) } else { @(60, 160, 260) }
$marker = Join-Path $PSScriptRoot 'hachage-par-unite-r71.out.log'

$vars = @('GTA6_KEYS_STOP_AT_ENTRY=1')
if ($With) {
    $vars += 'GTA6_TEX_PAGEHASH=1'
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
    # Le titre casse vers 200-250 s (incident connu) : le marqueur doit quand meme sortir.
    Add-Content -LiteralPath $marker -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
