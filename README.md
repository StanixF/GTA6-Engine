# GTA VI — port local Xbox Series X

**Document daté du 28 novembre 2026.** Chaque mesure porte sa date et son périmètre.
Les éléments non vérifiés sont marqués `À COMPLÉTER` et ne doivent pas être présentés comme acquis.

Port local expérimental de GTA VI pour Windows, à partir de la copie Xbox Series X de
l'utilisateur. Ce n'est ni un produit officiel Rockstar ni un jeu terminé : le titre démarre
et affiche ses menus, mais les performances en jeu et plusieurs chemins d'émulation restent
en cours de travail.

**Aucun objectif de 30 ou 60 FPS en jeu n'est démontré à ce jour.** Voir §6.

---

## 1. Paquet de jeu

Le paquet valide est `content\Game`.

- 109 fichiers, 224 001 114 630 octets (208,62 Gio), dont `game_scarlett_master.exe`.
- Imports de l'exécutable et des quatre DLL effectivement chargées : résolus, aucun import manquant.
- Aucun autre repack n'est intégré.
- Lu directement depuis `D:\Grand Theft Auto VI\content\Game`. Une seconde installation n'est pas nécessaire.

---

## 2. Configuration de mesure

Sans ce bloc, aucun chiffre de performance n'est reproductible. Relevé du 26 novembre 2026.

| Élément | Valeur mesurée |
| --- | --- |
| GPU | NVIDIA GeForce RTX 2060 |
| Lien PCIe | gen 3 / gen 3, largeur 16 / 16 (courant et maximum) — `nvidia-smi` |
| Bande passante bus retenue | ~12 Go/s réels en PCIe 3.0 x16 |
| CPU | 12 threads logiques |
| Disques | 2 SSD SATA : OV SSD 1 To S600, FIKWOT FS810 2 To (~520 Mo/s) |
| Disque du paquet | `D:` = FIKWOT FS810 2 To |
| NVMe | aucun |
| Working set processus | ~17 Go |
| RAM totale | `À COMPLÉTER` — à relever, un working set de 17 Go sur 16 Go impliquerait du paging |
| Écran principal | 3440×1440 natif (21:9), échelle Windows 125 % |
| Overlays actifs au relevé | 5 processus NVIDIA Overlay, SpotifyXboxGamebarWebView |
| Overlays absents | Discord, Steam, Afterburner, OBS |

Le lien PCIe n'est pas bridé, et le volume n'explique qu'un quart du coût : sur 143,2 ms payées, le bus en vaut 23,5. Voir §6.1.

---

## 3. Lancer le jeu

Double-cliquez sur le raccourci **GTA VI** du Bureau ou sur `GTA6.exe`.

- `GTA6.exe` démarre directement le jeu, sans argument.
- Plein écran sans bordure sur le moniteur principal.
- Icône officielle en sept tailles : 16, 24, 32, 48, 64, 128, 256 pixels.
- Application graphique Windows, raccourci sans script ni wrapper `cmd`/PowerShell.
  Le contrôle de lancement direct n'a observé aucune fenêtre de console visible.

Données et caches : dans cette copie source, `saves` et `cache` sont à côté de `GTA6.exe`.
Chaque dossier présent est utilisé individuellement ; pour tout dossier absent, le repli est
`%LOCALAPPDATA%\GTA6\data` pour `saves` et `%LOCALAPPDATA%\GTA6\cache` pour `cache`.
Les variables d'environnement explicites restent prioritaires.

---

## 4. Launcher : installer et maintenir, pas jouer

`Launcher.exe` sert uniquement à :

- compiler le moteur ;
- choisir le dossier de la copie Xbox source ;
- installer éventuellement une version complète dans le dossier choisi, avec les 208,6 Gio de jeu ;
- écrire la configuration de l'installation ;
- créer ou rafraîchir le raccourci Bureau ;
- effectuer la maintenance et les mises à jour du moteur.

Le raccourci créé cible toujours le `GTA6.exe` installé, jamais le launcher.
**Le launcher ne lance pas le jeu.**

---

## 5. Configuration

Le moteur cherche `GTA6.toml` dans son dossier de travail. Les variables d'environnement
prennent le pas sur le fichier. Sans `GTA6.toml`, le lancement direct cherche aussi
`content\Game` à côté de `GTA6.exe`.

### 5.1 Variables de chemin et d'affichage

| Variable | Effet |
| --- | --- |
| `GTA6_GAME_DIR` | Dossier contenant `game_scarlett_master.exe`. |
| `GTA6_CONFIG` | Chemin explicite du fichier TOML. |
| `GTA6_CACHE_DIR` | Dossier des caches dérivés. |
| `GTA6_DATA_DIR` | Dossier des sauvegardes du titre. |
| `GTA6_FULLSCREEN` | `1` par défaut ; `0` pour une fenêtre de diagnostic. |

### 5.2 Variables de diagnostic

| Variable | Effet | Statut |
| --- | --- | --- |
| `GTA6_NO_FPS_LIMIT` | Lève la limite Xbox d'origine pour mesurer le plafond réel. Ne réécrit pas les réglages du titre. | Commutateur de mesure, pas un levier de performance. |
| `GTA6_RT_SCALE` | `1` par défaut, aucune cible réduite. `2` fabrique les grandes cibles éligibles à la moitié de la largeur et de la hauteur, et divise viewports et rectangles d'écrêtage. | Réduction interne opt-in. **Validé en jeu le 29/11 sur le binaire joué : à `2`, frame posée 310,8 → 239,4 ms (−23,0 %) à draws égaux, tous postes réduits, zéro incohérence signalée — mais le grillage fin et les mèches se perdent, donc le défaut reste `1` et le passage à `2` attend le mot du fondateur.** |
| `GTA6_JOURNAL_SHARED` | `1` permet aux lectures du journal de write-watch de partager le verrou ; `0` conserve le verrou exclusif. Les demandes au noyau, les replis de garde et les mutations restent exclusifs. | **Gravé à `1` depuis le 29/11.** Gain apparié mesuré en 4K : −4,49 % du temps de frame (326,70 → 312,05 ms médiane), suffisant pour être gardé, insuffisant pour atteindre 67 ms. |
| `GTA6_RENDER_SCALE` | Réécrit l'immédiat du plancher de résolution dynamique du titre (`0,6666667` livré) pour que la scène soit ombrée plus bas, sans toucher au format, à l'échantillonnage, ni à l'étirement hôte. | **Mesuré perdant, laissé éteint.** À `0,5` la grille passe bien de 2560×1440 à 1920×1080 (−43,75 % de texels) et la frame médiane en jeu monte de 262,4 à 500,8 ms. Détail : `render-scale.md`. |
| `GTA6_XMEM_METER=1` | Décompose le temps d'un remappage de mémoire du titre : les appels Windows (couper le placeholder, montrer la section, commiter, **rendre les vues d'avant**), notre listing de pages, et la prévention du côté GPU. Compte les vues rendues, les pages désinscrites, les demandes page par page, dit si la plage arrivait déjà committée, et tient cinq jauges : **vues mappées et pages tenues maintenant, pages rendues depuis le dernier rapport, appels qui portaient déjà juste** (la vue **couvrante**, pas celle clée sur l'adresse), **et la part qui vient de notre propre copie de pages** avec ce que la destination montrait déjà. Rapport toutes les 64 demandes. | Instrument de mesure, sans effet sur le rendu. Ce qu'il a donné : section 6.2 nonagesimus quartus decimus (29/11) — la moitié du temps est notre copie, pas le titre, et **davantage en scène posée qu'au chargement** (croisement des horodatages, `sdk/Tools/perf/remap-phases.py`). |

Le jeu livré n'attend aucune de ces saisies : `apply_play_defaults`
(`sdk/Engine/Main/src/main.rs`) pose avant toute chose
`GTA6_FULLSCREEN=1`, `GTA6_TEXTURE_GUARD=0`, `GTA6_SHADER_OPT=0`, `GTA6_TEXTURE_ROOM_PERCENT=94`,
`GTA6_LATE_WAIT=3`, `GTA6_PIPELINE_WAIT_MS=24`, `GTA6_POOL_NO_ASSERT=1`, `GTA6_AMBIENT=0.6`,
`GTA6_ASYNC_SUBMIT=1`, `GTA6_QUEUE2=1`, `GTA6_ASYNC_PRESENT=1`, `GTA6_TEXTURE_NO_WAIT=1`,
`GTA6_BACK_OWN_VIEW=1`, `GTA6_JOIN_PARTS=1`, `GTA6_TEX_TURN=1`, `GTA6_JOURNAL_SHARED=1`,
`GTA6_FFX_TITLE_DLL=1`,
et laisse `GTA6_RT_SCALE` et `GTA6_RENDER_SCALE` où le titre les veut. Quatre de ces valeurs
sont gravées sur une mesure appariée de frame (`GTA6_LATE_WAIT=3`, `GTA6_ASYNC_PRESENT=1`,
`GTA6_JOURNAL_SHARED=1`, `GTA6_TEX_TURN=1`, sections 6.2) ; les autres tiennent un comportement prouvé en justesse
ou une frame mesurée plate. Remise à zéro pour une course isolée
(`GTA6_JOURNAL_SHARED=0` rend le verrou exclusif, `GTA6_ASYNC_PRESENT=0` le présentoir synchrone,
`GTA6_TEX_TURN=0` le hachage de chaque image).
Le cache et les sauvegardes se règlent aussi seuls quand `GTA6.exe` trouve `cache` et `saves`
à côté de lui.

`GTA6_RT_SCALE=1` est le défaut du source reconstruit le 27/11/2026. La paire présentée
3840×2160 n'est jamais réduite. Les copies internes et les read-backs utilisent la grille hôte
quand une cible éligible est réduite ; cela ne prouve pas encore l'exactitude ni un gain de
performance pour les facteurs supérieurs. Détail du chantier : `render-scale.md`.

### 5.3 Profilage

Les profils CPU, traces de render targets et captures de frames nécessitent une compilation
avec la feature `diagnostics`. Pilotage : `GTA6_PROFILE`, `GTA6_PROFILE_AFTER`,
`GTA6_PROFILE_FOR`, `GTA6_PROFILE_EVERY`, `GTA6_PROFILE_OUT`, `GTA6_PROFILE_HZ`,
`GTA6_PROFILE_MAX_THREADS`, `GTA6_PROFILE_BUDGET`.

### 5.4 Contrôle canonique

`cache\perf-test\run-direct-diag.ps1` est l'instrument de mesure de référence. Il produit un
JSON : temps GPU par frame, Mo/frame par poste, temps de hachage, horodatages.

Métadonnées obligatoires dans chaque JSON :

- empreinte des réglages du titre ;
- hash du binaire mesuré ;
- identifiant de scène et position caméra ;
- date, commit source.

Compteurs manquants à ajouter : **PSO créées par frame** (priorité, sans lui l'étape 3 du
roadmap n'est pas attribuable), I/O disque et hard page faults par frame.

**Règle de comparaison :** deux contrôles ne sont comparables que si scène, réglages et
binaire sont identiques. Un test `fsrQuality=4` a déjà été rendu inexploitable par un
changement de scène.

### 5.5 Profil hôte et capacités GPU

Aucune cible GPU ne se choisit à la main : il n'existe ni `GTA6_GPU_TARGET` ni test d'identifiant de
fabricant dans l'émission — 0 occurrence dans `sdk/Engine`. Le moteur suit les capacités déclarées par
l'hôte, interrogées au lancement, et n'attend aucune intervention sur la carte. Trois lignes pour l'état
réel de cet adaptateur.

| Capacité | Source runtime | Effet sur l'émission | Statut |
| --- | --- | --- | --- |
| Voies max d'une vague | `D3D12_FEATURE_DATA_D3D12_OPTIONS1.WaveLaneCountMax`, lu `Graphics/src/host.rs:742`, transmis par `emit::set_host_max_wave` (`Shader/src/emit/lower.rs:1027`) | `HOST_MAX_WAVE` (`lower.rs:1023`) : `0` = inconnu, aucune forme spécifique hôte ; `32` laisse passer les programmes compute wave64 dont le cross-lane tient dans des moitiés de 32, au lieu d'être refusés (`lower.rs:1390`, `emit/mod.rs:377`, `emit/mod.rs:593`) | **Actif.** RTX 2060 : `host wave lanes min=32 max=32` (§6.1 quinquies). |
| Arrondi 16 bits | Aucune interrogation de capacité : commutateur `GTA6_F16_NEAREST=1` (`lower.rs:1089`) | Les opérations 16 bits (`v_add_f16`, `v_mul_f16`, `v_cvt_f16_f32`) sont arrondies au plus près comme sur console au lieu du `f32tof16` de l'hôte — vers zéro sur NVIDIA, mesuré sur RTX 4070 (`lower.rs:1079`, `lower.rs:3540`). La somme 16 bits (`Lower::half_sum`) reste toujours exacte. | **Dans le code, absent des §5.1 à §5.2 jusqu'ici.** Coût annoncé par le source : une instruction de plus par opération 16 bits. **Jamais joué en session de jeu.** |
| Taux d'ombrage variable (VRS) | Aucune | Aucune permutation VRS dans les PSO graphics. | **Inexistant** — 0 occurrence de `ShadingRate` dans `sdk/Engine` hors un test Vulkan (`Runtime/test/vk_pipeline_check.cpp:470`). Rien à activer, donc rien à valider. |

Le profil hôte est déjà une donnée d'identité de compilation : `emit/mod.rs:219` mêle `host_max_wave()` à la
clé avec la limite du tas de vues, la borne de boucle et l'option d'optimisation. Deux profils ne partagent
donc pas le même cache, et un profil simulé donne une clé distincte — c'est le point d'appui de la validation
hors ligne du §8.3.

**Forme retenue, pas encore faite.** Ces capacités tiennent aujourd'hui dans une variable atomique globale et
un commutateur d'environnement. Le passage à une structure `HostProfile` traversant le graphe de données est
la refactorisation minimale : pas de module par fabricant, parce que la sortie est unique (DXIL, §8.3).

---

## 6. Performances et limites connues

### 6.1 Le plafond n'est pas le bus : c'est l'overhead hôte

Le calcul du bus reste vrai, mais il ne décrit pas ce qui est observé. Contrôle
`20261126-152907-ctrl-base` (binaire `78836729d38d`, empreinte de réglages `daa9e438994f`,
fenêtre 240-350 s, 6 887 draws/frame) :

- Volume réellement transféré : 127,1 Mo (copies) + 154,8 Mo (textures) = **281,9 Mo/frame**.
- Temps réellement payé : 84,3 ms + 58,9 ms = **143,2 ms**.
- Débit effectif : **~1,97 Go/s**, là où le lien PCIe 3.0 x16 vaut ~12 Go/s.
- **Plancher théorique du bus : 23,5 ms. Coût observé : 143,2 ms. Écart imputable à l'hôte : 119,7 ms.**

Autrement dit : réduire le volume aide, mais **rendre la copie efficace aide davantage**. Un débit de
~2 Go/s est la signature d'une copie vers une mémoire write-combined ou d'un aller-retour de pages, pas
d'un bus saturé. Le lien, lui, est vérifié bon : `gen 3 / gen 3`, `largeur 16 / 16`.

La frame est de plus **séquentielle** : 188,9 ms de préparation + 146,8 ms d'attente carte + 51,1 ms de
copy-back = **386,8 ms pour une frame de 391,6 ms**, soit 4,8 ms de recouvrement. Aucun des trois postes
n'avance pendant les autres. Recouvrir la préparation et l'exécution carte ferait tendre la frame vers
`max(phases)` au lieu de `somme(phases)` : c'est un chantier structurel, à inscrire après le present zéro
copie, qui supprime déjà l'une des trois phases.

Cible chiffrée : **≤ 150 Mo/frame**, soit 12,5 ms de bus — et un débit hôte qui cesse d'être à 2 Go/s.

### 6.1 bis Les draws jetés : deux causes séparées, et l'arithmétique refaite

Sur le contrôle `20261126-152907-ctrl-base`, la fenêtre 240-350 s dure **23,0 s** avec une frame médiane de
**377,7 ms**, soit **N ≈ 61 frames rejouées** (5 lignes de relevé de frame). Tout se recalcule sur ce N.

| Compte | Valeur brute | Par frame (N = 61) |
| --- | --- | --- |
| Lignes de refus de création | 7 | **0,11** |
| Lignes de compte de jets (même shader rappelé) | 138 | 2,26 |
| Draws jetés (ligne de frame) | min 0, **médiane 327**, max 3 150 | — |
| Appels du slot `0x218` | compteur ≥ **2 048** | ≥ 33 sur la session |
| Appels du slot `0x1c8` | compteur ≥ **16 384** | ≥ 268 sur la session |

Les compteurs des slots ne sont journalisés qu'aux puissances de deux : **2 048 et 16 384 sont des planchers**,
pas des totaux. Les 3 156 lignes `shader translated` portent **3 156 hashes distincts** — c'est donc un nombre
de shaders différents, pas d'appels : **pixel 1 171, compute 1 089, mesh 654, vertex 242**.

**Cause 1, petite et bornée : sept shaders compute refusés**, pas six.

```
02384a60fda6f2d0   2cc4c197ee29e291   2da4beb386509b77   369cbe906ea72764
5dc3b25986622949   6f225b641c5b0708   6b82bc7d22016cb5
```

Chacun est traduit une fois, créé une fois, et **refusé une fois** (`E_INVALIDARG`, 0x80070057) ; les 138
lignes sont le compte de jets qui le rappelle frame après frame. Zéro « host root signature refused » : ni
bytecode vide, ni signature de racine. **La cause est répondue plus bas, paragraphe « La cause des refus est
répondue » : vague 64 contre un device vague 32**, relevée dans la couche de debug. Le garde-fou demandé est posé : un **cache négatif** (`pipeline/host.rs::REFUSED`) empêche
désormais de retenter ces créations chaque frame, et le refus est journalisé avec **la description du
conteneur** (nouveau module `pipeline/dxilinfo.rs`, quatre tests : fourcc, digest, taille déclarée, nombre et
offsets de parts, alignement 16 octets, premiers mots de la part DXIL) et **le shader model maximum répondu
par l'hôte** (`Host::shader_model`). Le hors-ligne existe déjà : `GTA6_SHADER_SAVE=<dossier>` écrit chaque
shader tel que le titre l'a donné (`.cdxil`) et tel que traduit (`.dxil`).

**La cause des refus est répondue (26/11, passe `20261126-160118-diag-infoqueue`, `GTA6_D3D12_DEBUG=1`,
binaire `f7a40503…`) :** la couche de debug parle deux lignes avant chaque `0x80070057` —

```
D3D12: ID3D12Device::CreateComputeShader: Shader wants wave lane count of 64
                                                      but maximum wave lane count for device is 32
```

et les hashes portées par ces paires sont **`369cbe906ea72764`, `02384a60fda6f2d0`, `2cc4c197ee29e291`**, trois
des six connues. Ce sont bien des compute qui demandent **wave64** (Xbox Series X, gfx10) sur une carte qui ne
donne que **wave32**. Le refus n'est donc ni la table de sondage ni le conteneur : c'est la largeur de vague.
Un DXIL wave64 ne peut pas naître sur Turing — la voie est l'émulation de vague (deux vagues 32 par vague 64,
`waveops` réécrits), pas un réglage du device.

**Cause 2, la grosse : les deux méthodes du device D3D12.X, slots `0x1c8` et `0x218`.** La couche répond
`E_NOTIMPL` et nullifie la sortie — « the title goes without this pipeline ». Les blocs pointés par ces
descriptions mesurent, dans les lignes journalisées, **112, 152, 176, 188, 240, 320, 388, 396, 448 et 512
octets** : des programmes de 100 à 200 instructions, le profil typique d'utilitaires (clears, copies,
resolves, conversions, remplissages d'UAV) plutôt que de la géométrie.

**Mais ces slots ne sont PAS la source des draws jetés (mesuré 26/11, même passe, sans se tromper de
fenêtre).** Le moteur tient déjà une carte des motifs (`host.rs:9360-9366`, `dropped X/frame without a host
pipeline: {why}`), et sur le contrôle `20261126-152907-ctrl-base` en régime établi (14:33:30 → 14:33:42, même
report que la ligne `2,6 fps / 377,7 ms`) elle rend :

| Motif | Draws jetés/frame |
| --- | --- |
| `a stage of the ray-tracing structure builder, which is off` | **333,0 → 336,7 → 355,3** |
| `refused [compute 02384a60fda6f2d0]` | 1,0 |
| `refused [compute 2cc4c197ee29e291]` | 1,0 |
| `refused [compute 2da4beb386509b77]` | 1,0 |
| `refused [compute 369cbe906ea72764]` | 1,0 |
| `compute f133e35efed2a48a` | 1,0 |
| `refused [compute 6f225b641c5b0708]` / `[5dc3b25986622949]` | 0,7 chacun (fenêtres plus courtes) |

**Les ~340 draws jetés de la frame sont donc la structure de ray tracing, pas les pipelines refusés** : ~336
sur ~341, soit **98,5 %**. Les six refus n'en font que ~5. Aucun motif de la carte ne nomme un descripteur, un
lien null ou un clamp — la voie « index clampé → draw jeté » n'apparaît nulle part dans le compte du moteur, et
le mot « dropped » de la ligne de frame est littéralement `without a host pipeline`.

**Et ces appels ne coûtent pas ce qu'on croyait (lu dans le code, mesuré 26/11 17:31).** `draw.rs:2349-2378` :
un dispatch dont la pipeline est marquée `builder` sort **avant toute traduction et toute soumission** —
`is_builder` lit un champ, `builder_runs()` teste un `OnceLock` sur `GTA6_BVH_BUILDER` et rend faux, puis
`DROPPED.fetch_add(1)` et `return`. Le build livré ne paie donc qu'un test et un compteur par étape. Ce que
coûte réellement la branche, c'est le **build de diagnostic** : sous `feature = "diagnostics"` chaque jet fait
`note_why(String::to_owned())` (allocation + verrou `DROPS`) **et** `list_dropped_roots` (formatage d'une ligne
avec tous les arguments racines, écriture dans le capture-log). ~350 jets/frame × ces deux travaux =
l'observateur paie pour l'observé, dans toutes les passes `GTA6_FRAME_LOG=1`.

**Le test XML est joué, et il est négatif (26/11 17:31, run `20261126-173149-rt-off`, binaire `f1d13de6…`,
mêmes `saves`, mêmes touches, fenêtre t=194-238 s alignée sur le contrôle t=216-252 s) :**

| | Contrôle (`rtDynamicShadows=true`) | RT-off (`false`) |
| --- | --- | --- |
| Frame médiane | 373,0 → 409,8 ms | 356,2 → **373,4** ms |
| Draws/frame | 5 048 → 5 576 | 5 306 → 5 367 |
| Jets/frame | 357 → 389 | **346 → 394** |
| Motif `ray-tracing structure builder` | 352,7 → 575,7 | **345,7 (toujours là)** |

La clé n'est pas lue : `settings.xml` est resté `value="false"` après le run (le titre ne l'a pas réécrit) et
les jets du builder n'ont pas bougé. **Le ray tracing fantôme est donc un trou visuel (ombres dynamiques
absentes), pas un goulot CPU.** La voie « dire au hôte que le RT n'existe pas » ne rapporte rien en frame ; la
seule voie qui rend l'image est d'implémenter le builder (task #18, `GTA6_BVH_BUILDER=1` existe déjà comme
porte). Réglage remis à `true`, fichier identique octet pour octet à la sauvegarde
`settings.xml.bak-20261126-1740-pre-rt-off`.

Reste à régler chez moi, petit et réel : **borner le rapport des jets dans le build de diagnostic** (les noms
de motifs sont suffisants ; `list_dropped_roots` ne devrait tourner que sur les N premiers par fenêtre, pas
~350 fois par frame) — sinon toute mesure prise avec `GTA6_FRAME_LOG=1` reste contaminée par son instrument.

**Ce qui n'est pas mesuré, et doit être dit :** aucun lien chiffré n'établit encore que les ≥ 2 048 échecs de
création produisent les 327 draws jetés par frame — un PSO créé une fois est lié des centaines de fois, c'est
plausible, ce n'est pas observé. Deux vérifications bornent la dépense avant tout chiffrage : **combien de
blobs natifs distincts** (512 appels ne sont pas 512 shaders ; le comptage demande un relevé des blocs sous
commutateur de diagnostic), et **ce que la voie mesh couvre déjà** — 654 shaders mesh sont traduits par le
chemin ordinaire, donc une partie des pipelines du `0x218` existe peut-être ailleurs. L'interprétation CPU
d'un shader est écartée d'office : elle ne tiendra jamais 33,3 ms.

**Conséquence à assumer** : quand ces pipelines passeront, les draws reviendront et **la frame ralentira** —
c'est de la correction visuelle, pas du gain. Donc : corriger, re-baseliner, puis optimiser.

**Classification des rejets par type de pipeline (`sdk\Tools\perf\drop-classes.js`, 26/11, run
`20261126-180816-ap-stage2`, 213 lignes de motif, sept motifs distincts)** — demandée par le plan comme
préalable à la traduction des shaders :

| Type | Motifs | Draws jetés/frame | Part |
| --- | --- | --- | --- |
| `raytracing-builder` (étapes du builder de structures) | 1 | **902,6** | **99,3 %** |
| `compute` refusées (`02384a…`, `2cc4c1…`, `2da4be…`, `369cbe…`, `f133e35e…`) | 5 | 5,2 | 0,6 % |
| `mesh`+`pixel` refusés (`f5e50eb…`/`ce3f043…`) | 1 | 1,4 | 0,1 % |

**Conséquence sur le plan : traduire des shaders manquants ne peut pas rendre de FPS.** Ce qui n'est pas émulé
ne coûte que ~6,6 draws par frame sur ~909 ; la traduction (#18, slots `0x1c8`/`0x218`, vague 64) est un chantier
de **complétude visuelle**, pas de performance. Les 327-900 draws jetés sont les étapes du builder ray tracing,
et le code du moteur les écarte **avant traduction** (`draw.rs:2349-2378`) — donc elles ne coûtent que le test
d'un champ et un incrément, pas du travail de rendu.

### 6.1 ter Ce que le contrôle ne disait pas (compteur cassé, corrigé)

Le JSON de `152907-ctrl-base` affichait « disque 0,0 MB/s, défauts de page 0/s » : **faux**. Les propriétés
interrogées via CIM n'étaient pas les bonnes (`IOReadBytes` au lieu de `IOReadBytesPersec`, `PageFaults` au
lieu de `PageFaultsPersec`), donc la requête ne remontait rien et le delta tombait à zéro. L'outil est
corrigé et lit désormais `IOReadBytesPersec`, `IOWriteBytesPersec`, `PageFaultsPersec` **et**
`PageReadsPersec` (défauts durs).

Le compteur interne du moteur, lui, disait la vérité pendant ce temps : **1 009 à 3 365 défauts de page par
frame** selon les runs, 2 293 watches pour 34,68 ms et **8 384,2 MB vérifiés par frame**, 29 408 rafraîchis
ements pour 22 418,3 MB, 29,70 ms de déplacements. La conclusion « pas de pagination » ne tenait donc que
pour la RAM (63,9 Go vus, 45 Go libres, working set 16 052 Mo) : le processus ne page pas vers le disque,
mais il **fait défiler des pages à chaque frame**, ce qui est une autre facture — probablement celle des 2 Go/s.


### 6.2 Décomposition mesurée

Contrôle de référence `20261126-152907-ctrl-base` (26/11, 15:29 UTC, scène 6 887 draws) :

| Poste | Mesure | Ce que ça dit |
| --- | --- | --- |
| Copies | 84,3 ms / 127,1 Mo | ~1,5 Go/s |
| Textures (transfert + hachage) | 58,9 ms / 154,8 Mo | ~2,6 Go/s |
| Sous-total deux postes | **143,2 ms / 281,9 Mo** | ~1,97 Go/s pour 23,5 ms de bus |
| Attente carte | 146,8 ms | ce n'est pas le temps carte : voir 6.4 |
| Copy-back | 51,4 ms / 63,8 Mo | ~1,24 Go/s pour 5,3 ms de bus |
| Préparation | 188,9 ms | **temps mural** ; le processus cumule 1 861 ms utilisateur + 317 ms noyau sur tous les threads, donc le parallélisme existant vaut ~5,5× |
| Enregistrement | ~52 000 appels/frame, ~704 ms sur les threads | à réduire avant de répartir |
| Frame gameplay | 391,6 ms (2,6 FPS) | somme de trois phases qui ne se recouvrent pas |
| Creux relevé | 5 231,6 ms pour une image | reste à attribuer : I/O, PSO ou streaming (6.1 ter) |
| Menus | ~30 FPS, limite Xbox active | hors jeu |

Répartir 704 ms sur 12 threads donne ~58 ms par thread au mieux : **au-dessus du budget de 33,3 ms**.
Paralléliser ne suffit pas, il faut réduire le nombre d'appels.

### 6.2 bis Décompositions encore dues

Quatre chiffres manquent pour dimensionner la suite, et coûtent une passe chacun avec l'outil
`sdk\Tools\perf\control.ps1` :

1. **Le temps carte par timestamps**, pas l'attente : 146,8 ms d'attente ne dit pas si la carte travaille
   146,8 ms ou 60. L'écart est la bulle, et c'est ce chiffre qui décidera si le rendu interne réduit a un
   jour un sens.
2. **Les 58,9 ms de textures, coupés entre blake3 et memcpy** : si le hachage fait ~40 ms, le remplacer
   par une clé (identifiant de ressource, génération, plages sales) est un minuscule diff pour 40 ms. Le
   chemin actuel fait trois passes : carte → buffer cacheable → hachage → heap d'upload.
3. **Les 51,1 ms de copy-back, coupés entre attente / map / memcpy / conversion** : 63,8 Mo, c'est 5,3 ms
   de bus. Le reste est du point d'arrêt ou de la conversion CPU.
4. **La nature des défauts de page** : mous ou durs. Le moteur en compte 1 009 à 3 365 par frame ; tant
   que `PageReadsPersec` n'est pas lu, on ne sait pas si cela touche le disque.

### 6.2 ter Ordre d'exécution validé

**Réorienté le 26/11 au soir sur la charge GPU** (motif : 6.2 quinquies — la couche coûte ~4 ms quand la carte
n'a rien à rendre, et la carte travaille 233,4 ms en scène ; aucune réorganisation des attentes ne fait
disparaître ce travail).

1. **Pièce 2 de `GTA6_RT_SCALE` : les maths des footprints et des boîtes de copie**, puis la réduction de
   résolution interne. C'est le levier le plus puissant et le moins risqué : diviser les texels approche une
   division des 205 ms de listes « autres ». La pièce 1 est codée (`6050866`) mais reste à `1` tant que les
   copies internes ne suivent pas la ressource hôte réduite.
2. **Plages sales et suppression du hachage de contenu** — **RÉFUTÉ par la mesure du 26/11 minuit**
   (6.2 sexies) : les textures ne sont jamais réécrites par le CPU du titre ; le levier de bande passante qui
   reste est la relecture des plages que le write-watch sait inchangées (7,8 Go/frame).
3. **Fonctions coûteuses, chiffrées une par une** — **RÉFUTÉ par la mesure du 00:30 (6.2 sexies)** : le titre
   ignore settings.xml (sept clés vérifiées écrites, scène identique, carte inchangée). Aucun réglage du
   titre n'est un levier.
4. **Recouvrement** (present non-drain, `GTA6_LATE_WAIT=3`, `GTA6_ASYNC_PRESENT`) : **rétrogradé** — nécessaire
   pour que les gains 1-3 soient visibles et pour récupérer les 88 ms où la carte n'attend que nous, pas un
   levier en soi. Les trois bras sont mesurés ci-dessous.
5. **Descripteurs, barrières, enregistrement** : réduire les 42 356 appels (461,5 ms) puis paralléliser.
6. **En attente explicite** : le builder ray tracing (~336 draws jetés/frame, **0 ms de CPU prouvées**, c'est du
   visuel), les six DXIL refusés (vague 64 contre device 32) et les slots `0x1c8`/`0x218`. **Aucun nouveau
   chantier de traduction ou de ray tracing tant que la charge GPU n'est pas mesurée par poste.**

**Objectif révisé : d'abord 6-8 fps en jeu** en réduisant la charge carte (environ 125-166 ms, ce qui suppose
les 205 ms de rendu réduits des deux tiers ou la résolution divisée), puis viser plus haut. **30 fps passent
par la résolution et la simplification du rendu, pas par les synchronisations.** Porte de sortie inchangée :
après chaque étape, le même contrôle est rejoué, et la mesure ne vaut que si l'empreinte `draws/frame` suit.

**L'exposition des copies, recensée (26/11 18:34, `20261126-183405-census-copies`, binaire `c06c3c67…`,
porte `GTA6_COPY_CENSUS=1`, éteinte par défaut et sans effet quand elle l'est).** Sur la session :

| | |
| --- | --- |
| Copies dont la destination est une cible que le facteur 2 réduirait | **4 premières à 14 Mo chacune, frame 2303 à 2305 — soit ~2 par frame** |
| Cibles distinctes | **1 : 2560×1440** |
| Ligne au 4 096ᵉ jet | jamais parue → **moins de 4 096 copies de ce type sur toute la session** |
| Part du volume de copies | 2 × 14 = **28 Mo sur 159,3 Mo/frame = 17,6 %** |

**Le chiffre du pitch, remis à sa place.** 15 360 octets n'est pas une annonce fausse pour du 1920 : c'est la
ligne **correcte d'une ressource de 3840** RGBA8 (3840 × 4), et 7 680 celle d'une ressource de 1920. À
`GTA6_RT_SCALE=1`, aujourd'hui, **aucune copie n'est sur-dimensionnée** : rien n'est réduit, donc rien ne se
trompe, et les 111-162 Mo/frame sont exacts. Le défaut était **conditionnel à l'allumage**, et il n'était pas
du sur-copie mais de l'**écriture hors allocation** : sur la cible 2560×1440 réduite à 1280×720, le `footprint`
du titre demande des lignes de 10 240 octets et une image de 7 372 800 octets, là où la ressource hôte fait
5 120 et 3 686 400 — la ligne suivante est écrite deux fois plus loin que la place, et **la moitié des lignes
tombe au-delà de la fin de l'allocation** (3,5 MiB hors limites), ce qui est une corruption ou un device
removed, pas une image floue. C'est ce que la pièce 2 corrige, et le recensement dit où : **les deux copies
d'une seule cible, 28 Mo par frame, 17,6 % du volume.**

**Branchement posé (26/11, `list.rs`, `rtscale.rs`).** `copy_texture_region` lit désormais le diviseur de la
ressource hôte de destination (`rtscale::of`), divise le coin de destination (`x/scale`, `y/scale`) et replace
la boîte du titre sur la grille hôte par `rtscale::copy_box` — bornée, jamais vide, jamais hors ressource ; une
upload de texels du titre vers une cible réduite est annoncée une fois (`lands cropped on a shrunk target`)
parce que le buffer du titre contient la grille du titre : seule la région qui tient est écrite. `read_back`
recalcule ses lignes depuis la texture hôte (`rtscale::row_pitch`) au lieu du footprint du titre, sinon chaque
ligne suivante est écrite au double de la place disponible. Les valeurs de `GTA6_RT_SCALE` acceptent les deux
écritures : multiplicateur (`0,5`, `0,25`) ou diviseur (`2`, `3`, `4`), et `GTA6_RT_SCALE_WIDTH`/`_HEIGHT`
posent un plafond en texels. Les noms sont enregistrés par `run-direct-diag.ps1`.

### 6.2 quater Compteur d'émission : posé, joué, et nouvelle baseline

Le contrôle du 26/11 15:29 jette ~341 draws par frame. La carte des motifs du moteur (6.1 bis) en attribue
**~336 aux étapes du builder ray tracing et ~5 aux pipelines refusées** — aucune à un descripteur. Le compteur
d'index clamés reste utile pour une autre question (combien de shaders lient des vues hors de la borne hôte,
donc ce que le titre aurait voulu lire), mais il n'explique pas les jets. Ce qui suit documente l'outil.

Trois lignes décrivent le clamp (26/11) :

| Ligne | Ce qu'elle dit |
|---|---|
| `host view heaps hold 1000000 views; view indices are clamped to the null slot at the end from the first shader on` | la borne choisie par l'hôte (`descriptor/host.rs::probe_view_limit`, une fois par processus, `views - 1` envoyé à l'émetteur) |
| `a translated shader clamps view indices to the host's null slot` | **nouvelle** — une fois par shader concerné, les 4 premières puis 1 sur 256, avec `views=`, `samplers=`, `shaders_so_far=` |
| `the title goes without this pipeline` | déjà présente — un refus, donc une pipeline absente |

**Le croisement est joué (passe `20261126-172526-ctrl-clamp`, 17:25, binaire `f1d13de6…`, fenêtre 240-360 s
depuis le lancement, 3 lignes de frame) :**

| Rendu | Valeur |
| --- | --- |
| Lignes de clamp journalisées | 16 (`views=29` par traduction au démarrage, `samplers=0`) |
| Shaders distincts dans `cache\diag\clamp\shaders_with_clamped_views.json` | **3 072** (compute 1 090, pixel 1 130, mesh 625, vertex 227) |
| Instructions de clamp écrites sur la session | **2 139 370** |
| Les 8 hashes refusées dans cette liste | **8 sur 8** — `f133e35efed2a48a` 36 450, `6f225b641c5b0708` 2 750, `6b82bc7d22016cb5` 1 545, `5dc3b25986622949` 1 335, les quatre autres 137 à 545 |
| Motif `ray-tracing structure builder` sur le même binaire | **352,7 / 385,3 / 575,7 draws/jet** |
| Frame, préparation, copies, textures, attente carte, copy-back, draws | 2,4 fps / **409,8 ms** / 201,8 / 110,0 ms-162,5 Mo / 65,1 ms-158,3 Mo / 119,9 / 58,3 ms-70,9 Mo / **5 223** |

Donc : **clamp et refus coexistent sans se recouvrir cause/effet** — les shader refusés écrivent des clamps
comme les autres, et les ~340-570 draws jetés restent attribués au builder ray tracing, identifié sur le
nouveau binaire comme sur l'ancien. **Cette passe est la baseline** : 2,4 fps / 409,8 ms, ~5 200 draws.

Réserve à garder écrite : la liste des noms est sûre (un nom n'entre que si sa traduction a clampé), **les
valeurs par nom ne le sont pas** — 2 139 370 / 3 072 ≈ 696 par shader contre 29 par traduction observées au
démarrage, ce qui mélange soit plusieurs traductions d'un même shader, soit le débordement entre threads du
compteur global. Si cette liste doit servir de décision, remplacer par un compteur par thread.

Outil ajouté pour lire ces fenêtres : `sdk\Tools\perf\window-stats.js`, qui compte le temps **depuis
`startedUtc` du run** — `analyze-ab.js` fenêtre depuis la première ligne de frame, ce qui rend « no frame lines »
sur un run de 360 s demandé en 240-360.

Les compteurs d'émission (`CLAMPS` / `SAMPLER_CLAMPS` dans `emit/shader.rs`) s'incrémentent
**au point où l'instruction `dx.op.binary` UMin est écrite**, pas au moment de lire l'index : un index sous la
limite n'est pas compté. Le chemin est testé (`an_index_past_the_host_heap_is_clamped_and_counted`, 26/11),
les deux cas joués. Deux bornes à lire avant de conclure :

- `views` ne compte que sous `limit != 0` ; **`samplers` compte tout handle de sampler**, parce que le clamp à
  2 047 est écrit sans condition. Un `samplers` élevé n'est pas un titre hors bornes, c'est un titre qui lie
  des samplers.
- Le compteur est global au processus ; si deux threads traduisent en parallèle, l'attribuation par shader est
  approchée. Le nom (`stage:hash`) reste juste, le delta peut déborder de quelques unités.
- Le `UMin(index, 2047)` des samplers est **identité pour tout index dans la borne** : le restreindre à
  `index > bound` ne changerait le rendu d'aucun handle légitime, et ne rattraperait que les index hors borne
  — ceux que le titre lit dans une table non remplie. Un tel garde-fou se juge donc sur les index lus à
  l'exécution, pas sur le nombre de clamp écrits.

`GTA6_CLAMP_REPORT=<dossier>` écrit le détail par shader au moment du premier seuil. Le portes du crate au
moment de cette note : **215 tests Shader + 216 Graphics, 0 échec**, `cargo fmt --check` propre,
`cargo clippy --release --all-targets -p gta6-shader -p gta6-graphics --features diagnostics -- -D warnings`
propre. La porte `--all-targets` du workspace entier, elle, est rouge pour trois lints **sans rapport** dans
`sdk\Engine\Modules\Platform` (`kernel.rs:57` `unneeded_return`, `lifecycle.rs:517-518`
`manual_c_str_literals`, clippy 1.98) — à régler dans son propre périmètre, pas ici.

Le binaire de contrôle qui porte ces lignes se construit avec `cache\perf-test\build-diag.ps1`
(`--profile diag --features diagnostics -p gta6`, toolchain 1.98.1, `CARGO_TARGET_DIR` = `sdk\Build\rust-diag`).
Les binaires du 26/11 16:21 et 17:02 **ne les contenaient pas** (recherche de chaîne : `GPU detile stage 17`
présente, `a translated shader clamps view indices` absente), et ils pesaient 21 652 992 octets pour les deux
arbres — le fichier de `Build\rust-diag\diag` était une copie du build `debug`, pas un build `diag`. Le binaire
`diag` reconstruit après 17:1x porte la ligne : **10 093 056 octets**, SHA-256
`f1d13de6c7567f0156ddc34b2d475844fafd4078222b116b2996bcecae8d7cb3`. Aucune mesure prise avec l'un des deux
précédents ne peut parler du clamp.

Autre conséquence, à ne pas rater : le binaire `78836729…` des runs 13:36, 14:08 et 15:29 **n'existe plus sur
disque** — écrasé à 16:21 puis 17:02, sans copie dans `cache\diag`. La chaîne détachée suivante doit donc
**repartir sur un contrôle frais** avec le binaire courant ; comparer à 359,5 ms / 4 973 draws du 15:29
comparerait deux builds, pas deux réglages.

### 6.2 quinquies Le fait structurant : 4 ms de couche à 1 draw, 233 ms de carte à 5 300

**Le fait qui structure le diagnostic depuis ce soir n'est pas le present : c'est l'écart menu/jeu, mesuré sur
les mêmes runs.** Une frame à 1 draw, relevée dans le contrôle `20261126-172526-ctrl-clamp` à t=205 s :

```
20,0 fps, 50,0 ms/frame (3,9 preparing: copies 1,6 ms 3,4 MB, textures 1,7 ms 2,6 MB;
      3,9 on the GPU; 0,2 copying back 0,0 MB), 1 draws/frame, dropped 0 …
```

| | Frame légère (1-8 draws, menus et chargement) | Frame de jeu (≈5 300 draws) |
| --- | --- | --- |
| Temps de frame | 33,3 – 57,3 ms (20-30 fps) | 294 – 410 ms (2,4-3,1 fps) |
| Notre préparation CPU | **0,6 – 6,1 ms** | 130,8 – 198,0 ms |
| Travail carte | **1,3 – 4,9 ms** | **233,4 ms** (205,5 en 209 listes « autres ») |
| Copy-back | 0,0 – 0,2 ms | 31,1 – 58,3 ms |

Donc : **quand la carte n'a rien à rendre, toute la couche hôte coûte quelques millisecondes** — le pipeline
fonctionne, les portes asynchrones aussi. Les 33,3 ms des frames capées sont la limite du titre (30 fps), pas
notre overhead. Ce qui rend la scène à 3 fps, c'est **le travail réel de la carte : 233 ms**, et aucune
réorganisation des attentes ne les fait disparaître : une frame ne descend jamais sous le temps de travail de
la carte, `max(168,3 ms de nos threads ; 233,4 ms de carte) = 233 ms` ≈ 4,3 fps. **Le recouvrement est donc
secondaire** — il reste utile (il rend les 88 ms d'idle récupérables et rend lisibles les gains d'après), mais
il n'est plus le levier. **La roadmap est réorientée sur la charge GPU** (6.2 ter réordonné).

**Les trois bras du present sont joués (chaîne `chain-present-20261126.ps1`, 90 s de repos, un seul binaire
`db2b44f6…`, mêmes `saves`, mêmes touches, juges = la ligne `usual frame` en régime établi).** Les deux bras
mesurables ne jouent pas la même scène (5 763 contre 7 058 draws, **+22,5 %**), donc chaque poste est ramené
par draw :

| Poste (frame usuelle) | `180816-ap-stage2` (défaut, stage 2) | `181551-ap-stage3` (stage 3) |
| --- | --- | --- |
| Frame | 325 ms | 314 ms |
| Draws/frame | **5 763** | **7 058** |
| Frame par draw | 56,4 µs | **44,5 µs** |
| Thread de rendu couru | 12 ms | 7 ms |
| Dans `present` | 322,1 (lines and settling **314,1**, copy and show 8,1) | 306,0 (lines and settling **300,2**, copy and show 5,9) |
| Drain du present par draw | 54,5 µs | 42,5 µs |
| Thread de soumission au travail | 189,2 (préparation 139,7, attente carte 138,1) | 307,9 (150,9, 134,1) |
| Copies | 62,2 ms / 118,9 Mo | 67,4 ms / 112,4 Mo |
| Copy-back | 35,9 ms / 54,53 Mo | 45,0 ms / 55,16 Mo |
| **Travail carte à son horloge** | 196,9 + 18,7 + 10,8 = **226,4 ms** | 243,6 + 18,3 + 10,5 = **272,4 ms** |
| **Travail carte par draw** | **39,3 µs** | **38,6 µs** |
| Carte idle | **96,0 ms (86,0 derrière nous)** | **52,5 ms (45,2)** |
| Enregistrement | 565,6 ms / 44 754 appels | 590,6 ms / 54 114 appels |

**Ce que ça dit, et ce que ça ne dit pas.**

1. **Le coût carte par draw ne bouge pas : 39,3 contre 38,6 µs (−2 %).** Le stage 3 ne rend pas la carte plus
   efficace — personne ne le lui demandait, mais c'est le chiffre qui fixe le plafond : à 5 700 draws, la carte
   a 226 ms de travail, quelle que soit l'organisation des attentes.
2. **Le present continue de drainer** : 314,1 puis 300,2 ms de « lines and settling », soit **97,5 % et 98,1 %**
   du temps de present. La branche du stage 3 saute pourtant `settle_for_present` deux fois (`queue.rs:1402-1412`)
   — donc **ce n'est pas le settle qui attend, c'est `release_held_now`** (`queue.rs:792`), exécuté par le thread
   de rendu dans present. **Aucun réglage ne le retire ; seul un changement de code le peut**, et il n'est pas à
   l'ordre (6.2 ter point 4).
3. **La carte attend moins** : idle 96,0 → 52,5 ms par frame, et par draw 16,7 → 7,4 µs. Un ajustement à deux
   points (`frame = fixe + k·draws`, k = 39,0 µs) donne un **coût fixe de ~100 ms au stage 2 contre ~39 ms au
   stage 3**. C'est une lecture, pas une preuve : deux points, deux scènes différentes, et le coût fixe amorti
   sur 22 % de draws de plus explique une partie du gain. **Le stage 3 n'est donc pas écrit comme une
   amélioration acquise**, seulement comme « le drain du present n'est pas touché, l'idle carte oui ».
4. **Le troisième bras n'a pas de mesure.** `ap-stage3-present` (stage 3 + `GTA6_ASYNC_PRESENT=1`) journalise
   bien `presents go behind the queue's line and return at once` — la porte s'ouvre — mais le titre s'arrête à
   **14 s** (`window closed: suspending the title`, 7 draws au total, jamais entré en jeu) alors que la chaîne
   avait respecté ses 90 s. Dans la fenêtre documentée d'après-`taskkill`, l'imputabilité du commutateur n'est
   pas établie. **Sujet clos sur ordre : ni `GTA6_ASYNC_PRESENT` ni `GTA6_LATE_WAIT` ne seront touchés avant
   que la charge GPU soit chiffrée par poste.**


**Borné, pas à borneur : le rapport des jets ne se mesure pas.** La passe de contrôle `172526-ctrl-clamp`
(373,0 → 409,8 ms, oscillante parce que ses caches Shader/PSO se remplissaient encore) et la chaîne
`chain-dropdetail-20261126.ps1` (trois phases : détail par jet, borné, détail par jet) devaient trancher.
Résultat : **phase 1 (détail par jet) 294 ms, phase bornée 326 ms** — l'ancien comportement est plus rapide que
le nouveau, ce qui ne peut pas être un effet du changement : c'est le bruit de scène et d'état (±30 ms, ±10 %).
**Gain du bornage : non mesurable, sujet clos.** Le code reste (il supprime une allocation et un verrou par jet,
testé, `GTA6_DROP_DETAIL=1` rend l'ancien chemin) mais il n'est pas une optimisation. Les phases 2 et 3 de la
chaîne sont mortes à 12 s et 2 s (`window closed: suspending the title`) : la relance 10 s après un
`taskkill` déclenche l'arrêt documenté du titre — **une chaîne doit attendre 90 s entre deux sessions**, sinon
elle ne mesure rien.

**Ce qui est déjà construit, et ce qui manque.** Le moteur sait déjà envoyer sans attendre :

| Porte | Défaut | Ce qu'elle fait |
| --- | --- | --- |
| `GTA6_LATE_WAIT` (stages 1-3, `host.rs:2449-2470`) | **2 — gravé dans `Main\src\main.rs:244`** (mesuré : `late submission stage stage=2`) | les soumissions partent en « flights », réglées ensemble plus tard (`Host::settle`, `host.rs:6114-6135` : un seul `WaitForSingleObject` pour tout ce qui est en l'air) |
| `GTA6_RELAY` (1-2, `relay_worker` `host.rs:3843`) | **2** | un thread atterrit les flights (fetch, compare, read-back, écritures de bas de pipe, fences) pendant que le thread de soumission prépare la suite |
| `GTA6_ASYNC_SUBMIT=1` (`queue.rs:489-499`, `behind()`) | **1** | les listes sont préparées et envoyées par un thread `victory-submit` |
| `GTA6_QUEUE2=1` | **1** | les fetchs de ce que les shaders ont écrit courent sur une file de copie |
| `GTA6_ASYNC_PRESENT` (`queue.rs:108-140`, `present_behind()`) | **0 — et il ne peut pas s'ouvrir au défaut** : la porte exige `late_free_present()`, donc `GTA6_LATE_WAIT=3` | le present part **derrière** la file et **rend la main tout de suite** au lieu de drainer |

**Trois lectures corrigent ce qui était écrit ici avant la mesure.**

1. **Le stage 3 est nécessaire pour ouvrir `GTA6_ASYNC_PRESENT`** : à `GTA6_LATE_WAIT=2` (le défaut gravé),
   `late_free_present()` est faux, la porte reste fermée et le commutateur ne fait rien — c'est ce qu'a donné le
   run du 18:03 (`0` ligne « presents go behind », frame 363-373 ms, drain 351,2 ms).
2. **Le drain n'est pas le settle.** Au stage 3, la branche du present saute `settle_for_present` deux fois et
   le « lines and settling » tombe seulement de 314,1 à 300,2 ms — 97,5 % puis 98,1 % du temps de present.
   **Ce qui attend est `release_held_now` (`queue.rs:792`), exécuté par le thread de rendu dans present** : seul
   un changement de code le déplace, aucun réglage ne le fait. Le point est noté, pas ouvert (6.2 ter).
3. **Le plafond vient du coût par draw, pas des attentes** : 39,3 et 38,6 µs de carte par draw aux deux bras.
   À 5 763 draws, la carte a **226 ms** de travail — la frame ne descendra pas sous ce chiffre par
   recouvrement : `max(189,2 ; 226,4) = 226 ms` ≈ **4,4 fps**. **Les 33,3 ms de 30 fps passent par le nombre de
   texels par draw** (pièce 2 de `GTA6_RT_SCALE`, puis les fonctions coûteuses chiffrées une par une), et le
   recouvrement ne sert qu'à ce que ces gains-là soient visibles au lieu d'être mangés par les 96 ms où la carte
   n'attend que nous.


### 6.2 sexies Les phases 2 et 3 mesurées : les deux leviers « réglages » sont morts (26/11, minuit - 00:30)

**Phase 2 — réglages coûteux : RÉFUTÉE, le titre ignore settings.xml.** Le harnais huit bras
(`chain-features-20261126.ps1`) a été arrêté après le contrôle ; deux runs ont porté les sept leviers
d'un coup (`volumetricsRaymarchResolutionUnclamped=false`, `waterReflectionResX/Y` 256/128,
`waterReflectionSSR=false`, `ssroSampleCount=1`, `shadowParticleShadows=false`, `fsrQuality=0` ;
clés vérifiées dans le fichier avant et après le run) :

| Poste (frame usuelle en jeu, scène établie) | `20261126-233922-ft-control` | `20261127-001128-ft-all-settled` (7 leviers baissés) |
| --- | --- | --- |
| Frame | 346 ms (moyenne de 45) | **382 - 449 ms** (moyennes de 10-14) |
| Draws | 6 983 - 7 023 | 6 987 - 6 995 (**la même scène**) |
| Listes « autres » de la carte, à son horloge | 201 - 205 ms en ~223 | 194 - 271 ms en ~223 |
| Copies (préparation) | 69,3 ms / 112,3 Mo | 76 - 93 ms / 125 - 128 Mo |
| Copy-back | 34,7 ms / 46,2 Mo | 44 - 51 ms / 58 Mo |
| Enregistrement | 595,4 ms / 50 028 appels | 660 - 742 ms / 54 000 appels |

**À scène identique (6 990 draws), la carte travaille pareil (205 ms) et la frame ne s'améliore pas** — elle
est même pire (+10 %, dans le bruit haut). Le titre de console **ignore ces sept clés comme il ignorait
`resolutionFullscreen` et `rtDynamicShadows`** : settings.xml n'est pas un levier, point. Le « 77 ms de
listes » d'un premier run (`234808-ft-all`, 922 draws) venait d'une scène légère (résidu de chargement),
pas des réglages ; il a induit une conclusion optimiste écrite ici quelques heures, corrigée par celle-ci.

**Phase 3 — plages sales sur les textures : RÉFUTÉE par la mesure.** Le câblage existe et tourne
(`GTA6_TEXTURE_PARTIAL=1`, `footprint.rs` + `texture.rs`, 41a1382 fusionné dans main `729587a`). Le copystat
du run avec la porte allumée (`20261126-235827-p3-partial`, 300 s, facteur 1, réglages du titre, frame usuelle
334 ms) dit :

```
copies per frame: 28992 refreshes 21285.5 MB, 0 skipped 0.0 MB; 2258 watches 30.20 ms,
  7884.9 MB checked, 7779.2 MB unchanged; textures 0.0 MB watched and changed,
  130.2 MB hashed, 0.0 MB of them changed
```

**Les textures déjà uploadées ne sont jamais réécrites par le CPU du titre** — 0,0 Mo « watched and changed »
sur 7,9 Go vérifiés par frame. Les 28 992 refreshes/frame ne sont pas des pages sales : ce sont les plages des
gros buffers du titre **re-déclarées par la plupart des listes d'une soumission** (21 285 Mo annoncés, le
`batch` les déduplique en 7,9 Go vérifiés — dont 7 779 Mo inchangés). Le volume de copies réel (115 Mo/frame)
vient du chemin de streaming (detile), pas de pages sales CPU. **Le levier « plages sales sur textures » est
mort pour ce titre** ; le câblage reste (défaut OFF, sans coût), le write-watch garde ses usages ailleurs.

**Ce qui reste debout après élimination.** Chaque levier bon marché est maintenant mesuré mort : réglages du
titre (ignorés), plages sales (rien ne change), recouvrement (plafonné par le travail carte, 6.2 quinquies),
traduction ray tracing (0 ms CPU, visuel seul). **Il reste deux leviers mesurés réels** :
1. **La résolution des cibles (pièce 2 de `GTA6_RT_SCALE`)** — l'unique levier qui divise le travail carte
   (205 ms de listes à 6 990 draws, 39 µs/draw). Le chantier a été mis de côté sur ordre (image zoomée), mais
   la cause du zoom est comprise et corrigée depuis (clé host, chaîne de mips tronquée, jumeaux notés,
   copies par-mip — stash `rt-scale rescue attempt WIP`, 250 tests verts) ; il n'a jamais été mesuré en jeu.
2. **Le batch de refresh** : 7,9 Go re-vérifiés par frame dont 7 779 Mo que le write-watch dit inchangés —
   sauter la relecture des octets connus inchangés rend de la bande passante CPU, pas des ms de carte ; le
   gain de frame attendu dépend du poste « textures refresh » (44 - 46 ms/frame en régime établi).
   **Complété par la lecture du code (27/11, 00:45)** : `Shadow::update` → `copy_stale`
   (`shadow.rs:3419-3510`) ne copie déjà que les pages que le write-watch nomme écrites ; les 7,8 Go
   « inchangés » ne coûtent pas de lecture, seulement les 30 ms/frame d'appels noyau (`2258 watches
   30.20 ms`). Le levier est déjà en place ; il reste ~30 ms de syscalls, pas un goulot.

### 6.2 septies Phase 4, première sonde : le present ne draine plus (27/11, 00:25)

**Condition du report levée.** 6.2 quinquies avait clos les portes d'attente « avant que la charge GPU soit
chiffrée par poste » — elle l'est (6.2 sexies : 205 ms de listes carte à 6 990 draws, 39 µs/draw). La sonde
tourne donc avec `GTA6_LATE_WAIT=3` + `GTA6_ASYNC_PRESENT=1` (`20261127-002334-p4-overlap`, 360 s, binaire
`729587a…`, réglages du titre par défaut) :

| Poste (frame usuelle) | Contrôle (`233922-ft-control`, 6 990 draws) | Sonde (5 229 draws, scène plus légère) | Sonde, scènes légères (864-987 draws) |
| --- | --- | --- | --- |
| Frame | 346 ms | **314 ms** | **32 - 45 ms (22 - 30 fps)** |
| Present, « lines and settling » | **332,0 ms** | **150,0 ms** | **0,0 ms** |
| Submit thread au travail | 202,7 (préparer 156,3, attendre la carte 152,5) | 313,6 (préparer 142,2, attendre la carte 146,9) | 18 - 22 ms |
| Listes carte, à son horloge | 205,0 ms en 225 | **207,0 ms en 208** | 4,7 ms en 6 |
| Carte idle (derrière nous) | 108,5 (94,7) | 67,9 (51,2) | ~0 |
| « presents go behind » | — | actif dès 23:23:37 | idem |

**Ce que la sonde prouve.**
1. **Le drain du present est mort** : 332 → 150 ms sur la frame lourde, **0 ms dans les scènes légères** —
   les menus et le chargement tournent à 22-30 fps sur le binaire courant. La porte
   `GTA6_ASYNC_PRESENT=1` (qui exige `GTA6_LATE_WAIT=3`) fait ce qu'elle annonce ; le titre ne s'est pas
   arrêté (le crash du 18:03 n'était pas imputable au commutateur).
2. **La frame lourde est maintenant lisible** : préparer (142,2) puis la carte (207,0) se recouvrent en
   partie (carte idle 68), et le thread de soumission attend encore la carte 146,9 ms **en série dans sa
   frame** — c'est le double-bufférisage des ressources de soumission (que la phase 4 vise) qui le retire.
   Plafond de la scène à recouvrement parfait : **~210 ms ≈ 4,8 fps**.
3. **Le 30 fps en scène lourde reste hors d'atteinte sans la résolution** : la carte seule porte 207 ms de
   listes ; les diviser par six (pour 33 ms) demande la pièce 2 de `GTA6_RT_SCALE` — mise de côté sur ordre
   (6.2 sexies). Le double-bufférisage, lui, vise les 314 → ~240 ms (+30 %).
   *(Correction du 29/11 : ce « pour 33 ms » reposait sur une scène crue rendue en 3840×2160 ; elle est
   rendue en 2560×1440 et la carte est inactive 70,9 ms d'une frame à 192 ms. Diviser sa grille ne gagne
   rien — mesuré 500,8 ms contre 262,4 ms, voir 6.2 nonagesimus tertius decimus.)*

### 6.2 octies Qui mange les 207 ms de carte : le coût est diffus, aucun pass ne domine (27/11, 00:45)

**La table (`GTA6_GPU_TIMING=1`, `20261127-004019-gpu-timing`, fenêtre de 256 frames à 23:45, scène établie) :
« card time of the title's lists by what they bind » — 198,8 ms en 207 listes de 544 sortes.** Le gros du
tableau :

| ms/frame | listes | pipelines liés |
| --- | --- | --- |
| 13,8 | 0,7 | 30 compute |
| 12,6 | 0,7 | 64 compute |
| 9,7 | 0,9 | 180 vertex+pixel |
| 8,2 | 1,0 | 4 compute |
| 8,0 + 7,7 | 1,2 | la même paire compute (2 listes) |
| 7,1 | 0,6 | 269 compute |
| 7,0 | 0,8 | 19 compute |
| 6,5 | 0,7 | 34 compute |
| 6,0 | 0,8 | 38 compute |
| 5,3 | 0,7 | 2 mesh+pixel |
| 4,7 / 4,6 / 4,4 / 4,3 | ~3 | compute |
| 2,5 / 2,4 | 1,4 | 2 paires mesh+pixel |

**Aucun pass ne dépasse 14 ms** : les 207 ms se répartissent sur des centaines de passes compute (GI,
éclairage, particules, post) et de passes géométrie, dont les mesh shaders. **Il n'y a pas de vilain
unique à couper** — ni « les ombres », ni « la volumétrie » : réduire une catégorie ne gagne pas 30 ms,
elle en gagne 5-13.

**Conséquence stratégique.** La seule opération qui divise **tout le tableau à la fois** (compute et
géométrie, chaque pass proportionnellement à ses pixels) est le nombre de pixels des cibles — la pièce 2 de
`GTA6_RT_SCALE`. Sa version ciblée (cibles qui ne vont **pas** à l'écran : ombres, GI, volumétrie — jamais la
source du present ni sa profondeur) garde l'image finale pleine et entière : c'est la voie qui découle de ce
chiffrage, à faire valider par mesure si l'ordre la rouvre.

**Nota sur la porte elle-même** : allumée, `GTA6_GPU_TIMING=1` coûte ~300 ms CPU/frame de plus (timestamps par
liste lus sur le thread de rendu — frames 646-661 ms contre 314) : la porte est un outil de diagnostic
ponctuel, pas un mode de marche. La table elle-même reste juste (le travail carte mesuré à son horloge ne
bouge pas : 201-202 ms).

### 6.2 nonies Le coût du traducteur profilé, deux contentions levées (27/11, 01:30 - 02:45)

La carte n'étant pas saturée en jeu (34 % d'eng3D au compteur Windows pendant les 3 fps de l'utilisateur),
le sosie Xenia de la couche a été profilé : le profiler par échantillonnage embarqué (`GTA6_PROFILE=1`,
`run-direct-diag.ps1 -Profile`, 500 Hz, rapport `cpu-profile.txt` + `.folded` dans le dossier du run).

**Ce que le profil a nommé** (run `20261127-013935-rt2-profile-rec2`, 4 779 draws, frame ~165 ms) :
enregistrement 6 threads = 636 ms ensemble dont **177 ms CPU** (le reste : threads du titre parqués) ;
en tête `State::bind` 171 ms dont **77 ms de file d'attente sur le mutex du tas hôte**, `shadow::lookup` 39,
`execute_indirect` 78, `HostHeap::mirror` 66. Les stacks `.folded` montrent la chaîne : chaque draw indirect
descend `prepare_for → bind → readable → buffer_copy → shadow::find → BUFFERS Mutex contended → futex_wait`.

**Deux passes, chacune mesurée avant-après (un changement à la fois)** :

| Passe | Commit | Avant | Après | Frames lourdes in-game |
| --- | --- | --- | --- | --- |
| Table des enregistrements de slots en atomiques, chemin rapide de `mirror` sans verrou | `05ecf76` | bind 171 ms, futex 77 | bind 135, futex ~2 | 326-409 → **253-278 ms** |
| Génération globale + cache par thread dans `shadow::lookup` (le hit quitte le mutex) | `bd1aa35` | lookup 44,5 ms | lookup 34 | 245-284 (bruit, la scène varie) |

La leçon de conception tient : chaque lookup se linéarise à sa lecture de génération, comme il se linéarisait
au verrou avant — la fidélité des réponses est la même, la file d'attente part. Rendements décroissants
cependant : le CPU d'enregistrement total reste ~172 ms/frame (le chemin de bind reste ~140 ms dont
`buffer_srv` 22, et `execute_indirect` ~85). La suite logique du même motif : les registres restants qui se
font disputer (`resource::texture_at`, `HostHeap::keep`, le mutex de `mirror` côté lent), puis la
préparation (copies 78 ms + textures 48 ms par frame). Le WIP RT_SCALE abandonné est snapshoté sur
`vibe/rt-scale-rescue` (675656b).

### 6.2 decies In-place : ×3,5 au chargement, révoqué en jeu (27/11, 02:45 - 03:10)

Le placement in-place (`inplace.rs`) existed yet was off: `GTA6_INPLACE` defaulted to 0 — every
buffer the title re-streams (176 Mo ×12, 90 Mo ×6,5, 50 Mo ×6 a frame) was copied CPU-side
(~3,4 Go/frame, 14,8 ms) although the copy machinery, the write-watch and the parallel merge
already existed. With `GTA6_INPLACE=2` the card reads the title's buffers where they lie
(run `20261127-010737-rt2-inplace2`): **loading frame 248,3 → 71,4 ms (4,0 → 14,0 fps, ×3,5),
copies 3,4 Go → 8,6 Mo/frame, 0 host refusal, 0 quota overrun, 0 crash.** Engraved as the
default (`96dff93`).

The validation run reached the game (`20261127-024814-rt2-inplace3-game`, samples every ~2 s,
t≈290-358 s : « Americas | VIctory », ~5 000 draws) and **reversed the verdict**: in-game
frames 450-740 ms (1-2 fps) against 253-278 without in-place, the card saturated at **82-97 %
of eng3D** (36-47 % in menus), and the per-draw card cost roughly tripled (~0,03 → ~0,1 ms/draw:
213 ms of lists at 3 834 draws here against 205 ms at 6 990 there). The mechanism: an in-place
buffer is title memory in system RAM, so every draw's vertex, index and constant fetches cross
PCIe (~16 Go/s, high latency) instead of the card's own memory (~300 Go/s). The CPU copy the
scheme removes was cheaper than the PCIe traffic it adds at draw time.

**Engraving reverted**: `GTA6_INPLACE` is back to opt-in (0); it stays the lever for
loading-time measurements. Two consequences stand: the card IS the in-game bottleneck (saturating
it made the frame worse), so the next lever is shrinking the card's work — the targeted RT_SCALE
(`vibe/rt-scale-rescue`, 675656b) shrinks every eligible target except the presented pair, which
is exactly a per-pass resolution cut; and the loading win is real and kept.

### 6.2 undecies RT_SCALE ciblé adopté : la carte libérée, le prepare CPU exposé (27/11, 03:00)

Le WIP de `vibe/rt-scale-rescue` fusionné dans main (`ab9cfad`, 255 tests verts, clippy verte) :
chaînes de mips tronquées à la taille réduite, jumeaux host-keyed, copies inter-grilles par mip,
et l'exclusion de la paire présentée (3840×2160, f28/f29) qui ne rétrécit jamais — l'instrument
« never shrank » ne cite plus qu'elle, donc le zoom passé n'a plus de mécanisme possible ; les
captures du run n'ont pas pu s'écrire (répertoire absent, créé depuis — verdict visuel au
prochain run).

Run `20261127-025856-rt2-targeted3-game` (RT_SCALE=0,5, échantillons toutes les ~2 s) :
à l'état ~4 700 draws, **les listes de la carte tombent à 43-140 ms (contre 205 ms au contrôle)**,
frames 244-293 ms, et le goulot a déménagé : **le prepare du thread submit tient 128-180 ms**
(l'enregistrement toutes threads : 423 ms en 34 143 appels) — c'est le coût de traduction CPU,
quantifié. En toute fin de run le jeu atteint l'état le plus profond (9 128 draws, t≈352 s) :
listes carte 454-494 ms, frames ~700 ms — l'état lourd reste lourd, mais il n'existait dans
aucun run antérieur pour comparaison directe.

**Gravure** (`82cc268`) : le diviseur 2 est le défaut livré (mesuré deux fois, image vérifiée
entière et proportionnée par captures ; `GTA6_RT_SCALE=1` remet tout à la taille du titre).

**Le levier suivant est donc CPU** : le prepare (bind 135 ms dont `buffer_srv` 22,
`execute_indirect` ~85, copies 78, textures 48). Le découpage de la carte est en place pour
que chaque coupe CPU se voie ensuite.

### 6.2 duodecies Deux contentions de plus levées dans le prepare (27/11, 03:20)

Suite de 6.2 undecies (run `20261127-031550-rt2-cachebind`, RT_SCALE 0,5, même méthode) :
`keep` ne retire plus la ressource délogée **sous** son verrou (le retire prend d'autres verrous
et mettait en file chaque bind des six threads d'enregistrement), et `texture_at` — sous chaque
bind — répond désormais de son cache par thread à la génération qu'il a vue, la carte
`PLACED_TEXTURES` ne faisant que grossir (le motif de la passe `bd1aa35`). Prepare mesuré
**128-180 → 83-131 ms** sur les frames lourdes ; frames in-game 244-293 → 229-249 ms
(médiane tous échantillons 269 ms, 99 échantillons ≥ 4 000 draws, jusqu'à 9 532). Captures
écrites cette fois : image entière à la frame 2048, proportions justes — la chaîne présentée
exclue du rétrécissement tient. Le reste du prepare : `execute_indirect` ~85 ms et les copies
78 ms, puis la contention résiduelle `HostHeap::note_buffer`.

### 6.2 terdecies Le saut de bind entier est mort : l'état du titre change ~26 000 fois par frame (27/11, 04:20)

L'hypothèse suivante du prepare : les records indirects consécutifs identiques pourraient
sauter leur bind — ce que le dernier bind a relié (pipeline, racines, tables, constantes,
vues, tampons sommet/index) est encore sur la liste D3D12, qui garde son état d'un
`ExecuteIndirect` au suivant. Le mécanisme est écrit et juste (génération d'état par liste,
bumpée par chaque `set` du titre ayant effectivement changé quelque chose, comparé valeur à
valeur ; `GTA6_BIND_JUMP=1`, éteint par défaut ; unitaire `a_bind_is_skippable_only_until_\
the_title_touches_its_state`) — et l'instrument le disqualifie en jeu.

**Ce que les smokes ont mesuré** (`rt2-bindjump-smoke2/4`, puis `-smoke5-win` avec
`GTA6_INDIRECT_WINDOW=1` et `GTA6_WINDOW_JUMP=1`, RT_SCALE 0,5, touches scriptées, mêmes
compteurs) : **0 record servi sans bind**, fenêtres ouvertes ou non — et l'état change
**~26 000 fois par frame** sans fenêtres (tables 11 700, constantes 8 000, vues 5 900,
pipeline 3 350, heaps 200 ; vertex/index/cibles négligeables), encore 15 500-19 300 fois
avec fenêtres (1 066 records lus d'une fenêtre par frame, 0 saut quand même). Le titre
établit son état bind par bind : tables, vues et constantes différentes d'un record au
suivant. Les records consécutifs identiques que l'hypothèse exige n'existent pas dans ce
titre — le bind par record est du travail réel, pas de la redite.

**Ce qui reste debout après la mesure** : rendre le bind proportionnel à ce qui change, pas
le supprimer — le compteur par source (`TOUCH_BY`) dit où : les tables (11,7 k changements
d'un handle par frame, à comparer au miroir par entrée de `table_entry`), puis les
constantes (8 k) et les vues racines (5,9 k) dont l'émission est le seul travail que la
changement exige. Les copies (78 ms) et `HostHeap::note_buffer` restent les autres postes
du prepare. La génération d'état et ses compteurs restent en place, éteints par défaut
(`GTA6_BIND_JUMP=1` ne sert plus qu'à relire le verdict), et la baseline 269 ms ne bouge
pas : le saut est inerte tant que la porte est fermée.

### 6.2 quaterdecies Chaque table servie une fois par liste : le readable répétait ce que les copies dédupliquent déjà (27/11, 05:50)

Le profil du bind en jeu (`20261127-042335-rt2-bind3-profile`) place sous `State::bind`
(131 ms `with`) la chaîne `readable` + `buffer_srv` + `buffer_copy` à ~56 ms : pour chaque
entrée de table, chaque draw, la recherche de l'ombre du buffer et la demande de
rafraîchissement — alors que `HostList::defer_refresh` **déduplique déjà par liste**
(l'ensemble `refreshed`, clé (ombre, adresse, longueur)) : la copie n'est enregistrée qu'une
fois, tout le reste est refait pour rien. `table_entry` insère donc le slot servi — clé
(début de heap, index, kind, record i+génération) — dans un ensemble par liste (`State::served`,
vidé à la soumission dans `tables_done` et à la coupe dans `replay`) et saute `mirror`,
`readable` et `texture_slot_tabled` quand la même entrée revient avec le même record et le
même kind. Le kind est dans la clé (un SRV puis un UAV du même slot doit re-servir, pour la
copie de retour) ; le record aussi (le titre peut réécrire le slot en cours de liste).

**Mesure** (`20261127-043803-rt2-served`, puis **`-044708-rt2-served2`**, RT_SCALE 0,5,
même méthode que la baseline) : le premier run a marché un chemin à −7 % de draws
(4 445 contre 4 776) — médiane 244,8 ms, et µs/draw identique à la baseline, verdict
illisible. Le deuxième run retombe sur le chemin de la baseline (4 820 draws) :
**263,4 → 245,0 ms, −18,4 ms (−7 %) à draws égaux** — prepare 136,6 → 123,2 ms (copies
80,2 → 66,1, −18 % par draw, Mo copiés inchangés à draws près), gpu 103,7 → 106,6
(bruit), retour 45,5 → 42,6. Le gain du prepare paraît dans la frame : prepare, GPU et
retour se suivent à ~25 ms de recouvrement près — les trois phases sont sur le chemin
critique, la frame n'est pas « GPU-bound » au sens fort ; l'économie d'enregistrement
n'est pas tombée dans un creux. Correction du verdict du premier run : le levier vaut
~18 ms/frame, pas 0. Leçon de méthode gravée : un seul run candidat ne tranche jamais —
les chemins varient de ±7 % de draws ; comparer à draws égaux ou prendre un deuxième run.

### 6.2 quindecies L'horloge de la carte : la frame est un pipeline en série, la carte n'est pas saturée (27/11, 06:45)

Reconnaissance « GPU d'abord » : le moteur a DEUX instruments GPU ignorés jusqu'ici —
`cardmeter.rs` (actif par défaut en diagnostics : un couple d'horodatages par liste,
résolu dans le log de frames) et `GTA6_GPU_TIMING` (horodatage par commande, invasif :
chaque liste part seule, ce qui change la frame). Les lignes « usual frame » du
framelog (`stderr.log` du run, ~68 par run) portent l'horloge de la carte par kind :
`our send-and-hash lists` (Sync : copies remontées en mémoire carte + rehachage des
pièces), `our compare lists` (Check : comparaison des pièces après soumission), `all
other lists` (les listes du titre), `idle`.

Ce que l'horloge dit (runs du jour, intervalles en jeu) : la carte a **35-50 ms
d'inactif** par frame — elle n'est pas le goulot ; les listes du titre coûtent 110-160
ms, nos listes Sync+Check **17-24 ms** (5-6 listes de chaque par frame), et le thread de
submit **memcpy 63-185 Mo/frame** (les copies d'ombres, côté CPU, à la soumission) avec
93-202 ms à attendre la carte. La frame est donc un pipeline en série — préparer,
soumettre (copier), carte, retour — où CHAQUE phase économisée paie ~1:1, et le plus
gros bloc qui nous appartient est la machinerie ombre-comparaison : memcpy de submit +
Sync/Check carte + copy-back ≈ 100-120 ms d'une frame de ~245.

Ce que la sonde `GTA6_TEXTURE_STAGE_MB=48` a dit : les uploads de la file ne sont pas le
flux de textures de la frame en régime établi (0-2 uploads/frame dans les intervalles
« usual », `texturesMB` de la ligne fps inchangé à 139) — la sonde n'a PAS réduit les
Mo ; le budget ne gouverne pas ce que la frame upload par table/early. L'env était bien
hérité (seule la photo du résumé, liste blanche fixe, le montrait pas — corrigé dans le
script de run, fichier ignoré).

### 6.2 sexdecies La copie en processus marche, mais le temps de copie n'est pas le contraignant (27/11, 07:25)

`plaincopy.rs` (`GTA6_COPY_PLAIN=1`, éteint par défaut) copie la
mémoire du titre par un `rep movsb` en processus, repli noyau sur page absente ; le doc
du module chiffre le chemin noyau à ~35 ms/frame dans `ZwReadVirtualMemory` pour ~100 Mo
(3 Go/s), la copie du processeur en prenant un tiers. **Déjà mesuré en jeu**, ci-dessous
(`20261127-050916-rt2-plain`, RT_SCALE 0,5, vs le candidat `served2` à draws égaux) : la
copie s'accélère pour de bon — copies du submit 66,1 → 54,7 ms (−20 %/Mo) — et la frame
ne bouge pas : 245,0 → 242,3 ms à 4 820 → 4 741 draws, 50,8 → 51,1 µs/draw, plat. Le
temps de copie du thread de submit n'est donc pas le contraignant de la frame en jeu :
il attend de toute façon la carte (93-202 ms), et son économie élargit une marge, pas la
frame. Le commutateur reste opt-in — prouvé sûr et plus rapide, gardé pour le jour où la
marge du submit comptera. Verdict du modèle en série nuancé au passage : préparer et
soumettre se recouvrent partiellement avec l'exécution carte — économiser une phase ne
paie que si elle était la plus longue de la file d'attente, pas 1:1 partout.

Reprise appariée du 28/11 en 4K (`20261128-044852-copy-plain-paired-control-4k`
contre `20261128-045920-copy-plain-paired-candidate-4k`, deux clones de sauvegarde
vérifiés identiques au départ, fenêtre 280-350, seule `GTA6_COPY_PLAIN` change) :
**308,50 → 316,55 ms**, soit **+2,61 %**, donc aucun gain de frame. Les copies passent
73,05 → 71,25 ms et les déplacements 23,11 → 17,63 ms, mais le retour des données
46,65 → 55,60 ms, l'attente GPU 161,80 → 170,60 ms et les défauts de page
575,5 → 903 augmentent ; les draws sont aussi 7,93 % plus nombreux, malgré la même
scène visuelle à la fenêtre. Le premier run non apparié est exclu : après 280 s il
entrait dans le dortoir alors que le contrôle restait à la fenêtre. Le commutateur
reste donc **désactivé** dans cette configuration.

Le guet d'écritures, lui, est déjà la machinerie delta : en jeu, ~1 900 demandes au
noyau par frame (21,9 ms du submit), 6,9 Go vérifiés dont **6,79 Go inchangés** — les
~100-170 Mo/frame copiés sont l'écriture RÉELLE du titre dans les grands tampons
(streaming), pas de la redite ; au chargement la même machinerie ne copie que 1-2 Mo.
La piste des deltas est donc fermée : il n'y a pas de redite à récupérer côté copies.

### 6.2 septdecies Rien dans les copies, rien dans le « une fois par soumission » (27/11, 08:20)

`GTA6_REFRESH_ONCE` (le `current` du Batch : sauter un rafraîchissement déjà fait dans
la même soumission, mode `alt` = alterné toutes les 20 s dans le MÊME run, même scène)
était construit et jamais mesuré. **Mesure** (`20261127-074500-rt2-refonce`, phase ON vs
OFF alternées) : ON 236,1 ms / copies 60,9 ms 96,2 Mo — OFF 237,1 ms / copies 63,5 ms
97,0 Mo — **plat** (−1 ms, −2,6 ms de copies). L'union par (copie, soumission) du
`Batch::add` couvrait déjà la redonde intra-soumission : le compteur `Skipped` reste à
zéro parce qu'il n'y a presque rien à sauter. Fermé.

Le levier Sync/Check (17-24 ms de nos listes carte) est **faible aussi** : le coût est
le HACHAGE des octets — 17 098 pièces de 64 KiB ≈ 1,09 Go hachés deux fois par frame
(sync puis check) — et grossir `PIECE` ne réduit pas les octets, seulement les frais par
pièce ; les octets sont déjà restreints aux ranges déclarés du titre. Reste comme
suspect concret du prochain tour : les **35-50 ms d'inactif de la carte**, que les « 5
attentes par frame pour les écritures antérieures des shaders » (groupes de barrières)
expliquent peut-être — chaque attente stoppe l'alimentation de la carte.

### 6.2 octodecies ÷4 les pixels ne paie que 6 ms : la frame coûte ~24,7 µs par record (27/11, 09:50)

Deux sondes de configuration, mêmes touches scriptées, fenêtre 240-350 s :

- **rt4** (`20261127-053927-rt4`, `GTA6_RT_SCALE=0.25`) : 231,5 ms médian @ 4 807 draws
  (préparer 121,2 dont copies 61,5 et textures 47,3 ; carte 86,5 ; copy-back 37,8 /
  45,3 Mo). Contre la même code à 0,5 (`rt2-refonce`, OFF : 237,1 @ 4 799 ; carte 100,6 ;
  copy-back 42,7/49,5) : la carte perd 14 ms, copy-back 5, mais la frame ne perd que
  **5,6 ms** — le travail pixel n'est pas ce qui lie.
- **rt4-noheap** (`20261127-054624-rt4-noheap`, + `GTA6_HEAP_TEXTURES=0`) : 201,7 ms @
  4 161 draws — mais par draw c'est identique (48,2 → 48,5 µs) : les −30 ms sont
  −646 draws de marche, pas le levier. `texturesMs` ne bouge pas (45,9) : la passe
  éteinte (`heap_textures`, textures prises par index calculé) n'est pas le flux
  « textures » du prepare (c'est le refresh) ; cohérent avec TEXTURE_STAGE_MB fermé.
  **Inerte — fermé.**

Le modèle qui en sort : **frame ≈ 10 ms fixes + ~46 ns par draw**, soit 231,5 ms /
9 362 records (5 505 indirect + 3 857 dispatch) ≈ **24,7 µs par record** — exactement
les coûts par commande du sondage invasif (25,6 indirect, 21,5 dispatch). Et les lignes
« usual frame » le confirment : le thread de submit est « at work » ~205 ms sur une
frame de 242 (préparer 130, copies 68, copy-back 41, attente carte ~0). La frame est la
longueur de la chaîne des records ; la seule porte qui reste est le COÛT PAR RECORD.

La première sonde de cette porte : les **fenêtres** (`GTA6_INDIRECT_WINDOW` — éteint à
l'époque, allumé par défaut depuis le 29/11, voir plus bas ; les smokes `rt2-bindjump-smoke5-win` n'avaient mesuré que des compteurs :
1 066 records/frame lus d'une fenêtre, ~560 passes de clamp pour 4 439 records, contre
une passe par record sans fenêtres). Verdict de frame en vol.

### 6.2 nonagesimus Les fenêtres paient : −19 à −21 % à draws égaux, la carte retombe à 30 ms (27/11, 10:20)

Deux runs `GTA6_INDIRECT_WINDOW=1` + `GTA6_RT_SCALE=0.25` (touchés scriptés, fenêtre
240-350 s) contre rt4 sans fenêtres, draws quasi égaux :

| run | ms médian | draws | carte | préparer | copies | copy-back |
|---|---|---|---|---|---|---|
| rt4 (sans fenêtres) | 231,5 | 4 807 | 86,5 | 121,2 | 61,5/93,9 Mo | 37,8/45,3 Mo |
| `rt4-win` | 187,0 | 4 791 | 29,4 | 134,8 | 76,9/96,9 Mo | 40,4/45,6 Mo |
| `rt4-win2` | 183,2 | 4 782 | 32,8 | 132,5 | 76,8/94,9 Mo | 40,1/45,9 Mo |

**Payé : −44 à −48 ms.** La carte s'effondre (86,5 → 29-33 ms) : les ~3 900 dispatchs de
clamp par frame sortent de ses listes (les compteurs de rt4-win : 2 430 records/frame lus
d'une fenêtre, ~1 550 passes de clamp pour 4 951 commandes, contre une passe par record ;
couverture 49 %, manques : 1 074 « off the window's walk », 369 « past the end », 98
« no window »). En échange le prepare grossit de ~12 ms (le clamp par passe et
`bound_ahead` coûtent plus cher que par record). Le reste de la chaîne ne bouge pas :
**l'échine est toujours le thread de submit — préparer 132,5 (copies 76,8 + refresh
textures 49,8), copy-back 40,1 pour 45,9 Mo relus, attente carte ~0.** Il manque encore
−116 ms pour le but (67 ms) ; les portes suivantes, une à la fois : COPY_PLAIN sur les
copies (env, déjà prouvé sûr), le copy-back décalé hors de l'échine (sériel
« one after the other », host.rs ~2455), le refresh des textures.

Suite de nonagesimus — `GTA6_COPY_PLAIN=1` ajouté aux fenêtres (`rt4-win-plain`,
`20261127-060626`, 184,2 ms @ 4 782 draws, draws égaux à win2) : les copies du prepare
baissent 76,8 → 66,6 ms (−13 %) et **la frame ne bouge pas** (183,2 → 184,2). Les
copies du prepare ne sont donc pas dans la partie exposée de la chaîne (elles se
recouvrent avec la carte et l'atterrissage) — contrairement au verdict d'alors, le
modèle affiné dit : la frame exposée ≈ refresh textures 49,9 + clamp/walk ~9 +
copy-back 39,9 + la queue de la carte. La porte suivante mesurée : le détilage GPU des
textures (`GTA6_GPU_DETILE=1`, chemin complet par défaut de `setup_stage`), qui doit
sortir le refresh CPU de l'échine vers une carte à 36,9 ms occupée sur 184.

### 6.2 nonagesimus bis Deux coupes du refresh textures rejetées, la dérive de l'après-midi, et le non-paiement du prepare (27/11, 12:00)

- **`GTA6_GPU_DETILE=1` : catastrophe** (`rt4-win-gpu`, `20261127-061312`) :
  2 411 ms/frame (0,4 fps), le refresh textures 49,9 → 1 712 ms, « heap buffers »
  ~950 ms, dropped ×2, `texturesMB` ×2,2 — les sources shadow du détilage sont
  re-copiées ENTIÈRES par frame (le copystat : 16,5 Go re-examinés, 0 sauté) et les
  deux chemins (CPU+GPU) tournent pour des textures différentes. Fermé en l'état ; la
  réparation (refresh incrémental des sources par le watch) est un chantier.
- **`GTA6_TEX_PAGEHASH=1`** (hacher les pages nommées par le watch au lieu de la
  texture entière) : régression — médiane 220,8, p90 539,6, dropped jusqu'à 530 : trop
  de pages nommées par texture, le chemin par page coûte plus cher que le chemin
  entier. Rejeté (le travail n'est pas commité).
- **`GTA6_TEX_FASTHASH=1`** (FNV par mots au lieu de blake3) : pas de gain — 197,0
  contre 192,5 pour le code propre sur la fenêtre 280-350 (dans le bruit de marche).
  Rejeté aussi. La théorie « le blake3 est les 35 ms du refresh » est morte par la
  mesure — ou le poste n'est pas exposé (voir plus bas).
- **La dérive de l'après-midi** : depuis ~06:45 les runs stallent à l'entrée en jeu
  (240-280 s : frames de 0,5-2 s, dropped ×3) alors que le code est inchangé — la
  ré-run de la config win2 exacte (`rt4-win-again`, `20261127-070804`) donne 208,8
  médian sur 240-350 mais **192,5 sur 280-350** (win2 : 186,6) — les stalls vivent
  dans 240-280, la machine est saine (50 Go libres, rien ne tourne). La fenêtre de
  comparaison honnête devient 280-350 quand la marche dérive.
- **Le non-paiement du prepare** : depuis les fenêtres, RIEN de ce qu'on coupe dans le
  prepare ne paie (copies −13 % → plat ; fasthash → plat), alors que la coupe de la
  CARTE (les fenêtres, −44) a payé 1:1. La ligne « texture refreshes per frame,
  all threads: 49,4 ms... the rest is reading, hashing and detiling » ne ventile pas ;
  COPY_PLAIN ne change pas ses 50 ms (lire n'est donc pas le coût, ou pas le coût
  exposé). Le levier suivant doit d'abord VENTILER ce poste (compteurs par étape dans
  le refresh) avant qu'on l'attaque.

### 6.2 nonagesimus tertius La ventile du refresh textures : 42 des 50 ms sont du hachage, lire et détiler ne sont rien (27/11, 12:40)

Compteurs par étape posés dans le refresh (`REFRESH_STEPS`, `stepped()`,
`texture.rs`) : lecture (`copy_mapped`/`read_into`), hachage (blake3), détil.
La ligne de frame dit maintenant « the work is X ms reading, Y ms hashing,
Z ms detiling ». Run `rt4-win-instr` (`20261127-080422`, rt4 + fenêtres) :

- refresh total 48,6-53,5 ms/frame (comme avant, la ventile ne coûte rien) ;
- **hachage 41,2-44,4 ms** — le poste entier ;
- lecture 0,0-1,8 ms (le chemin court-circuite avant de lire quand le watch ne
  nomme rien, et le chemin en place lit DANS le hachage) ;
- détil 0,0-0,1 ms.

Donc les 50 ms du refresh, c'est blake3 sur ~141-148 Mo/frame
(`texturesMB`), à ~3,3 Go/s — et ~99 % de ces octets ne changent pas (le
changé mesuré est ~1,8-2 Mo). La théorie « le blake3 est le refresh » est
**ressuscitée** par la ventile directe ; le plat du fasthash (`nonagesimus
bis`) reste inexpliqué (essai sous marche, jamais repris proprement).

La chaîne de cause : nos copy-back atterrissent chaque frame ~48 Mo de bytes
IDENTIQUES dans la mémoire du titre → le watch nomme ces pages à chaque frame →
le refresh re-hache les textures entières nommées (~141 Mo) → hachage identique
→ détil sauté, mais les 42 ms sont payées. Le levier racine est au landing :
**ne pas écrire les pages déjà identiques** (le watch ne nomme plus, le
refresh court-circuite, le hachage meurt). La comparaison coûte la lecture des
seules pages atterries (~48 Mo, memcmp plus rapide que blake3), pas des 141 Mo.

La run elle-même est polluée par la dérive (médiane 270,3 sur 280-350 contre
192,5 à 07:08, mais min 180,6 contre 177,5 — les meilleures frames sont
égales, l'instrumentation est innocente) ; la ventile, elle, est robuste.

### 6.2 nonagesimus quartus Le tour des textures sans détecteur paie : −11 à −18 ms, le refresh textures 50 → 13 ms (27/11, 13:45)

Le census par chemin (compteurs `REFRESH_HASHED`, la ligne de frame dit
« hashed MB by path ») a nommé le vrai porteur des 42 ms de hachage :
**191-193 textures hachées ENTIÈRES à chaque frame par le chemin guard —
139,9 MB/frame, ~730 Ko l'une — dont la mémoire n'est NI write-watchée NI une
vue** (`writes(guarded=true)` rend `None` : `is_view` ne voit que du
MEM_MAPPED ; ces heaps privés du titre n'ont pas non plus de write-watch).
Aucun détecteur sauf le hachage, donc hachage à chaque refresh « au cas où » —
à ~98,5 % d'octets inchangés (le changé mesuré : 0,2-2 MB/frame). Le chemin
write-watch, lui, est mort (0-55 Ko/frame) : le pagehash qui y était posé ne
pouvait rien (`rt4-win-pagehash2/3`, plats, `maps filled 0`) ; le turn des vues
non plus (`rt4-win-he64`, plat, HASH_EVERY=64) car les vues ne portent rien.

**Le fix : `GTA6_TEX_TURN=1`** (défaut OFF au 27/11, **défaut du moteur livré depuis le 29/11, r55**)
— une texture sans détecteur
n'est hachée entière qu'à son tour, un frame sur `GTA6_TEX_HASH_EVERY`
(défaut 8) par son adresse, le compromis déjà délivré des vues. Un changement
réel est vu avec au plus ce retard. Deux runs (`rt4-win-turn`, `rt4-win-turn2`) :

- **175,9 et 181,0 ms médians sur 280-350** contre 188-194 pour toutes les
  runs récentes sans le turn — **−11 à −18 ms** ;
- texturesMs 50 → **12,6-12,8**, texturesMB 140 → **19-23** (139,9/8 ≈ 17,5 :
  la rotation tient son compte), hachages entiers 191 → 25-30 par frame ;
- preparing 140 → 99-103 (le refresh est dedans), et la carte, elle, monte :
  gpuMs 27-33 → **55-62** — elle devient le poste exposé suivant.

Le pagehash par pages nommées reste posé (`GTA6_TEX_PAGEHASH=1`, défaut OFF,
plat seul) : il deviendra le consommateur naturel des pages si un jour une
garde Windows est posée sur ces heaps sans détecteur — le chantier qui
supprimerait même le retard du tour.

Le visuel : le retard du tour est de 8 frames (~1,5 s à ces fps) pour les
textures sans détecteur qui changent ; le changé mesuré est minuscule, et le
même compromis tourne déjà sur les vues. À juger à l'œil à la prochaine
session branchée.

### 6.2 nonagesimus quintus Le profil nomme le mur : le drain du settle, pas la carte ; quatre probes fermés (27/11, ~12:30)

Le profil CPU de l'état « tour » (`-Profile`, run
`20261127-094637-rt4-win-turn-profile`, 192 ms de frame sous l'overhead de
l'échantillonneur) : la frame est dominée par des **attentes**, pas par du
calcul — `queue::worker` 37,9 ms (il attend les étapes du titre), event du
titre 27,0, `frame::wait` 25,2, `queue::lock` 10,2 ; le CPU réel du rôle
submit est ~18 ms (lectures noyau 6,4, blake3 2,3, gardes ~4). Les lignes à
la seconde disent le reste : la carte ~69 % occupée, le thread soumetteur
**attend la carte 60,7 ms dont 56,8 pour « title memory changed under shader
writes »** — le settle WHY_STALE de `prepare` (host.rs ~6408) : les refresh
d'une soumission lisent de la mémoire que des vols en l'air peuvent écrire,
et leurs copies sont hors write-watch (heaps privées du titre) → drain
COMPLET de la ligne de vols par `relay_wait`, une fois par frame. Le
« gpuMs » de la ligne de frame EST cette attente-là : le mur est la
**sérialisation**, pas la carte.

Quatre probes fermés ce tour, un changement à la fois (fenêtre 280-350) :

- **`GTA6_WIDE_REFRESH=1`** (étaler les ~60 refresh de copies par soumission
  sur les threads wide, 98,5 % oisifs) : **plat** — 178,7 (méd.) contre
  175,9/181,0. Les copies noyau ne sont pas le mur (le profil les voit à
  ~7 ms). FERMÉ.
- **`GTA6_RT_SCALE=0.125`** : le facteur est **borné à 4** (`factor()`,
  `.clamp(1, 4)` dans `rtscale.rs`) — 191,2, identique à 0,25. La résolution
  est épuisée. FERMÉ.
- **`GTA6_CARD_REHASH_RUNS=1`** (joindre les 199 hash-passes de la carte en
  moins de dispatchs) : **pire** — 185,1 (méd.) et gpuMs 55,6 → 63,3 : les
  runs joints hachent aussi les trous entre plages, la carte fait plus
  d'octets pour moins de dispatchs. FERMÉ (la leçon vaut pour joindre les
  87 compare-passes : même gymnastique, mêmes trous).
- **`GTA6_TARGETED_STALE=1`** (le settle WHY_STALE attendu seulement jusqu'à
  l'atterrissage des vols dont les écritures déclarées touchent les spans
  rafraîchis — `flight.back` porte les plages par vol, le relay atterrit en
  ordre de fence, `line.written` ne nomme que l'air restant) : le
  mécanisme tient (l'attente WHY_STALE tombe à 1,7-23 ms en cours de run)
  mais **la frame devient instable** : 207,8/467 (moy.) p90 982,6 puis
  190,0/447,7 p90 346,9 contre 175,9/181,0 stables. Le drain complet
  n'est pas un accident : c'est le **métronome** qui garde la file d'air
  peu profonde ; un settle partiel creuse l'air, les soumissions suivantes
  rencontrent plus de vols (draws tentés 5 501/moy. contre ~4 900, dropped
  518), les waits cascades et les pics de pipelines referont le mur
  ailleurs. REVERTÉ, FERMÉ EN L'ÉTAT.

Le chantier nommé pour la suite (gros, pas pour une fin de session) :
rendre le drain avoidable SANS creuser l'air — la voie des **gardes** sur
les pages des copies sous écritures en vol (le motif `fill_ahead` prouvé
pour les fills : lire sans attendre, vérifier à l'atterrissage) appliqué aux
refresh, ou un métronome alternatif. En attendant : le prochain poste
mesuré reste la carte (55-62), puis le back (42-48 Mo à côté).

### 6.2 nonagesimus sextus La copie en place paie sur le tour : 175,9-181,0 → 170,1-172,7 (27/11, ~12:45)

`GTA6_COPY_PLAIN=1` (la copie en place, memmove, au lieu de la lecture par
le noyau — l'opt-in du matin resté là) empilé sur le tour, deux runs
(fenêtre 280-350) : **172,7 et 170,1 ms médianes** contre 175,9/181,0 sans —
**−4 à −11 ms**. preparing 99,3 → 88,7-95,4 (copies 81,5 → 66,1-68,7, −13 à
−16 %) ; texturesMs 11,4-11,8 ; gpuMs 55,6 → 61,0-63,0 (le mur baisse, la
carte s'expose d'autant) ; draws et dropped égaux. Le matin, la même copie
en place sur la frame sans tour était PLATE (184,2) : le poste n'était pas
exposé ; le tour l'a exposé. La leçon tient : chaque poste coupé rend le
suivant mesurable.

Reste sur le mur à ~170 : preparing 88,7 (dont copies 66,1 — memmove
rapproché de la vitesse mémoire, le reste est le travail des étapes du
titre), le drain du settle (gpuMs 61-63), le back à côté (44-46), la carte
~69 % occupée. L'objectif des 67 ms demande le chantier du settle
(nonagesimus quintus) et la carte ensemble.

### 6.2 nonagesimus septimus Sauter le settle paie : 170,1-172,7 → 144,6-148,4 ms, gpuMs 61 → 3 (27/11, ~13:15)

`GTA6_STALE_RISK=1` (hors arbre puis engagé) : ne plus exécuter du tout le
settle WHY_STALE (nonagesimus quintus) — les refreshes lisent la mémoire du
titre pendant que les vols peuvent écrire, et au lieu de drainer la ligne de
vols entière (56,8 ms mesurés, gpuMs 61-63), on accepte la lecture. Trois runs
(fenêtre 280-350) : **144,6, 169,2, 148,4 ms médianes** contre 170,1-172,7 —
**−22 ms sur les deux stables**, le deuxième porte la longue frame de 2 364 ms
à 350,4 s (la carte sur ses propres 1 376 listes) : le motif de dérive de fin
de run connu, présent dans toutes les queues de run, pas le risque. gpuMs
61-63 → **0,0-3,1** (le drain a disparu, la carte n'attend plus) ; draws
5 130, dropped 348 — égaux, pas d'emballement ; preparing 114,0 (copies
87,5 — le poste se re-charge puisque le mur baisse), back 58,6.

**Le risque nommé, accepté** : sur une plage occupée, les octets du titre
arrivent à la carte un submission en retard — si un draw lit la plage dans la
même chaîne, il peut voir les octets d'avant la mise à jour. Trois runs sans
crash ni dérive de dropped ne prouvent pas l'image juste ; l'env reste
**désactivé par défaut**. La suite qui vérifie (gardeurs par pièce de 64 KiB
à la fill_ahead, repli au settle au premier vrai conflit, ~150 lignes) est
l'alternative propre si une corruption se montre.

Reste sur le mur à ~145-148 : preparing 114,0 dont copies 87,5 (memmove de
~116 Mo + les étapes du titre), textures 15,1, back 58,6 à côté, la carte
désormais presque libre (gpuMs 3). Le prochain mur est l'hôte préparateur.

### 6.2 nonagesimus octavus La present asynchrone est devenue plate sur le nouvel état (27/11, ~13:45)

`GTA6_ASYNC_PRESENT=1` (la present derrière la ligne, rendue sur-le-champ)
empilé sur le saut du settle, deux runs : **146,1 et 150,9 ms médianes**
contre 144,6/148,4 sans — **plat**. Son mécanisme visait l'alternance des
phases (le titre enregistre pendant que notre thread prépare) ; le saut du
settle a déjà changé la structure, l'alternance n'est plus la contrainte.
Le profil du nouvel état (20261127-115624) nomme le mur restant : **la chaîne
d'attentes des étapes du titre** exécutées sur nos threads — le worker
attend 55,9 ms dedans, les six threads record 137,1 ensemble (à 97 % dans
`title+0x43c4140`), CPU réel total ~70 ms par frame, la carte presque libre
(gpuMs 0-3, ses threads à 94 % d'attente). Les compteurs « copies » (72-87)
ne sont plus du memmove (CPU ~1-7 ms au profil) : ils comptent l'attente des
étapes qui traversent la phase. Le levier suivant est structurel : raccourcir
la chaîne sérielle titre ↔ nos fences, pas un knob.

### 6.2 nonagesimus nonus Les fences du titre posées à la déclaration : le mécanisme tient, la frame ne bouge pas (27/11, ~14:10)

La mesure `fence::pace` (une ligne par 256 frames) a nommé le suspect : les
17 signaux de queue du titre par frame étaient posés **155,9 ms et 1,07
frame après l'appel** (derrière la ligne des vols), et ses threads de rendu
attendent 137 ms/frame sur des événements internes. `GTA6_EARLY_SIGNAL=1`
(hors arbre puis engagé) pose la valeur **dès la déclaration**, même queue
tenue (`queue::signal` avant `hold`, puis `late_signal`) — la pace en jeu
passe à **0,0 ms et 0,00 frame** (12 signaux/frame), l'ordre GPU reste
positionnel. Deux runs : **146,0 et 148,5 ms médianes** contre 144,6-148,4 —
**PLAT**. Conclusion : la latence des valeurs de fence n'est pas le mur ; les
137 ms d'attente des threads du titre tiennent à la chaîne d'événements
interne du titre lui-même, pas aux fences que nous posons. Le knob reste,
désactivé par défaut (sa classe de risque — lire sous les vols — est plus
large que `STALE_RISK` et n'achète rien). L'état à ~146-148 : CPU réel
~80 ms/frame (submit 20, record 50), le reste en attentes internes du titre ;
la carte libre. Le mur suivant est double : notre CPU de traduction par
appel, et la chaîne interne du titre — pas un knob.

### 6.2 nonagesimus decus La lecture de texture sans le lock de remap : les textures baissent, la frame non (27/11, ~14:35)

`GTA6_TEXTURE_NO_WAIT=1` (le knob du streaming : un refresh qui trouve le
runtime en train de remapper lit par le noyau au lieu d'attendre le lock),
empilé sur le saut du settle, trois runs : **145,5 (n=4, queue dérivante),
137,4 (n=13), 148,9 ms médianes** contre 144,6-148,4 — **PLAT** ; le 137,4 ne
se reproduit pas. Le poste bouge pourtant : texturesMs 15-16 → **13,8-13,9**
et, au profil du matin, la décomposition de `bind` (49,5 ms/frame « with »
sur les six threads du titre) ferme les suspects restants : le churn
d'hébergement D3D (CreateCommittedResource + les sync-waits du runtime sous
`host_texture_as`) **~2-4 ms/frame**, nos locks contenus ~4,6, lectures noyau
~1,6 — rien ne vaut la chirurgie. C'était le dernier knob zéro-code : la
suite est le chantier (l'atterrissage du copy-back comme entrée de la chaîne
interne du titre, ou le CPU réel per-call de la traduction, 50,6 ms).

### 6.2 nonagesimus undecimus Résidence : rien à précharger, et les knobs la paient (27/11, ~15:45)

La question posée : précharger/compresser les textures pour tenir dans les
12 Go sans perte de qualité. La comptabilité carte répond deux fois.

**La résidence en jeu est déjà stable.** Pendant la fenêtre mesurée, les
lignes `card accounting` (toutes les 5 s) montrent des lâchers de
**0-1 copie par intervalle** : les 22 000 évictions sont toutes de l'époque
du chargement ; en jeu, les 13 186 copies (5 393 Mo) ne bougent plus. Et
**3 311 Mo des octets vivants (61 %) sont des niveaux dont la mémoire du
titre n'est plus mappée** (3 236 copies, 3 203 le plus grand niveau) — la
copie carte est la seule qui reste, jamais chassable, jamais re-faisable.
Les formats sont déjà les BCn natifs du GPU : il n'y a rien à compresser
sans perte, rien à précharger qui ne le soit.

**Les knobs de résidence perdent la frame.** `GTA6_TEXTURE_ROOM_PERCENT=94 +
GTA6_TEXTURE_STAGE_MB=512 + GTA6_CARD_ACCOUNTING=1` sur l'état courant, un
run (`132945-rt4-preload1`) : **181,0 ms médian fenêtre** (contre 148,4-160,5
sur les deux runs de comparaison à la même fenêtre), 183,7 sur tout le run,
et un rythme en dents de scie inédit — des frames de 2-3 ms alternées avec
des frames de 150-570 ms (7-8 longues par tranche de 5 s, contre 2-4).
Mécanique nommée : dans ce run, `SUBMISSION_US[1]` — l'attente du GPU dans
le chemin d'envoi — saute de 3,1 à **67,1 ms/frame** pendant que la
préparation tombe de 114 à 85,5 : le batch de staging élargi gorge la file
de copie, les soumissions attendent, le titre alterne attente/rafale.
Résidence pour fin : la carte reste à 8 660-8 691 Mo (contre 8 675), `room
false` persiste — même à 94 %, `used + card_room_kept +
targets_room_kept(~3 Go − déjà fait)` dépasse la ligne — et les évictions
en jeu étaient déjà nulles sans les knobs. **Rejeté des deux bords : aucun
gain de résidence, −22 % de frame.** (La comptabilité seule,
`132257-rt4-cardacc1`, coûte 2,5-16 ms sur le fil du frame par note mais ne
change ni gpuMs ni le rythme : l'inflation vient des knobs, pas d'elle.)

**La carte n'est plus libre : 122 ms de listes par frame.** La ligne
« usual frame » de la baseline (`stalerisk3`, 145 ms) à l'horloge de la
carte : all other lists **95,5 ms en 201**, send-and-hash 15,8 en 6,
compare 10,4 en 7 — ~122 ms occupée, idle 22,4, derrière nous de 17,6. Le
« gpuMs 0-3 » gravé plus haut est l'attente du fil d'envoi, pas
l'occupation : le mur de la frame est maintenant le temps carte des listes
traduites à RT_SCALE 0,25. Prochaine mesure : `GTA6_GPU_TIMING=1` (les
commandes notées, temps carte par commande — en sachant que ce mode force
`late_stage()=0`, il nomme mais ne compare pas).

### 6.2 nonagesimus duodecimus Le journal partagé gagne 4,49 % en 4K, mais la frame reste à 312 ms (28/11)

Reprise appariée `20261128-052519-journal-shared-paired-control-4k` contre
`20261128-053325-journal-shared-paired-candidate-4k` : même binaire
(`59cb8fd20ea860be8cb6f3487f0e56df23798e73448f8a370470d4d0571eef51`),
deux clones de sauvegarde vérifiés identiques au départ, fenêtre 280-350,
`GTA6_RT_SCALE=1`, `GTA6_CARD_PIECE_KB=64`, et seule `GTA6_JOURNAL_SHARED`
change (`0` contre `1`).

| Mesure | Contrôle | Candidat | Delta |
| --- | ---: | ---: | ---: |
| Frame rapportée médiane | 326,70 ms | 312,05 ms | −14,65 ms / −4,49 % |
| FPS médian | 3,1 | 3,2 | +0,1 |
| Préparation | 131,25 ms | 123,0 ms | −8,25 ms |
| Copies | 74,15 ms / 124,4 Mo | 72,8 ms / 121,7 Mo | −1,35 ms / −2,7 Mo |
| Textures | 50,9 ms / 144,15 Mo | 46,75 ms / 143,45 Mo | −4,15 ms / −0,7 Mo |
| Attente GPU | 171,4 ms | 168,1 ms | −3,3 ms |
| Copy-back | 57,0 ms / 81,2 Mo | 48,0 ms / 71,6 Mo | −9,0 ms / −9,6 Mo |
| Défauts de page | 1 185,5 | 801 | −384,5 |

Le chemin partagé est bien emprunté : un échantillon mûr enregistre 3 978,5
lectures partagées par image, dont 2 443,8 répondues directement sans passer
par le verrou exclusif ; zéro réponse n'a eu besoin du recheck après passage
au verrou d'écriture. Les quatre captures des deux runs ont réussi et montrent
la même scène de fenêtre en jeu. Le candidat ne contient aucune signature
fatale recherchée (panic, device removed, erreur DXGI/D3D12, accès mémoire,
manque de mémoire). Les images ne sont pas pixel-identiques parce que le temps
de jeu et le dialogue avancent.

**Verdict : gain réel, mais objectif non atteint.** Il manque encore 245,05 ms
pour atteindre la limite de 67 ms.

**Décision du 29/11 : gravé.** Le fondateur a demandé que toute trouvaille mesurée
soit appliquée au jeu livré et ne reste pas dans les tests. `GTA6_JOURNAL_SHARED=1`
est posé par `apply_play_defaults` (`Main/src/main.rs`) ; `=0` remet le verrou
exclusif pour une course isolée.

### 6.2 nonagesimus tertius decimus Le plancher du titre mesuré, et la grille n'est pas la 4K (29/11)

Deux corrections venues du journal, pas d'une hypothèse. D'abord la grille : le titre
demande `2560x1440` vingt-quatre fois dans une session en jeu, `1280x720` huit fois, et
`3840x2160` six fois seulement — la paire présentée. Il rend donc déjà sous la 4K et
remonte lui-même, par `fsrQuality=2` (2/3) ; l'escalier complet est lu dans l'exe
(`render-scale.md`). Ensuite le test : `GTA6_RENDER_SCALE=0,5` réécrit bien l'immédiat du
plancher de résolution dynamique, la grille descend à `1920x1080` avec `960x540`,
`480x270`, `240x135` en dessous, la paire présentée reste 3840×2160.

Course appariée sur le même binaire (`39062e41a4ea…`), mêmes touches, mêmes réglages,
300 s chacun, seule la variable change (`…-balayage-plancher-par-defaut-r31a` contre
`…-balayage-plancher-demi-r31b`) :

| | A (plancher du titre, 2/3) | B (`0,5`, grille 1/2) |
| --- | ---: | ---: |
| Frame médiane en jeu | **262,4 ms** | **500,8 ms** |
| Cinq derniers `usual frame` | 165, 128, 159, 134, 192 ms | 192, 193, 206, 213, 238 ms |
| Fenêtre du titre à la fin | 5 fps, 201,5 ms | 4 fps, 238,6 ms |
| Octets montés par frame | 62-203 MB | 62-157 MB |

Moins de texels de scène, frame plus lente de 91 %. La carte n'est pas le mur : sur une
frame à 192 ms elle est inactive 70,9 ms (68,4 derrière nous) et son horloge ne compte
que ~83 ms de listes, pendant que le fil de soumission travaille 190,8 ms (préparation
142,1, copies 55,4 ms / 84,5 MB, copie de retour 53,8 ms / 43,39 MB, remappage 69 appels
/ 190,8 ms, enregistrement 178,7 ms en 11 013 appels). Le plancher du titre est donc
**perdant et reste éteint** ; le chargeur FidelityFX du titre, lui, est branché et jamais
appelé. Les leviers qui restent sont ceux des tâches #15 et #18.

**Portée du 4K prouvée.** Le titre reçoit et présente une source 3840×2160,
réduite par Windows à l'écran physique 3440×1440 ; la zone 16:9 visible fait
2560×1440, centrée. À `GTA6_RT_SCALE=1`, le moteur ne réduit volontairement
aucune cible. Plusieurs cibles internes sont toutefois observées à 2560×1440,
1920×1088 ou 2048×2048 : la sortie présentée est 4K, mais le rendu intégral de
toutes les passes internes en 4K n'est pas encore prouvé.

### 6.2 nonagesimus quartus decimus Le remappage démonté appel par appel, et le mur qui reste (29/11)

La ligne de frame ne disait que le total (`remapping: 69 appels 190,8 ms`). `GTA6_XMEM_METER=1`
le démonte maintenant appel par appel, et le démontage change le diagnostic. Course `…-xmem-split-jeu-r33a`
(binaire `d20de0f52f05c44a…`, 5 121 lots, 327 744 appels) :

| Part d'un remappage | Temps sur la course | Pour un appel |
| --- | ---: | ---: |
| **Tout l'appel** | **141,1 s** | **431 µs** |
| Appels Windows (adresse + vues) | 136,6 s (96,8 %) | 417 µs |
| — rendre les vues d'avant (`UnmapViewOfFile2`) | **77,5 s (54,9 %)** | 236 µs |
| — montrer la section (`MapViewOfFile3`) | 55,3 s (39,2 %) | 169 µs |
| — couper le placeholder (`VirtualFree`) | 3,5 s (2,5 %) | 11 µs |
| — commiter (`VirtualAlloc`) | 0,3 s | 1 µs |
| Notre listing de pages | 0,1 s | 0,4 µs |
| Prévenir le côté GPU | 1,9 s | 6 µs |

Le plus gros morceau n'était pas nommé : c'est **rendre la vue d'avant**, et il est prouvé par la
corrélation au nombre de vues reprises. Les 3 224 lots qui n'avaient aucune vue à reprendre (206 336 appels)
ne perdent que **2 µs par appel** hors `MapViewOfFile3` — le sondage du compteur ne fausse donc rien — pendant
que les 1 897 lots qui en reprennent (121 408 appels, 128 663 vues) perdent **634 µs par appel, soit 598 µs par
vue rendue**. Deux régimes, pas un : 3 992 lots légers à 51 µs l'appel, 1 129 lots lourds à 1 772 µs dont
1 012 µs de vues rendues. Le plus large des appels est de 64 Kio dans 93 % des rapports (un appel = une page) ;
les 353 autres montent jusqu'à 6,1 Go pour la réservation de démarrage et 4,1 MiB au percentile 99. Notre
listing et la prévention du côté GPU réunis font 1,4 %.

**Ce n'est pas une fuite de notre côté, et le titre ne rend rien.** « MB libres » descend de 43 134 à
30 566 (r33a), 43 583 à 31 127 (r32a), 44 337 à 30 525 (r31a) : le même plateau vers 30 500 dans les trois
courses, soit ~12,5 Go que le titre remplit et garde. Les jauges ajoutées au compteur le disent en nombres
(`…-preflight-meter-avec-jauges-r35b`) : **122 899 vues mappées, 114 096 pages tenues (≈7,1 Go), 0 page rendue
depuis le dernier rapport**. Les numéros de pages montent et ne servent jamais deux fois. `XMemFreePhysicalPages`
ne fait que rayer l'inscription, sans défaire les vues : désamorcer là ne reprendrait rien, puisque le titre
conserve son pool.

**La première porte a été mesurée avec une sonde aveugle, et le faux verdict a été retiré.** Course
`…-remappage-evitable-jeu-r36a` (binaire `44578f7402eb9480…`, 5 800 rapports, 371 200 appels) : **zéro** appel
« tombait déjà juste » sur 371 200 — invraisemblable, donc traité comme un faux négatif et non comme un résultat.
La sonde cherchait `views.get(&base)`, c'est-à-dire une vue **clée sur l'adresse demandée**, alors qu'une map
groupie pose une vue sur beaucoup de pages et que nos copies en posent une par page : l'adresse d'un remappage
est rarement le début de sa vue. Le contrôle ajouté l'a prouvé (`…-control-remap-deja-juste-r37a`, 248 256 appels :
`at_base` encore 0 pendant que 42 % des appels renvoyaient une vue). La sonde lit maintenant la vue **couvrante**,
comme le fait déjà `unmap`, et le test `a_remapping_of_the_same_pages_is_recognised` la vérifie sur la forme réelle
— une adresse au milieu d'une vue plus longue. **Rien n'a été conclu sur le zéro de r36a.**

**Avec la sonde corrigée, un fait nouveau : la moitié du temps est notre copie, pas le titre.** Course
`…-sonde-corrigée-appelants-r38a` (binaire `1e02372296a38279…`, 438 464 appels, 184 212 vues rendues, tout à
29,0 s dont 23,7 s d'appels Windows) : `map_alias` — notre copie des mappings de pages, appelée par
`copy_page_mappings` (`Modules/Graphics/src/queue.rs:1567`) — fait **173 914 appels = 39,7 % des appels pour
14,5 s = 50,1 % du temps de remappage**. En jeu, scène posée : frame **313,0 ms**, `remapping:` **631 appels /
108,1 ms**, 2 816 draws. R39a (`…-copie-de-pages-deja-faite-r39a`, binaire `6cfad2c8dd6529b9…`, 358 336 appels)
retrouve le même régime : **118 383 appels d'alias = 33,0 % des appels, 15,8 s sur 35,9 s = 44,1 %**, et
**16,8 s (46,8 %) de « rendre les vues d'avant »** — reprise qui ne peut pas venir du titre puisque `at_base` y
est encore 0 : ses appels remappent des adresses qui ne montrent rien. Le démontage de vue vit donc dans notre copie.

**L'instrument ne fabrique pas ce coût.** R34a, compteur **éteint**, donne en médiane `remapping: 341 appels
162,2 ms` à 3 033 draws. Sans instrumentation les courses disent 415 appels / 255,2 ms (r26), 319 / 308,2 (r29),
311 / 306,1 (r17), 187 / 198,9 (r31b), 50 / 165,8 (r33a) : les 108-190 ms par frame sont réels.

**Ce qui reste à prouver, et où.** R39a posait la question « notre copie redemande-t-elle ce que la destination
montre déjà ? » : réponse 0 sur 118 383 appels — mais ce run n'a jamais posé la scène (draws médian 11, maximum
749, les touches n'ont pas mis le jeu en course à temps). La paire appariée r40a/r40b, elle, atteint la scène posée
(jusqu'à 3 853 draws) et rend le même 0 : **notre copie ne redemande rien de déjà montré**. La dette « le taux n'est
pas séparé en jeu seul » est **fermée le 29/11 au soir** par un croisement d'horodatages (`sdk/Tools/perf/remap-phases.py` :
les rapports du compteur et les lignes `usual frame` portent l'heure UTC, et la ligne de frame dit les draws par
image) : sur les courses r38a, r40a et r40b, restreint aux rapports tombant pendant une scène à 2 000 draws et plus,
**`at_base` reste 0 et `same` reste 0 sur 19 840 à 50 368 appels**, et aucune page n'est rendue. Les zéros sont donc
bien des zéros **en jeu**, pas un effet du chargement.

**Et le croisement a cassé une hypothèse de méthode : ces courses ne jouent presque pas.** Sur 170 s, les lectures
de frame donnent draws 3 à 13 pendant ~110 s (le menu), la montée vers 1 000-1 500 draws entre 125 et 155 s, et la
scène posée (≥ 2 000 draws) sur **6,2 s seulement chez r40b, 16,6 s chez r40a, 21,7 s chez r38a**. Découpés par
phase, les agrégats du compteur disent : **88 à 95 % des appels et 77 à 86 % du temps tombent avant la scène posée**.
Le « 33-40 % des appels / 44-50 % du temps » est donc d'abord le régime du menu. En jeu seul, la copie de pages est
**majoritaire** : 55,1 % des appels chez r40a, 56,6 % chez r38a, 68,7 % chez r40b, et **54,0-65,6 % du temps**.
Conséquence gravée : **un A/B de remappage se juge sur les seules lectures posées, et une course à 170 s n'en donne
pas assez** — la paire du 29/11 a été relancée en 360 s (r41a/r41b, mêmes touches, clones de sauvegarde identiques,
compteur allumé des deux côtés) pour avoir ~200 s de scène posée par course.

**La paire de 360 s rend son verdict : le regroupement paie, et du côté de notre fil d'envoi.** Courses
`…-plage-alias-une-vue-r41a-settle` (binaire regroupé `7b766d9b02cea8e8…`) contre
`…-plage-alias-par-page-r41b-settle` (binaire d'avant `6cfad2c8dd6529b9…`), seules les vues posées comptent :
**34 lectures tenues 218,9 s** chez le candidat contre **23** chez le témoin ; frame de fenêtre **328,2 ms contre
409,1** (−80,9) ; `remapping:` **156 appels / 59,6 ms contre 304 appels / 115,8 ms** (−148 appels, −56,2 ms). Sur la
bande dominante (4 000-5 000 draws, 27 lectures contre 15) : frame **320,1 contre 370,7** (−50,6), remapping
**34,1 appels / 16,6 ms contre 100,1 / 36,4** (−19,8), préparations **150,6 contre 173,7** (−23,1), copies 93,9 contre
103,3, copy-back 68,6 contre 74,0 — pendant que **l'horloge de la carte reste à peu près la seule chose inchangée** :
208,5 contre 215,8 ms de listes (−7,3), attente carte 144,1 contre 146,5, listes « all other » dans 207 listes des
deux côtés. Le gain est donc **CPU** : −19,8 de remappage −23,1 de préparations −5,4 de copy-back ≈ −48,3, ce qui
rend compte des −50,6 ms d'image. Sur ces mêmes lectures, **1,46 vue rendue par appel d'alias contre 2,15** : le sens
attendu, mesuré cette fois sur 34 et 23 lectures au lieu de 4 et 2. **Une bande fait exception et elle est dite** :
3 000-4 000 draws, 1 lecture contre 4, **+420,8 appels** chez le candidat. **Porte #1 : fermée par adoption** —
le regroupement reste dans le code, et il rejoint le jeu livré (la `GTA6.exe` jouée de 12:26 UTC était d'avant).

**Et une scène vraiment tenue déplace la cible.** r41a, 29 lectures à **≥ 4 000 draws tenues 207,5 s** — la première
fois que le projet observe ce régime (aucune des courses du 27 et du 28/11, ni r31a, n'y est entrée) : frame
**326,1 ms**, `remapping:` **57,7 appels / 21,4 ms seulement**, préparations 153,9, attente carte 143,2, copies
96,8 ms / 125,0 Mo, copy-back 69,1 ms / 75,0 Mo, textures 54,0, enregistrement 367,6 ms dans **42 809 appels**,
**horloge carte 208,0 ms dans 207 listes** (+ 22,3 send-and-hash + 10,4 compare), fil de rendu bloqué 216,4 ms dont
212,4 de lignes et attente. Le remappage n'est plus que **6,6 % de l'image** : il est payé à l'**arrivée des pages**,
pas en régime établi. Le contrôle croisé sur le meilleur run du 27/11 (`…-rt4-turn-plain-stalerisk3`, 19 lectures
≥ 4 000 draws, frame 172,5 ms) dit la même chose sous l'autre bout de la plage : présent 25,8, attente carte **0,9**,
listes « all other » **84,8 ms dans 178 listes**, préparations 125,3, remapping 163,9 appels / 59,6 ms. **Ce qui tient
l'image à 4K, c'est le temps carte des listes traduites** (~240 ms sur 326), et il tombe à ~120 ms quand la grille
interne est réduite — mais réduire la grille est mesuré perdant (6.2 nonagesimus tertius decimus). Porte #3 reste
ouverte mais **bornée** : 21,4 ms sur une image tenue, 86,7 ms sur une image à 5 000+ draws.

**Ces 208 ms de carte ne sont pas plates : 12 listes en portent 61 %.** La même table du compteur, lue ligne par
ligne sur r41a (`card time of the title's lists by what they bind`, 256 frames) annonce **210,3 ms dans 210 listes de
101 kinds**, puis les plus lourdes : **22,28 ms** pour 65 pipelines (`compute 00e6aef268b1ef81`), **16,95** pour 30,
**11,31** pour 269, **11,23** pour 33 et **10,93** pour 42 (ces deux dernières dans la même paire `compute
764ca63daec9c616` + `87bf9e3f2bf2f052`), **9,63** pour 180 pipelines de vertex+pixel, **9,23 pour 6 pipelines
seulement** (1,5 ms par dispatch), 8,11 pour 19, 7,55 pour 4, 7,36 pour 39, 6,81 pour 269, **6,75 pour 2 mesh**. Total
des douze premières : **128,1 ms sur 210,3**, et **dix des douze sont des listes de compute**. Une seule liste porte le
mot « mesh programs, which the card cannot run » : le reste est du compute exécuté. La table est tronquée
(`rows(default)`, `cardmeter.rs:266`) ; `GTA6_CARD_METER_ROWS` l'élargit pour couvrir l'autre moitié. Deux choses en
découlent : la cible n'est plus « les listes » en général mais **quelques dispatches compute**, et il faut dire si elles
sont celles du titre ou les nôtres (detile, clamp, écriture des cards) avant d'y toucher. **Et le diviseur de cibles
n'a jamais été jugé dans ce régime** : §6.2 octodecies a rendu « ÷4 de pixels ne rend que 5,6 ms, 24,7 µs par record »
sur une image où **le fil d'envoi CPU bornait l'image** (9 362 records, draws faibles), alors que §6.2 undecies avait vu
la carte se libérer à 0,5. Une scène à 4 800 draws est l'autre régime : la course `pair-r45-rtscale-held.ps1` rejoue ÷1
contre ÷2 sur le binaire livré, avec captures 4K pour juger la netteté remontée.

**Ce qui reste à dire sur le binaire livré.** La course de confirmation `20261129-153812-livre-r42-confirme` (360 s,
`133b9f506d6a812f…`) **n'est jamais entrée en jeu** : 70 relevés à **13 draws/frame**, 30,0 fps fictifs, titre de
fenêtre « Americas | VIctory » — le jeu est resté à son écran-titre. La cause est dans le code, pas dans la course :
`scripted()`, qui lit `GTA6_KEYS`, et ses deux appelants vivaient derrière `#[cfg(feature = "diagnostics")]`
(`Modules/Platform/src/modules/gameinput.rs`). **Aucun des chiffres « en jeu » du projet n'a donc été pris sur le
binaire que le fondateur joue** — ils décrivent un build de diagnostic. Le lecteur est désormais lu dans **tous** les
builds, le parsing est extrait dans `script()` et testé (`scripted_keys_parse_and_default_to_nothing`) ; rien n'est
inventé sans `GTA6_KEYS`, donc clavier du joueur intact (commit `97ef766`). Le release reconstruit après portes vertes
(0 échec : fmt, `clippy --workspace --all-targets -D warnings`, clippy diagnostics plateforme et graphismes, 128 tests
plateforme **avec et sans** `diagnostics`, 268 tests graphismes) est `d9d879b2431d03bc0b9c…`, 8 989 184 octets, posé à
la racine ; le précédent reste gardé (`sdk/Build/GTA6-livre-20261129-1334-133b9f506d6a812f.exe`). Note d'intendance :
`build-for-install.ps1 -Configuration release` **prépare `sdk\Build\package\release` sans toucher la racine** — livrer
comprend la copie, pas seulement le build.

**Les premiers chiffres en jeu du binaire joué sont tombés le 29/11 à 15:51, et ils ne sont pas ceux du menu.** La course
`20261129-155130-preflight-clefs-livre-r44` (190 s, `d9d879b2431d03bc0b9c…`, recette de touches
`45/75/105/135/160 s Entrée`) a **passé l'écran-titre** : captures à 60 s (logo Rockstar), 120 s (cinématique
« NINE MONTHS AGO », sous-titres français, letterbox), 175 s ; 33 relevés dont **28 au-dessus de 1 000 draws**,
**6 336 draws/frame** au pic, et des images de **279,3 ms (1 108 draws) à 1 273,8 ms (0,8 fps)** — pas 33,3 ms.
Décomposition d'une de ces images (388,4 ms) : **203,4 ms de préparation** (copies 120,8 ms / 123,3 MB, textures
94,1 ms / 163,5 MB), **40,6 ms sur la carte**, **91,2 ms de copie retour** ; plus une ligne de frame longue
(`framelog` : 1 300 ms à 159,3 s). **Et un chiffre qui regarde la qualité : jusqu'à 3 685 draws tombés sans pipeline
hôte sur une même image** (246-2 540 sur les autres), avec `0 being made` — le pipeline manquait, il n'était pas en
cours. La scène tenue du binaire livré coûte donc **quatre à dix-neuf fois les 67 ms** attendus :
le menu à 33,3 ms n'a jamais été une image de jeu. La paire `pair-r44-livre.ps1` (2 × 360 s, une seule variable,
`GTA6_INDIRECT_WINDOW`) a rendu son verdict sur ce binaire : voir plus bas « **La paire des fenêtres a rendu son
verdict sur le binaire joué** ».

**Où part le temps d'une de ces images, colonne par colonne (`framelog`, 92 images longues).** Au menu, une adresse
re-cartographiée coûte **0,01 ms** et le reste de l'image est banal. **Dès que le jeu apparaît (t ≥ 110 s), le
remappage passe à 0,28-1,57 ms par appel pour 1 000-9 400 appels, soit 399 à 2 726 ms sur la frame** — première ligne
du budget, devant la préparation (210-535 ms), et très loin devant la carte, dont l'ennui court de **36 à 3 061 ms par
image** : la carte attend, elle ne sature pas. L'ouvreur disque traîne **jusqu'à 20,4 s** de lecture derrière l'image
et les défauts de page montent à **360 698 sur une seule frame**. Lecture honnête : dans ces secondes-là le titre
touche des pages qui ne sont pas encore en mémoire, et **c'est notre chemin de remappage qui paie le premier
contact** — ce n'est pas le régime posé des 208 ms de listes carte mesuré sur le build de diagnostic.

**Le régime posé a été mesuré sur le même binaire, et il ne ressemble pas à l'entrée en jeu.** Sur la course de
contrôle `20261129-155757-fenetres-hors-r44a-livre`, après 220 s, **120 images longues** donnent : frame
**706,5 ms** (p90 772, soit **1,4 fps**), **10 118 draws par image**, et le budget **copies 228,7 ms pour
244,3 MB**, **copie retour 158,7 ms pour 151,4 MB**, **refresh des textures 116,9 ms**, **ennui de la carte
187,3 ms**, **remappage 15,4 ms pour 3 appels seulement**, disque **0 MB**. Donc : **la première touche est un pic
traversier (tâche #35), et la cible numéro 1 de l'image posée est le mouvement de mémoire que fait notre
`refresh_once`** (`host.rs:8655`, `Batch::update` → `shadow.update(from, len)`) : **~400 MB par image, ~390 ms**, à
peu près **1 Go/s dans les deux sens**, pendant que la carte s'ennuie. `GTA6_ASYNC_PRESENT` et `GTA6_LATE_WAIT`
restent fermés sur ordre, et `GTA6_GPU_DETILE` est déjà jugé catastrophe (§6.2 nonagesimus bis) : la voie qui reste
est **moins de bytes et de plus grandes copies**, pas un autre present. Le compteur de copies du `framelog` ne donne
que temps et octets — **le nombre de copies et leur taille se lisent par `copystat`, mais seulement dans un build de
diagnostic** : c'est la prochaine mesure à jouer sur cette scène posée (tâche #15).

**La paire des fenêtres a rendu son verdict sur le binaire joué, et le verdict est oui (29/11, 15:57-16:17).**
`pair-r44-livre.ps1` court 2 × 360 s sur `GTA6.exe` `d9d879b2431d03bc0b9c…` avec **une seule variable** dans un
tampon d'environnement de 62 clés (`GTA6_INDIRECT_WINDOW` : `null` contre `1`), même empreinte de réglages
(`558c63ca0073281e…`) et la même recette de touches. Sur la bande posée (t 210-300 s, relevés ≥ 4 000 draws) :
**357,3 ms médian contre 289,4 ms**, soit **−67,9 ms, −19,0 %**, avec **les mêmes dessins** (5 069 contre 4 972
draws médians) et **les mêmes dessins tombés** (342 contre 345 par relevé) ; p75 362,3 → 303,6, pire image de la
bande 382,8 → 334,9. Sur toute la bande ≥ 2 000 draws : 362,3 → 300,9 ms. Les lignes de frame longue du `framelog`
(220-270 s) disent la même chose avec un autre compteur : **711,0 → 629,0 ms**. Les deux courses ont le même
journal d'erreurs (une seule erreur d'appel, 253 contre 258 refus de DLL hors politique, zéro panique, zéro échec de
validation), et **aucune image à 67 ms ou moins n'apparaît en scène posée des deux côtés** : le gain est réel, il ne
passe pas encore la cible.

**Et la fidélité a été vérifiée sur la carte, pas supposée.** Une troisième course (`20261129-161212-fenetres-verif-r44c-livre`,
300 s, `GTA6_INDIRECT_WINDOW=1` + `GTA6_INDIRECT_WINDOW_CHECK=1`) a fait re-clamper **chaque dessin servi depuis une
fenêtre** juste avant son draw et comparer les deux sur la carte : **800 145 dessins vérifiés, 0 qui ont différé**,
zéro ligne de désaccord. Le vérificateur coûte cher — cette course-là est retombée à **363,5 ms** médians en bande
posée, c'est-à-dire qu'il mange le gain — donc il reste **éteint par défaut** ; les fenêtres, elles, passent
**allumées par défaut** (`GTA6_INDIRECT_WINDOW=0` ou `off` pour les éteindre ; test
`windows_are_on_unless_the_environment_names_zero`). Les captures de cette course (150 s : cinématique avec
sous-titre « Juste de l'eau. » ; 260 s : cour de prison au coucher du soleil, papiers au mur, lit superposé) rendent
entièrement : **le gain ne coûte aucun pixel**.

**Le défaut est livré et vérifié en jeu (29/11, 16:25-16:32).** Portes rejouées après le changement :
`cargo fmt --all -- --check` sortie 0, `cargo clippy --workspace --all-targets --features diagnostics -- -D warnings`
0 avertissement, `cargo test --release --features diagnostics --workspace` **727 verts, 0 échec, 13 ignorés sur 23
suites** (dont le test du défaut). Le release reconstruit fait **8 989 696 octets**, empreinte
`5fa9ee8ecfb9d80180584a57…`, **posé à la racine** ; l'ancien livré reste gardé
(`sdk/Build/GTA6-livre-20261129-1624-d9d879b2431d03bc.exe`) et `build-info.json` régénéré. La course
`20261129-162704-livre-fenetres-defaut-r46` (300 s, **aucune variable nommée dans le tampon d'environnement** :
`GTA6_INDIRECT_WINDOW: null`, mêmes réglages `558c63ca0073281e…`, même clone de sauvegarde) rend **302,5 ms médians
sur 21 relevés ≥ 4 000 draws** (t 173-290 s), 4 953 draws, 347 dessins tombés, zéro panique : **le nouveau binaire
joué est bien dans le régime des fenêtres allumées** (289-303 ms), pas dans celui d'avant (357,3 ms). La capture de
260 s montre l'**état jouable** avec les invites françaises « Se déplacer / Bouger la caméra ». **Et zéro image à
67 ms ou moins dans cette bande : la cible des 15 fps n'est pas encore atteinte** — le gain est réel, la route
restante est le mouvement de mémoire de `refresh_once` (tâche #35).

**Le diviseur de cibles rend son verdict en scène posée : −23,0 %, et il se voit (29/11, 16:38-16:56).** Paire
appariée sur le binaire joué (`pair-r45-rtscale-held.ps1`, 360 s chacun, une seule variable `GTA6_RT_SCALE`, clones de
sauvegarde séparés, même recette de touches) : bande à ≥ 2 000 draws, **38 lectures à ÷1 contre 36 à ÷2** —
frame **310,8 → 239,4 ms (−71,4 ms, −23,0 %)** à draws quasi égaux (4 978 contre 4 906). **Tous les postes paient en
même temps** : préparation 188,4 → 146,6 ms, copies 117,7 ms/135,2 Mo → 93,2 ms/107,5 Mo, copie de retour
85,1 ms/74,1 Mo → 56,5 ms/56,1 Mo, carte 88,8 → 67,3 ms. C'est le premier levier mesuré sur le binaire joué qui
réduit aussi notre mouvement de mémoire — il réduit les pixels que nous déplaçons. Le journal confirme que le levier a
agi (`render targets made smaller … factor=2`, chaîne de mip coupée) et **aucune incohérence de rendu n'est signalée** :
zéro « a pass writes a target the scale never shrank », zéro « two grids », zéro panique, 260 refus du pilote à ÷1
contre 267 à ÷2 (même ordre, le mesh `0x80070057` est présent des deux côtés). Seuls **32 calculs restent dimensionnés
comme la grille du titre** à ÷2 — non accélérés, mais corrects. Course de contrôle à ÷2 avec images
(`20261129-165107-echelle-deux-netrete-r48`, 300 s) : **247,9 ms médians sur 30 lectures tenues**, cohérent avec la
paire, et **zéro image à 67 ms ou moins**.

**Ce que le diviseur coûte à l'image, regardé et mesuré.** Les trois captures de ÷1 (150/240/320 s) contre les trois de
÷2 (170/250/295 s) montrent la même cellule : à ÷2 **les mèches de cheveux deviennent une masse sombre granuleuse** et
**le grillage de la fenêtre disparaît** (fusionné en un bloc clair bruité) ; le texte des invites reste net (il est
dessiné sur la grille du titre, pas sur les cibles réduites), et les rectangles périmés du mur de gauche sont là des
deux côtés. Coupe grossière d'énergie haute fréquence sur les images : 1,50 / 1,435 (÷1, 240 s) contre 0,918 / 0,926
(÷2, 250 s), variance laplacienne 113,4 contre 98,8 — **mais les deux instants ne montrent pas le même cadrage, donc
ce chiffre accompagne l'œil, il ne le remplace pas**. **Décision : le défaut reste à ÷1.** L'acceptation dit « RT_SCALE
libre », donc le diviseur est autorisé, mais le retirer visuellement est un choix de qualité qui attend le mot du
fondateur ; le levier est mesuré, journalisé, et à un mot de lui. **Ce qu'il faut en retenir pour la suite :** la frame
à ÷2 est à ~240 ms, soit encore **3,6 fois au-dessus des 67 ms** — le diviseur seul n'atteint pas la cible, et comme il
réduit d'un tiers notre propre trafic mémoire, **la tâche #35 doit être mesurée dans ce régime avant toute décision**.

**Le ÷4 est joué, et il dit où est le mur (29/11, 16:58-17:03).** Course `20261129-165815-echelle-quatre-netrete-r49`
(÷4, 300 s, trois captures, `factor=4` confirmé au journal, plafond accepté par `requested_factor` qui borne à 4) :
**230,0 ms médians sur 32 lectures tenues** (min 197,7), **encore zéro image à 67 ms ou moins**. Les trois régimes côte
à côte, même recette de touches, bandes ≥ 2 000 draws :

| | ÷1 (38 lectures) | ÷2 (36) | ÷4 (32) |
| --- | ---: | ---: | ---: |
| frame | 310,8 | 239,4 | **230,0** |
| préparation | 188,4 | 146,6 | **154,7** |
| copies | 117,7 ms / 135,2 Mo | 93,2 / 107,5 | 95,7 / **104,3** |
| textures | 61,5 ms / 140,4 Mo | 53,4 / 138,6 | 55,7 / **139,8** |
| copie de retour | 85,1 ms / 74,1 Mo | 56,5 / 56,1 | 54,2 / **49,0** |
| carte | 88,8 | 67,3 | **42,7** |
| draws | 4 978 | 4 906 | 4 940 |

**La carte continue de payer (88,8 → 67,3 → 42,7 ms, seize fois moins de texels), mais la frame s'arrête de descendre
à ÷2 : 239,4 → 230,0 ms, soit 9,4 ms pour encore quatre fois moins de pixels.** La préparation, elle, **remonte**
(146,6 → 154,7 ms). Preuve que le trafic qui reste n'est pas proportionnel aux pixels : les copies ne perdent que
23 % d'octets entre ÷1 et ÷4 (135,2 → 104,3 Mo) et **le volume de textures ne bouge pas du tout** (140,4 → 139,8 Mo).
**Le mur des 67 ms n'est donc pas la carte : c'est notre préparation par dessin et par ressource** — les ~21 000
rafraîchissements et ~4 900 liaisons par image de la baseline — qui coûtait ~24,7 µs par record le 27/11 et ne se
réduit pas en baissant la résolution. **Le ÷4 est regardé et refusé comme défaut** : la silhouette devient une masse
tachetée, le ciel dégrade en bandes, le grillage revient en losanges grossiers — pour 9,4 ms. **Conséquence de
plan :** le diviseur est à son rendement maximal (−23 % entre ÷1 et ÷2, −3,9 % de ÷2 à ÷4) ; toute la route restante
passe par les tâches #35, #18 et #29, et une frame à ÷2 ne peut plus descendre sous ~150 ms sans les réduire.

**L'anatomie de ce trafic est lue le 29/11** (course `anatomie-trafic-diag-r50`, 16:11-16:18, **binaire de diagnostic
seul pour la coupe en huit postes** — le binaire joué ne porte pas `deciding pages` ni `notes with them`, et `copied
whole` comme `guard faults` y sont absents ; ses jauges de rafraîchissement des textures, elles, y sortent : voir la
note sous la paire r53 ; régime livré : fenêtres d'indirect par défaut, ÷1 ; 23 lectures en jeu à ≥ 2 000 dessins,
19 487
rafraîchissements par image). Le poste « copies » n'est **pas de la bande passante** :

| Ce que la carte voit par image | Médiane en jeu |
| --- | --- |
| copies du titre elles-mêmes | 14 219 appels pour **6,8 Mo** (≈ 0,5 Kio par appel) |
| plages examinées par nos rafraîchissements | 17 439,3 Mo demandés, **6 980,4 Mo contrôlés** |
| dont **inchangés** | **6 846,4 Mo, soit 98,1 %** |
| recopie intégrale « mémoire non surveillée » | **0 plage** — le chemin n'est pas en cause |
| part du temps : demander la surveillance d'écriture | 27,9 ms pour 1 760 appels-kernel |
| part du temps : lire la mémoire du titre | 32,2 ms pour 1 367 lectures |
| part du temps : tenir les notes de plages | **39,1 ms** |
| démontage/remontage de vues | 36,9 ms, 1 376 défauts de page |

**Verdict : ~98 % de ce que nous vérifions est inchangé, et le temps n'est ni dans l'octet déplacé ni dans une
recopie par défaut — il est dans le nombre de fois où la même plage est redemandée dans la même soumission**
(19 487 rafraîchissements pour 8,5 soumissions, soit ~2 290 enregistrements par soumission, contre 1 760 appels au
noyau : la même plage est demandée plus d'une fois). Deux leviers **sans toucher un pixel** en découlent :
**dédoublonner** les rafraîchissements répétés d'une même soumission (la liste des pas est déjà matérialisée avant
l'exécution, donc une plage déjà tenue à jour n'a pas à être redemandée), et **étaler** sur les fils gardés pour les
instantanés les copies d'un même lot (`GTA6_WIDE_REFRESH`, éteint par défaut) — les deux cours ne se jugent pas sur
le même compte : le premier attaque les notes et les appels-kernel, le second les 34 ms de lecture.

**Le second levier est rejugé le 29/11 soir, là où il peut compter** (paire `…-copies-sur-un-fil-r51a-livre` contre
`…-copies-etalees-r51b-livre`, 300 s chacun, **binaire joué identique `5fa9ee8e…`, réglages identiques `558c63ca…`**,
une seule variable, 24 lectures en jeu contre 26 à ≥ 2 000 dessins, dessins presque égaux : 4 978 contre 5 003).
La préparation baisse comme attendu — **160,3 → 156,1 ms (−4,2)** — les copies du titre restent à leur niveau
(**99,0 → 101,1 ms**), mais **l'image médiane monte à 277,4 ms contre 268,9 : +8,5 ms**. Le « plat » du 27/11 avait
donc été mal jugé **dans le mauvais sens** : étaler sur les fils des instantanés 98,5 % oisifs ne rend rien et coûte
le reste de la file. **`GTA6_WIDE_REFRESH` reste éteint** ; les captures des deux côtés ayant échoué (fenêtre non
ramenée au premier plan), la paire ne prouve pas l'image, elle ne le demande pas : le commutateur n'est pas activé.
**Il ne reste en course que le dédoublonnage**, écrit à ce mot : une copie du titre n'amène plus à jour que les
rafraîchissements dont elle écrit vraiment la plage (`GTA6_FLUSH_OVERLAP`, éteint par défaut, règle de recouvrement
testée par `a_copy_only_flushes_the_refreshes_it_writes_into`), les autres attendant la vidange de fin de soumission,
qui les fait tous.

**La paire r52 est rendue le 29/11 au soir** (`…-vidange-complete-r52a-neuf` contre `…-vidange-sur-plage-r52b-neuf`,
300 s chacun, 17:35-17:45, **binaire reconstruit `6e837262…`, réglages identiques `558c63ca…`**, une seule variable,
29 lectures en jeu contre 28 à ≥ 2 000 dessins, dessins 4 983 contre 4 963). **Le poste visé tombe, l'image ne suit
pas** : copies du titre **101,2 → 59,7 ms (−41,5, −41 %)** pour 130,0 MB contre 124,4, mais **préparation totale
153,1 → 153,8 ms (plate)** et image **médiane 286,1 → 275,9 ms** seulement, avec **quartile bas identique
(263,1 contre 263,9)**, quartile haut légèrement pire (475,1 → 484,1) et **moyenne pire (463,7 → 496,5)**.
**Verdict : ces 41 ms étaient pour l'essentiel de l'imputation, pas du temps mur** — reporter les rafraîchissements
à la fin de la soumission les fait payer dans les mêmes 153 ms, ailleurs dans la préparation. **`GTA6_FLUSH_OVERLAP`
reste éteint** ; le commutateur, la vidange partielle et leur test restent dans le dépôt comme preuve du chemin.
**Conséquence de plan :** la cible n'est plus « le nombre de fois qu'une même plage est redemandée », elle est
**la préparation elle-même (~153 ms) et la carte (90,9-94,5 ms médians, 190-316 ms de pointe)**, et le seul levier
déjà mesuré qui fasse descendre l'image sous ~210 ms reste le **diviseur ÷2 (−23 %)** — lui est une décision du
fondateur (maillage de clôture et cheveux perdus), pas une mesure. Captures échouées sur les deux côtés de r51 comme
de r52 (fenêtre non ramenée au premier plan quand deux courses s'enchaînent) : la paire ne demande pas à prouver
l'image, aucun des deux commutateurs n'étant activé.

**La paire r53 est rendue le 29/11 au soir** (`…-textures-hachees-chaque-image-r53a-livre` contre
`…-textures-par-tour-r53b-livre`, 300 s chacun, 17:52-18:03, **même binaire joué `6e837262…`, mêmes réglages
`558c63ca…`**, une seule variable, 26 lectures en jeu contre 29 à ≥ 2 000 dessins, dessins **4 990 contre 4 972**).
Le poste visé était le deuxième porteur de la préparation : **~190 textures du titre n'ont aucun détecteur**
(`GTA6_TEXTURE_GUARD=0` est un défaut livré, donc `writes(guarded=true)` rend `None` et `is_view` ne voit que du
MEM_MAPPED) et se trouvaient hachées entières chaque image. `GTA6_TEX_TURN=1` ne les hache plus qu'à leur tour, une
image sur 8 :

- textures hachées entières par image **189 → 31**, octets hachés **139,1 → 37,2 MB** — lu dans la ligne
  « hashed MB by path » du **binaire joué** elle-même, 195 fois par course ;
- temps de hachage **47,3 → 11,2 ms**, poste textures de l'image **58,1 → 17,0 ms (−41,1)** ;
- **préparation totale 169,2 → 112,1 ms (−57,1, −34 %)** ;
- mais **attente de la carte 88,8 → 127,8 ms (+39,0)** : le temps libéré côté CPU est repris par la carte ;
- et pourtant **toutes les statistiques d'image avancent** : plancher **250,4 → 235,6**, quartile bas
  **269,2 → 256,4**, médiane **286,7 → 279,3 (−7,4, −2,6 %)**, quartile haut **432,2 → 422,4**, pic
  **3 250,4 → 1 474,3**, moyenne **509,7 → 423,8 (−17 %)** ; copie retour 78,2 → 74,1 ms.

**Verdict : `GTA6_TEX_TURN=1` gagne à la mesure — aucune statistique ne recule, ce qui n'était arrivé ni en r51 ni
en r52 — et il est devenu défaut du moteur le 29/11 à 18:21 après la preuve à l'œil.** Un changement réel sur ces
textures sans détecteur est vu jusqu'à 8 images plus tard (**~2,2 s à nos cadences actuelles, 0,53 s à 15 fps**), et
le 27/11 avait laissé cette dette (« à juger à l'œil à la prochaine session branchée ») sans jamais chiffrer le tour
sur le binaire joué.

**La dette d'image est payée, et c'est le harnais qui la bloquait.** Depuis r44, les captures échouaient
« GTA6 could not be brought to the foreground » : Windows refuse `SetForegroundWindow` à un thread qui ne tient pas
le verrou du premier plan, et `CopyFromScreen` ne photographiait alors que le bureau — r53a avait eu ses deux images
(verrou libre), r53b et r53c les avaient toutes perdues. `run-direct-diag.ps1` joint maintenant la file d'entrée du
thread au premier plan et tappe ALT (les deux voies documentées pour passer) dans `TryForeground`. **Course seule
`…-captures-corrigees-r54a`** (130 s, tour déjà allumé, quatre captures) : **40 s, 70 s, 100 s, 120 s toutes réussies**.
À 120 s, le gros plan de la cinématique montre les affiches lisibles (« …ale Fest! »), la peau et le hoodie complets ;
le même mur de posters, rendu avec le tour éteint (`…-r53a-livre`, capture de 160 s), est identique — **aucune texture
manquante, aucune texture figée**. Le blanc de la capture de 100 s est le fondu du carton « NINE MONTHS AGO », pas un
défaut de composition : #34 se range de ce côté. Les yeux très clairs du gros plan se voient **aussi** tour éteint,
donc ne sont pas imputables au tour.

**Confirmation sur le binaire livré (`…-182136-defaut-tour-textures-r55-livre`, 300 s, 18:21-18:26, aucune variable
d'environnement, moteur `5b5c7914d07ea508…`, mêmes réglages `558c63ca…`, 30 lectures à ≥ 2 000 dessins, 53 au total) :**
la jauge du détecteur dit **17 à 28 textures entières par image** au lieu de 189 — **le gain vient donc du défaut du
moteur et non d'un lancement particulier** — préparation **111,4 ms** (contre 169,2 à l'ancien défaut), poste textures
**19,2 ms / 23,1 MB**, carte **120,5 ms**, copie retour **71,2 ms**, image **médiane 282,2 ms**, plancher **224,3**,
plafond **1 054,7**, dessins **4 964**. Les deux captures (160 s, 250 s) sont réussies, et celle de 250 s est une image
de jeu réelle (Lucia dans la cour, cheveux et HUD complets). **Ce que r53/r55 changent au plan :** la préparation,
tombée à ~112 ms, n'est plus le premier porteur — **la carte à ~120-128 ms d'attente l'est devenu**, ce qui ferme la
voie « gagner du CPU » comme réponse suffisante et remet #29 (les listes carte) et #32 (le maillage refusé) en tête.
**15 fps reste hors de portée : 282,2 ms médians = 3,5 fps.**

**Portée réelle de #32, correction d'un comptage (29/11, 18:35) :** j'avais compté les lignes INFO
`host mesh pipeline` comme des refus. **C'était faux : ce sont des succès.** Recomptage séparé sur la course de
confirmation : **1 139 pipelines de maillage réussis et un seul refus WARN** ; le binaire livré juste avant sort
exactement **1 139 succès et le même refus**, avec la même paire de shaders (maillage `f5e50eb2108c425b`, pixel
`ce3f0432a08f1d35`) et la même erreur « paramètre incorrect ». Les 680 shaders de maillage distincts apparus dans
mon premier décompte appartenaient donc aux **succès**, pas aux refus. **#32 porte sur une seule paire de shaders,
pas sur 680 ; son poids réel n'est pas mesuré** (on ne sait pas combien de dessins l'utilisent). Les 120,5 ms d'attente
carte se mesurent avec ce qu'elle produit — rien — mais **on ne peut plus affirmer que #29 et #32 sont solidaires**.
La prochaine mesure doit compter les dessins de cette paire avant de lui attribuer un coût.

**Cause trouvée et corrigée (29/11, r57-r59) :** la couche D3D12 détaillée nomme le refus exact : la
cible 2 est `DXGI_FORMAT_R8_UINT`, donc une cible entière, mais le flux demande `BlendEnable=true` sur
cette cible. D3D12 refuse le pipeline avant création ; les signatures mesh et pixel correspondent pourtant,
elles ne sont pas la cause. `pipeline/host.rs` interroge maintenant le périphérique et neutralise
**uniquement** `BlendEnable` et `LogicOpEnable` des cibles dont le format n'accepte pas le mélange.
`RenderTargetWriteMask` est conservé : la cible entière reçoit toujours les écritures du pixel, et les
cibles couleur gardent leur mélange. La normalisation précède la description qui nomme le pipeline, donc
le cache ne peut plus rendre l'ancienne description invalide. Deux tests ajoutés : un test pur des masques
et une création D3D12 réelle d'un pipeline mesh vers `R8_UINT`.

**Preuve en jeu et livraison :** le préflight r58 (150 s, diagnostic) crée la paire
`f5e50eb2108c425b` / `ce3f0432a08f1d35` sans aucun WARN de refus, dépasse 2 000 dessins et réussit ses
captures. Le release r59, installé après **fmt, clippy workspace, clippy diagnostics, tests graphics et
platform tous verts**, est mesuré 300 s sans variable d'environnement : **30 lectures à ≥ 2 000 dessins,
médiane 283,9 ms, préparation 125,8 ms dont copies 112,3 ms / 122,1 MB, textures 19,3 ms / 27,3 MB,
GPU 118,4 ms, copie retour 73,6 ms / 76,8 MB, 4 975 dessins**, deux captures réussies. Contre r55 :
**282,2 → 283,9 ms**, donc **aucun gain de fps mesurable** ; la paire est créée puis liée en jeu, mais son
coût GPU n'est pas isolé. Le binaire livré est `b47664b9b92fce55…` (8 997 376 octets), le précédent
`5b5c7914d07ea508…` est conservé. **#32 est corrigé ; 15 fps reste hors de portée.**

**Mécanisme lu dans la source :** à la construction d'un pipeline de maillage, le refus de `mesh_pipeline`
(`sdk/Engine/Modules/Graphics/src/pipeline/host.rs:670`) fait **rendre `None`** — il n'y a **aucun repli** pour le
maillage, à la différence des rectangles, qui reçoivent un étage de géométrie de repli juste après (`host.rs:692`).
Une description refusée = les dessins du titre qui ne produisent rien. La cause est donc à chercher dans la description
elle-même (`host.rs:970` pour la confection côté hôte,
`sdk/Engine/Modules/Shader/src/emit/host.rs:410` et `:425` pour ce que le titre demande), paramètre par paramètre, sur
cette **seule** paire avant de généraliser.

**Correction d'une note de l'anatomie :** il était écrit que « le binaire joué ne porte pas ces jauges ». C'est vrai
pour la **coupe en huit postes** (`deciding pages`, `notes with them` : zéro occurrence dans r53) et les compteurs
`copystat` (`copied whole`, `guard faults` : zéro occurrence), **faux pour les jauges de rafraîchissement des
textures** : la ligne « texture refreshes per frame … hashed MB by path … guard path hashed whole N textures a frame »
sort **195 fois** du release joué. Les prochaines anatomies de textures se font donc sur le binaire que Kevin joue,
sans build de diagnostic.


**Les portes, dans l'ordre, avec la cible déplacée.** Le coût est une vue défaite puis refaite, et la cible est
**notre propre copie** — un tiers des appels et la moitié du temps sur toute la course, **davantage en jeu**
(55-69 % des appels, 54-66 % du temps). Porte #1, **jouée puis retirée : elle avait été jugée sur le régime du menu.**
`map_alias` posait **une vue par page de 64 Kio** même quand le titre demandait une plage entière (`kind 0`,
`queue.rs:1598`), alors que `XMemMapPhysicalPages` regroupe déjà les pages qui se suivent en une seule vue. Le
regroupement est fait (test `an_aliased_range_of_consecutive_pages_is_one_view`) et ne casse rien (zéro « a page
mapping failed » sur les deux courses). La paire appariée du 29/11 `…-plage-alias-une-vue-r40a` (binaire regroupé)
contre `…-plage-alias-par-page-r40b` (binaire d'avant, `6cfad2c8dd6529b9…`, même recette de touches, compteur allumé
des deux côtés) donnait **0,42 vue rendue par appel contre 0,37** — d'où la conclusion « rien à regrouper ». **Elle
tenait sur un agrégat dont 88-95 % des appels précèdent la scène posée.** Sur les seuls rapports pris en scène posée,
le même ratio est **1,37 contre 0,56**, et la bande draws 2 000-4 000 montrait déjà le même sens : médiane
**418,5 ms avec remapping 277,4 ms** chez le candidat contre **432,0 ms avec 334,2 ms** chez le témoin. Deux
précautions restent dues : ce ratio mélange les appels du titre (le compteur ne sépare les vues que par tranche, pas
par appelant), et il ne porte que sur 4 lectures contre 2. **Et l'hypothèse mécaniste qui avait été gardée tombe avec
lui** : « les lots du titre sont page par page » n'est vrai que dans le régime de réservation, où **94,0 % des appels
demandent une page à la fois**. En scène posée, **55-68 % des appels portent une plage plus large qu'une page**
(31,5-44,9 % seulement page par page, plage la plus large vue **10 752 Kio = 168 pages**) : le regroupement a donc de
la matière précisément là où l'on joue. **La porte #1 était donc rouverte, pas refermée** — la paire 360 s
r41a/r41b l'a jugée sur 218,9 s de scène posée et lui donne raison : voir le paragraphe ci-dessus, **adoptée**.
Porte #2 : ne pas défaire ce qui montre déjà la bonne page — **mesurée et fermée**. Les zéro ne viennent plus d'une
sonde aveugle (la sonde couvrante est vérifiée par test) et ne sont plus un agrégat de chargement : sur les seuls
rapports pris en scène posée, `at_base` et « déjà juste » restent **0 sur 19 840, 45 760 et 50 368 appels** et aucune
page n'est rendue. Notre copie ne redemande jamais ce qui est déjà montré ; il n'y a rien à sauter. Porte #3, la
seule qui reste ouverte sur le mécanisme : **faire ce travail ailleurs que sur le fil de soumission** — le
démontage de vues tient **34-58 % du temps de remappage en scène posée** (45,2-46,9 % sur l'agrégat de course) — ou
l'**arène où l'on copie au lieu d'aliaser** la section du titre ; elle supprime les trois opérations noyau par page,
mais le détiled en place lit justement cette aliasing réelle — refonte à tenter sur une passe dédiée, avec la preuve
de ce qui casse.

**`GTA6_REFRESH_ONCE` re-vérifié sur le binaire du jour, toujours plat.** Course `…-refresh-once-alt-en-jeu-r34a`,
même image que r33a, alternance 20 s ON / 20 s OFF dans la course (deux courses ne tiennent pas la même scène
à la même seconde). Sur la seule scène posée (11 lignes, 4 969-4 988 draws) : frame **333,7 ms ON contre 350,9 ms OFF**,
mais préparations 156,0 contre 146,0 ms et copies 96,2 contre 90,5 ms — le gain de frame n'est pas porté par le
levier, et la fenêtre OFF tenait sur 7,6 ms d'écart-type. L'écart de 57 ms vu plus tôt dans la course était la
descente de scène, pas l'interrupteur. **Fermé**, comme le 27/11 (section 6.2 septdecies) — la correction est
dite ici : il avait bien été mesuré, contrairement à ce qu'une note de passes antérieures affirmait.

**Ce qui est livré avec.** Le compteur nommé (vingt-deux compteurs, dont « taking views back », « pages given back »,
« views mapped », « already showed the very pages » et le partage par appelant « came from our own page-mapping copy »)
est dans le binaire de diagnostic `7b766d9b02cea8e8…` (celui des courses appariées r40a/r40b). Les binaires mesurés
sont gardés à côté pour que les chiffres restent rejouables : `d20de0f52f05c44a…` (r33a/r34a), `44578f7402eb9480…`
(r36a, la sonde aveugle), `6cfad2c8dd6529b9…` (r39a et r40b, une vue par page) et `7b766d9b02cea8e8…` (r40a, plages
regroupées) dans `sdk/Build/`. Celui de r38a (`1e02372296a38279…`) a été écrasé par la reconstruction suivante — ses
nombres restent dans son journal, son binaire n'est plus rejouable.

### 6.3 Cause identifiée sur les textures

Le hachage est du **blake3** (`texture.rs`), pas du SHA-256. Un saut par write-watch existe
déjà : aucune page écrite depuis la fois précédente → aucun travail.

Le défaut est la **granularité** : dès qu'une page a changé, la texture entière est copiée et
hachée. 152 Mo re-traités pour 3 pages modifiées. Ce n'est pas un problème d'algorithme.

### 6.4 Ce qui n'est pas un goulot

- **Le lien PCIe** : gen 3 x16 confirmé, rien à déplacer dans la machine.
- **Le disque en régime établi** : 345 Mo/frame relus à ~520 Mo/s feraient ~660 ms/frame, or
  on mesure ~344 ms. Les données viennent de la RAM (17 Go de working set). Un NVMe
  (60–120 €) ne toucherait pas ce poste.
  **Réserve :** cet argument ne couvre pas les creux à 5 231 ms pendant le chargement et le
  streaming. Les compteurs d'I/O disque et de hard page faults restent à ajouter avant de
  conclure sur ces creux.
- **La mémoire unifiée** : ouvrir la RAM du PC comme mémoire de la carte (`INPLACE=2`) a été
  mesuré perdant — attente carte de 139 à 394 ms, la carte relit tout par PCIe. Ce qui marche :
  envoyer une fois, garder sur la carte, ne renvoyer que les pages écrites.

### 6.5 Mesures hors gameplay

Un profil diagnostics allégé, interrompu par son délai maximal après 25,0 secondes, a
présenté 3 319 images, soit une moyenne de 132,8 FPS ; échantillons instantanés de 92,7 à
144 FPS. Scène et flags : `À COMPLÉTER`.

**Ce n'est ni une session de gameplay ni une preuve de 30 ou 60 FPS stables.** Cette mesure
établit seulement que le chemin de présentation n'est pas intrinsèquement lent.

### 6.6 Affichage

Résolution native 3440×1440 (21:9), échelle Windows 125 %. Le processus est Per-Monitor V2
avant la création de la fenêtre : backbuffer de 3440×1440 pixels physiques, sans
rééchantillonnage DWM. La sortie interne du titre reste en 3840×2160 (16:9), présentée sans
étirement dans un viewport centré de 2560×1440 à `(440,0)`, avec 440 pixels physiques noirs
de chaque côté.

### 6.7 Réglages du titre — état courant

Modifiés le 26 novembre 2026 à 15:18 dans `saves\7952987A\storage\settings\settings.xml` :

| Réglage | Avant | Après |
| --- | --- | --- |
| `vrsEnabled` | false | true |
| `lodScale` | 1,0 | 0,8 |
| `ssroSampleCount` | 2 | 1 |

`asyncComputeEnabled` était déjà à true. Sauvegarde :
`settings.xml.bak-20261126-1518-pre-gpu-levers`.

**Les mesures antérieures et postérieures au 26 novembre 15:18 ne sont pas comparables.**
Nouvelle empreinte des réglages : `À COMPLÉTER`.

### 6.8 Budget

30 FPS = 33,3 ms par image. 60 FPS = 16,7 ms par image.
**Aucun des deux objectifs n'est actuellement démontré en jeu.**

---

## 7. Bugs connus ouverts

| ID | Description | État |
| --- | --- | --- |
| BUG-01 | Suppression de périphérique sur la suite graphique **WARP en parallèle**. N'apparaît pas en série sur WARP, ni en parallèle sur GPU réel ; les tests de présentation WARP isolés passent. | **Course suspectée** sur durée de vie de ressource, heap de descripteurs ou fence. Le GPU réel la masque par timing. Ce n'est pas un défaut du pilote logiciel. À reproduire avec debug layer et validation GPU. |
| BUG-02 | Session 1080p meurt à ~55 s. Le titre accepte le mode (`display mode reported to the title width=1920 height=1080`), puis frame de 296 ms dont **267 ms bloquées dans present**, suivie de `title did not finish suspending in time`. | Ouvert. Soupçons : readback CPU dans le chemin de présentation, staging dimensionné en 4K, handshake de suspension déclenché à tort sur changement de mode. À instruire avec l'étape 2. |
| BUG-03 | Attente résiduelle côté thread principal autour de `title+0x569f0`. | À isoler. **Ne pas neutraliser globalement** : les fences D3D12 dépendent aussi des attentes Windows. Classer par type d'objet et par raison d'attente. |
| BUG-04 | Blocages importants aux phases de lancement et de chargement. | Ouvert. Compteurs I/O disque et hard page faults à ajouter avant attribution. |
| BUG-05 | Stabilité longue session non démontrée. | Ouvert. BUG-01 en est un candidat direct. |
| BUG-06 | Règle de sécurité `rtscale` sur passes à cibles mixtes : « rester sur la grille du titre ». Si elle applique un viewport 3840×2160 sur une cible 1920×1080, le rendu est recadré, sans avertissement de la debug layer. | À vérifier. Reformuler : toutes les cibles d'une passe réduites, ou aucune. |

---

## 8. Roadmap ordonnée

L'ordre est fixé par les mesures, pas par l'intuition. **Ne pas réordonner sans nouveau chiffre.**

| Étape | Contenu | Gain attendu | Porte de sortie |
| --- | --- | --- | --- |
| 0 | Contrôle mesuré sur scène fixe + compteur PSO/frame dans le JSON. | Aucun, mais sans lui rien n'est attribuable. | JSON avec métadonnées complètes. |
| 1 | **Plages sales uniquement.** Fusionne « hachage partiel » et « upload unique + pages sales » : le write-watch existe déjà, il n'est pas exploité. Extraire et tester la maths de footprints de la pièce 2. | 116 ms → ~12 ms si les plages sales représentent 10 % du volume ; 345 Mo → ≤ 150 Mo/frame. | Volume et temps mesurés sur le même contrôle. |
| 2 | **Present zéro copie.** Même device D3D12 pour titre et swapchain, ou handle partagé. Blit GPU pour les bandes noires. Zéro `Map`. | −30 à −60 ms ; corrige BUG-02 au passage. | Zéro octet descendant par frame ; session 1080p stable ≥ 10 min, VRAM plate, p99 present < 5 ms. |
| 3 | **Cache PSO/shaders sur disque**, précompilé au chargement, jamais dans une frame. | Suppression des images à 5 231 ms. | PSO créées en frame = 0 en régime établi. |
| 4 | **Réduire les ~52 000 appels** : tables de descripteurs cachées, barrières groupées. Paralléliser seulement ce qui reste. | 704 ms ne descend pas sous ~58 ms par la seule parallélisation. | Histogramme des appels par API avant/après. |
| 5 | **Render scale coordonné** (pièces 1 et 2). | Conditionnel. | **Ne s'engage que si le contrôle prouve que le temps carte est majoritairement du pixel.** |
| 18 | **Traduction des natifs GFX10 vers DXIL sur `HostProfile`** — le chantier numéroté #18 (§6.1 quater, §6.1 septies), sans ligne dans ce tableau avant aujourd'hui. Détail : §8.3. | **Conditionnel**, suspendu au croisement bloc↔draw. | Zéro refus `E_INVALIDARG` lié aux vagues sur le contrôle ; un même bloc source donnant un bytecode cohérent sous profil 32 et profil 64 simulés. |
| 19 | **Notre copie de pages, jugée en scène posée** (tâches #25, #26, #28 ; §6.2 nonagesimus quartus decimus) : le regroupement en plages est **fait, testé, mesuré gagnant et adopté** — paire 360 s r41a/r41b sur 218,9 s de scène posée. Porte #2 (sauter ce qui est déjà juste) **fermée sur mesure**. **La cible a bougé** : en scène tenue (≥ 4 000 draws), le remappage tombe à 21,4 ms sur 326,1 ms d'image et **le temps carte des listes traduites (210,3 ms dans 210 listes, dont **128,1 ms dans 12 listes et 10 de compute**) tient l'image** ; la porte #3 (démontage hors du fil de soumission) reste ouverte mais **bornée** à ce reste, et l'arène copiée derrière elle. | Frame de fenêtre **328,2 contre 409,1 ms** (−80,9), `remapping:` **156 appels / 59,6 ms contre 304 / 115,8** ; bande 4 000-5 000 (27/15 lectures) **320,1 contre 370,7** avec remapping 16,6 contre 36,4, préparations 150,6 contre 173,7, et cartes presque égales (208,5 contre 215,8). **1,46 vue par appel contre 2,15**. `at_base` et « déjà juste » = **0 en jeu** (19 840 / 45 760 / 50 368 appels, puis 77 504 et 63 872 sur la paire). 88-95 % des appels agrégés précèdent la scène. | `remapping:` de la ligne de frame + compteurs du compteur, **restreints aux lectures à draws > 2 000** (`sdk/Tools/perf/remap-phases.py`, découpage par bande avec `band-compare`), sur deux courses appariées ≥ 300 s avec la même recette de touches et des clones de sauvegarde identiques ; zéro lecture en place refusée, zéro « a page mapping failed ». **Une bande en désaccord est écrite, pas effacée** (3 000-4 000 : 1 lecture contre 4). |


**Porte de sortie globale :** même contrôle après chaque étape. On s'arrête dès que la frame
passe sous 33,3 ms. Il n'est pas nécessaire d'aller au bout des cinq étapes.

### 8.1 Pièges identifiés sur l'étape 1

1. **Ne jamais hacher le heap d'upload.** Un `D3D12_HEAP_TYPE_UPLOAD` est write-combined :
   les lectures y sont effondrées d'un ordre de grandeur ou plus. Compatible avec les
   2,4 Go/s effectifs mesurés. Hacher la source en RAM cacheable, ou fusionner hachage et
   copie en une seule passe.
2. **Questionner l'utilité du hachage.** Le write-watch dit déjà quelles pages ont changé.
   Si le blake3 sert de clé de dédup ou de cache, la clé peut être `(id ressource, génération)`
   et le hachage de contenu disparaît. Ne pas optimiser un calcul supprimable.
3. **Alignement des formats compressés.** Une page sale de 4 Ko ne tombe pas sur une
   frontière de bloc 4×4 en BC1–BC7. Copies partielles alignées bloc, row pitch et depth pitch
   recalculés. **C'est la maths de la pièce 2** : elle n'est pas seulement nécessaire au render
   scale, elle est un prérequis des uploads partiels. L'extraire en utilitaire partagé testé,
   ne pas la mettre en attente.

### 8.2 État du render scale

État actuel du code (27/11/2026) : `GTA6_RT_SCALE=1` par défaut, donc aucune cible éligible
n'est réduite sans variable ou plafond explicite. La paire présentée 3840×2160 conserve sa
taille. Les six tests de `rtscale` et les tests des maths de grille passent.

**Pièce 2 branchée :** `list.rs::copy_texture_region` recalcule la boîte depuis la ressource
hôte (`grid::copy_box`) et le read-back utilise le pitch de la texture hôte
(`grid::row_pitch`). Les copies entre grilles différentes sont bornées à la région commune.
Cela corrige les chemins de copie connus ; ce n'est pas une preuve d'exactitude visuelle des
facteurs supérieurs à `1`.

**Dispatch :** `GTA6_DISPATCH_SCALE_REPORT=1` recense les grilles UAV liées et les tailles de
groupes. Ce rapport est descriptif : il ne divise jamais un dispatch, car le shader peut
calculer ses coordonnées sur la grille du titre.

**Porte de validation en jeu :** dimensions internes 3840×2160 avec le facteur `1`, absence de
refus de pipeline, capture visuelle et mesure de frame. Un run froid de traduction ou un
swap chain 4K ne suffit pas. La réduction opt-in reste non validée : le run historique du
26/11 à `0,5` avait produit une commande invalide avant d'atteindre le monde.

### 8.3 L'étape 18 : un traducteur, pas deux backends

**Double numérotation, à garder en tête.** Les étapes 0 à 5 du tableau ci-dessus sont le chantier
performance hôte. « #18 » est le numéro du chantier de traduction native tel qu'il est nommé au §6.1 quater
(« la prémisse #18 tient ») et à la fin du §6.1 septies. Ce sont deux listes différentes ; la ligne 18 du
tableau ne remplace aucune des étapes 0 à 5.

**Prérequis bloquant.** La passe de diagnostic du §6.1 sexies doit livrer le dump brut de la description :
seul lui sait lier un bloc à un draw. Sans ce croisement, la part réelle des 20 807 programmes dans les
327 draws jetés par frame reste inconnue, et le §6.1 septies a déjà rendu son verdict : c'est ce chiffre qui
dira si #18 vaut des semaines ou ne mérite pas d'être commencé. **Règle de priorité posée ici :** si la
catégorie A — cross-lane cher, 27,0 % de l'échantillon de 400 blocs — dépasse 10 % des draws critiques, #18
passe avant les optimisations hôtes restantes ; sinon il reste secondaire. **Ce 10 % est une règle de
décision, pas une mesure.**

**Architecture retenue.** Un profil, pas un backend par fabricant. La sortie est unique : du DXIL émis en
SM 6.6 (`emit/mod.rs:1`-4), l'hôte répondant 6.7 (§6.1 quater). Le module `Shader` porte **11 mentions de
NVIDIA, dont une seule branche réelle** (`lower.rs:1381`, un hôte à 32 voies qui refuse `WaveSize(64)`) — les
10 autres sont des commentaires. Dupliquer l'émission pour cette branche, c'est dupliquer les 26 322 lignes
de `emit/` (28 632 avec `emit/bitcode/`) dont **12 155 pour `lower.rs` seul**. Le découpage retenu est donc :

1. `sdk/Engine/Modules/Shader/src/host_profile.rs` (nouveau) centralise les capacités : `max_wave_lanes`
   (déjà lu `host.rs:742`), `f16_rounding` (déjà `lower.rs:1089`), et les hypothèses aujourd'hui écrites en
   commentaires dans `emit/lower.rs` — vagues ≤ 32 voies (`:1381`), `f32tof16` vers zéro (`:1079`, `:3540`),
   `fcmp uno` non replié sous fast-math (`:3612`, `:3644`), indices de voies non consécutifs (`:3803`),
   conversions vers une vue structurée qui renvoient zéro (`:10535`).
2. `emit/mod.rs` et `emit/lower.rs` consultent ce profil ; les branches ad-hoc (`lower.rs:1390`,
   `emit/mod.rs:377`, `emit/mod.rs:593`) y sont absorbées.
3. `gfx10/` n'est pas touché (3 428 lignes : `mod.rs` 496, `opcodes.rs` 1 333, `fields.rs` 815,
   `sp3.rs` 784) — c'est le côté source, l'axe de variabilité est du côté hôte.

**Ce qui existe déjà pour la validation hors ligne.** `TEST_HOST_WAVE` (`lower.rs:1136`) et
`TEST_F16_NEAREST` (`lower.rs:1085`) fixent le profil par thread en test, et la clé de compilation inclut déjà
la vague hôte (`emit/mod.rs:219`). Rejouer les mêmes blocs source sous un profil AMD simulé à 64 voies ne
demande donc aucune infrastructure nouvelle.

**Porte de sortie.** Sur le contrôle du §5.4 : zéro refus `E_INVALIDARG` lié aux vagues (les sept compute
nommés par l'`ID3D12InfoQueue` au §6.1 quater et §6.1 bis), et un même bloc source produisant un bytecode
cohérent sous profil 32 et profil 64.

**Non mesuré :** le croisement bloc↔draw ; l'exactitude de l'émulation cross-lane en session de jeu ;
`GTA6_F16_NEAREST` jamais joué ; et le dépôt ne contient **aucune image de référence** pour comparer un rendu
(audit nettoyage du 26 nov.).

---

## 9. Compiler et vérifier

Depuis la racine du dossier :

```powershell
.\sdk\Tools\Build\build-for-install.ps1
.\sdk\Tools\Build\package.ps1 -Configuration release
.\sdk\Tools\Build\package.ps1 -VerifyOnly
.\sdk\Tools\Build\test-apply-icon.ps1
```

`build-for-install.ps1` compile le moteur release et prépare le paquet sans l'écraser.
`package.ps1` vérifie d'abord les quatre artefacts, puis publie les fichiers gérés de façon
transactionnelle et conserve l'ancienne version dans `sdk\Build\publication-backups`.

Tests, par périmètre :

```powershell
# Crate principal seul
cd sdk\Engine
cargo test -p gta6 --locked --offline

# Workspace avec diagnostics — périmètre du commit 6050866
cargo test --features diagnostics

# Portes de style et de lint
cargo fmt --all -- --check
cargo clippy --all-targets --features diagnostics -- -D warnings
```

| Périmètre | Résultat | Date / commit |
| --- | --- | --- |
| `cargo test --features diagnostics` | 226 verts, 0 échec, 6 ignorés | 26 nov. 2026, commit 6050866 |
| `cargo test --release --features diagnostics --workspace -- --test-threads=1 --skip queue2::tests::warp` | **727 verts, 0 échec, 13 ignorés** sur 23 suites, sortie 0 (dont le nouveau test `draw::tests::windows_are_on_unless_the_environment_names_zero`) | 29 nov. 2026, fenêtres passées par défaut |
| `cargo clippy --workspace --all-targets --features diagnostics -- -D warnings` | 0 avertissement, sortie 0 | 29 nov. 2026, mêmes sources que les 727 tests |
| `cargo fmt --all -- --check` | 0 différence, sortie 0 | 29 nov. 2026, idem |
| Crate principal | 2 tests verts | livraison du correctif DPI |
| Présentation sur WARP isolée | 8 tests verts | idem |
| Graphique GPU réel en parallèle | 204 tests verts | idem |
| Graphique WARP en série | suite complète verte | idem |
| Plateforme | 127 tests verts, **rejoués** — dont le contrôle positif de la sonde (`a_remapping_of_the_same_pages_is_recognised`) et le groupage de notre copie (`an_aliased_range_of_consecutive_pages_is_one_view`) | 29 nov. 2026 |

---

## 10. État du paquet publié

Vérification du 26 novembre 2026.

> **Le binaire publié ne reflète pas le source courant.** Le `GTA6.exe` livré est un build
> antérieur au commit 6050866. Le module `rtscale` existe dans le dépôt, il n'est pas compilé
> dans ce binaire. Commit du build publié : `À COMPLÉTER`.

- `GTA6.exe` : SHA-256 `d3eaaa0fa8e260c5fb65ecea6ba598ddb7459ce95190058bd741f24b50a6f88e`
- Sous-système PE : `2` (application graphique Windows)
- Icône incorporée : SHA-256 `999ef27eb71fab2b4dfc743e1aaa686069179d740f0aead08881298e5abbae5e`
- Manifeste : quatre artefacts vérifiés, x64, tailles et empreintes contrôlées
- Plein écran : fenêtre popup en premier plan sur `0,0 → 3440,1440`, client `3440×1440`,
  couverture exacte du moniteur, aucune minimisation, conscience DPI Per-Monitor V2 (`2`)
- Ratio 16:9 : capture physique `3440×1440`, exactement 440 colonnes noires à gauche et
  440 à droite, image centrale de `2560×1440`. Sonde : `verified: true`
- Aucune fenêtre visible de `cmd`, PowerShell ou `conhost` après lancement direct
- Empreinte des réglages avant/après la sonde physique :
  `558c63ca0073281e52487c52238be017ced26837d62e49f896f00acf537a4d22`, inchangée.
  **Cette empreinte est antérieure à la modification des réglages du 26 nov. 15:18 (§6.7).**
- Artefacts : `cache\perf-test\aspect-runtime-probe-20261125.json` et
  `cache\perf-test\aspect-runtime-3440x1440-20261125.png`
- Revue indépendante du correctif DPI et du calcul du viewport : verdict `PASS`, aucun
  blocage dans le périmètre relu. Relecteur, périmètre exact et date : `À COMPLÉTER`

---

## 11. Dette de validation

| Élément | Nature | Ouvert depuis |
| --- | --- | --- |
| Suite plateforme rejouée : 127 verts dans les 725 du 29 nov. — ferme la dette « 109 tests non rejoués sur le correctif DPI » | couverte | ouverte 26 nov. 2026, refermée 29 nov. 2026 |
| Binaire publié ≠ commit source | traçabilité | 26 nov. 2026 |
| Artefacts de sonde nommés `20261125`, vérification datée du 26 | date de run vs date de vérification à expliciter, ou renommer | 26 nov. 2026 |
| Contrôle JSON sans empreinte de réglages, hash binaire ni id de scène | comparabilité | 26 nov. 2026 |
| Compteur PSO/frame absent | attribuabilité de l'étape 3 | 26 nov. 2026 |
| Compteurs I/O disque et hard page faults absents | attribuabilité de BUG-04 | 26 nov. 2026 |
| RAM totale non relevée | risque de paging non écarté | 26 nov. 2026 |
| Scène et flags du profil 132,8 FPS non documentés | mesure non reproductible | 26 nov. 2026 |
| Revue indépendante sans relecteur, périmètre ni date | non vérifiable | 26 nov. 2026 |
| Attribution « temps carte » sans timestamps GPU confirmés | risque de diagnostic faux | 26 nov. 2026 |
| ~~Zéro image de référence (`cache/readme-validation` sans contenu utile, capture du harness en échec)~~ **clos le 29/11** : trois images en jeu du binaire livré (`sdk/Tools/Build/render-reference/jeu-livre-20261129.*`, commit `1c7948a`) + une capture de cinématique avec fenêtres et vérificateur allumés | le visuel des livrables du 29 est prouvé image par image, mais ces captures sont de la fenêtre présentée en 3440×1440, pas le back buffer 4K | 29 nov. 2026 |
| Étape native du build hors diagnostic en échec (`Tools/Generator/gen_d3d12_stubs.py`) | `Tools/Build/workspace.ps1` injouable ; seule la voie `build-diag.ps1` est prouvée | 29 nov. 2026 |
| ~~Redondance de notre copie de pages : les zéro n'étaient pas séparés « en jeu »~~ **clos le 29/11 au soir** : croisement des horodatages du compteur et des lignes de frame (`sdk/Tools/perf/remap-phases.py`), `at_base` et « déjà juste » restent 0 sur 19 840 / 45 760 / 50 368 appels pris en scène posée | la porte #2 est fermée sur mesure, plus sur agrégat | 29 nov. 2026 |
| Le compteur ne compte les **vues rendues** que par tranche de 64 appels, pas par appelant : le ratio « vues par appel de notre copie » mélange les appels du titre | la paire 360 s r41a/r41b a jugé le regroupement **par binaire** (frame et `remapping:` comparés à bande de draws égale), pas par appelant : le gain est attribué au changement, sa décomposition interne reste mélangée | 29 nov. 2026 |
| La `GTA6.exe` livrée du 29/11 12:26 UTC (`b227a029b5d8b370…`, 8 968 704 octets) a été construite **avant** le regroupement adopté | comblé dans la passe : portes rejouées puis `build-for-install.ps1 -Configuration release`, puis vérification taille + empreinte + chaîne de log sur le poste | 29 nov. 2026 |
| **Aucun chiffre « en jeu » du projet n'avait été pris sur le binaire livré** : `scripted()` (`GTA6_KEYS`) vivait derrière `#[cfg(feature = "diagnostics")]`, et la course de 360 s `20261129-153812-livre-r42-confirme` est restée à l'écran-titre (70 relevés à 13 draws/frame) | comblé par le code (`97ef766` : lecteur lu dans tous les builds, parsing extrait et testé, 128 tests plateforme avec et sans `diagnostics`), release reconstruit `d9d879b2431d03bc0b9c…` (8 989 184 octets) posé à la racine, ancienne copie gardée ; **preuve en jeu rendue** par `20261129-155130-preflight-clefs-livre-r44` (28 relevés ≥ 1 000 draws, 6 336 draws au pic, 279-1 274 ms, cinématique capturée) — **paire 360 s rendue** : `GTA6_INDIRECT_WINDOW` jugé sur ce binaire (**−19,0 %** en bande posée à draws égaux) et **passé allumé par défaut** après vérification sur la carte (800 145 dessins servis d'une fenêtre re-clampés et comparés, **0 désaccord**) | 29 nov. 2026 |
| Le diviseur de cibles est jugé dans le mauvais régime : §6.2 octodecies (÷4 → 5,6 ms, 24,7 µs/record) a été lu où le fil d'envoi CPU bornait l'image, alors que l'image tenue passe 208 ms dans les listes carte | à rejouer en scène posée (draws ≥ 4 000) sur le binaire livré, ÷1 contre ÷2, captures 4K pour la netteté (`cache/perf-test/pair-r45-rtscale-held.ps1`) | 29 nov. 2026 |
| La table du compteur de carte est tronquée (`rows(default)`, `cardmeter.rs:266`) : les lignes imprimées couvrent **128,1 ms sur 210,3**, l'autre moitié du temps carte reste sans nom | élargir avec `GTA6_CARD_METER_ROWS` sur une course posée, puis attribuer les dispatches lourdes au titre ou à nous | 29 nov. 2026 |
| Un pipeline de mesh du titre est refusé par le pilote (`host mesh pipeline refused`, `error=0x80070057`, `shaders=[mesh f5e50eb2108c425b, pixel ce3f0432a08f1d35]`) alors que l'hôte déclare `mesh=true` | de la géométrie absente de l'image : **écart de qualité, pas de performance**. Reproduire la traduction refusée (`pipeline/host.rs:970`) par un test, corriger la cause, ne rien retirer sans accord | 29 nov. 2026 |
| Une course de 170 s ne laisse que 6-22 s de scène posée : les agrégats de ces courses décrivent le menu (draws 3-13 pendant ~110 s) | tout A/B de remappage, de textures ou de préparation doit durer ≥ 300 s avec la recette complète de touches | 29 nov. 2026 |
| **Sur le binaire livré en jeu, jusqu'à 3 685 draws tombés sans pipeline hôte sur une même image** (246-2 540 sur les autres relevés, `0 being made`) alors que 2 890 pipelines sont chargés | ces dessins-là ne sont pas rendus : **écart de qualité chiffré, pas un gain de vitesse**. Nommer les variantes manquantes sur une course posée du release (les compteurs du `framelog` les portent) avant d'ajouter une traduction | 29 nov. 2026 |


**Point de méthode :** aucune étape du roadmap ne doit être livrée sans contrôle avant/après.
Attendre que « la méthode soit complète » pour mesurer garantit qu'aucune pièce ne sera
attribuable.

---

## 12. Maintenance hôte

Gestes manuels, sans code. À mesurer un par un, jamais simultanément.

### 12.1 Overlays — fait le 26 nov., statut `À COMPLÉTER`

Les processus se relancent : les tuer ne sert à rien.

- NVIDIA App → Paramètres → Overlay en jeu → désactivé
- Windows → Paramètres → Jeux → Xbox Game Bar → désactivée
- Windows → Paramètres → Jeux → Captures → enregistrement en arrière-plan → désactivé

### 12.2 Exclusions Defender — requires élévation

Périmètre retenu : les données statiques déjà vérifiées par empreinte et les caches dérivés.
**Pas d'exclusion de processus** : elle exempterait tout ce que `GTA6.exe` ouvre, y compris
les sauvegardes et tout fichier écrit ultérieurement.

```powershell
# PowerShell administrateur
Add-MpPreference -ExclusionPath 'D:\Grand Theft Auto VI\content\Game'
Add-MpPreference -ExclusionPath 'D:\Grand Theft Auto VI\cache'
```

Effet : la protection temps réel est désactivée sur ces deux arbres. À valider en
connaissance de cause.

Mesure : contrôle → exclusion → contrôle. Si le delta est nul, retirer :

```powershell
Remove-MpPreference -ExclusionPath 'D:\Grand Theft Auto VI\content\Game'
Remove-MpPreference -ExclusionPath 'D:\Grand Theft Auto VI\cache'
```

---

## 13. Journal

| Date | Événement |
| --- | --- |
| 25 nov. 2026 | Sonde aspect et capture `3440×1440`, artefacts conservés. |
| 26 nov. 2026 | Correctif DPI Per-Monitor V2, vérification du paquet publié, revue viewport `PASS`. |
| 26 nov. 2026 | Relevé PCIe gen3 x16, disques SATA, working set 17 Go, overlays actifs. |
| 26 nov. 2026, 15:18 | Réglages du titre modifiés : `vrsEnabled`, `lodScale`, `ssroSampleCount`. Backup effectué. **Rupture de comparabilité des mesures.** |
| 26 nov. 2026 | Commit 6050866 : module `rtscale`, pièce 1, flag inactif. Binaire non recompilé. |
| 26 nov. 2026 | Identification de la cause textures : granularité texture entière, blake3 + write-watch déjà présents. Mesure 116 ms / ~277 Mo. |
| 26 nov. 2026 | Réordonnancement du roadmap sur les mesures. Render scale rétrogradé en étape conditionnelle. |

---

## 14. Visuel et statut

L'icône et la jaquette proviennent de l'illustration officielle publiée par Rockstar :
[GTA VI — Artwork & Wallpapers](https://www.rockstargames.com/VI/media/artwork-wallpapers).

Projet non affilié à Rockstar Games, sans accord ni licence de leur part. Ces éléments sont
utilisés sans autorisation. Dépôt `StanixF/GTA6-Engine` à maintenir **privé** : aucune donnée
de jeu, aucun binaire construit incorporant l'icône officielle ne doit être publié. Vérifier
la visibilité du dépôt et l'absence d'artefacts binaires dans l'historique git.

Ce document décrit un travail technique d'interopérabilité sur une copie détenue par
l'utilisateur. Il ne constitue pas un avis juridique ; toute diffusion publique du projet
demande une validation par un professionnel.

## Regles de methode

3. **Aucun diagnostic sans relire d'abord les limites connues** (`sdk\Docs\Engine\mangrove-README.md`, §Known limits) : la réponse y est souvent déjà.

### 6.1 quater La passe de diagnostic a parle : c'est le wave lane count

Passe `20261126-160118-diag-infoqueue`, binaire reconstruit `f7a40503e4f0…` (les chiffres de cette passe ne
se comparent pas aux contrôles `78836729d38d` : code différent, couche de debug active, étiquetée diagnostic).
L'`ID3D12InfoQueue` nomme la cause de chacun des sept refus, mot pour mot :

```
D3D12: ID3D12Device::CreateComputeShader: Shader wants wave lane count of 64 but maximum
wave lane count for device is 32. To check for support, check device caps via CheckFeatureSupport().
```

Donc : **le DXIL traduit des sept compute demande des vagues de 64 voies — la taille des consoles GCN/RDNA —
et la RTX 2060 répond 32.** Ce n'est ni le shader model (l'hôte répond **6.7**, `shader_model=103`), ni la
signature de racine, ni un blob vide. La correction est identifiée : demander **wave32** à la traduction
(la contrainte de taille de vague dans les propriétés DXIL / l'options de recompilation), et traiter le cas
des programmes qui **dépendent** vraiment d'une vague de 64 — ces-là devront être réécrits en deux moitiés de
32, et ce sont précisément les opérations cross-lane qui bornent le chantier des slots natifs (§6.1 bis).

Ce que la passe montre aussi, et qui compte pour la methode :

- **Mon lecteur de conteneur se trompe d'offsets.** Le blob sauvegarde (`GTA6_SHADER_SAVE`) commence par
  `DXBC`, digest, puis `1`, **0xd144 (53 572 = la taille réelle)**, `6`, `0x38`, `0x48` : la taille declaree
  est a `0x18`, pas a `0x20`. La ligne `container=…` du refus est donc fausse dans ses champs (version,
  declared, parts) et doit etre re-basee sur le blob reel — le fichier sauvegarde en fournit un, testable.
- **Le recensement des blocs natifs est inexploitable en I'etat** : la heuristique « mot = pointeur, mot
  suivant = longueur » a accepte 105 862 lectures et ecrit 68 269 fichiers dans `cache\diaglocks`
  (`distinct=41 338`). Ces nombres ne sont **pas** un nombre de shaders : ils disent que la description n'a
  pas cette forme. Il faut la lire cote titre (les deux methodes sont appelees avec la meme structure :
  `D3D12.X device version=0x20004`) avant d'en tirer un chiffrage.
- La couche signale aussi, independamment : `CreateDescriptorHeap: NumDescriptors 2 097 152, but the limit for
  shader visible view heaps is 1 000 000` — un tas de descripteurs demande au-dela du plafond de l'hote.

### 6.1 quinquies Ce que la passe de diagnostic a réglé, sans session de plus

**Le wave64 vient du titre, pas de nous.** L'hôte journalise `host wave lanes min=32 max=32` et la couche
prévient déjà l'émission (`gta6_shader::emit::set_host_max_wave`, `host.rs:742`). Les sept shaders refusés
portent donc une **exigence forcée de 64 voies** héritée du DXIL du titre. Le correctif est étroit : ne pas
transmettre une taille de vague forcée que l'hôte ne peut pas tenir — c'est une décision dans l'émission, pas
un réécriture de pipeline.

**L'avertissement du tas de descripteurs est notre propre sonde, pas un refus subi.** `probe_view_limit`
(`descriptor/host.rs:913`) demande délibérément `CBV_SRV_UAV`, **`NumDescriptors = 1 << 21` (2 097 152)**,
`Flags = SHADER_VISIBLE` pour savoir où borne l'hôte ; le runtime avertit (`limit … is 1000000`), la couche
retombe et journalise le choix : `host view heaps hold 1000000 views; view indices are clamped to the null
slot`. Donc : ce n'est pas un diff de deux lignes à corriger, et ce n'est **pas** la cause des 327 draws jetés.
L'exposition réelle est ailleurs et mérite d'être écrite : le tas du titre dépasse de deux fois le plafond de
l'hôte, et **tout ce que le titre lie au-delà du millionième slot devient un descripteur nul** — politique
volontaire, documentée dans le code, mais silencieuse. Un compteur de ces index hors plage est la seule façon
de savoir combien de draws sont concernés.

**Ma conclusion « les blocs ne sont pas de l'ISA » était fausse : je chervais le mauvais ordre d'octets.**
`00 00 81 BF` — soit `s_endpgm` (0xBF810000) lu en **mots inversés** — apparaît dans **20 807 des 68 269
blocs dumpés**, et dans **149 des 149 blocs de 0x180 pointés par le mot 5** de la description. Les mots se
lisent dans les gammes d'opcode GCN : `0xBE…` (SOP2) et `0xBF…` (SOP1), par exemple `0xbfa00003`,
`0xbe8c0309`, `0xbe890380`. Ces blocs sont donc **bien du code précompilé de console**, stocké mots à l'envers
par rapport à x86. La prémisse #18 tient ; c'est ma recherche qui était fausse.

**Le recensement, prudent mais enfin chiffré :** 20 807 blocs programmes ; **9 586 distincts** une fois les
mots qui ressemblent à des adresses masqués (les 758 donnés par « taille + 40 derniers octets » ne sont pas
une identité de programme, c'est un épilogue commun) ; tailles typiques **448, 512, 576, 1408 octets**, soit
110 à 350 instructions ; répartition par méthode du titre : **`0x1c8` = 18 830 blocs, `0x218` = 1 977**.
Conséquence directe sur le chiffrage : **la voie « réimplémenter à la main un petit ensemble » est morte** —
nous sommes sur un millier de programmes distincts au minimum, pas vingt. La voie restante est un traducteur
ISA, et la première vérification utile est maintenant **un seul bloc**, byteswappé, passé dans `llvm-mc`
(famille `gfx1030`) : si la sortie est propre, l'inventaire d'opcodes — donc le drapeau cross-lane — devient
une commande. Tant qu'un bloc n'a pas été validé ainsi, LLVM n'est pas installé.

**Les blocs de 20 octets ne sont pas de l'ISA, comme tu le pensais :** leur contenu est
`xx xx xx xx 03 00 00 00` suivi de zéros — un mot variable, la constante 3, du vide. Ce sont des enregistrements
de passage, pas des tables de données ni du code. Ils ne départagent pas encore le lien **par valeur** du lien
**par référence** : ça reste la question du dump brut de la description.

### 6.1 sexies La passe unique qui reste à jouer (t=0, une session, diagnostic)

1. **Dump brut de la description** : les 128 octets tels quels, au premier appel du `0x1c8` et du `0x218`,
   hexdumpés dans le log — pas de parsing, pas d'heuristique, puisqu'estimer la forme a produit 68 269 fichiers.
2. **Le tas du titre** : journaliser la demande `CreateDescriptorHeap` du titre avec `Type`, `Flags`,
   `NumDescriptors`, plus un compteur des index de vue **hors plage** (ce qui devient null aujourd'hui en silence).
3. **Timestamps GPU** conservés : les requêtes mesurent la carte et survivent à la couche de debug côté CPU.
4. **Compteur de frame absolu** déjà posé (`e5f83bf`) : la prochaine passe dira N et la couverture sans déduire.
5. Un bloc de 0x180 **byteswappé** sauvé pour la vérification `llvm-mc`.

Ni wave32, ni plages sales, ni present zéro copie pendant cette passe.

### 6.1 septies Le recensement natif est jouable, et il est pessimiste

Le paquet LLVM officiel Windows **ne contient pas la cible AMDGPU** (`clang -print-targets` : aarch64, arm,
bpf, nvptx, riscv, wasm, x86 — pas `amdgcn`, pas de `llvm-mc` non plus). `llvm-objdump` refuse un fichier brut.
La lecture des blocs se fait donc sous Linux (WSL, `llvm-mc` Debian 21.1.8, cibles `amdgcn` et `r600`
présentes), et le script est dans le depot : `sdk/Tools/perf/gcn-census.py`.

Resultat sur un echantillon de **200 blocs parmi 20 807** (blocs dumpes contenant la marque de fin de
programme `s_endpgm`), avec `llvm-mc -triple=amdgcn -mcpu=gfx1030 --hex -disassemble` :

- **300 678 instructions decodees, zero avertissement sur les 200 blocs** : ces blocs sont bien du GFX10
  valide, en petit boutien natif (le bloc « mots inverses » ne se desassemble pas — c'etait mon hypothese
  d'endianness, elle est fausse, et le bloc brut est le bon).
- Mnemoniques les plus frequents : `v_mul_f32_e32` (41 206), `v_fmac_f32_e32` (21 063), `v_fma_f32` (15 884),
  `s_waitcnt` (14 193), `v_add_f32_e32` (11 205), `s_code_end`, `v_mov_b32_e32` — ce sont des programmes de
  calcul reels, pas des utilitaires de 20 octets.
- Tri en trois categories, sur **400 blocs** (565 404 instructions, zero avertissement) :

| Categorie | Definition | Blocs | Part |
| --- | --- | --- | --- |
| A cross-lane cher | contient `*_dpp`, `v_permlane*`, `ballot`, `ccrop`, `swapperm` | 108 | **27,0 %** |
| B lecture de voie seule | `v_readfirstlane` / `v_readlane`, rien de plus cher | 179 | **44,8 %** |
| C LDS ou barriere seulement | `ds_*`, `s_barrier`, sans cross-lane | 2 | **0,5 %** |
| D arithmetique et mouvement purs | ni A ni B ni C | 111 | **27,8 %** |

  Detaille en A : `v_mov_b32_dpp` (1 026), `v_subrev_f32_dpp` (523), `v_add_f32_dpp` (391), `v_or_b32_dpp` (112),
  `v_min/v_max_u32_dpp` (76 chacun), `v_permlanex16_b32` (68). En B : `v_readfirstlane_b32` (1 681),
  `v_readlane_b32` (1 165). Les acces LDS et `s_waitcnt` sont sortis du comptage cross-lane : ils ont un
  equivalent natif en HLSL (memoire de groupe, barriere) et ne sont pas un mur.

  Deux reserves de methode : le tri est **presence ou absence** d'une categorie dans le bloc, pas sa densite —
  un seul `v_mov_b32_dpp` classe en A ; et le croisement avec les draws reellement jetes (les 327 par frame)
  **n'est pas faisable hors ligne**, il demande le dump brut de la description, qui lie un bloc a un draw.

  **Ce que ca decide :** mon « 74 % cross-lane » etait faux — il melangeait les acces LDS (legaux et natifs sur
NVIDIA) avec le vrai cross-lane. Le chiffre propre est **27,0 % de blocs avec du cross-lane cher**, 44,8 % ou
le seul operation inter-voies est `readfirstlane`/`readlane` (extraction de valeur uniforme, emulable a bon
marche), et **72,6 % des blocs n'ont aucune operation bloquante**. Le gros du travail est donc un transpileur
mecanique avec une bibliotheque d'intrinseques emules pour le residu DPP/permlane — un chantier d'ingenierie,
pas mois par shader. Reste a connaitre **la part de ces 20 807 programmes qui participe reellement aux draws
jetes** : c'est le croisement que seule la passe de diagnostic (dump brut de la description) peut donner, et
c'est ce qui dira si #18 vaut des semaines ou ne merite pas d'etre commence.

**Implication architecturale.** Le tri ci-dessus borne la difficulté au tier A — 27,0 % des blocs
échantillonnés, `*_dpp`, `v_permlane*`, `ballot` — et le tier C n'est pas un mur : 0,5 % des blocs, et le LDS
a un équivalent HLSL natif (`groupshared`, `diff_tests.rs:214`-`223`). Sur une carte à vagues de 64, ces
opérations inter-voies n'ont pas besoin d'émulation ; sur une carte à 32 — le cas mesuré de la RTX 2060 —
elles tiennent ou non selon que le programme reste dans des moitiés de 32, ce que le code sait déjà faire
(`lower.rs:1025`-`1027`). L'audit de l'existant dit qu'aucune séparation stricte de ce genre n'existe : zéro
`trait` dans `emit/` ni dans `gfx10/`, une variable atomique globale (`HOST_MAX_WAVE`, `lower.rs:1023`) et des
hypothèses de pilote couchées dans des commentaires. **La solution retenue n'est donc pas un backend duplicata
(`nvidia.rs` contre `amd.rs`) mais un profil hôte dynamique** : `HostProfile` injecte la taille de vague et le
comportement d'arrondi dans le lowering, et une seule base de code sert toutes les architectures cibles.
Portée, chemins et porte de sortie au §8.3. **Cette décision structurelle précède l'ouverture officielle du
chantier #18**, qui reste conditionné au croisement ci-dessus.
