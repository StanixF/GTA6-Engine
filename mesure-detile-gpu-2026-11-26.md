# Mesure A/B du détile GPU dans le jeu — 26 novembre 2026

Verdict : le détile GPU (`GTA6_GPU_DETILE=1`) ne rend pas le jeu plus rapide en conditions réelles, il le ralentit. Il reste donc désactivé par défaut. La voie est mesurée, pas devinée.

## Protocole

Même binaire de diagnostic `sdk\Build\rust-diag\diag\GTA6.exe`, SHA-256 `78836729d38dd05e7fdfce1e5f9f4c213e7284fa1ea7a303976c91a4f8f1cf30`, sur les trois sessions, source `content\Game`, plein écran, mêmes touches scriptées à 150/180/210/240 s, fenêtre de relevé 240-350 s après la première frame. Lanceur : `cache\perf-test\run-direct-diag.ps1` (ignoré par Git, locaux), chaîne : `cache\perf-test\chain-20261126.ps1`, comparaison : `cache\perf-test\analyze-ab.js`.

| Session | Commutateurs | fps médian | ms/frame médian | `texturesMs` | `preparing` | `gpuMs` | draws |
|---|---|---|---|---|---|---|---|
| OFF `20261126-130331-ab-off` | detile 0 | 2,2 | 451,8 | 73,4 | 200,8 | 81,6 | 2 916 |
| ON `20261126-132105-ab-detile-on` | detile 1, sync, sans vérif | 0,4 | 2 372,8 | 598,4 | 872,8 | 285,4 | 562 |
| ON + vérif octet `20261126-132718-ab-detile-verify` | detile 1, sync, vérif 1 | 0,4 | 2 575,9 | 678,8 | 1 023,4 | 254,8 | 14 |

Le temps du stade textures est multiplié par 8, et la session ralentie joue une scène plus légère (562 draws contre 2 916) : la régression vient du chemin, pas du contenu. Aucun `host GPU device removed` sur les trois sessions, pas de plantage.

## Ce que la vérification n'a pas prouvé

Avec `GTA6_GPU_DETILE_VERIFY_TEST=1`, aucune ligne « GPU detile stage 16: output verified against CPU detile » et aucune « output differs » : le log marque une seule fois « stage 17: no output verification was scheduled ». Le comparateur octet-à-octet n'a donc jamais été armé pendant les 420 s de jeu. L'exactitude du rendu GPU en conditions réelles reste non prouvée, et le prototype ne peut pas être activé.

## Prochaine étape, dans l'ordre

1. Armer la vérification sur les vraies textures du titre (le plan détecté est rare : une ligne stage 13 par session), sinon le test ne prouve rien.
2. Rendre le détile asynchrone et groupé par frame (`GTA6_GPU_DETILE_ASYNC_TEST=1` n'a jamais été mesuré en jeu) : aujourd'hui chaque détile attend sa fence, ce qui sérialise le CPU derrière le GPU — c'est l'objet réel de la régression, pas le calcul GPU.
3. Garder comme cible le poste `preparing` (200,8 ms/frame OFF) : c'est le CPU qui tient la frame, et le GPU n'est pas la limite.

## Non mesuré

Le regroupement des passes de hachage carte (`GTA6_CARD_REHASH_RUNS`), la session longue, et le détile asynchrone en jeu. Aucune amélioration de FPS n'est revendiquée ici.
