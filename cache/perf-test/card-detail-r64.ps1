# R64 : enumerer les pipelines des listes lourdes, et chiffrer ce que me coute ma traduction.
#
# Deux ajouts, aucun pixel touche :
#   * GTA6_CARD_METER_LIST_DETAIL=1 -- la marche existante qui imprime, pour la plus lourde
#     instance de chaque liste couteuse, TOUS les pipelines qu'elle a lies. R61 a nomme ma masse
#     (36 sortes de listes sur 810 font la moitie de 144,7 ms) mais le nom de table est coupe a
#     116 caracteres : une liste a 20,93 ms par image pour 0,6 appel (environ 34,9 ms
#     l'execution) restait sans liste de programmes. C'est la seule facon de savoir si cette
#     liste est un seul programme enorme ou des dizaines de moyens.
#   * GTA6_CARD_METER_FRAMES=64 -- ma table se coupe toutes les 256 presentations. En tempete de
#     traduction, une presentation coute 700 ms : 256 d'entre elles font trois minutes, et je
#     n'aurais qu'une table in-game par course. A 64, la table tombe environ chaque 45 s.
#
# La traduction elle-meme est desormais comptee dans le binaire (pipeline.rs : TRANSLATED, lu
# par la ligne de stats « N programs translated in X ms so far ») : j'ai trouve en relisant mes
# dossiers qu'aucune de mes courses tenues n'a moins de 812 traductions, et que les cours qui en
# font 2 400 rendent 620 a 840 ms d'image contre 426 a 530 ms pour ceux qui en font 800 a 1 000.
# Cette course est la premiere ou ce cout a un nombre de millisecondes.
param(
    [int]$Seconds = 320,
    [string]$Label = 'detail-listes-et-traduction-r64',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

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
    -CaptureFrames @(60, 160) `
    -Variables @(
        'GTA6_KEYS_STOP_AT_ENTRY=1',
        'GTA6_CARD_METER=1',
        'GTA6_CARD_METER_ROWS=2000',
        'GTA6_CARD_METER_PIPELINES=1',
        'GTA6_CARD_METER_LIST_DETAIL=1',
        'GTA6_CARD_METER_FRAMES=64',
        'GTA6_WAVE_WHY=1'
    )
