# Lanceur de la porte A/A ancree sur l'entree en jeu.
#
# Pourquoi un fichier au lieu d'appeler aa-gate-runs.ps1 depuis un shell : le 1er
# decembre, « -CaptureOffsets 10,40,80,120 » passe par le shell arrive converti en
# 104080120 (PowerShell lit la virgule comme separateur de milliers), et la course
# echoue sur une capture impossible au lieu de dire que son reglage est faux.
# Un tableau litteral dans un script PowerShell ne traverse aucun shell.
#
# Le cache de depart est celui chauffe par le preflight : une course qualifiee en
# jeu, rejouee au lieu de repartir d'un prechauffage.
param(
    [int]$Seconds = 460,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut'
)

$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'aa-gate-runs.ps1') `
    -Seconds $Seconds `
    -RequireGameplayAfter 300 `
    -CaptureOffsets @(5, 25, 60, 110) `
    -BaseCache $BaseCache
