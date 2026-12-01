# Solution 1 et 2 du plan : nommer la moitie muette du temps de carte, et compter
# pourquoi les programmes du titre gardent des vagues de 64 lanes.
#
# Pourquoi ces deux-la : la masse est etablie (README 9.1, course 20261201-025838)
# -- 426,2 ms d'image, dont 213,2 ms de preparation sur mon fil et 95,3 ms de
# carte. Mais ma table de carte ne rendait que 24 lignes sur 48 : « 12 listes sur
# 210 = 128,1 ms sur 210,3 » veut dire que la moitie du temps de carte n'avait
# pas de nom. Elargir la table ne change AUCUN pixel : le compteur lit des
# horodatages deja la. 2000 lignes : assez pour que la table soit complete et que
# la part du volume long se lise au lieu d'etre devinee. GTA6_WAVE_WHY compte lui
# les programmes que la carte ne
# peut pas courir en vagues de 32, et depuis ce commit il dit AUSSI a quel etage
# ils appartiennent -- c'est ce qui permet de croiser les vagues avec les listes
# lourdes, qui sont classees par etage dans la meme table.
#
# Reglages : 300 s (la porte du fondateur), graine de scene etablie, cache chaud,
# pas de grille d'horloge, captures exactes aux presentations 60 et 160 pour
# prouver que l'image est normale pendant que les compteurs tournent.
#
# Les quatre compteurs : GTA6_CARD_METER allume la jauge, GTA6_CARD_METER_ROWS=2000
# rend TOUTES les lignes (la table in-game compte 599 sortes de listes : a 24 lignes
# par defaut, la moitie du temps n'avait pas de nom), GTA6_CARD_METER_PIPELINES=1
# est obligatoire pour la table par pipeline -- eteint par defaut, c'est ce qui a
# fait qu'aucune table de pipelines n'est sortie des courses du 1/12, et
# GTA6_WAVE_WHY compte les vagues de 64 lanes avec leur etage.
param(
    [int]$Seconds = 300,
    [string]$Label = 'nom-carte-et-vagues-r61',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

# Entrees comme dans les marches alternees : la scene se pose a l'entree en jeu et
# ne se laisse plus piloter apres.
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
        'GTA6_WAVE_WHY=1'
    )
