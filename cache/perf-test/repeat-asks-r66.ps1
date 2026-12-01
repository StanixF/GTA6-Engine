# R66 : combien de mes demandes au surveillant repetent une fenetre deja demandee
# dans la meme image.
#
# Pourquoi cette course. La lecture de r65 (dossier
# 20261201-043519-partage-de-mes-copies-r65, lecture dans refresh-split-r65.txt) nomme
# mes 128,2 ms de copies : 50,6 ms a demander au surveillant d'ecriture, 50,8 ms a lire
# la memoire du titre, 1,5 ms a decider, 0,1 ms a marquer. 1 582 lectures par image a
# 32,0 us la demande : la demande est MOITIE de mon prix, et elle ne deplace aucun
# octet. La ligne de rapport de r65 dit aussi « 2047 watches 52,75 ms » par image et
# « journal reads under a shared lock 4904,3 a frame, 2903,3 answered there » : environ
# 2 000 demandes tombent jusqu'au noyau par image.
#
# Avant d'ecrire un regroupement, il faut savoir ce qu'il regrouperait. L'instrument
# (note_asking dans watch.rs, ligne « of those askings ») compte, parmi les demandes
# qui atteignent vraiment le noyau, celles qui portent sur une fenetre de pages deja
# demandee dans la MEME image. Une repetition est une reponse payee deux fois : l'appel
# coute le meme prix quelle que soit la taille de la fenetre, donc la seule economie est
# de faire moins d'appels. Si les repetitions sont rares, le regroupement est mort avant
# d'etre ecrit et la marche A se referme sans correctif.
#
# Reglages identiques a r65 (300 s, graine posee, cache chaud, Enter toutes les 200
# presentations jusqu'a l'entree en jeu, captures exactes aux presentations 60 et 160)
# pour que les chiffres se lisent cote a cote.
param(
    [int]$Seconds = 300,
    [string]$Label = 'repetitions-de-mes-demandes-r66',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    # Le meme raccourci, 90 s seulement : la porte est que ma nouvelle ligne sorte et
    # que le titre entre en jeu (dessins > 2 000), pas la mediane de l'image.
    $Seconds = 90
    $Label = 'repetitions-preflight-r66'
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$captures = if ($Preflight) { @(60) } else { @(60, 160) }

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
        -CaptureFrames $captures `
        -Variables @(
            'GTA6_KEYS_STOP_AT_ENTRY=1',
            'GTA6_REFRESH_SPLIT=1'
        )
} catch {
    # Le titre casse vers 200-250 s (incident connu) : le marqueur doit quand meme sortir.
    Add-Content -LiteralPath (Join-Path $PSScriptRoot "repetitions-r66.out.log") `
        -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
