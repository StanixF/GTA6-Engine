# Course de departage : le monde du titre avance-t-il a l'horloge que nous donnons ?
#
# Ce que la course au recensement vient de montrer (20261201-012506, 200 s, grille
# portee) : sur les dix portes que nous tenons, le trafic est ecrase par
# QueryPerformanceCounter — 2 263 377 741 lectures, soit 11,3 millions par seconde,
# quand GetSystemTimeAsFileTime n'en fait que 1 162 et GetTickCount64 23. Donc ce
# n'est pas une porte oubliee : le titre passe par la notre, et elle est pilotee.
# Reste qu'il existe des chemins hors de nos portes (ntdll en direct, compteur
# d'horloge du processeur), et c'est ce que cette course departage.
#
# GTA6_CLOCK_STEP=0 gele la grille a son ancre : des l'entree en jeu, le titre ne
# recoit plus une microseconde de plus. Deux issues, toutes deux instructives :
#   - le monde se fige (captures identiques a l'interieur d'une MEME course, a
#     l'ecart 5 et a l'ecart 150) : la logique du titre vient bien de notre horloge,
#     et le differentiel restant d'une course a l'autre vient de ce qui n'est pas
#     l'heure — chargements asynchrones finis a des instants differents ;
#   - le monde bouge malgre le gel : le titre trouve son temps ailleurs, et aucune
#     grille ne le rendra deterministe.
#
# Une seule course : la question est un compteur et un equality d'images DE LA MEME
# course, pas un ecart entre deux courses.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut',
    [string]$Label = 'freeze-check'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'

$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root $BaseCache) -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

& (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label $Label `
    -SceneId "freeze-$stamp" `
    -DataDir $data `
    -CacheMode 'warm' `
    -CacheDir $cache `
    -RequireGameplayAfter 150 `
    -MinimumDraws 2000 `
    -KeysFrames ($EnterPresses -join ',') `
    -ExactCapture `
    -RelativeCapture `
    -CaptureFrames @(5, 60, 150) `
    -Variables @('GTA6_CLOCK_STEP=0', 'GTA6_KEYS_STOP_AT_ENTRY=1')
