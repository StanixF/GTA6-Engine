# Porte A/A jouee sur la scene EN PAUSE.
#
# Pourquoi cette scene : la course pause-check (20261201-013622) a montre qu'Echap a
# l'ecart 20 arrete le monde. Deux captures prises a 40 presentations d'ecart dans
# la meme course (frames 1397 et 1437) different de 19,657 % de pixels AU PLUS, avec
# un ecart maximal de 8 sur 255, et seulement dans les colonnes 0..1087 sur 3840 :
# les 71 % de droite sont identiques octet pour octet. Encadrant la pause (1342 contre
# 1397), c'etait 29,365 % de pixels, ecart maximal 255, toutes les colonnes touchees.
# Autrement dit : le monde ne bouge plus, il reste un residu a faible amplitude sur la
# gauche, qui est le profil d'un filtre temporel qui se repose.
#
# Ce que cette paire doit prouver : que deux courses du MEME binaire, sur une scene
# ou le monde est arrete, rendent les MEMES images octet pour octet. Si le differentiel
# tombe a zero ici, l'instrument est innocent : la porte « differentiel nul » est
# satisfaisable, et le differentiel non nul de la pairie pilotee du 1er decembre vient
# de la vie du monde (circulation, pedestrians, ordre des fils, chargements finis),
# pas du rendu. Si le differentiel reste non nul sur une scene morte, c'est le rendu
# lui-meme qui n'est pas deterministe, et la porte zero difference ne peut pas se jouer
# telle quelle — cela se dit au fondateur avec les chiffres, pas en douceur.
#
# Reglages : grille a 33 333 us, Entree coupee a l'entree en jeu, Echap a 20 images,
# trois captures a 200, 320 et 480 images. Pourquoi ces ecarts-la : la course
# pause-converge (20261201-014830) a rendu trois captures BYTE-IDENTIQUES aux ecarts
# 160, 320 et 640 (frames 1541, 1701, 2021, meme empreinte blake3 013138a69d7d…), alors
# que 40 et 80 etaient encore differentes. Le residu de la gauche se repose donc en
# moins de 160 presentations : au-dela, l'image est figee. Une image en pause coute
# 33-35 ms (29,0 / 29,9 / 28,7 / 29,5 fps a 84-88 dessins), donc l'ecart 480 tombe a
# ~16 s apres l'entree, tres loin des 161-171 s ou le titre s'arrete seul.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut'
)

$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'aa-gate-runs.ps1') `
    -Seconds $Seconds `
    -RequireGameplayAfter 150 `
    -CaptureOffsets @(200, 320, 480) `
    -PausedCaptures `
    -BaseCache $BaseCache `
    -Variables @(
        'GTA6_CLOCK_STEP=33333',
        'GTA6_KEYS_STOP_AT_ENTRY=1',
        'GTA6_KEYS_AFTER_ENTRY=20:Esc:2'
    )
