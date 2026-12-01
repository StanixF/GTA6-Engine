# Course unique pour savoir si une scene en pause peut devenir la scene de reference.
#
# Pourquoi : la paire pilotee du 1er decembre aligne pourtant les deux courses. Les
# evenements pauvres en dessins tombent aux MEMES ecarts apres l'entree (26, 61, 111
# des deux cotes) et l'ecart 5 est dense des deux cotes (7 196 contre 7 481 dessins).
# Le temps est donc le meme ; ce qui change, c'est le CONTENU : 1 147 dessins d'ecart
# moyen sur les quarante premieres images, soit 44 % de la mediane, et 4,94 % des
# pixels differents des la cinquieme image. Un monde vivant ou la circulation et les
# pedestrians dependent de l'ordre des threads et des chargements finis ne rendra pas
# deux process identiques octet pour octet, une fois l'horloge prise en main.
#
# Le test : une seule course, Entree coupee a l'entree en jeu, puis une pression Echap
# a vingt images (le menu pause du jeu) et deux captures a 60 et 100 images. Si ces
# deux images sont identiques DANS la meme course, le monde est arrete : la scene en
# pause devient une scene de reference possible pour la porte A/A, parce que le rendu
# seul reste compare octet pour octet. Si elles different, la pause ne fige rien et la
# porte zero difference ne peut pas se jouer sur cette scene.
#
# La grille reste a 33 333 microsecondes : la question est l'egalite de deux images
# d'une meme course, pas un ecart de performance.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut',
    [string]$Label = 'pause-check'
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
    -SceneId "pause-$stamp" `
    -DataDir $data `
    -CacheMode 'warm' `
    -CacheDir $cache `
    -RequireGameplayAfter 150 `
    -MinimumDraws 2000 `
    -KeysFrames ($EnterPresses -join ',') `
    -ExactCapture `
    -RelativeCapture `
    -CaptureFrames @(5, 60, 100) `
    -Variables @('GTA6_CLOCK_STEP=33333', 'GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_KEYS_AFTER_ENTRY=20:Esc:2')
