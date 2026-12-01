# R70 : combien de ma preparation serait encore en train de tourner si je remettais la
# carte au travail des que ce qui est pret part — le mecanisme des tampons de commande
# fluxes de KytyPS5-Native (« ni l'horloge CPU, ni l'horloge GPU, ni le nombre de threads,
# ni la copie de presentation n'ont change le taux — demarrer plus tot, oui »).
#
# Pourquoi cette course avant d'ecrire le decoupage. Le temps de carte qui dort pendant que
# mon fil d'envoi travaille est le plus grand chiffre invisible de mon mur : 110 a 172 ms par
# image, releve sur 14 courses tenues (r66 113,5 ; r68 110,4 ; r69 118,3 ; r65 150,5 ;
# r64 144,4 ; spread-alt 172,2). Mais « demarrer plus tot » ne vaut que si un decoupage est
# permis : preparer la suite ne doit rien lire de ce que les ombreurs des listes deja envoyees
# vont ecrire. `StreamCeil` (host.rs) compte donc, pour chaque envoi, LE premier endroit ou le
# decoupage est propre et ce qui reste de preparation derriere lui.
#
# Ce que la ligne repond, et ce qu'elle ne repond pas :
#   derriere le decoupage = 0 ms  -> le mecanisme ne rapporte rien ici, on ne l'ecrit pas ;
#   derriere ~ le temps de carte  -> il rapporte autant que la carte travaille, on l'ecrit ;
#   aucun decoupage propre        -> c'est ma structure qui l'empeche (un pas qui ecrit la
#                                    memoire du titre n'importe ou), et le nombre de pas
#                                    concernés dit de combien il faudrait la changer.
# Cette course ne juge AUCUNE image : elle compte un plafond. Le jugement d'image vient a
# l'etape 2, quand le decoupage existe.
param(
    [int]$Seconds = 200,
    [string]$Label = 'plafond-flux-r70',
    [string]$Engine = 'sdk\Build\rust-diag\diag\GTA6.exe',
    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
if ($Preflight) {
    # 90 s seulement : la porte est que ma ligne sorte et que le titre entre en jeu
    # (dessins > 2 000), pas la mediane du plafond.
    $Seconds = 90
    $Label = 'plafond-flux-preflight-r70'
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\cache-pref-cut') -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
$captures = if ($Preflight) { @(60) } else { @(60, 160) }
$marker = Join-Path $PSScriptRoot "plafond-flux-r70.out.log"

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
            'GTA6_STREAM_PROBE=1'
        )
} catch {
    # Le titre casse vers 200-250 s (incident connu) : le marqueur doit quand meme sortir.
    Add-Content -LiteralPath $marker -Value "MARQUEUR ARRETE : $($_.Exception.Message)"
}
