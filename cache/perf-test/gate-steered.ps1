# Lanceur de la porte A/A avec l'horloge du titre poussee par image.
#
# Pourquoi ce reglage : la paire du 1er decembre a 01:04 (20261201-010414 et
# 20261201-010810) a joue le MEME binaire (bae5b673, 10 439 680 octets), la MEME
# graine, le MEME cache de depart (d8625ca3, 2 293 fichiers), la MEME scene et le
# MEME script d'entrees coupe sur l'entree. Resultat : les quatre captures sont
# toutes differentes, et a l'ecart 5 le titre avait 7 862 dessins d'un cote contre
# 3 845 de l'autre, soit 4 017 dessins d'ecart pour le MEME numero d'image apres
# l'entree. Deux courses ne sont donc pas au meme MOMENT du jeu quand elles sont a
# la meme image : la logique du titre avance au temps reel de la machine, et ici
# les images se font en 600 a 1 200 ms au lieu de 33 ms.
#
# GTA6_CLOCK_STEP=33333 remplace cette horloge par une grille ancre sur l'entree
# en jeu (clock.rs) : une presentation vaut 33 333 microsecondes de jeu, donc
# l'ecart 5 designe le meme instant dans les deux courses. Le cout a ete mesure le
# 30/11 (619,2 ms contre 441,3 ms au menu) : cette paire ne juge pas des fps, elle
# juge des octets, donc le cout est accepte et non cite comme performance.
#
# Duree et ecarts identiques a gate-entry-cut.ps1 : le titre s'arrete seul 161 a
# 171 s apres son entree, et 200 s garde une marge.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut',
    [string]$Step = 'GTA6_CLOCK_STEP=33333'
)

$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'aa-gate-runs.ps1') `
    -Seconds $Seconds `
    -RequireGameplayAfter 150 `
    -CaptureOffsets @(5, 25, 60, 110) `
    -BaseCache $BaseCache `
    -Variables @($Step)
