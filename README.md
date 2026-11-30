# GTA VI — portage expérimental Xbox Series X vers Windows

**État documenté au 30 novembre 2026.** Ce dépôt contient le moteur, les outils de construction et de mesure, ainsi que les documents du projet. Il ne distribue pas le jeu Xbox.

Le titre démarre, affiche ses menus et rend en jeu. **L'objectif de 15 FPS n'est pas atteint.** La dernière scène tenue valide mesure une médiane de **283,9 ms par image, soit environ 3,5 FPS**, sur la machine de référence. La cible reste **au moins 15 FPS, avec une médiane ≤ 67 ms**, sans baisser `GTA6_RT_SCALE` ni dégrader volontairement l'image.

Il s'agit d'un projet expérimental, non affilié à Rockstar Games, Take-Two ou Microsoft. Il n'est ni un produit officiel ni un jeu terminé.

## 1. Contenu et provenance

Le dépôt public contient :

- le workspace Rust du moteur et le chargeur natif Windows ;
- la traduction des shaders Xbox vers DXIL, les caches de shaders et de pipelines ;
- les shims d'exécution, la gestion de la mémoire vidéo et l'émulation des API du titre ;
- les scripts de build, de contrôle, de profil et de mesure ;
- l'illustration officielle utilisée pour l'icône et des captures de référence du rendu.

Il ne contient **ni `GTA6.exe`, ni `Launcher.exe`, ni exécutable Xbox, ni archives RPF/XVD, ni dossier `content\Game`, ni sauvegardes, ni données de cache**. Les fichiers de jeu nécessaires doivent provenir de la copie Xbox Series X de l'utilisateur. Le projet ne fournit pas de téléchargement du jeu et ne concède aucun droit sur ses assets.

La copie utilisée pour les mesures du 29 novembre contient **119 fichiers pour 224 002 894 190 octets (208,62 Gio)**, dont `game_scarlett_master.exe`. Ce décompte décrit l'installation locale, pas le contenu de Git. Une installation complète demande donc cet espace, auxquels s'ajoutent les caches et les sauvegardes.

La source de jeu retenue est uniquement `content\Game`. Aucun autre repack et aucune donnée de GTA V ne sont intégrés.

## 2. État du moteur

Le moteur charge le titre Xbox sous Windows et traduit son chemin d'exécution vers Direct3D 12 :

- chargement des images PE, imports, exports, TLS et callbacks ;
- traduction DXIL 6.6 avec profilage des capacités de l'hôte et cache sur disque ;
- ressources, descripteurs, vues, copies, uploads/readbacks et synchronisation ;
- préparation des listes de commandes sur plusieurs fils, puis soumission ordonnée ;
- protection et journal des écritures dans la mémoire du titre ;
- entrée clavier, GameInput hôte et Repli XInput ;
- prise en charge du chargeur FidelityFX du titre, sans remplacer le backend Windows par un backend fabricateur.

Le backend effectivement utilisé pour jouer est **D3D12 Windows**. Les outils Vulkan présents dans le runtime natif servent à la recherche et à la validation ; ils ne sont pas le backend du binaire joué. Aucun backend OpenGL ou DX11 n'est proposé.

### 2.1 Ce qui est prouvé

- Le paquet de jeu utilisé charge ses imports sans import manquant.
- Le titre démarre et des scènes de gameplay sont rendues.
- Une sortie **3840×2160** a été observée avec `GTA6_RT_SCALE=1`.
- La capture exacte relit ce que le titre présente : les quatre images produites le 30 novembre par le harnais de porte mesurent **3840×2160 RGBA** — la taille du tampon rendu — quand les captures d'écran des mêmes courses sont en **1920×1080**, taille de la swap chain. Elles sont prises à **offset relatif d'entrée en jeu** (10, 40, 80 et 120 présentations après l'entrée), donc comparables même quand deux courses n'entrent pas en jeu à la même présentation.
- Le lancement direct de `GTA6.exe`, le plein écran, l'icône et l'absence de console visible ont été contrôlés sur l'installation préparée.
- Plusieurs optimisations ont été retenues après une comparaison appariée, sans baisse de qualité observée sur les captures.

### 2.2 Ce qui reste incomplet

- Les performances en jeu restent très loin de 15 FPS.
- **La porte A/A échoue encore.** Sur la paire du 30 novembre — deux courses de 320 s du même binaire, mêmes réglages, même graine de sauvegarde, cache chaud — le titre est entré en jeu à la présentation **2 116** d'un côté et **1 536** de l'autre, soit **580 présentations d'écart**, et les quatre captures prises au même offset relatif donnent des images différentes. Le script d'entrées reste calé sur des numéros de présentation absolus : tant que cette porte ne rend pas un différentiel nul, aucun A/B n'est interprétable.
- **Aucun chiffre de FPS ne vient de l'horloge pilotée.** Les deux courses de la porte, calées sur un pas virtuel de 33 333 µs par présentation, mesurent une médiane autour de **920 ms**, très au-dessus des **283,9 ms** de la référence non pilotée. L'écart n'est pas attribué à une cause unique : le pilotage portait aussi les captures exactes et le recensement des lectures d'horloge.
- Le recensement des lectures d'horloge était allumé partout, y compris dans le release livré, et écrivait **430 377 lignes de journal** pour **4 303 767 714 lectures** comptées sur une course (181,5 Mo de sortie standard d'erreur). Il est devenu optionnel et son prix est chiffré au §6.3.
- Tous les shaders et pipelines du titre ne sont pas encore validés ; certains chemins restent refusés ou non implémentés.
- La fidélité visuelle n'a pas fait l'objet d'une comparaison exhaustive de chaque passe et de chaque scène.
- Des saccades de démarrage et de compilation subsistent. L'enregistrement fourni le 30 novembre confirme aussi un défaut visible en cinématique : **68,43 % des paires d'images consécutives sont identiques**, avec un gel maximal de **3,033 s** ; l'indicateur du jeu descend de 30 à 11 puis 4 FPS. Le début chevauche un préchauffage de shaders qui abandonnait plus d'un millier de dessins par image faute de pipelines, mais l'enregistrement continue après cette course : cela n'explique pas nécessairement toute la vidéo. Une désynchronisation de la logique du scénario n'est pas encore prouvée.
- La classification des manettes hôte et le maintien du clavier pendant une course scriptée sont validés par le préflight r65 : un pad hôte a été accepté et les touches ont quand même fait entrer dans une scène à 2 820 draws, avec deux captures réussies. Ce contrôle ne mesure pas un gain de performance.
- Les nouveaux leviers de préparation parallèle et de retrait groupé des descripteurs sont codés et testés, mais **n'ont aucun A/B gameplay valide**. La paire r66 a été rejetée : scènes différentes dans les captures et nouvelle panne identique du titre des deux côtés.
- La soumission ne clone plus toutes les étapes différées : leur allocation est déplacée puis restaurée, avec les ressources capturées conservées jusqu'au reset et l'ordre original préservé même en cas d'unwinding. Les tests passent ; aucun gain de frame n'a encore été mesuré.
- Les upload buffers one-shot sont réutilisés après la fin des soumissions de leur liste, uniquement à taille exacte et avec 128 Mio maximum gardés inactifs. Le compteur de reprises est visible dans la ligne mémoire ; aucun A/B gameplay valide ne montre encore de gain.
- Le correctif du 30 novembre n'est pas dans le `GTA6.exe` actuellement joué à la racine de l'installation de développement. Il en va de même pour les deux changements du module d'horloge (recensement optionnel et horloge pilotée) : ils sont dans le dépôt et dans le binaire de diagnostic mesuré, **pas encore dans le jeu livré**.

## 3. Construire

### 3.1 Prérequis

- Windows 11 x64 testé ; Windows 10 demande un runtime D3D12 à jour et reste à valider ;
- un CPU compatible AVX2 et un adaptateur D3D12 prenant en charge le modèle de shaders 6.6 et les mesh shaders pour le monde ;
- Rust et Cargo. Le dépôt fixe Rust **1.98.1** dans `sdk/rust-toolchain.toml` et `sdk/Engine/rust-toolchain.toml` ; le plancher déclaré du workspace est **1.88** ;
- Visual Studio 2022 avec les outils C++ x64 pour le launcher et le runtime natif ;
- le SDK Vulkan uniquement pour les outils natifs Vulkan optionnels ;
- Python 3 pour certains outils de traduction et de validation.

La machine de référence utilise un Ryzen 5 3600, 64 Go de RAM et une RTX 2060 12 Go. Ce n'est pas une configuration minimale garantie : le titre consomme beaucoup de mémoire et les mesures ne sont pas encore extrapolables à d'autres GPU.

### 3.2 Moteur Rust seul

Un clone du dépôt suffit pour compiler et tester le moteur, sans fichier de jeu :

```powershell
cd sdk/Engine
cargo build --locked -p gta6 --release
cargo build --locked --profile diag --features diagnostics -p gta6
```

La configuration Cargo du moteur place les sorties dans `sdk/Build/rust` :

- `release/GTA6.exe` pour le build normal ;
- `diag/GTA6.exe` pour le build de diagnostic.

La feature `diagnostics` ajoute les journaux de frames, les commutateurs de profilage, les captures et les touches scriptées. Une compilation réussie ne prouve pas, à elle seule, que le jeu démarre : il faut le paquet du titre et un lancement réel.

Tests et contrôles ciblés :

```powershell
cargo test --locked -p gta6-graphics -p gta6-platform
cargo clippy --locked -p gta6 --features diagnostics -- -D warnings
cargo check --locked -p gta6 --release
```

Les tests graphiques peuvent utiliser Windows WARP. Ils sont exécutés sérialément dans l'outillage du projet, car leur parallélisation a déjà provoqué des plantages intermittents de WARP.

### 3.3 Runtime natif et launcher

```powershell
powershell -ExecutionPolicy Bypass -File sdk/Tools/Build/build_runtime.ps1
```

Le script écrit les artefacts natifs dans `sdk/Build/native/release`, notamment `Launcher.exe`, `GTA6Runtime.exe` et `GTA6TLS.dll`, ainsi que les tests natifs. Il utilise CMake/Ninja fourni avec Visual Studio lorsqu'ils sont disponibles, sinon `cl.exe`.

Le runtime natif possède aussi une [documentation dédiée](sdk/Engine/Runtime/README.md). Certains passages de ce document décrivent un état antérieur du projet ; pour l'état du moteur jouable, utiliser le présent README et le journal de session.

### 3.4 Préparer une installation

Après les builds Rust et natif, le script de package peut préparer les exécutables, les licences et leur manifeste sans toucher au jeu déjà installé :

```powershell
powershell -ExecutionPolicy Bypass -File sdk/Tools/Build/package.ps1 -NoPublish
```

Le résultat est dans `sdk/Build/package/release`. Le script vérifie le format PE x64, les tailles, les empreintes SHA-256, l'icône et la liste fermée des fichiers.

`build-for-install.ps1` est un raccourci pour **l'installation de développement déjà préparée** : il compile le moteur, puis attend `Launcher.exe` et les licences à la racine du workspace. Ce n'est pas une construction complète en un clic pour un clone neuf. Pour un clone neuf, construire séparément le moteur et le runtime natif, puis utiliser `package.ps1 -NoPublish`.

Aucune release binaire n'est publiée par ce dépôt. Les commandes de publication sans `-NoPublish` remplacent les artefacts gérés à la racine du workspace et ne doivent être utilisées que volontairement.

## 4. Lancer le jeu

Une fois le moteur et le paquet Xbox disponibles, `GTA6.exe` lance le jeu sans argument. Le dossier du paquet peut être fourni explicitement :

```powershell
$env:GTA6_GAME_DIR = 'chemin\vers\content\Game'
$env:GTA6_CACHE_DIR = 'chemin\vers\cache'
$env:GTA6_DATA_DIR = 'chemin\vers\sauvegardes'
.\sdk\Build\rust\release\GTA6.exe
```

Sans variable explicite, le moteur cherche `cfg\GTA6.toml` à côté de l'exécutable, puis `content\Game` à côté de lui. Les variables d'environnement ont la priorité sur le fichier. Le modèle de configuration est [sdk/Engine/GTA6.example.toml](sdk/Engine/GTA6.example.toml).

Si les dossiers `cache` et `saves` existent à côté de `GTA6.exe`, ils sont utilisés individuellement. Sinon, le repli est :

- `%LOCALAPPDATA%\GTA6\cache` pour les caches ;
- `%LOCALAPPDATA%\GTA6\data` pour les sauvegardes.

Le cache contient des données dérivées ; il peut être supprimé pour forcer une reconstruction, au prix d'un nouveau temps de compilation. Les sauvegardes ne sont pas un cache et doivent être conservées.

`Launcher.exe` sert à compiler, choisir le paquet source, préparer une installation, écrire sa configuration, créer son raccourci et effectuer la maintenance. **Le launcher ne lance pas le jeu.** Le raccourci de jeu cible directement `GTA6.exe`.

## 5. Configuration et diagnostic

Le plein écran est le défaut. `GTA6_FULLSCREEN=0` ouvre une fenêtre de diagnostic. Les valeurs posées par `apply_play_defaults` ne remplacent pas une variable déjà définie par l'utilisateur.

### 5.1 Chemins et affichage

| Variable | Effet |
| --- | --- |
| `GTA6_GAME_DIR` | Dossier contenant `game_scarlett_master.exe`. |
| `GTA6_CONFIG` | Chemin explicite du fichier TOML. |
| `GTA6_CACHE_DIR` | Dossier des shaders, pipelines et autres caches dérivés. |
| `GTA6_DATA_DIR` | Dossier des réglages et sauvegardes du titre. |
| `GTA6_FULLSCREEN` | `1` par défaut ; `0` pour une fenêtre. |
| `GTA6_RT_SCALE` | `1` conserve la grille des grandes cibles RT. `2` réduit ces cibles et les viewports/rectangles associés. Ce n'est pas une réduction de la sortie finale. |
| `GTA6_RENDER_SCALE` | Réécrit le plancher de résolution dynamique du titre. Ce levier est mesuré perdant et reste éteint. |

`GTA6_RT_SCALE=1` est le défaut de qualité retenu. Le titre demande et reçoit des cibles 4K, mais une fenêtre demandée en 3840×2160 ne prouve pas une présentation physique 4K : le mode du moniteur et la taille de la swap chain restent à vérifier séparément. Chaque passe interne n'a pas encore été auditée en 4K et aucun pixel n'est déclaré identique au titre Xbox.

### 5.2 Optimisations et leviers de mesure

| Variable | État au 30 novembre |
| --- | --- |
| `GTA6_INDIRECT_WINDOW` | **Activé par défaut après mesure.** Fenêtre d'indirect appariée : 357,3 → 289,4 ms, draws et jets égaux ; 800 145 draws servis par la fenêtre vérifiés sans désaccord. |
| `GTA6_TEX_TURN` | **Activé par défaut après mesure.** Préparation 169,2 → 111,4 ms dans la comparaison appariée ; frame 286,7 → 279,3 ms. Une course de défaut ultérieure a mesuré 282,2 ms. |
| `GTA6_SHADER_OPT` | `0` par défaut. Le candidat gameplay est `47` (`DEAD`, `FOLD`, `REUSE`, `FACTS`, `FIRST`), pas encore adopté. Le jeu complet `63` avait réduit le DXIL du compute dominant de 20 096 à 13 976 octets (−30,5 %) et de 309 à 234 appels, avec les deux atomics, trois écritures UAV et l'opération de vague conservés. `LOADS` reste exclu du candidat : réutiliser une lecture UAV peut changer le résultat si un autre thread écrit entre les deux lectures. Validation D3D12 du shader dominant en `47` réussie. Le corpus complet donne 1 130 shaders valides sur 1 133 avec les trois mêmes erreurs de signature en `0`, `47` et `63` ; 11 tests ciblés passent, dont 400 programmes aléatoires comparés avant/après. Aucun gain gameplay mesuré ; les tests différentiels de rendu ont été ignorés faute de compilateur Xbox. |
| `GTA6_JOURNAL_SHARED` | **Activé par défaut après mesure.** Frame appariée 326,70 → 312,05 ms, soit −4,49 %. `0` rétablit le verrou exclusif. |
| `GTA6_ASK_ONCE` | **Activé par défaut.** Une demande write-watch couvre les plages de la soumission ; `0` rétablit les demandes par plage. |
| `GTA6_FILL_PARALLEL` | **Codé et testé, désactivé.** Parallélise seulement des fills locaux consécutifs, après refus des alias de destination et destination/source. r66 confirme l'exécution (environ 18 groupes, 171 fills, 0,8 Mo et 0,74-0,89 ms par image), mais pas un gain : scènes différentes et panne du titre des deux côtés. |
| `GTA6_JOURNAL_WROTE_FAST` | **Codé et testé, désactivé.** Évite le verrou du journal pour une copie vers la mémoire du titre quand aucune demande ne se tient. Nécessite `GTA6_ASK_ONCE=1`. Aucun gain gameplay mesuré. |
| `GTA6_DESCRIPTOR_BATCH` | **Codé et testé, désactivé.** Fusionne les plages d'un même heap et rend tous ses retours sous un seul verrou d'allocateur, même si les heaps s'entrelacent dans une liste. L'instant de réutilisation des slots ne change pas. Aucun A/B gameplay valide. |
| `GTA6_UPLOAD_POOL` | **Activé par défaut après tests de durée de vie.** Reprend les upload buffers one-shot à taille exacte après la fin GPU de leur liste ; 128 Mio maximum restent inactifs. `0` rétablit create/map/drop pour l'A/B. Aucun gain gameplay mesuré. |
| `GTA6_SPREAD`, `GTA6_BIND_JUMP` | Leviers de préparation encore à juger séparément. Leur gain n'est pas établi. |
| `GTA6_COPY_PLAIN=1` | **Mesuré perdant et laissé éteint** dans la dernière paire : 308,50 → 316,55 ms. |
| `GTA6_COPY_CHUNK=1` | **Codé et testé, désactivé, non encore mesuré en gameplay.** Essaie des copies alignées de 64 Kio dans le processus et ne passe par le repli noyau que pour une pièce qui échoue. Le test de reprise après un trou, clippy, 265 tests graphiques et la compilation release passent. Le compteur d'exécution est enregistré par le harnais. Le préflight r74 a échoué avant tout A/B : 808 draws maximum, jusqu'à 2 979 dessins perdus et environ 2 000 pipelines en attente ; aucun verdict de gain. |
| `GTA6_RT_SCALE=2` | **Non retenu.** 310,8 → 239,4 ms, mais perte du grillage fin et des mèches. Le défaut reste `1`. |
| `GTA6_RENDER_SCALE=0.5` | **Mesuré perdant.** La grille baisse, mais la frame monte de 262,4 à 500,8 ms. |
| `GTA6_XMEM_METER=1` | Instrumentation du remappage de mémoire, sans modifier le rendu. |
| `GTA6_HOST_REAL` | `Auto` par défaut ; `1` force GameInput/Repli XInput réel, `0` refuse ce chemin. La détection automatique reste préférable. |
| `GTA6_KEYS` | Touches scriptées des builds de diagnostic : `<secondes>:<touche>[:<maintien>],...`. Exemple : `150:Enter,180:W:2`. Ce n'est pas une garantie d'atteindre une scène donnée. |
| `GTA6_CLOCK_CENSUS` | **`0` par défaut depuis le 30 novembre.** `1` compte les lectures des dix portes d'horloge du titre et écrit une ligne de journal toutes les 10 000 lectures. Le comptage coûtait à la course entre 0,4 % et 42 % de son temps de processeur selon la contention (§6.3) ; le release le payait sans jamais lire le journal. |
| `GTA6_CLOCK_STEP` | Pas virtuel en microsecondes par présentation (la porte A/A utilise `33333`). La grille est ancrée sur l'entrée en jeu détectée. Sert à rendre deux courses comparables, **pas** à gagner des FPS : aucune image gagnée n'a été mesurée avec. |
| `GTA6_CLOCK_WALL` | `0` rend les portes calendaires (`GetSystemTime`, `GetLocalTime`, heures système) à l'heure réelle de la machine, l'horloge de performance restant pilotée. |
| `GTA6_CAPTURE_RELATIVE`, `GTA6_CAPTURE_ENTRY_DRAWS` | Capture exacte calée sur l'entrée en jeu détectée (seuil de dessins, `1500` pour la porte) plutôt que sur un compteur absolu de présentations. C'est ce qui a permis de comparer les offsets 10/40/80/120 entre deux courses entrées à 580 présentations d'écart. |

Les gains de ces lignes viennent de courses différentes. **Ils ne doivent pas être additionnés** pour estimer la frame actuelle.

Les barrières enhanced du titre deviennent des barrières UAV globales, mais leur coût direct mesuré dans la fin de r24 n'est que de **0,73 ms par image** pour les listes sans pipeline ; les supprimer pour gagner du temps n'est pas un correctif admissible. Le constructeur BVH du titre reste désactivé : r24 refuse des centaines de ses dispatchs par image, tandis que les programmes de ray tracing continuent de parcourir des structures non construites. C'est une limite de correction et de stabilité, pas un interrupteur de performance.

### 5.3 Profilage

Avec un build `diagnostics`, les principaux réglages sont :

- `GTA6_PROFILE=1` et `GTA6_PROFILE_OUT` pour le profil CPU ;
- `GTA6_PROFILE_AFTER`, `GTA6_PROFILE_FOR`, `GTA6_PROFILE_EVERY`, `GTA6_PROFILE_HZ` pour borner et échantillonner la mesure ;
- `GTA6_FRAME_LOG=1` pour les relevés de frame ;
- `GTA6_NO_FPS_LIMIT=1` pour mesurer le plafond sans réécrire les réglages du titre.

Les compteurs de copies, textures, readbacks, remplissage parallèle, retrait des descripteurs et reprises d'uploads sont émis par le build de diagnostic. `RecordNs` est cumulé entre fils : ce n'est pas un temps mural unique.

Les compteurs encore manquants sont notamment les PSO créées par frame, les I/O disque et les défauts de page durs par frame.

## 6. Performances

### 6.1 Dernière référence valide

Course tenue du 29 novembre, dite **r59**, sur RTX 2060. C'est une référence de frame en scène soutenue, **pas une preuve de sortie physique 4K** : la source présentée au presenteur était 3840×2160, mais la fenêtre et la swap chain ont été ajustées à 1920×1080, le mode rapporté au titre était 1920×1080 et les deux captures font 1920×1080.

| Mesure | Valeur médiane |
| --- | --- |
| Frame | **283,9 ms** |
| Fréquence correspondante | **≈ 3,5 FPS** |
| Préparation | 125,8 ms |
| Cartes | 118,4 ms |
| Copies | 112,3 ms pour 122,1 Mo |
| Textures | 19,3 ms pour 27,3 Mo |
| Copy-back | 73,6 ms pour 76,8 Mo |
| Draws | 4 975 par frame |
| Périmètre | 30 relevés tenus, 2 captures |

Ces valeurs ne décrivent pas le correctif du 30 novembre, qui n'a pas encore été mesuré en jeu. Elles ne sont pas une promesse de performance sur une autre machine. La prochaine comparaison de shaders impose `GTA6_DISPLAY_MODE=3840x2160` des deux côtés et une porte de scène soutenue ; la taille physique de présentation restera contrôlée séparément.

Le coût restant se partage entre préparation CPU, listes GPU dominantes, mouvements de mémoire et attentes. Le chevauchement CPU/GPU existe déjà ; la frame n'est pas simplement la somme des lignes du tableau. Le travail actuel porte surtout sur la préparation ordonnée et la réduction du trafic mémoire, pas sur le volume brut du bus PCIe.

### 6.2 Résultats déjà clos

- Le plancher de résolution dynamique du titre (`GTA6_RENDER_SCALE`) n'est pas un levier gagnant sur cette machine.
- `GTA6_RT_SCALE=2` améliore la frame mais dégrade visiblement la géométrie fine et les cheveux ; il n'est pas retenu.
- `GTA6_WIDE_REFRESH`, `GTA6_FLUSH_OVERLAP` et `GTA6_REFRESH_ONCE` n'ont pas apporté de gain de frame reproductible et ne sont plus à rouvrir tels quels.
- Une réduction du nombre de rafraîchissements redemandés a été observée dans l'anatomie, mais les leviers testés n'ont pas donné de gain total utile.
- Les optimisations de copies et de présentation ne peuvent pas, seules, combler l'écart entre 283,9 ms et 67 ms.

### 6.3 Le prix d'une lecture d'horloge (mesuré le 30 novembre)

Jusqu'au 30 novembre, chacune des dix portes d'horloge comptait ses lectures et écrivait une ligne de journal toutes les 10 000. Aucun build n'y échappait, **pas même le release livré**, qui payait ce prix sans jamais lire le journal. Avant de couper, le prix a été mesuré avec le banc ignoré `the_price_of_one_clock_read` (profil `diag`, même machine, rejoué trois fois).

L'unité est la course réelle, pas la nanoseconde isolée. Les deux courses de la porte A/A du 30 novembre ont compté **3 684 296 787** et **4 303 767 714** lectures, dont **99,9999 %** par une seule porte (`QueryPerformanceCounter` ; les neuf autres cumulent de 0 à 1 572 lectures), et ont consommé **1 897,8** puis **2 027,0 secondes de processeur** relevées par le harnais.

| Forme mesurée | nanosecondes par lecture | secondes de processeur par course | part du budget mesuré |
| --- | --- | --- | --- |
| Porte de Windows seule, un fil | 21,1 – 24,8 | 91 – 105 | 4,5 – 5,2 % |
| Notre porte, recensement **éteint**, un fil | 24,4 – 27,0 | 105 – 116 | 5,2 – 5,7 % |
| Notre porte, recensement **allumé**, un fil | 28,9 – 36,6 | 125 – 158 | 6,2 – 7,8 % |
| **Supplément du comptage, un fil seul** | **+1,9 – +10,2** | **+8 – +44** | **0,4 – 2,2 %** |
| **Supplément au rythme de la course, douze fils (890 ns entre deux lectures)** | **+160 – +198** | **+688 – +850** | **34 – 42 %** |
| Supplément douze fils collés sans pause (pire cas) | +230 – +266 | +990 – +1 145 | 49 – 56 % |

**Le prix du recensement s'étend donc de +8 secondes (0,4 %) à +850 secondes (42 %) par course.** Le plancher est le prix d'un fil seul, sans contention. L'estimation haute est celle du banc calibré sur le rythme réel de la course — 13,4 millions de lectures par seconde de temps mural, ce que reproduisent ses douze fils. **Ce qui départage les deux n'est pas mesuré : combien de fils du titre lisent l'horloge au même instant.** Aucune borne arithmétique ne les départage non plus : le budget de 2 027 secondes ne plafonne que 471 ns par lecture pour *tout* le travail du procédé, la contention forte tient donc dans le budget.

Une correction est appliquée ici même : une première analyse avait conclu que « 4,3 milliards de lectures tenues dans 320 secondes de temps mural » plafonnait le comptage à 74 ns, soit 14 % de la course. **Ce raisonnement était faux** : la course tournait sur ~7 cœurs à la fois, donc un temps mural ne borne pas des secondes de processeur. Le chiffre n'est pas retenu.

Les lignes de journal sont secondaires : les 430 376 lignes d'une course entière demandent **0,9 seconde** pour être bâties et **3,6 secondes** pour être bâties et écrites (105 442 120 octets). Le fichier de journal en pesait 181 454 835 parce que chaque ligne porte aussi l'horodatage, le niveau et la cible.

Conséquence livrée au dépôt : le recensement se demande avec `GTA6_CLOCK_CENSUS=1` et, sans lui, aucun compteur n'est touché sur le chemin chaud. La paire qui tranche entre 0,4 % et 42 % est item 3 du §9 : deux courses appariées avec et sans le commutateur sur le binaire joué. Elle est sans risque sur l'image — compter n'écrit aucun pixel — mais reste soumise à la porte de déterminisme.

Le détail chronologique, les anciennes courses et les mesures invalidées sont conservés dans [gta6-session-state.md](gta6-session-state.md). Le README ne sert pas de registre de toutes les courses.

## 7. Mesurer sans se tromper

L'instrument de référence est [cache/perf-test/run-direct-diag.ps1](cache/perf-test/run-direct-diag.ps1). Il refuse deux sessions `GTA6` simultanées, enregistre `summary.json`, les échantillons, les journaux, l'environnement, les empreintes du binaire et des réglages, l'état de la fenêtre et les captures.

Le script déduit désormais la racine du dépôt de sa propre position et accepte `-GameDir` pour un paquet externe. Exemple de principe :

```powershell
$env:CARGO_TARGET_DIR = Join-Path (Get-Location) 'sdk\Build\rust-diag'
cargo build --locked --profile diag --features diagnostics --manifest-path sdk/Engine/Cargo.toml -p gta6
powershell -ExecutionPolicy Bypass -File cache/perf-test/run-direct-diag.ps1 `
  -Seconds 180 -RequireGameplayAfter 150 -Label preflight -GameDir 'chemin\vers\content\Game' `
  -DataDir 'chemin\vers\sauvegardes'
```

Un préflight est un contrôle d'entrée en jeu, pas une mesure de performance. `-RequireGameplayAfter` surveille les relevés réels et arrête la course à l'échéance si aucun n'atteint `-MinimumDraws` (2 000 par défaut) ; une capture est alors tentée, le verdict est gravé dans `summary.json`, et le script échoue après avoir sauvegardé les preuves. Si le journal redirigé reste temporairement tamponné, un titre de fenêtre qui dépasse déjà ce seuil empêche l'arrêt prématuré ; après la fermeture, le journal complet doit quand même contenir une lecture horodatée qualifiée avant l'échéance, sinon le verdict échoue. Le maximum observé dans le titre est enregistré séparément. Sans cette option, la durée demandée reste inchangée. Avant une course longue, vérifier que la scène est réellement posée et que les relevés dépassent environ **2 000 draws/frame**. Une course restée sur l'écran-titre est invalide, même si elle a duré plusieurs minutes.

Règles d'un A/B :

1. Même binaire, même scène, mêmes réglages, même données de sauvegarde et une seule variable changée.
2. Au moins **300 secondes par côté**, sur une scène tenue.
3. Captures et journal de fenêtre au premier plan.
4. Lire les médianes avec [cache/perf-test/pair-summary.py](cache/perf-test/pair-summary.py).
5. Ne pas compiler ni lancer de test pendant la mesure ; une seule mesure active à la fois.
6. Comparer aussi la qualité. Un gain de frame avec une perte visuelle n'est pas adopté automatiquement.
7. Pour un levier nouveau, vérifier avant la course que le binaire choisi contient bien son commutateur et son compteur ; r68 a été rejetée comme test du pool parce que le diagnostic lancé était l'ancien.

Les JSON doivent conserver l'empreinte des réglages, le hash du binaire mesuré, la scène et la caméra, la date, le commit source, le dictionnaire `environment` et l'issue des captures. Un compteur qui bouge sans scène et environnement identiques n'est pas un résultat d'optimisation.

## 8. Vérification du correctif du 30 novembre

Contrôles rejoués le 30 novembre après la suppression du clone des étapes différées :

| Contrôle | Résultat |
| --- | --- |
| `gta6-graphics` avec diagnostics | 288 réussis, 0 échec, 6 ignorés |
| `gta6-graphics` sans diagnostics | 269 réussis, 0 échec, 5 ignorés |
| `gta6-platform` | 129 réussis, 0 échec |
| Test d'intégration de non-plantation de DLL | 1 réussi |
| Clippy avec diagnostics et avertements refusés | Réussi |
| `cargo check --release` sans diagnostics | Réussi |
| Build du profil diagnostic avec diagnostics | Réussi |
| Garde-fou gameplay du harnais | Syntaxe PowerShell valide ; liste `-CaptureAt '120,145'` vérifiée en deux heures distinctes ; détecteur vérifié sur r67 (34 draws, rejet) et r65 (6 277 draws, acceptation) ; avec un faux moteur, arrêt automatique/capture/FAIL à 2,2 s et PASS sans arrêt prématuré à 2 500 draws. Le 30/11, r68 a prouvé un faux échec de lecture en direct : le journal complet contenait 2 956 draws à 138,856 s. Le verdict relit maintenant l'horodatage des lignes et refuse une lecture postérieure à l'échéance. Le 30/11, r70 a révélé un arrêt prématuré à environ 170 s : la lecture en direct manquait une ligne encore tamponnée, puis la relue après fermeture la retrouvait trop tard. Le titre de fenêtre empêche désormais cet arrêt s'il montre déjà assez de draws ; la décision passe 7 cas hors jeu, dont les seuils 1 999 et 2 000 draws, et le journal complet reste obligatoire. |

Le workspace complet n'a pas été rejoué. Le préflight r65 a confirmé l'entrée en jeu malgré un pad hôte, avec une capture à 2 820 draws ; il ne constitue pas un A/B de performance. La paire r66 a bien activé le parallélisme, mais ses captures montrent des scènes différentes et les deux côtés ont produit une nouvelle panne identique du titre ; ses médianes ne sont donc pas comparables.

Le préflight r67 du 30 novembre a bien exécuté le nouveau binaire pendant 150 secondes avec deux captures réussies, sans nouvelle panne observée. Il est resté sur les écrans de sous-titres puis de luminosité : 28 lectures FPS, mais aucune lecture tenue à 2 000 draws. Il ne valide donc ni l'entrée en gameplay, ni un gain, et son échec d'entrée ne peut pas être attribué au correctif sans preuve. Aucun A/B long de ce lot n'est validé. Le binaire à la racine du jeu n'a pas été reconstruit ni remplacé.

Le préflight **r69** a, lui, exécuté le diagnostic contenant réellement le pool : porte gameplay à **122 s**, maximum **11 200 draws**, une capture de gameplay réussie à 150 s, **435 uploads repris** et aucune nouvelle panne ou erreur D3D12 détectée. Il valide le chemin runtime et le compteur, mais ne mesure pas de gain : ce n'est pas un A/B apparié et la fréquence reste très loin de 15 FPS.

La paire **r70** est rejetée : le garde-fou a tué les deux côtés après environ 171 s et 166 s au lieu des 360 s demandées, les captures de 250 s et 330 s n'ont pas eu lieu, et les deux images disponibles montrent des scènes différentes. Le pool a bien repris **180 uploads** côté activé contre **0** côté désactivé, sans nouveau motif fatal, mais les seules deux lectures tenues par côté ne permettent aucun verdict de gain ou de régression. La correction du garde-fou est testée hors jeu.

La paire **r71** a, elle, duré **372,3 s et 370,6 s**, avec les trois captures réussies, la porte gameplay PASS et aucun nouveau motif fatal. Le pool a repris **1 689 uploads** côté activé contre **0** côté désactivé. Elle ne démontre toujours aucun gain : la capture à 250 s montre le même cadrage, mais celle à 330 s oppose une scène extérieure à une scène intérieure, et le côté activé monte à 8 045 draws contre 5 325. Les médianes brutes, **288,5 ms contre 348,7 ms**, ne sont donc pas attribuables au pool. Autour du seul cadrage commun, les copies et le retour mémoire diffèrent aussi, sans que le mécanisme de pool les explique ; il ne conserve que quelques buffers arrondis à **0 Mio**. **Le pool est exécuté sans nouvelle panne sur ces courses, mais son intérêt de performance n'est pas démontré ; les mesures du pool s'arrêtent là.** Le harnais enregistre désormais aussi les commutateurs de soumission asynchrone et d'attente des files, absents du JSON de r71.

Le regroupement des descripteurs a ensuite été étendu aux heaps qui s'entrelacent : chaque heap ne prend plus qu'un verrou d'allocateur par liste, sans avancer la réutilisation des slots. Le diagnostic a été reconstruit avec ce code et les portes de test passent. Le préflight **r72** a exécuté le chemin groupé (**1 appel et 1 verrou par image**, 4 à 22 plages selon les relevés), sans nouveau motif fatal, mais il est resté sur l'écran titre à **13 draws maximum** : la porte gameplay a échoué et aucune capture de gameplay n'existe. Le levier reste désactivé par défaut et aucun gain n'est mesuré. Le binaire racine du jeu n'a pas été reconstruit.

Le préflight **r74** du candidat de copie par pièces a échoué à 120 s : **808 draws maximum**, jusqu'à **2 979 dessins perdus faute de pipeline**, environ **2 000 pipelines en attente** et une frame à **3 073 ms**. Aucun contrôle ni candidat de 300 s n'a été lancé. Cette course a aussi révélé une cause du défaut de lancement : le préchauffage du candidat DXIL `47` partageait le cache joué, puis le harnais tuait le processus avant la fin de la préparation. La course suivante, revenue au réglage `0`, a trouvé **0 hit de shader** et des centaines de pipelines encore en attente. Le harnais isole désormais chaque course dans son propre cache ; une paire partage explicitement un cache dédié entre préflight, contrôle et candidat. Le cache de jeu est réparé séparément, sans modifier la qualité ni supprimer des dessins.

L'attribution du temps carte a été vérifiée dans le code : les dispatchs compute coûteux sont des algorithmes du titre, traduits dans des listes D3D12 créées par l'hôte. `draw.rs` y lie les pipelines demandés par le titre et `host.rs` nomme la liste d'après ces pipelines ; `framelog.rs` mesure séparément nos propres listes d'envoi/hachage et de comparaison. La table r24 à 120 lignes couvre **120,34 ms sur 121,5 ms** et est massivement compute ; r71 retrouve les mêmes pipelines dominants. Cela n'exclut pas un prélude, des copies ou des barrières hôtes dans la durée d'une liste. Surtout, « N pipelines » compte les pipelines distincts liés, pas les dispatchs : le nombre de pipelines ne permet pas de déduire un coût par dispatch.

Le premier pipeline compute de r24, `cb6adcc6da2613ff`, coûte **9,65 ms par image**. Sa fusion exacte de deux groupes de 32 threads existe déjà, mais la paire contrôlée du 28/11 la **refuse comme gain** : la grille passe bien de 57 600 à 28 800 groupes, mais la médiane ne bouge que de **363,25 à 362,40 ms (−0,23 %)**, sans scène appariée ; le temps GPU augmente même de 3,4 ms. Elle reste donc désactivée par défaut et cette mesure n'est pas à relancer telle quelle. Le deuxième compute, `14264103296aa43a`, coûte **4,14 ms** ; son DXIL utilise 64 threads, de la mémoire partagée, des barrières et des communications entre vagues. Une fusion de groupes modifierait cette synchronisation et n'est pas autorisée sans réécriture équivalente. Les deux shaders auparavant suspectés, `00e6aef268b1ef81` et `03e3e26783a5799b`, ne figurent pas dans les 120 lignes les plus coûteuses : ils ne sont plus des cibles immédiates.

Les tests couvrent notamment :

- le refus des fills parallèles dont les destinations se recouvrent ou croisent une source ;
- l'attente de tous les fills avant la reprise des étapes ordonnées ;
- la synchronisation du journal write-watch avec le chemin rapide ;
- la fusion et l'idempotence des retraits de descripteurs, y compris un seul verrou pour les heaps entrelacés ;
- le maintien du clavier de secours pendant une course scriptée, même si une manette hôte apparaît ;
- le déplacement des étapes sans clone, la conservation de leurs ressources jusqu'au reset et leur restauration dans l'ordre, y compris pendant un unwinding ;
- la reprise des uploads uniquement à taille exacte, le plafond de 128 Mio du pool et la libération des entrées qui le dépassent ;
- la copie par pièces de 64 Kio qui continue après une page absente et ne réserve le repli noyau qu'à cette pièce.

Le test de retrait groupé avait d'abord supposé que l'allocateur rembobine son curseur. Il a été corrigé pour vérifier les slots libérés et l'absence de double crédit : l'allocateur ne rembobine pas et ne joint pas une plage libre de part et d'autre de la fin de l'anneau.

### 8.1 Module d'horloge, contrôles du 30 novembre

Après avoir rendu le recensement optionnel et écrit son banc de prix :

| Contrôle | Résultat |
| --- | --- |
| `cargo test --locked -p gta6-platform --features diagnostics` | 141 réussis, 0 échec, 1 ignoré (le banc de prix, volontairement hors des portes courantes). La suite du crate passe de 129 à 142 tests avec l'horloge pilotée et le recensement optionnel ; le tableau ci-dessus reste le relevé de la veille au soir. |
| `cargo clippy --locked -p gta6-platform --all-targets --features diagnostics -- -D warnings` | Réussi |
| `cargo fmt --check -p gta6-platform` | Réussi |
| Banc ignoré `the_price_of_one_clock_read`, profil `diag` | Rejoué deux fois ; chiffres au §6.3 |

La **porte A/A du 30 novembre** a joué deux courses de 320 s du même binaire de diagnostic, avec un cache chaud distinct par côté, la même graine de sauvegarde, les mêmes réglages et le même script. Chaque côté a rendu quatre captures exactes **3840×2160** aux offsets **10, 40, 80 et 120** présentations après l'entrée en jeu. **Les images ne correspondent pas d'un côté à l'autre : la porte est en échec.** Les médianes de la paire (924,9 ms contre 919,6 ms, 3 301 contre 3 675 dessins) ne sont donc pas interprétées.

Les journaux de ces deux courses donnent aussi la charge réelle du recensement : **3 684 296 787 lectures** comptées et **368 430 lignes** d'un côté, **4 303 767 714 lectures** et **430 377 lignes** de l'autre, pour **156 790 354** et **181 454 835 octets** de sortie standard d'erreur. Le cumul de temps de processeur relevé par le harnais sur ces courses va de **1 897,8** à **2 027,0 secondes**.


## 9. Suite du travail

L'ordre actuel est :

1. ~~Valider en jeu le correctif d'entrée scriptée avec un préflight à plus de 2 000 draws.~~ **Fait le 30/11 (r65)** : pad hôte accepté, touches efficaces, scène capturée à 2 820 draws.
2. **Décision du fondateur le 30 novembre : le déterminisme d'abord, la livraison ensuite.** Ancrer le script d'entrées sur l'entrée en jeu détectée, comme la capture exacte l'est déjà (§8.1), puis rejouer la porte A/A jusqu'à un **différentiel nul**. Tant ce nul manque, aucun A/B n'est interprété et aucun gain n'est déclaré.
3. Livrer après cela le release qui ne compte plus les lectures d'horloge (§6.3) : portes complètes, copie à la racine avec sauvegarde de l'exécutable joué, puis paire appariée sur le binaire joué pour trancher le prix réel du recensement entre ses deux bornes mesurées.
4. Rejuger séparément `GTA6_FILL_PARALLEL`, `GTA6_JOURNAL_WROTE_FAST` et `GTA6_DESCRIPTOR_BATCH` sur le binaire effectivement joué ; r66 ne remplit pas cette porte.
5. La soumission ordonnée est déjà séparée du thread du titre : `GTA6_ASYNC_SUBMIT=1` est posé par défaut dans le code de lancement, et les deux journaux r71 confirment que le diagnostic mesuré l'a effectivement activé. Le worker conserve l'ordre des files et les vols peuvent être réglés par le thread de retour. Ce mécanisme est stable, mais son gain mesuré reste nul : réduire le coût de préparation lui-même et faire chevaucher utilement la soumission suivante, sans changer l'ordre des écritures.
6. Généraliser la préparation parallèle seulement aux opérations locales dont l'analyse d'alias prouve l'indépendance ; ne jamais paralléliser tout `run_deferred` avec un `Batch` privé par fils.
7. Réutiliser les upload buffers : **codé, exécuté et testé**, mais gain gameplay non démontré ; r70 invalide, r71 complète mais non appariée. Arrêter les mesures du pool et sortir la destruction des objets retirés des chemins chauds.
8. Réduire les listes GPU dominantes et le mouvement mémoire restant, avec qualité constante.
9. Précompiler les pipelines dans des processus enfants pour attaquer les saccades de démarrage, sans confondre ce gain avec la frame soutenue. Les cinq préchauffages du candidat `47` ont tous échoué leur porte gameplay ; le candidat reste éteint jusqu'à obtenir un cache stable et une paire appariée.
10. Poursuivre la validation visuelle et combler les shaders/pipelines manquants.

Le journal technique et le plan vivant sont dans [gta6-session-state.md](gta6-session-state.md). L'architecture est décrite dans [sdk/Docs/Engine/architecture.md](sdk/Docs/Engine/architecture.md), les limites de résolution dans [sdk/Docs/Engine/render-scale.md](sdk/Docs/Engine/render-scale.md) et l'historique du fork avec les mesures AMD du 25 novembre dans [sdk/Docs/Engine-Status.md](sdk/Docs/Engine-Status.md). Ce dernier document ne décrit pas la référence RTX 2060 actuelle.
