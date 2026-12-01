# R69 : le noyau facture-t-il l'appel ou les pages, et mes demandes repetees
# trouvent-elles encore quelque chose ?
#
# Pourquoi cette course. r66 a compte ma proie : 381 demandes au surveillant par image,
# 221 (58,0 %) portent sur une fenetre deja demandee dans la meme image, et cela tenait
# dans 122 fenetres separees — 25,0 ms sur les 36,8 ms « demander ». Ce chiffre reposait
# sur une hypothese que r66 n'a pas mesuree : « l'appel coute le meme prix quelle que
# soit la taille de la fenetre ». Or les memes chiffres la contredisent — 96,6 us par
# demande de rafraichissement contre 22,6 us par envoi d'avance — si les secondes portent
# sur des fenetres plus larges. La forme du prix decide du correctif a ecrire :
#
#   prix plat    -> joindre les fenetres en un seul appel large paie (union) ;
#   prix a la page -> un appel large coute ce que coutent les petits, l'union ne rapporte
#                    rien et seule la suppression d'un appel paie.
#
# Supprimer un appel n'est sans perte que si cet appel n'aurait rien trouve de plus : le
# compteur note_reset / reset_covering (watch.rs) compte, pour chaque demande qui repete
# une fenetre que le noyau a videe dans la meme image, les pages qu'elle rapporte et que
# cette videe n'avait pas trouvees. C'est exactement ce qu'un saut rendrait invisible a
# l'image — donc une image differente, annulee par ta regle.
#
# Reglages identiques a r66 (300 s, graine posee, cache chaud, Enter toutes les 200
# presentations jusqu'a l'entree en jeu, captures exactes aux presentations 60 et 160)
# pour que les chiffres se lisent cote a cote.
param(
    [int]$Seconds = 300,
    [string]$Label = 'prix-et-saut-r69',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    # Le meme raccourci, 90 s seulement : la porte est que mes deux nouvelles lignes
    # sortent et que le titre entre en jeu (dessins > 2 000), pas la mediane de l'image.
    $Seconds = 90
    $Label = 'prix-et-saut-preflight-r69'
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
    Add-Content -LiteralPath (Join-Path $PSScriptRoot "prix-et-saut-r69.out.log") `
        -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
