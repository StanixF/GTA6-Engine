# Course unique qui mesure DEUX ETATS DANS LA MEME SCENE : rafraichissements une fois par soumission, ou pas.
#
# Pourquoi cette course plutot qu'une paire : GTA6_REFRESH_ONCE=alt (host.rs, refresh_once)
# tourne vingt secondes avec, vingt sans, et chaque bascule est dite dans le journal. Les
# deux etats vivent donc dans LE MEME process, sur la MEME marche du titre, a quelques
# secondes d'intervalle -- ce qu'aucune paire de deux courses ne peut promettre (les courses
# 228 et 229 l'ont montre, et le differentiel non nul de la paire du 1er decembre avec).
# Le banc de prix de l'horloge a montre que la concurrence des fils melange les moyennes ;
# ici la comparaison est intra-course, elle n'a pas ce probleme.
#
# Ce que le compteur dit deja, mesure (runs 222 et 225, ligne watches) : une liste de
# dispatches enregistre « rafraichis cette plage, les shaders l'ecrivent » pour CHAQUE
# dispatch, 1 800 a 2 700 fois par image, pour 23 a 29 ms -- et presque aucun de ces
# rafraichissements ne trouve quelque chose de neuf. L'amont Victory a adopte la regle
# contraire (commit 6d021fe : une plage remise a jour n'est pas recopiee dans la meme
# soumission tant que rien n'ecrit la memoire du titre). Notre commutateur existe depuis
# ce temps-la et n'a jamais ete joue sur le binaire mesure.
#
# Reglages volontaires : PAS de grille d'horloge. Piloter l'horloge coute 619,2 contre
# 441,3 ms (mesure du 30/11) et fausserait les fenetres ; la comparaison se fait entre deux
# moities de la meme course, pas entre deux courses. Entree en jeu coupee a
# GTA6_KEYS_STOP_AT_ENTRY, captures exactes aux ecarts 60 et 160 pour que chaque etat ait
# une image de controle.
#
# Duree : 200 s. L'entree en jeu tombe a ~60 s avec ce cache chauffe (observe : 61-63 s) et
# le titre s'arrete seul 161-171 s apres, donc la course tient ~3 bascules de chaque cote
# en jeu. L'analyse est rendue par alt-summary.py.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut',
    [string]$Label = 'alt-refresh'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'

$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root $BaseCache) -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

& (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label $Label `
    -SceneId "alt-$stamp" `
    -DataDir $data `
    -CacheMode 'warm' `
    -CacheDir $cache `
    -RequireGameplayAfter 150 `
    -MinimumDraws 2000 `
    -KeysFrames ($EnterPresses -join ',') `
    -ExactCapture `
    -RelativeCapture `
    -CaptureFrames @(60, 160) `
    -Variables @('GTA6_REFRESH_ONCE=alt', 'GTA6_KEYS_STOP_AT_ENTRY=1')
