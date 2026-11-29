# Grille interne native et réduction opt-in (`GTA6_RT_SCALE`)

## Le 29/11 : la grille du titre n'est pas la 4K, et c'est `fsrQuality` qui la choisit

La page entière partait d'une prémisse fausse (« le titre rend sa scène en
3840×2160 »). Le journal du 29/11 (`cache\perf-test\20261129-130013-balayage-plancher-par-defaut-r31a`,
binaire `39062e41a4ea…`, 300 s en jeu, réglages tels que livrés avec `fsrQuality=2`)
décompte les tailles que le titre demande :

| Taille annoncée | Occurrences | Ce que c'est |
| --- | --- | --- |
| `width=3840 height=2160` | 6 | la paire présentée (chaîne couleur + profondeur), jamais réduite |
| `width=2560 height=1440` | 24 | **la grille de la scène : les deux tiers de la 4K** |
| `width=1280 height=720` | 8 | les passes au demi de la scène |
| `width=3440 height=1440` | 7 | les cibles qui suivent le mode d'affichage annoncé |
| `960x540`, `640x360`, `320x180` | 5, 2, 2 | passes encore divisées |

Aucune occurrence de 2880×1620. Donc le titre **rend déjà en dessous de la 4K et
reconstruit l'image 3840×2160 qu'il présente**, avec son propre upscaler temporel :
la demande du fondateur ne nécessite ni le chargeur FidelityFX du titre, ni l'étirement
hôte de `GTA6_RT_SCALE`. Le « 3840×2160 » lu le 26/11 était la sortie, pas la grille.

Ce qui choisit cette grille, c'est le réglage du jeu lui-même. L'exe porte l'escalier :
un aide à RVA `0x3e3fbf0` indexe (avec `qualité - 1`) une table de numérateurs
(1, 2, 3, 4, 5, 7, 9, 11, 14, 29, … à RVA `0x655bc78`) contre une table de dénominateurs
(2, 3, 4, 5, 6, 8, 10, 12, 15, 30, … à RVA `0x655bcb4`) :

| `fsrQuality` | rapport | grille pour une sortie 3840×2160 |
| --- | --- | --- |
| 1 | 1/2 | 1920×1080 |
| **2 (livré)** | **2/3** | **2560×1440 — mesuré ci-dessus** |
| 3 | 3/4 | 2880×1620 |
| 5 | 5/6 | 3200×1800 |
| 10 | 29/30 | 3712×2090 (quasi natif) |

Cela explique le 26/11 : `fsrQuality=4` avait bien un effet possible sur la grille, et
le test l'a rejeté à tort parce qu'il regardait la taille présentée.

## Le plancher du titre : `GTA6_RENDER_SCALE`

`Modules/Loader/src/prepare.rs` réécrit l'immédiat du plancher de résolution
dynamique (`mov dword ptr [rcx+0x90], 0.6666667` à RVA `0x0028f1e78`, 10 octets,
vérifiés avant écriture, build contrôlé `NATIVE_FSR_BUILD` obligatoire) :
`GTA6_RENDER_SCALE=0,5` écrit un autre plancher et ne touche rien d'autre du cadre —
pas de format, pas d'échantillonnage, pas d'étirement hôte. Passé par `run.rs` dans
`NativeFsrOptions::render_floor`, ignoré tant que les changements de résolution native
(`GTA6_FSR_NATIVE`) sont allumés, parce qu'ils mettent déjà ce plancher à 1,0.
Le jeu livré ne pose aucun `GTA6_RENDER_SCALE` : `NativeFsrOptions::default()` garde
`render_floor = None` (test `the_delivered_game_moves_no_floor`).

Journal d'une course à `0,5` (`…-r31b`, même binaire, mêmes touches) : le patch est
annoncé (`the title's dynamic-resolution floor moved off its own two-thirds floor=0.5`)
et la grille du titre descend bien — `width=1920 height=1080` (26 fois, plus que les
2560×1440 qui restent à 4) avec `960x540`, `480x270`, `240x135` en dessous, pendant que
la paire présentée 3840×2160 reste là (6 fois comme au bras A). Zéro `ERROR`, zéro panic
dans les deux bras.

**Verdict mesuré du 29/11 : perdant, rien n'est gravé.** Même binaire
(`39062e41a4ea…`), même environnement (seul `GTA6_FULLSCREEN=1`), mêmes touches,
mêmes `saves`, 300 s chacun :

| | A (plancher du titre, 2/3) | B (`0,5`) |
| --- | --- | --- |
| grille de la scène | 2560×1440 | 1920×1080 (−43,75 % de texels) |
| médiane des 13 frame-line en jeu | **262,4 ms** (2,9 fps) | **500,8 ms** (2,0 fps) |
| cinq derniers `usual frame` | 165, 128, 159, 134, 192 ms | 192, 193, 206, 213, 238 ms |
| fenêtre du titre à la fin | 5 fps, 201,5 ms | 4 fps, 238,6 ms |
| octets montés par frame | 62-203 MB | 62-157 MB |

La carte n'est pas le mur : sur une frame à 192 ms, elle est **inactive 70,9 ms**
(68,4 derrière nous) et son propre horloge ne compte que ~83 ms de listes ; le reste est
de la préparation — `submit thread: at work 190,8 ms (user 64,5, kernel 76,2)`,
`preparing 142,1`, `copies 55,4 ms 84,5 MB`, `copy-back 53,8 ms 43,39 MB`,
`textures: refresh 58,8 ms`, `remapping: 69 calls 190,8 ms`,
`recording, all threads: 178,7 ms in 11013 calls`. Descendre la grille du titre enlève
une partie des ~57 ms de listes « autres », qui se trouvaient déjà derrière le travail
hôte : rien n'est gagné, et la reconstruction 2,0x au lieu de 1,5x coûte plus qu'elle
n'économise. `mesure-qualite-titre-r32.ps1` (le mode `fsrQuality=1` du jeu, même grille)
n'a donc pas été joué : il donnerait la même grille, donc le même résultat.

Le levier qui reste est celui des tâches #15 et #18 : les 11 013 appels d'enregistrement,
les 84,5 MB montés et les 43,4 MB redescendus par frame, les 190,8 ms de remappage.

## Le chargeur FidelityFX du titre : branché, et jamais appelé

`game_scarlett_master.exe` n'importe que quatre noms de
`amd_fidelityfx_loader_xbox.dll` (`ffxCreateContext`, `ffxDestroyContext`, `ffxDispatch`,
`ffxQuery` — vérifié dans la table d'import). Nos résolveurs passent avant les exports
du titre (`Modules/Loader/src/windows.rs::WithTitleDlls::resolve`), donc nos cinq points
d'entrée les interceptent. Une session de 300 s en jeu avec les cinq interceptés et une
journalisation à débit limité (`…-r30`) n'a produit **aucune** ligne FidelityFX, et les
slots d'import surveillés contenaient des adresses de l'image du moteur, pas du chargeur.
Le titre n'appelle jamais son chargeur : la reconstruction se fait dans son propre code.

Le kit 4.1.2 de son côté n'offre aucun upscaling seulement spatial (UPSCALE exige
couleur, profondeur et vecteurs de mouvement ; ni FSR1/EASU/RCAS/CAS nulle part) et FSR4
demande un matériel RDNA3/4, ce que cette carte n'est pas. Une branche AMD « rendre sous
la 4K et remonter » n'existe donc pas ici — mais elle n'a jamais été nécessaire : c'est
déjà ce que fait `fsrQuality`.

## Pourquoi

La carte fait ~222 ms de travail par frame **depuis la grille que lui impose
`fsrQuality=2`** — 2560×1440 ombrés, 3840×2160 présentés (mesuré ci-dessus ; la lecture
du 26/11 qui croyait la scène rendue en 3840×2160 décrivait la sortie). Mesure du 26/11
`cache\perf-test\20261126-140816-ab4-off` : 343,9 ms/frame, 139,5 ms d'attente carte,
~6 649 draws. Descendre encore cette grille ne marche pas : `GTA6_DISPLAY_MODE=1920x1080`
est bien annoncé (`display mode reported to the title width=1920 height=1080`) et
`fsrQuality=4` est bien écrit dans `saves\7952987A\storage\settings\settings.xml`, mais le
titre présente toujours une texture 3840×2160 (`20261126-150003-ab10-1080p`) — et le
plancher `GTA6_RENDER_SCALE=0,5`, qui lui, descend bien la grille, rend la frame plus
lente (voir le verdict mesuré du 29/11). Le dernier endroit qui décide du nombre de texels
utiles reste donc la ressource hôte fabriquée pour une texture du titre : `GTA6_RT_SCALE`.

## Ce qui est codé

`Modules/Graphics/src/rtscale.rs` et `Modules/Graphics/src/grid.rs` (6 tests de `rtscale`, plus les tests des maths de grille) :

- `GTA6_RT_SCALE` = diviseur, `1` (par défaut) = rien ne change ; `2` = chaque côté divisé par 2, soit **un quart de texels** ; `3` et `4` vont plus loin.
- `eligible` ne retient que les 2D simples (pas de MSAA), cible de couleur ou de profondeur, d'au moins 1920×1080 : masques, ombres et UI gardent leur grille.
- `side` arrondit vers le bas à un nombre pair, jamais sous 2 texels.
- `bound_factor` refuse de mélanger les grilles : dès qu'une cible liée à un pass n'est pas réduite (ou l'est d'un autre facteur), le pass garde la grille du titre.

Raccordement :

- `resource.rs::host_texture_as` rétrécit `d.width`/`d.height` et enregistre le facteur (`rtscale::note`), oublié à la libération (`Resource::drop` → `rtscale::forget`).
- `draw.rs::State::set_targets` publie la grille du pass (thread-local), `set_viewports` et `set_scissors` divisent en conséquence, `State::replay` rejoue les valeurs déjà divisées.

## Copies internes et dispatch : ce qui est branché, ce qui reste à prouver

**Les copies internes du titre.** `list.rs::copy_texture_region` reçoit des coordonnées et un `D3D12_BOX` dans la grille du titre, et des `D3D12_PLACED_SUBRESOURCE_FOOTPRINT` calculés sur la description de ce titre : sur une cible réduite, il faut recalculer les footprints depuis la ressource hôte et diviser la boîte, sinon le copy atterrit à côté. **C'est la pièce 2, branchée le 26/11** :

- `rtscale::of(ressource hôte)` donne le diviseur réellement appliqué à la cible ;
- `rtscale::copy_box(boîte, largeur_hôte, hauteur_hôte, facteur)` replace la boîte du titre sur la grille hôte (coin proche à l'arrondi inférieur, coin lointain à l'arrondi supérieur, jamais vide, jamais hors ressource) et le coin de destination est divisé (`x/facteur`, `y/facteur`) ;
- `rtscale::row_pitch(largeur_hôte, élément, bloc)` donne les lignes d'un read-back depuis la texture hôte, et non depuis le footprint du titre (15 360 octets pour 3840 RGBA8, 7 680 pour 1920 : garder le pitch du titre sur une cible réduite écrirait la moitié des lignes hors de l'allocation) ;
- une upload de texels du titre vers une cible réduite est annoncée (`lands cropped on a shrunk target`) : le buffer du titre contient la grille du titre, seule la région qui tient est écrite.

`GTA6_RT_SCALE` accepte maintenant les deux écritures — multiplicateur (`0,5`, `0,25`) ou diviseur (`2`, `3`, `4`) — et `GTA6_RT_SCALE_WIDTH`/`_HEIGHT` posent un plafond en texels. Les quatre noms sont enregistrés par `cache\perf-test\run-direct-diag.ps1`. Un recensement optionnel (`GTA6_COPY_CENSUS=1`) compte les copies qui landraient sur une cible réduite ; ses chiffres sont dans le README §6.2 ter (28 Mo/frame sur 159,3, soit 17,6 %, sur une seule cible 2560×1440).

## Historique du 26/11 : la réduction n'était pas encore validée

**Chaîne de départage jouée (26/11 18:41-18:52, `chain-rtscale.ps1`, même binaire `ddd899245bc7de24`, mêmes `saves`, six touches, 90 s de repos) : le facteur 2 cassait l'hôte.**

| Bras | Issue |
| --- | --- |
| `rt1-control` (facteur 1) | **entre en jeu** : fenêtre t=250-420 s, 30 lignes de frame, médiane **342,6 ms / 2,9 fps**, draws 5 197, attente carte 135,3 ms, copies 120,7 MB, textures 91,3 ms ; `usual frame` 311 ms |
| `rt2-half` (facteur 2) | **échec matériel à ~90 s** : `host GPU failure: a host command list did not close (0x80070057): a command recorded into it was invalid`, dernière ligne avant la panne = un read-back `1x1 f2`, draws plafonnés à 21, jamais entré en jeu |
| `rt2-debug` (facteur 2 + couche de debug) | relancé 20 s après une session tuée : le titre s'arrête à 37 s avant de produire l'erreur - la règle des 90 s avait été enfreinte, mesure perdue |

Donc **la Phase 1 n'était pas validée** : à `0,5`, ce run n'avait pas de mesure de frame, seulement une commande invalide. Le contrôle à facteur `1` entrait bien en jeu ; le problème observé était la combinaison « cible réduite + copie ».

La suite prévue à cette date était la parallélisation de l'enregistrement, puis la résidence des textures. L'ouverture directe de la RAM du PC comme mémoire de carte (`GTA6_INPLACE=2`) avait déjà été mesurée perdante : attente carte 139,5 → 394,1 ms.

## Portes historiques du 26/11

`cargo fmt --check`, `cargo clippy --all-targets --features diagnostics -- -D warnings` et `cargo test --features diagnostics` dans `Modules/Graphics` : **239 tests verts, 0 échec, 6 ignorés** (dont les six de la pièce 2). La pièce 1 n'avait jamais été jouée en jeu avant ce soir ; la première tentative à `0,5` n'a pas atteint le monde (voir ci-dessus), donc la performance de ce qui est décrit ici reste à mesurer.
