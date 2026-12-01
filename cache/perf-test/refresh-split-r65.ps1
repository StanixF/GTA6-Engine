# R65 : partager mes 125,2 ms de copies en quatre morceaux nommes.
#
# Pourquoi cette marche avant tout correctif. La course r64 (dossier
# 20261201-041411-detail-listes-et-traduction-r64) a deplace le poids de la preuve :
# sur ses 19 releves a 2 000 dessins et plus, une image medise 485,5 ms = 223,9 ms de
# preparation, 127,6 ms de carte, 100,3 ms de recopie. La preparation suit le prix de
# l'image (+0,86), la carte le suit a l'envers (-0,40). Dans ces 223,9 ms, 125,2 ms sont
# mes copies (164,8 Mio), soit 1,3 Go/s : une vitesse de copie processeur, pas de bus.
# Je ne sais donc pas QUOI reparer. GTA6_REFRESH_SPLIT=1 (deja construit, lu par
# run-direct-diag depuis r26) rend la ligne « refreshes split per frame » :
# demander au surveillant d'ecriture / decider quelles pages / lire la memoire du titre /
# marquer ma copie, plus ce que demandent d'avance mes envois, ce que coutent les copies
# propres d'une liste, et les notes qui vont avec. Les quatre ne se reparent pas pareil.
#
# Reglages identiques a r64 (300 s, graine posee, cache chaud, Enter toutes les 200
# presentations jusqu'a l'entree en jeu, captures exactes aux presentations 60 et 160)
# pour que mes chiffres se lisent cote a cote. Je laisse la table de carte de cote : la
# colonne carte est deja dans la ligne de stats, et ses 2 000 lignes font un journal de
# 10 Mio sans rien ajouter a cette question.
param(
    [int]$Seconds = 300,
    [string]$Label = 'partage-de-mes-copies-r65',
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

try {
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
            'GTA6_REFRESH_SPLIT=1'
        )
} catch {
    # Le titre casse vers 200 s (incident connu) : le marqueur doit quand meme sortir.
    Add-Content -LiteralPath (Join-Path $PSScriptRoot "partage-copies-r65.out.log") `
        -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
