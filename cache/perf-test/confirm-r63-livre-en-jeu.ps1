# Confirmer le binaire LIVRE (celui de la racine) EN JEU, pas sur les ecrans de titre.
#
# Pourquoi cette course existe : la porte de r62 (1/12 03:50) a rendu « 0 ligne de recensement »
# sur 300 secondes, mais son dossier montre observedMaxDraws = 676 et 0 image a 2 000 dessins :
# le procede n'a jamais quitte ses ecrans. La graine clonee etait `saves`, pas la graine posee.
# Le zero reste valable pour ce qu'il a couvert (le chemin de lancement, ou le titre consommait
# deja 91 secondes de processeur a lire mon horloge), mais il ne dit rien d'une marche reelle.
#
# Reglages repris de mes courses tenues : graine `saves-optiscaler-gameplay-preflight`, cache
# chaud copie de `cache-pref-cut`, entrees ancrees sur la detection d'entree en jeu, porte de
# scene a 150 s avec 2 000 dessins minimum, captures a 160 s et 250 s. Aucun commutateur :
# c'est le binaire que le fondateur joue, tel quel.
param(
    [int]$Seconds = 320,
    [string]$Engine = 'GTA6.exe',
    [string]$Out = 'confirm-r63.txt'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$log = Join-Path $PSScriptRoot $Out
$played = Join-Path $root $Engine
if (-not (Test-Path -LiteralPath $played)) { Add-Content -LiteralPath $log -Value "ABSENT $played"; exit 1 }
$bytes = (Get-Item -LiteralPath $played).Length
$hash = (Get-FileHash -LiteralPath $played -Algorithm SHA256).Hash.ToLowerInvariant()
Add-Content -LiteralPath $log -Value "=== r63 $(Get-Date -Format o) binaire $Engine $bytes octets $hash"

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-r63-livre-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-r63-livre-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
try {
    & (Join-Path $PSScriptRoot 'run-direct-diag.ps1') -Seconds $Seconds `
        -Label 'r63-livre-en-jeu' `
        -SceneId "r63-livre-$stamp" `
        -Engine $played `
        -DataDir $data `
        -CacheMode 'warm' `
        -CacheDir $cache `
        -RequireGameplayAfter 150 `
        -MinimumDraws 2000 `
        -KeysFrames ($EnterPresses -join ',') `
        -CaptureAt @(160, 250) `
        -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1') 2>&1 | Add-Content -LiteralPath $log
} catch {
    # Le marcateur meurt parfois avant l'echeance (le titre casse vers 250-280 s, defaut connu).
    # Ses preuves restent dans son dossier : la lecture ci-dessous la lit quand meme.
    Add-Content -LiteralPath $log -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}

# Le verdit se lit ici, dans le dossier que vient de produire la course.
$run = Get-ChildItem -LiteralPath (Join-Path $root 'cache\perf-test') -Directory -Filter '2026*-r63-livre-en-jeu' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $run) { Add-Content -LiteralPath $log -Value 'NO-RUN'; exit 1 }
Add-Content -LiteralPath $log -Value "course $($run.FullName)"
python (Join-Path $PSScriptRoot 'livre-read.py') $run.FullName 2>&1 | Add-Content -LiteralPath $log -Encoding utf8
Write-Host "R63 DONE -> $log"
