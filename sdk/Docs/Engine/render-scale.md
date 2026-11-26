# Rendu interne réduit (`GTA6_RT_SCALE`) — pièces 1 et 2 du plan

## Pourquoi

La carte fait ~222 ms de travail par frame parce que le titre rend sa scène en 3840×2160 (mesuré 26/11/2026, `cache\perf-test\20261126-140816-ab4-off` : 343,9 ms/frame, 139,5 ms d'attente carte, ~6 649 draws). Lui demander de rendre moins grand ne marche pas : `GTA6_DISPLAY_MODE=1920x1080` est bien annoncé (`display mode reported to the title width=1920 height=1080`) et `fsrQuality=4` est bien écrit dans `saves\7952987A\storage\settings\settings.xml`, mais le titre présente toujours une texture 3840×2160 (`20261126-150003-ab10-1080p`). Le dernier endroit qui décide du nombre de texels est donc la ressource hôte fabriquée pour une texture du titre.

## Ce qui est codé

`Modules/Graphics/src/rtscale.rs` (nouveau, 5 tests) :

- `GTA6_RT_SCALE` = diviseur, `1` (par défaut) = rien ne change ; `2` = chaque côté divisé par 2, soit **un quart de texels** ; `3` et `4` vont plus loin.
- `eligible` ne retient que les 2D simples (pas de MSAA), cible de couleur ou de profondeur, d'au moins 1920×1080 : masques, ombres et UI gardent leur grille.
- `side` arrondit vers le bas à un nombre pair, jamais sous 2 texels.
- `bound_factor` refuse de mélanger les grilles : dès qu'une cible liée à un pass n'est pas réduite (ou l'est d'un autre facteur), le pass garde la grille du titre.

Raccordement :

- `resource.rs::host_texture_as` rétrécit `d.width`/`d.height` et enregistre le facteur (`rtscale::note`), oublié à la libération (`Resource::drop` → `rtscale::forget`).
- `draw.rs::State::set_targets` publie la grille du pass (thread-local), `set_viewports` et `set_scissors` divisent en conséquence, `State::replay` rejoue les valeurs déjà divisées.

## Ce qui manque avant de pouvoir l'allumer

**Les copies internes du titre.** `list.rs::copy_texture_region` reçoit des coordonnées et un `D3D12_BOX` dans la grille du titre, et des `D3D12_PLACED_SUBRESOURCE_FOOTPRINT` calculés sur la description de ce titre : sur une cible réduite, il faut recalculer les footprints depuis la ressource hôte et diviser la boîte, sinon le copy atterrit à côté. **C'est la pièce 2, branchée le 26/11** :

- `rtscale::of(ressource hôte)` donne le diviseur réellement appliqué à la cible ;
- `rtscale::copy_box(boîte, largeur_hôte, hauteur_hôte, facteur)` replace la boîte du titre sur la grille hôte (coin proche à l'arrondi inférieur, coin lointain à l'arrondi supérieur, jamais vide, jamais hors ressource) et le coin de destination est divisé (`x/facteur`, `y/facteur`) ;
- `rtscale::row_pitch(largeur_hôte, élément, bloc)` donne les lignes d'un read-back depuis la texture hôte, et non depuis le footprint du titre (15 360 octets pour 3840 RGBA8, 7 680 pour 1920 : garder le pitch du titre sur une cible réduite écrirait la moitié des lignes hors de l'allocation) ;
- une upload de texels du titre vers une cible réduite est annoncée (`lands cropped on a shrunk target`) : le buffer du titre contient la grille du titre, seule la région qui tient est écrite.

`GTA6_RT_SCALE` accepte maintenant les deux écritures — multiplicateur (`0,5`, `0,25`) ou diviseur (`2`, `3`, `4`) — et `GTA6_RT_SCALE_WIDTH`/`_HEIGHT` posent un plafond en texels. Les quatre noms sont enregistrés par `cache\perf-test\run-direct-diag.ps1`. Un recensement optionnel (`GTA6_COPY_CENSUS=1`) compte les copies qui landraient sur une cible réduite ; ses chiffres sont dans le README §6.2 ter (28 Mo/frame sur 159,3, soit 17,6 %, sur une seule cible 2560×1440).

**Première tentative à `0,5` : non concluante.** Run `20261126-183910-rtscale-05` (binaire `ddd899245bc7de24`, 360 s, mêmes `saves`, mêmes touches) : `render targets made smaller for the card factor=2` bien journalisé, **mais la session n'est jamais entrée en jeu** — 17 lignes de frame, **25 draws au maximum** (contre ~5 700 en jeu), copies 5,3 MB/frame contre 118,9, carte à 0,3 ms de travail, et deux à trois secondes de halte (`1 251,9` et `2 132,0 ms`). `device removed` : 0 ; `cropped on a shrunk target` : 0. Aucune conclusion de performance n'est donc possible : le critère « frame < 100 ms en jeu » n'a pas été mesuré, faute de jeu. Une chaîne en deux bras (`cache\perf-test\chain-rtscale.ps1`, contrôle à `1` puis `0,5`, 420 s, six touches, 90 s de repos) départage « le facteur 2 empêche le monde de charger » de « cette session n'a simplement pas chargé ».

Viennent ensuite, dans l'ordre prévu : la parallélisation de l'enregistrement (~52 000 appels et 704 ms par frame, répartis sur les threads), puis la résidence des textures (envoyer une fois, ne renvoyer que les pages sales — l'ouverture directe de la RAM du PC comme mémoire de carte, `GTA6_INPLACE=2`, a été mesurée perdante : attente carte 139,5 → 394,1 ms).

## Portes jouées

`cargo fmt --check`, `cargo clippy --all-targets --features diagnostics -- -D warnings` et `cargo test --features diagnostics` dans `Modules/Graphics` : **239 tests verts, 0 échec, 6 ignorés** (dont les six de la pièce 2). La pièce 1 n'avait jamais été jouée en jeu avant ce soir ; la première tentative à `0,5` n'a pas atteint le monde (voir ci-dessus), donc la performance de ce qui est décrit ici reste à mesurer.
