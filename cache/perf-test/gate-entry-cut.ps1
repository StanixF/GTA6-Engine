# Lanceur de la porte A/A ancree sur l'entree en jeu.
#
# Pourquoi un fichier au lieu d'appeler aa-gate-runs.ps1 depuis un shell : le 1er
# decembre, « -CaptureOffsets 10,40,80,120 » passe par le shell arrive converti en
# 104080120 (PowerShell lit la virgule comme separateur de milliers), et la course
# echoue sur une capture impossible au lieu de dire que son reglage est faux.
# Un tableau litteral dans un script PowerShell ne traverse aucun shell.
#
# Le cache de depart est celui chauffe par le preflight et qualifie par le
# sondage du 1er decembre : une course entreree en jeu a la presentation 1 405,
# 299 lectures en jeu, cinq captures exactes aux cinq ecarts demandes, toutes
# differentes, et aucun arret fatal du titre.
#
# Duree : 200 s par cote. Le titre s'arrete seul dans son module d'images, et le
# delai s'est montre mesurablement variable : 171 s apres son entree a 00:46,
# 161 s apres a 00:59. Une course qui s'arrete avant sa duree demandee est refusee
# par le harness, et la paire 260 s du 1er decembre a ainsi perdu son cote A sans
# verdict (l'entree etait tombee a 59 s, l'arret a 221 s). 200 s garde une marge
# de 20 s meme si l'entree glisse tot.
#
# Les quatre captures (5, 25, 60, 110 presentations apres l'entree) ne coutent pas
# 110 secondes : la course mesuree du 1er decembre rend 20 presentations en
# 11,9 s, soit 595 ms l'une, donc l'ecart 110 tombe a ~65 s de jeu.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut'
)

$ErrorActionPreference = 'Stop'
# Le garde-fou de la porte doit rester SOUS la duree demandee (le harness le
# refuse sinon, et le premier essai du 1er decembre l'a appris sans jouer de
# course) : l'entree en jeu est tombee a 118 s avec ce cache chauffe, puis a 59 s
# avec celui de la paire, donc 150 s laisse la porte frapper seulement si le jeu
# n'a vraiment pas demarre.
& (Join-Path $PSScriptRoot 'aa-gate-runs.ps1') `
    -Seconds $Seconds `
    -RequireGameplayAfter 150 `
    -CaptureOffsets @(5, 25, 60, 110) `
    -BaseCache $BaseCache
