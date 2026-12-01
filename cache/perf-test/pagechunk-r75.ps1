# R75 : juger enfin la copie par pieces de 64 KiB, en jeu.
#
# Pourquoi elle passe avant toute ligne de code. La baseline propre de la nuit
# (r71 sans, `20261201-075214-hachage-par-unite-r71-sans`, 22 images tenues) rend
# 426,85 ms dont 196,65 ms de preparation, et dans ces 196,65 ms : 108,00 ms de
# copies pour 160,65 MB, avec 16 979 fautes de page par image. C'est le plus gros
# poste ou le processeur travaille pour moi, et 0,67 ms par MB copie dit que ce
# n'est pas la bande passante qui paie : ce sont les trous.
#
# `GTA6_COPY_CHUNK=1` (plaincopy.rs:81) tente la copie en place par pieces alignees
# de 64 KiB et ne passe par le noyau que pour la piece qui rencontre un trou. Eteint
# par defaut. Codé le 30/11, porte de compilation et 265 tests graphiques verts, et
# JAMAIS juge en jeu : la course de controle de ce jour-la (`copy-chunk-r74-preflight`)
# n'a jamais passe la porte de scene (808 dessins au mieux).
#
# Ce que la porte de refus est ici : aucune ligne `copies of title memory tried in
# 64 KiB pieces` avec des copies non nulles = la variable n'a pas atteint le moteur ;
# et des captures qui changent sans que l'instrument l'explique.
param(
    [int]$Seconds = 300,
    [string]$Label = 'copie-par-piece-r75',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$With,
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    $Seconds = 150
    $Label = 'copie-par-piece-preflight-r75'
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$captures = if ($Preflight) { @(15) } else { @(60, 160, 260) }
$marker = Join-Path $PSScriptRoot 'copie-par-piece-r75.out.log'

$vars = @('GTA6_KEYS_STOP_AT_ENTRY=1')
if ($With) {
    $vars += 'GTA6_COPY_CHUNK=1'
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
        -RequireGameplayAfter ([Math]::Min(120, $Seconds - 30)) `
        -MinimumDraws 2000 `
        -KeysFrames ($EnterPresses -join ',') `
        -ExactCapture `
        -RelativeCapture `
        -CaptureFrames $captures `
        -Variables $vars
} catch {
    Add-Content -LiteralPath $marker -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
