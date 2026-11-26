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

## Deuxième chaîne, même jour (contrôle frais + recouvrement asynchrone)

Le premier contrôle OFF (13:03, 451,8 ms, 1 296 draws) jouait une scène dérivée. Un contrôle rejoué juste avant
la phase asynchrone, sur le même binaire `78836729…`, mêmes touches, même sauvegarde (`20261126-133630-ab2-off`) :
**2,8 fps / 359,5 ms, textures 54,7 ms, preparing 160,6 ms, 4 973 draws** — ce qui recoupe le contrôle du matin
(3,0 fps / 335,7 ms / 51,4 ms / 4 996 draws) et confirme que la scène de référence est bien retrouvée.

Phase `GTA6_GPU_DETILE=1` **avec** `GTA6_GPU_DETILE_ASYNC_TEST=1` (`20261126-134243-ab2-detile-async`) :
**0,6 fps / 1 794,8 ms, textures 415,7 ms, preparing 606,8 ms, 24 draws/frame**, zéro retrait de device, aucun
plantage. Ce commutateur n'est pas un detile asynchrone sûr : `host.rs` dit qu'il « permet délibérément le
recouvrement dangereux » pour attribuer un crash à la soumission. Il supprime donc l'attente de fence, et le
stade textures reste **7,6 fois plus cher** que le OFF.

**Conclusion corrigée :** ce n'est pas l'attente qui coûte, c'est le travail de detile lui-même (plans, refresh de
source, dispatch, aller-retour mémoire). Une version asynchrone bien ordonnée ne rattraperait pas l'écart. Avant
de toucher au code, il faut mesurer le coût de chaque étape du detile GPU par texture (le stage 13 ne rend qu'une
ligne par session : le chemin est rarement pris, donc le surcoût vient de ce qui l'entoure) et comparer au detile
CPU sur la même texture. Le detile GPU reste hors par défaut ; la piste « source GPU-résidente » ne suffit plus
comme explication unique.

## Lecture du chemin : où la facture est payée (code, 26/11, 12:50)

`texture.rs:2114-2184` : dès que `GTA6_GPU_DETILE=1`, **toute** texture non `on_demand` entre dans la branche
GPU. Ce qui y est payé, par texture :

1. `host.detile_pass()` (2118) — recherche du passe compute.
2. `crate::shadow::owned(memory, layout.size)` (2125) — **copie CPU de la source tiled** dans un shadow privé.
3. boucle 2138-2158 sur `footprints` = `MipLevels × DepthOrArraySize` : `layout.plan_detile(...)` puis
   `detile::plan_buffer(&host.device, &plan)` — **une ressource D3D12 allouée par sous-ressource**, donc
   typiquement 13 buffers pour une 4K à 13 mips, et davantage pour un array.
4. `GTA6_GPU_DETILE_SETUP_TEST` vaut 4 par défaut, donc la boucle va au bout et les `parts` sont **conservés** :
   les trois runs ON mesurés ci-dessus jouent bien le chemin complet, pas un bouchon.

Conséquence : le ×7,6 du stade textures avec l'attente supprimée (415,7 ms contre 54,7 ms) ne peut pas venir du
compute — le stage 13 ne signale qu'un seul candidat par session. Il vient de ce que chaque texture paie
désormais une copie shadow **plus** une rafale d'allocations de buffers de plan ; le chemin CPU continue par ailleurs de remplir le staging. C'est un coût d'infrastructure par texture, pas un coût GPU.

## Discriminant lancé

Une chaîne séparée (`cache\perf-test\chain-stage-20261126.ps1`) rejoue `GTA6_GPU_DETILE=1` avec
`GTA6_GPU_DETILE_SETUP_TEST=2` (rien après le passe) puis `=3` (source shadow, sans plans) sur la même
fenêtre. Si `texturesMs` retombe vers ~55 ms en stage 2 ou 3, la facture est attribuée aux plans ou au shadow,
et le correctif est un cache de plans + une réutilisation de buffer — pas le compute.
## Discriminant de configuration (chaîne `ab3`, 26/11 13:51-13:04)

Attention à la sémantique réelle des paliers, lue dans `detile.rs:131-139` (`setup_stage()` est borné à 1-4) et
`texture.rs:2114-2180` : la condition est `setup_stage() < N`, donc `SETUP_TEST=2` **ne sort pas** avant la copie
de source, il sort après ; `=3` construit les plans puis les jette ; `=4` (défaut) les conserve. Autrement dit
mes runs « stage 2 » et « stage 3 » sont en réalité « source shadow sans plans » et « source shadow + plans jetés ».
Cette correction annule l'idée que le surcoût viendrait de la simple lookup du passe.

Même binaire `78836729…`, mêmes touches, scène appariée (draws 4 755-5 093 contre 4 973 au contrôle, volume de
textures 142-165 Mo dans tous les cas) :

| Phase | Ce que le chemin fait réellement | fps | ms/frame | texturesMs | preparing | gpuMs |
|---|---|---|---|---|---|---|
| OFF `133630` | detile CPU seul | 2,8 | 359,5 | 54,7 | 160,6 | 136,0 |
| `135126` (SETUP 2) | passe + copie shadow de la source, plans abandonnés | 0,6 | 1 593,6 | 891,3 | 1 024,9 | 340,5 |
| `135738` (SETUP 3) | + plans construits puis libérés | 0,6 | 1 683,9 | 931,7 | 1 056,4 | 308,8 |
| `132105` (SETUP 4, défaut) | + plans conservés, detile GPU complet | 0,4 | 2 372,8 | 598,4 | 872,8 | 285,4 |
| `134243` (SETUP 4 + `ASYNC_TEST=1`) | idem, attente de soumission supprimée | 0,6 | 1 794,8 | 415,7 | 606,8 | 130,2 |

Lecture des deltas :

1. **Entrer dans la branche coûte ~+837 ms** (54,7 → 891,3) alors qu'aucun detile GPU n'est encore utilisé.
   La cause lisible est `host.rs:6212-6231` : dès qu'une `Step::Texture` a `uses_gpu_detile()`, `late` devient
   faux et la soumination n'est plus différée — le CPU attend la carte. Le run `ASYNC_TEST=1`, qui réautorise le
   différé, rend 415,7 ms au lieu de 598,4 : **l'attente explique ~180 ms du chemin complet, mais pas le reste**.
2. **Les plans ne coûtent que ~+40 ms** (891,3 → 931,7) : l'allocation par sous-ressource n'est pas le problème.
3. **Le detile GPU complet fait gagner du CPU** (931,7 → 598,4 en texturesMs, malgré l'attente) : le calcul sur
   carte remplace bien une partie du detile CPU. C'est le seul signal positif de la série.

**Ce que ça change pour la suite, en chiffres :** la cible n'est pas « rendre le compute plus rapide » mais
**supprimer l'obligation de synchroniser la soumination** — c'est-à-dire rendre la source du compute indépendante
des rafraîchissements CPU (buffer GPU-résident au lieu du shadow copié par le CPU, `texture.rs:2125`), pour que
`uses_gpu_detile()` n'interdise plus `late`. Tant que cette contrainte tient, le detile GPU reste perdant de
~1 400 ms/frame, et il reste désactivé par défaut. Le nombre de textures concernées (une ligne de stage 13 par
session) doit aussi être relevé : si le chemin ne traite qu'une texture, aucun gain d'échelle n'est possible.

Aucun gain de FPS revendiqué dans ce document : toutes les mesures sont des régressions, et la vérification
octet-à-octet n'a jamais été armée en jeu.

## Reprise clef en main (pour la prochaine passe)

Reproduire la chaîne : `cache\perf-test\chain-async-20261126.ps1` (OFF puis `ASYNC_TEST=1`) et
`cache\perf-test\chain-stage-20261126.ps1` (SETUP 2 puis 3), lancées détachées via
`powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "& '<chemin complet>'"`, puis
`node cache\perf-test\analyze-ab.js --window 240,350 <run... >`. Portes avant toute activation :
`cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` dans `sdk\Engine\Modules\Graphics`, build diag,
et une chaîne complète OFF vs candidat sur la même sauvegarde avec `draws/frame` dans les 5 %.

Critère de décision de la prochaine passe (à mesurer avant d'écrire du code) : compter les textures qui entrent
dans la branche `texture.rs:2114` par frame. Si le compte reste à l'échelle d'une unité par session, le detile GPU
ne peut pas gagner ~1 400 ms/frame quel que soit son agencement, et l'effort doit passer aux autres postes CPU
mesurés (copy-back ~52 ms, descripteurs, hachage carte ~19,5 ms/frame). S'il est de plusieurs dizaines, le
correctif « source GPU-résidente » devient la priorité, avec un gain attendu de ~180-840 ms/frame.

## Leviers existants mesurés en jeu (26/11, 13:08-13:43 UTC)

Même binaire `78836729…`, mêmes touches, fenêtre 240-350 s, scène 5 500-6 650 `draws/frame` :

| Configuration | fps | ms/frame | preparing | copies | textures | attente carte | copy-back |
|---|---|---|---|---|---|---|---|
| OFF (contrôle `140816`) | 2,8 | 343,9 | 161,7 | 66,0 ms / 125,4 Mo | 50,1 ms / 152,4 Mo | 139,5 | 40,9 |
| OFF (contrôle `133630`) | 2,8 | 359,5 | 160,6 | 67,7 / 150,0 | 54,7 / 142,2 | 136,0 | 52,1 |
| `LEVELS_ON_DEMAND=1` | 3,1 | **324,8** | 155,0 | 63,7 / 120,8 | 46,7 / 131,8 | 135,6 | 38,9 |
| `CARD_REHASH_RUNS=1` | 2,9 | 336,5 | 152,2 | 66,6 | 42,8 | 143,4 | 37,9 |
| `INPLACE=2` (zéro copie) | 1,7 | **570,7** | 139,2 | 54,9 / 103,5 | 46,8 / 131,5 | **394,1** | 36,6 |

Réponse à la question posée : **aucun de ces leviers ne descend sous 250 ms.** Les deux meilleurs gagnent 5,5 %
(`LEVELS_ON_DEMAND`) et 2 % (`CARD_REHASH_RUNS`).

Le résultat `INPLACE=2` est le plus instructif : le CPU baisse comme espéré (préparation 161,7 → 139,2 ms,
copies 66,0 → 54,9 ms ; le recensement confirme 85 fenêtres 396 Mo et 3 539 buffers titre « no copy, no refresh,
no copy-back »), mais **l'attente carte explose de 139,5 à 394,1 ms**, donc la frame finit à 570,7 ms. Ouvrir la
mémoire du titre comme heap hôte transforme la RAM du PC en VRAM étendue : la carte relit ces pages par PCIe au
lieu de les lire dans sa propre mémoire. Sur cette 2060, c'est un mauvais échange — **la voie « zéro copie par
heaps ouverts » est mesurée perdante sur ce matériel**, ce qui ferme une hypothèse de plus.

Ce qui reste, après ces mesures : réduire le travail lui-même, pas son transport. Deux postes, aucun gratuit —
rafraîchir les textures à la page sale plutôt que la texture entière (le watch connaît déjà les pages écrites),
et rendre la carte moins occupée (222 ms/frame de travail à 4K). Le second suppose une résolution interne plus
petite, donc une perte de netteté : décision du fondateur, pas du moteur.
