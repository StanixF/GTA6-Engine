# R67 : est-ce que je paie des demandes au surveillant qui savaient d'avance qu'elles
# échoueraient ?
#
# Pourquoi cette course. La lecture de r66 (dossier
# 20261201-050840-repetitions-de-mes-demandes-r66, archived next to
# refresh-split-r65.txt as repetitions-r66.txt) nomme mes demandes par image :
# 381 demandes atteignent le noyau par le chemin des rafraîchissements, 354 d'entre
# elles ECHOUENT (93 %), 27 seulement répondent ; 1 622 autres ranges sont déjà
# refusés avant l'appel parce que leur première page est une vue gardée. Chaque
# échec est payé deux fois : l'appel qui ne répond pas, puis la marche qui recompose
# la réponse à la main (la ligne « guards » dit 30,3 ms par image).
#
# Le correctif existe déjà dans le code — `GTA6_VIEW_KNOWN=1` : une page une fois
# mise en lecture seule reste connue comme mémoire de vue tant que le titre n'a pas
# remappé, donc sa demande ne part plus. Il n'a jamais été jugé qu'en menu (runs 222
# et 225, 338-450 demandes ratées par image, 6,5-7,8 ms de VirtualQuery). Cette
# course le juge en jeu.
#
# `alt` (le mode du harnais pour juger sans compter sur deux courses identiques) :
# vingt secondes avec, vingt sans, chaque bascule écrite dans le journal. Une seule
# scène, un seul processus, donc aucune comparaison entre deux mondes.
param(
    [int]$Seconds = 360,
    [string]$Mode = 'alt',
    [string]$Label = "regime-vues-connues-$Mode-r67",
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    # 90 s seulement : la porte est que les bascules de phase sortent et que le titre
    # entre en jeu (dessins > 2 000), pas la médiane de l'image.
    $Seconds = 90
    $Label = "regime-vues-connues-$Mode-preflight-r67"
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$captures = if ($Preflight) { @(60) } else { @(60, 160) }
$ask = if ($Mode -eq 'off') { @() } else { "GTA6_VIEW_KNOWN=$Mode" }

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
        -Variables ((@(
            'GTA6_KEYS_STOP_AT_ENTRY=1',
            'GTA6_REFRESH_SPLIT=1'
        )) + $ask)
} catch {
    # Le titre casse vers 200-250 s (incident connu) : le marqueur doit quand même sortir.
    Add-Content -LiteralPath (Join-Path $PSScriptRoot "view-known-r67.out.log") `
        -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
