# Rendu interne réduit (`GTA6_RT_SCALE`) — pièce 1 du plan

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

**Les copies internes du titre.** `list.rs::copy_texture_region` reçoit des coordonnées et un `D3D12_BOX` dans la grille du titre, et des `D3D12_PLACED_SUBRESOURCE_FOOTPRINT` calculés sur la description de ce titre : sur une cible réduite, il faut recalculer les footprints depuis la ressource hôte et diviser la boîte, sinon le copy atterrit à côté. C'est la pièce 2. Sans elle le commutateur reste à `1` — c'est l'état livré, donc le jeu joué aujourd'hui est inchangé.

Viennent ensuite, dans l'ordre prévu : la parallélisation de l'enregistrement (~52 000 appels et 704 ms par frame, répartis sur les threads), puis la résidence des textures (envoyer une fois, ne renvoyer que les pages sales — l'ouverture directe de la RAM du PC comme mémoire de carte, `GTA6_INPLACE=2`, a été mesurée perdante : attente carte 139,5 → 394,1 ms).

## Portes jouées

`cargo fmt --check`, `cargo clippy --all-targets --features diagnostics -- -D warnings` et `cargo test --features diagnostics` dans `Modules/Graphics` : **226 tests verts, 0 échec, 6 ignorés**. Aucune partie jouée dans le jeu : la mesure de ce qui est décrit ici attend la pièce 2.
