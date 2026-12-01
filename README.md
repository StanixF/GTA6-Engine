# GTA VI — portage expérimental Xbox Series X vers Windows

**État documenté au 30 novembre 2026.** Je dépose ici mon moteur, mes outils de construction et de mesure, et mes documents de travail. Je ne distribue pas le jeu Xbox.

Je fais démarrer le titre, il affiche ses menus et il rend en jeu. **Je n'ai pas atteint 15 FPS.** Ma dernière scène tenue valide mesure une médiane de **283,9 ms par image, soit environ 3,5 FPS** sur ma machine. Je garde la cible : **au moins 15 FPS, une médiane à 67 ms ou moins**, sans baisser `GTA6_RT_SCALE` et sans dégrader l'image exprès.

Mon projet est expérimental, sans lien avec Rockstar Games, Take-Two ou Microsoft. Ce n'est ni un produit officiel ni un jeu fini.

## 1. Contenu et provenance

Dans ce dépôt public, je mets :

- mon workspace Rust de moteur et mon chargeur natif Windows ;
- ma traduction des shaders Xbox vers DXIL, mes caches de shaders et de pipelines ;
- mes relais d'exécution, ma gestion de la mémoire vidéo, mes traductions des API du titre ;
- mes scripts de compilation, de contrôle, de profil et de mesure ;
- l'illustration officielle dont je fais mon icône, et des captures de référence de mon rendu.

Je n'y mets **ni `GTA6.exe`, ni `Launcher.exe`, ni exécutable Xbox, ni archives RPF/XVD, ni dossier `content\Game`, ni sauvegardes, ni données de cache**. Tu dois fournir ta propre copie Xbox Series X. Je ne fournis aucun téléchargement du jeu et je ne concède aucun droit sur ses assets.

La copie dont je me sers pour les mesures du 29 novembre contient **119 fichiers pour 224 002 894 190 octets (208,62 Gio)**, dont `game_scarlett_master.exe`. Je compte là mon installation locale, pas le contenu de Git : une installation complète demande cet espace, plus mes caches et mes sauvegardes.

Je ne travaille que depuis `content\Game`. Je n'intègre aucun autre repack et aucune donnée de GTA V.

## 2. État du moteur

Je charge le titre Xbox sous Windows et je traduis son chemin d'exécution vers Direct3D 12 :

- je charge ses images PE, ses imports, ses exports, sa TLS et ses rappels ;
- je traduis en DXIL 6.6 après avoir relevé ce que ma machine sait faire, et je garde le résultat sur disque ;
- je gère ressources, descripteurs, vues, copies, envois et lectures retour, et la synchronisation ;
- je prépare les listes de commandes sur plusieurs fils, puis je les soumets dans l'ordre ;
- je protège la mémoire du titre et j'y journalise les écritures ;
- je donne au titre le clavier, la manette Windows réelle et mon repli XInput ;
- je reprends le chargeur FidelityFX du titre, sans jamais remplacer ma sortie Windows réelle par une sortie inventée.

Pour jouer, je sors en **Direct3D 12 de Windows**. Les outils Vulkan de mon runtime natif me servent à chercher et à valider : ce n'est pas eux que je joue. Je ne propose aucune sortie OpenGL ni DX11.

### 2.1 Ce qui est prouvé

- Le paquet de jeu que j'utilise charge tous ses imports, sans aucun manquant.
- Le titre démarre et je rends des scènes de gameplay.
- J'ai observé une sortie **3840×2160** avec `GTA6_RT_SCALE=1`.
- Ma capture relit exactement ce que je présente : les quatre images que mon script de contrôle a produites le 30 novembre mesurent **3840×2160 RGBA** — la taille du tampon que je rends — alors que mes captures d'écran des mêmes courses sont en **1920×1080**, la taille de ma chaîne d'échange. Je les prend à **10, 40, 80 et 120 présentations après mon entrée en jeu**, donc elles restent comparables même quand deux courses n'entrent pas en jeu à la même présentation.
- J'ai contrôlé sur mon installation préparée le lancement direct de `GTA6.exe`, le plein écran, l'icône et l'absence de console visible.
- J'ai retenu plusieurs optimisations après comparaison appariée, sans baisse de qualité visible sur mes captures.

### 2.2 Ce qui reste incomplet

- Mes performances en jeu restent très loin de 15 FPS.
- **Ma porte A/A échoue encore, et je sais maintenant où.** Sur ma paire du 1er décembre jouée sur une **scène à l'arrêt** (Échap posé vingt présentations après mon entrée en jeu) : je suis entré en jeu à la présentation **1 299** d'un côté et **1 406** de l'autre, et mes trois captures appariées diffèrent de **21 382 119 octets sur 33 177 600** et d'environ **90 % de mes pixels**. L'écran arrêté lui-même n'a pas le même contenu : **174 dessins** des trois fois d'un côté, **156, 156 puis 136** de l'autre.
- **Mon instrument de capture n'est pas en cause : le monde ne s'arrête pas au même endroit.** Dans une seule course, mes captures prises aux décalages **160, 320 et 640** partagent une seule empreinte : identiques octet pour octet sur 480 présentations d'écart. Ce qui m'échappe, c'est la reproduction du contenu figé — 174 objets disponibles d'un côté, 136 de l'autre — parce que les fils du titre et mes chargements n'ont pas laissé la même scène au moment de la bascule. **Je ne peux donc pas encore dire si mon rendu est identique entre deux procédés distincts** : cette question reste ouverte tant que mes deux procédés ne rendent pas la même scène.
- **Je juge donc mes leviers à l'intérieur d'une seule course.** Huit de mes commutateurs tournent vingt secondes avec, vingt sans, dans la même marche (§5.2) : le comparatif ne dépend plus de mon déterminisme inter-courses. Mon zéro reste la condition pour **retenir** une correction, plus celle pour **mesurer**.
- **Aucun chiffre de FPS ne vient de mon horloge pilotée.** Mes deux courses de la porte, calées sur un pas virtuel de 33 333 µs par présentation, mesurent une médiane autour de **920 ms**, très au-dessus des **283,9 ms** de ma référence sans pilotage. Je n'attribue pas cet écart à une cause unique : le pilotage portait aussi mes captures exactes et mon recensement des lectures d'horloge.
- Je recensais les lectures d'horloge partout, **y compris dans ma version livrée**, qui payait ce prix sans jamais lire son journal : **430 377 lignes** écrites pour **4 303 767 714 lectures** comptées sur une course, soit 181,5 Mo de sortie standard d'erreur. J'ai rendu ce recensement optionnel et je chiffre son prix au §6.3.
- Je n'ai pas encore validé tous les shaders et tous les pipelines du titre ; certains chemins me restent refusés ou non écrits.
- Je n'ai pas comparé passe par passe et scène par scène la fidélité de mon image.
- Mes saccades de démarrage et de compilation subsistent. L'enregistrement que j'ai fourni le 30 novembre montre aussi un défaut visible en cinématique : **68,43 % des paires d'images consécutives sont identiques**, avec un gel maximal de **3,033 s** ; mon indicateur de jeu descend de 30 à 11 puis 4 FPS. Le début chevauche un préchauffage de shaders qui abandonnait plus d'un millier de dessins par image faute de pipeline, mais l'enregistrement continue après cette course : je n'explique pas toute la vidéo. Je n'ai pas prouvé non plus une désynchronisation de la logique du scénario.
- J'ai validé le 30 novembre (course r65) que je classe bien mes manettes Windows et que je garde mon clavier pendant une course scriptée : une manette réelle a été acceptée et mes touches ont quand même fait entrer le jeu dans une scène à 2 820 dessins, avec deux captures réussies. Ce contrôle ne mesure aucun gain de performance.
- J'ai codé et testé la préparation en parallèle et le retrait groupé des descripteurs, mais **aucun de ces deux leviers n'a de comparaison appariée valide**. J'ai rejeté la paire r66 : scènes différentes sur les captures et nouvelle panne identique du titre des deux côtés.
- Je ne clone plus toutes mes étapes différées : je déplace leur allocation puis je la rends, je garde leurs ressources capturées jusqu'à la réinitialisation et je préserve l'ordre d'origine même quand une annulation traverse le chemin. Mes tests passent ; je n'ai encore mesuré aucun gain d'image.
- Je réutilise mes tampons d'envoi à usage unique après la fin des soumissions de leur liste, uniquement à taille exacte, et je laisse au plus 128 Mio dort. Je compte mes reprises dans ma ligne mémoire ; aucune comparaison appariée ne montre encore de gain.
- ~~Mon correctif du 30 novembre n'est pas dans le `GTA6.exe` que je joue actuellement à la racine. Mes deux changements d'horloge (recensement optionnel, horloge pilotée) non plus : ils sont dans le dépôt et dans le binaire de diagnostic que je mesure, **pas encore dans le jeu livré**.~~ **Cette ligne était vraie le 30 novembre et ne l'est plus.** Mes changements d'horloge sont livrés dans la version du 1er décembre 03:50, et le binaire que je joue depuis **09:34 le même jour** est celui que j'ai mesuré à la paire r77 (8 685 056 octets, optimisation globale à l'édition de liens) — vérifié par empreinte au moment de la copie, prédécesseur conservé (§6.2). Ce qui reste vrai : mes chiffres d'image provenaient du binaire de diagnostic jusqu'à cette paire, qui est la première jouée sur les binaires eux-mêmes.

## 3. Construire

### 3.1 Prérequis

- Windows 11 x64, que j'ai testé ; Windows 10 demande un runtime Direct3D 12 à jour et me reste à valider ;
- un CPU compatible AVX2 et une carte Direct3D 12 qui sait faire le modèle de shaders 6.6 et les shaders de maillage, dont le monde a besoin ;
- Rust et Cargo. Je fixe Rust **1.98.1** dans `sdk/rust-toolchain.toml` et `sdk/Engine/rust-toolchain.toml` ; mon plancher déclaré est **1.88** ;
- Visual Studio 2022 avec les outils C++ x64 pour mon launcher et mon runtime natif ;
- le SDK Vulkan seulement pour mes outils natifs Vulkan optionnels ;
- Python 3 pour une partie de mes outils de traduction et de validation.

Ma machine de référence est un Ryzen 5 3600, 64 Go de RAM et une RTX 2060 12 Go. Je ne te garantis pas que ce soit un minimum : le titre consomme beaucoup de mémoire et je n'ai pas encore extrapolé mes mesures à d'autres cartes.

### 3.2 Moteur Rust seul

Un clone du dépôt me suffit pour compiler et tester le moteur, sans aucun fichier de jeu :

```powershell
cd sdk/Engine
cargo build --locked -p gta6 --release
cargo build --locked --profile diag --features diagnostics -p gta6
```

Ma configuration Cargo écrit mes sorties dans `sdk/Build/rust` :

- `release/GTA6.exe` pour ma compilation normale ;
- `diag/GTA6.exe` pour ma compilation de diagnostic.

La feature `diagnostics` ajoute mes journaux d'images, mes commutateurs de profilage, mes captures et mes touches scriptées. Une compilation réussie ne prouve pas, à elle seule, que le jeu démarre : il me faut le paquet du titre et un vrai lancement.

Mes tests et contrôles ciblés :

```powershell
cargo test --locked -p gta6-graphics -p gta6-platform
cargo clippy --locked -p gta6 --features diagnostics -- -D warnings
cargo check --locked -p gta6 --release
```

Mes tests graphiques peuvent passer par WARP de Windows. Je les joue un par un, parce que leur parallélisation m'a déjà fait planter WARP de façon intermittente.

### 3.3 Runtime natif et launcher

```powershell
powershell -ExecutionPolicy Bypass -File sdk/Tools/Build/build_runtime.ps1
```

J'écris mes artefacts natifs dans `sdk/Build/native/release`, notamment `Launcher.exe`, `GTA6Runtime.exe` et `GTA6TLS.dll`, plus mes tests natifs. Je prends CMake et Ninja fournis avec Visual Studio quand ils sont là, sinon `cl.exe`.

Mon runtime natif a aussi sa [documentation dédiée](sdk/Engine/Runtime/README.md). Certains passages décrivent un état antérieur : pour l'état du moteur que je joue, je me fie au présent README et à mon journal de session.

### 3.4 Préparer une installation

Après mes compilations Rust et native, mon script d'emballage prépare les exécutables, les licences et leur manifeste sans toucher au jeu déjà installé :

```powershell
powershell -ExecutionPolicy Bypass -File sdk/Tools/Build/package.ps1 -NoPublish
```

Je trouve le résultat dans `sdk/Build/package/release`. Le script vérifie le format PE x64, les tailles, les empreintes SHA-256, l'icône et ma liste fermée de fichiers.

`build-for-install.ps1` est mon raccourci pour **mon installation de développement déjà préparée** : il compile mon moteur puis attend `Launcher.exe` et les licences à la racine. Ce n'est pas une construction en un clic pour un clone neuf : pour un clone neuf, je compile séparément le moteur et le runtime natif, puis j'utilise `package.ps1 -NoPublish`.

Je ne publie aucune version binaire depuis ce dépôt. Mes commandes de publication sans `-NoPublish` remplacent les fichiers que je garde à la racine, et je ne les lance que volontairement.

## 4. Lancer le jeu

Une fois mon moteur et mon paquet Xbox en place, `GTA6.exe` lance le jeu sans argument. Je peux lui donner le dossier du paquet explicitement :

```powershell
$env:GTA6_GAME_DIR = 'chemin\vers\content\Game'
$env:GTA6_CACHE_DIR = 'chemin\vers\cache'
$env:GTA6_DATA_DIR = 'chemin\vers\sauvegardes'
.\sdk\Build\rust\release\GTA6.exe
```

Sans variable explicite, mon moteur cherche `cfg\GTA6.toml` à côté de l'exécutable, puis `content\Game` à côté de lui. Mes variables d'environnement passent avant le fichier. Mon modèle de configuration est [sdk/Engine/GTA6.example.toml](sdk/Engine/GTA6.example.toml).

Si les dossiers `cache` et `saves` existent à côté de `GTA6.exe`, je les utilise chacun. Sinon je retombe sur :

- `%LOCALAPPDATA%\GTA6\cache` pour mes caches ;
- `%LOCALAPPDATA%\GTA6\data` pour mes sauvegardes.

Mon cache ne contient que des données dérivées : je peux le supprimer pour forcer une reconstruction, au prix d'un nouveau temps de compilation. Mes sauvegardes ne sont pas un cache et je les conserve.

`Launcher.exe` me sert à compiler, choisir mon paquet source, préparer une installation, écrire sa configuration, créer son raccourci et faire la maintenance. **Mon launcher ne lance pas le jeu.** Mon raccourci de jeu vise directement `GTA6.exe`.

## 5. Configuration et diagnostic

Je pars en plein écran. `GTA6_FULLSCREEN=0` m'ouvre une fenêtre de diagnostic. Les valeurs que je pose dans `apply_play_defaults` ne remplacent jamais une variable que j'ai déjà définie moi-même.

### 5.1 Chemins et affichage

| Variable | Ce que je fais avec |
| --- | --- |
| `GTA6_GAME_DIR` | Je désigne le dossier qui contient `game_scarlett_master.exe`. |
| `GTA6_CONFIG` | Je donne le chemin explicite de mon fichier TOML. |
| `GTA6_CACHE_DIR` | Je désigne le dossier de mes shaders, pipelines et autres caches dérivés. |
| `GTA6_DATA_DIR` | Je désigne le dossier des réglages et sauvegardes du titre. |
| `GTA6_FULLSCREEN` | `1` par défaut ; `0` pour une fenêtre. |
| `GTA6_RT_SCALE` | `1` garde ma grille de grandes cibles. `2` réduit ces cibles et les fenêtres de rendu associées. Je ne réduis pas la sortie finale. |
| `GTA6_RENDER_SCALE` | Je réécris le plancher de résolution dynamique du titre. J'ai mesuré ce levier perdant : je le laisse éteint. |

`GTA6_RT_SCALE=1` reste mon défaut de qualité. Le titre demande et reçoit des cibles 4K, mais une fenêtre demandée en 3840×2160 ne prouve pas une présentation physique 4K : je dois encore vérifier séparément le mode de mon moniteur et la taille réelle de ma chaîne d'échange. Je n'ai pas encore audité chaque passe interne en 4K et je ne déclare aucun pixel identique à celui du titre Xbox.

### 5.2 Optimisations et leviers de mesure

| Variable | État au 30 novembre |
| --- | --- |
| `GTA6_INDIRECT_WINDOW` | **J'allume par défaut après mesure.** Ma fenêtre d'indirection appariée : 357,3 → 289,4 ms, dessins et jets égaux ; 800 145 dessins servis par cette fenêtre vérifiés, sans aucun désaccord. |
| `GTA6_TEX_TURN` | **J'allume par défaut après mesure.** Préparation 169,2 → 111,4 ms dans ma comparaison appariée ; image 286,7 → 279,3 ms. Une course de défaut jouée après a mesuré 282,2 ms. |
| `GTA6_SHADER_OPT` | `0` par défaut. Mon candidat de jeu est `47` (`DEAD`, `FOLD`, `REUSE`, `FACTS`, `FIRST`), que je n'ai pas encore adopté. Mon jeu complet `63` réduisait le DXIL de mon shader de calcul dominant de 20 096 à 13 976 octets (−30,5 %) et de 309 à 234 appels, en gardant mes deux atomiques, mes trois écritures UAV et mon opération de groupe. Je tiens `LOADS` hors du candidat : réutiliser une lecture UAV peut changer le résultat si un autre fil écrit entre les deux lectures. Ma validation Direct3D 12 du shader dominant en `47` réussit. Sur mon corpus complet je tiens 1 130 shaders valides sur 1 133, avec les trois mêmes erreurs de signature en `0`, `47` et `63` ; 11 tests ciblés passent, dont 400 programmes pris au hasard comparés avant/après. Je n'ai mesuré aucun gain en jeu, et je n'ai pas pu jouer mes tests différentiels de rendu faute de compilateur Xbox. |
| `GTA6_JOURNAL_SHARED` | **J'allume par défaut après mesure.** Image appariée 326,70 → 312,05 ms, soit −4,49 %. `0` me rend mon verrou exclusif. |
| `GTA6_ASK_ONCE` | **J'allume par défaut.** Une seule demande d'observation couvre les plages de ma soumission ; `0` me rend une demande par plage. |
| `GTA6_FILL_PARALLEL` | **Codé et testé, éteint.** Je ne parallélise que des remplissages locaux consécutifs, après avoir refusé les recouvrements de destination et destination/source. Ma course r66 confirme l'exécution (environ 18 groupes, 171 remplissages, 0,8 Mo et 0,74-0,89 ms par image) mais pas un gain : scènes différentes et panne du titre des deux côtés. |
| `GTA6_JOURNAL_WROTE_FAST` | **Codé et testé, éteint.** J'évite le verrou de mon journal pour une copie vers la mémoire du titre quand aucune demande ne tient. Je le joue seulement avec `GTA6_ASK_ONCE=1`. Aucun gain mesuré. |
| `GTA6_DESCRIPTOR_BATCH` | **Codé et testé, éteint.** Je fusionne les plages d'un même tas et je rends tous mes retours sous un seul verrou d'allocateur, même quand les tas s'entrelacent dans une liste. L'instant où je réutilise mes emplacements ne change pas. Aucune comparaison appariée valide. |
| `GTA6_UPLOAD_POOL` | **J'allume par défaut après mes tests de durée de vie.** Je reprends mes tampons d'envoi à usage unique à taille exacte, après la fin de leurs soumissions sur la carte ; je laisse au plus 128 Mio dort. `0` me rend création, mapa et abandon pour comparer. Je n'ai mesuré aucun gain en jeu. |
| `GTA6_SPREAD`, `GTA6_BIND_JUMP` | Deux leviers de préparation que je dois encore juger séparément. Leur gain n'est pas établi. **Ce que j'ai appris le 1er décembre :** `GTA6_SPREAD` n'élargit rien tant que je ne nomme pas les processeurs de réserve — sans `GTA6_SPREAD_SPARE`, mon module écrit « no spare processors » et la marche ne bascule jamais. Avec `GTA6_SPREAD_SPARE=0xFFF` il s'arme (mes onze bascules lues au journal), et ma course de 200 s me donne un verdict qui ne se retient pas : mes rafraîchissements montent de **21,8 %** (13 147 → 16 020 par image) et mon brut de **+30,2 ms**, mais mes trois cases de poids égal sont en sa faveur (−131,1 ms pondéré, médiane −217,5 ms) à `p = 0,08`, et mon image appariée ne bouge pas (−0,4 ms, `p = 0,52`). Je ne le retiens pas, et je ne le rouvre qu'à 300 s. |
| `GTA6_COPY_PLAIN=1` | **Mesuré perdant, laissé éteint** dans ma dernière paire : 308,50 → 316,55 ms. |
| `GTA6_COPY_CHUNK=1` | **Joué et refusé le 1er décembre, sur ses propres compteurs.** Ma pièce de 64 Kio tourne bien : **11 846 pièces copiées en place contre 91 finies par le noyau** (99,2 %). Et mes copies restent à **100,10 → 101,30 ms** pour 166,85 → 169,00 Mio, pendant que mes fautes de page montent de **16,5 %**. Le noyau n'était donc pas le prix : ce sont les pages absentes, et les découper ne les fait pas réapparaître. Reste éteint. |
| `GTA6_RT_SCALE=2` | **Je ne le retiens pas.** 310,8 → 239,4 ms, mais je perds le grillage fin et les mèches. Mon défaut reste `1`. |
| `GTA6_RENDER_SCALE=0.5` | **Mesuré perdant.** Ma grille baisse, mais mon image monte de 262,4 à 500,8 ms. |
| `GTA6_XMEM_METER=1` | J'instrumente mon remappage de mémoire, sans toucher au rendu. |
| `GTA6_HOST_REAL` | `Auto` par défaut ; `1` me force la manette Windows réelle, `0` me la refuse. Je préfère ma détection automatique. |
| `GTA6_KEYS` | Mes touches scriptées des compilations de diagnostic : `<secondes>:<touche>[:<maintien>],...`. Exemple : `150:Enter,180:W:2`. Ça ne me garantit pas d'atteindre une scène donnée. |
| `GTA6_CLOCK_CENSUS` | **`0` par défaut depuis le 30 novembre.** `1` me compte les lectures de mes dix portes d'horloge et écrit une ligne de journal toutes les 10 000 lectures. Ce comptage coûtait à ma course entre 0,4 % et 42 % de son temps de processeur selon la contention (§6.3), et ma version livrée le payait sans lire le journal. |
| `GTA6_CLOCK_STEP` | Je pose mon pas virtuel en microsecondes par présentation (ma porte A/A utilise `33333`). J'ancre ma grille sur mon entrée en jeu. Je m'en sers pour rendre deux courses comparables, **pas** pour gagner des FPS : je n'ai mesuré aucune image gagnée avec. |
| `GTA6_CLOCK_WALL` | `0` me rend les portes calendaires (`GetSystemTime`, `GetLocalTime`, heures système) à l'heure réelle de ma machine, l'horloge de performance restant pilotée. |
| `GTA6_CAPTURE_RELATIVE`, `GTA6_CAPTURE_ENTRY_DRAWS` | Je cale ma capture exacte sur mon entrée en jeu détectée (seuil de dessins, `1500` pour ma porte) au lieu d'un compteur absolu de présentations. C'est ce qui m'a permis de comparer les décalages 10/40/80/120 entre deux courses entrées à 580 présentations d'écart. |
| `GTA6_x=alt` (neuf commutateurs) | **Ma façon de juger un levier sans attendre ma porte A/A.** `GTA6_SPREAD`, `GTA6_CARD_REHASH_RUNS`, `GTA6_REFRESH_ONCE`, `GTA6_BACK_OWN_VIEW`, `GTA6_ASYNC_PRESENT`, `GTA6_JOIN_PARTS`, `GTA6_WINDOW_JUMP`, `GTA6_VIEW_KNOWN` (jugé et refusé le 1er décembre, §6.2) et `GTA6_BVH_HOLD` acceptent `alt` : vingt secondes avec, vingt sans, et chaque bascule écrite dans mon journal. Les deux états sont donc mesurés sur la même marche du titre, dans mon seul procédé. Je découpe mes fenêtres avec [cache/perf-test/alt-summary.py](cache/perf-test/alt-summary.py), qui rend le temps d'image, le temps ramené à 1 000 dessins — ma scène se charge pendant la course, ses dessins grimpent de 3 700 à 5 300 — et mes colonnes préparation, copies, textures, carte, retour et tas. Depuis le 1er décembre la lecture apparie aussi les fenêtres **de poids de scène égal** (cases de 500 dessins, épreuve par mélange de 4 000 tirages) et associe chaque état à sa propre anatomie : deux de mes marches qui paraissaient gagnantes y ont résisté. Une seule marche par course, sinon mes fenêtres se mélangent. |

Je tire les gains de ce tableau de courses différentes. **Je ne les additionne pas** pour estimer mon image actuelle.

Je traduis les barrières améliorées du titre en barrières UAV globales, mais je ne leur ai mesuré que **0,73 ms par image** dans la fin de ma course r24, pour les listes sans pipeline : les supprimer pour gagner du temps ne serait pas un correctif que je m'autorise.

**Ce que je dis de son ray tracing, et jusqu'où va ma preuve.** Le titre ne demande aucune API de ray tracing à ma machine : ses structures statiques **arrivent construites** dans ses fichiers et se dépaquetent par des programmes de calcul ordinaires, et ses boucles de parcours vivent dans **64 de ses propres programmes**, que je traduis. Ce qui ne tourne pas, c'est son **constructeur** de structures dynamiques (les 52 programmes de `XboxBvhBuilder.dll`) : mesuré dans mes deux courses du 1er décembre, **386 et 436 de ses étages refusés par image en médiane, jusqu'à 2 169 en pointe**, parce que quelques-uns de ses pipelines demandent encore 64 fils sur ma carte à 32 fils, et qu'un constructeur à moitié fonctionnel a déjà écrit des bornes fausses dans sa mémoire et fait tomber le titre. Donc : **rien n'est éclairé par ray tracing dans mon image**, et mes 64 programmes de parcours courent quand même sur des structures qui ne sont pas tenues à jour. Ce n'est pas un interrupteur de performance — je l'ai mesuré deux fois (§9.1) — c'est **une limite de correction** que je te dois nommer.

### 5.3 Profilage

Avec ma compilation `diagnostics`, je règle surtout :

- `GTA6_PROFILE=1` et `GTA6_PROFILE_OUT` pour mon profil CPU ;
- `GTA6_PROFILE_AFTER`, `GTA6_PROFILE_FOR`, `GTA6_PROFILE_EVERY`, `GTA6_PROFILE_HZ` pour borner et échantillonner ;
- `GTA6_FRAME_LOG=1` pour mes relevés d'image ;
- `GTA6_NO_FPS_LIMIT=1` pour mesurer mon plafond sans réécrire les réglages du titre.

Ma compilation de diagnostic émet mes compteurs de copies, de textures, de lectures retour, de remplissage parallèle, de retraits de descripteurs et de reprises d'envois. `RecordNs` cumule entre mes fils : ce n'est pas un temps unique mesuré au mur.

Mes compteurs encore manquants sont notamment les pipelines créés par image, les entrées-sorties disque et les défauts de page durs par image.

## 6. Performances

### 6.1 Dernière référence valide

Course tenue du 29 novembre, que j'appelle **r59**, sur ma RTX 2060. C'est une référence d'image en scène soutenue, **pas une preuve de sortie physique 4K** : ma source présentée était 3840×2160, mais j'ai ajusté ma fenêtre et ma chaîne d'échange à 1920×1080, le mode rapporté au titre était 1920×1080, et mes deux captures font 1920×1080.

| Ce que je mesure | Valeur médiane |
| --- | --- |
| Image | **283,9 ms** |
| Fréquence correspondante | **≈ 3,5 FPS** |
| Ma préparation | 125,8 ms |
| Mes listes sur la carte | 118,4 ms |
| Mes copies | 112,3 ms pour 122,1 Mo |
| Mes textures | 19,3 ms pour 27,3 Mo |
| Mes retours mémoire | 73,6 ms pour 76,8 Mo |
| Dessins | 4 975 par image |
| Périmètre | 30 relevés tenus, 2 captures |

Ces valeurs ne décrivent pas ma version livrée du 1er décembre : ses deux courses (hors jeu à 300 s, puis en jeu à 320 s avec **722,0 ms médians sur 144 images tenues**) se sont déroulées pendant que ma scène se chargeait, et **rendent une charge qui monte, pas une image posée**. J’ai vérifié depuis que le coupable n’était pas la traduction de mes programmes (§6.2) : ces 722 ms sont bien le prix de ma préparation sur une scène alourdie. Elles ne promettent rien sur une autre machine. Ma prochaine comparaison de shaders imposera `GTA6_DISPLAY_MODE=3840x2160` des deux côtés et une porte de scène soutenue ; je contrôlerai la taille de présentation physique à part.

Mon coût restant se partage entre ma préparation CPU, mes listes dominantes sur la carte, mes mouvements de mémoire et mes attentes. Je fais déjà se chevaucher le CPU et la carte : mon image n'est pas la simple somme des lignes de ce tableau. Je travaille surtout la préparation ordonnée et la réduction du trafic mémoire, pas le volume brut du bus PCIe.

### 6.2 Résultats déjà clos

- Mon plancher de résolution dynamique (`GTA6_RENDER_SCALE`) ne me rapporte rien sur cette machine.
- `GTA6_RT_SCALE=2` améliore mon image mais dégrade visiblement la géométrie fine et les cheveux : je ne le retiens pas.
- `GTA6_WIDE_REFRESH` et `GTA6_FLUSH_OVERLAP` ne m'ont donné aucun gain reproductible. `GTA6_REFRESH_ONCE`, rejoué le 1er décembre **en alternance dans une seule course**, ne bouge pas son propre compteur : **16 372 rafraîchissements par image sans lui, 16 374 avec**, et mes copies ne tombent que de 3,5 % pendant que mes dessins tombent de 11 % — la baisse suit la légèreté de ma scène, pas mon commutateur. Je ne les rouvre plus tels quels.
- J'ai bien vu, dans mon anatomie de course, qu'on peut réduire le nombre de rafraîchissements redemandés ; les leviers que j'ai testés ne m'ont donné aucun gain total utile.
- Je ne comblerai pas l'écart entre 283,9 ms et 67 ms par mes seules copies et ma seule présentation.
- **Le 1er décembre, mes neuf marches jugées dans leur propre course n'ont rien retenu.** `GTA6_BVH_HOLD` (la retenue de mes programmes qui parcourent ses structures de ray tracing) : mes trois cases de poids égal me rendent **+20,7 ms** (1 sur 3 en sa faveur, `p = 0,68`) et mon image appariée **−25,4 ms** sans que ni l'épreuve du mélange ni le sens des paires ne suivent (2 paires sur 5, `p = 0,29`). Sa paire du 30 novembre, jouée sur le binaire que je joue, disait **496,4 → 451,0 ms**, mais avec **4 850 dessins contre 4 174** : c'était une scène plus légère, pas un gain. `GTA6_SPREAD` armé de ses processeurs de réserve (`GTA6_SPREAD_SPARE=0xFFF`, la marche précédent n'avait jamais basculé) : trois cases en sa faveur (−131,1 ms pondéré) mais `p = 0,08`, image appariée inchangée, et 200 s seulement — sous ma barre de 300 s. `GTA6_REFRESH_ONCE`, `GTA6_WINDOW_JUMP` : leurs rafraîchissements baissent (0 et −13,7 %) sans que mon image suive. `GTA6_CARD_REHASH_RUNS` (cases `p = 0,047`) et `GTA6_JOIN_PARTS` (cases `p = 0,026`) passent l'épreuve du mélange mais **leur propre anatomie va à l'envers** : image appariee **+53,4 ms** et carte +45,9 ms pour le premier, image **+151,3 ms** et tas +61,7 ms (0 paire sur 4) pour le second. Je les refuse. Lecture complète dans [cache/perf-test/alt-ladder-matched.txt](cache/perf-test/alt-ladder-matched.txt) et [cache/perf-test/alt-ladder2.txt](cache/perf-test/alt-ladder2.txt).
- **L'attente de ma carte est le bloc restant qui a une taille.** Dans ma course du 1er décembre, mes lignes d'anatomie en jeu rendent **126,2 à 146,4 ms d'attente par image** — jusqu'à **211 ms** en pointe — pour 16,0 à 16,5 soumissions envoyées d'avance, **0,0 vol à chaque regroupement**, et mes causes sont nommées : une lecture de mémoire du titre par une copie de tampon (1,0 par image) et une mémoire du titre modifiée sous écritures de shader (1,5 à 2,0). Ma carte à 48 % occupée et 5 % de débit mémoire (30 novembre) est donc **affamée en ordre**, pas en bande passante.
- **La « moitié muette » de mon temps carte n'existait pas : c'était ma table tronquée.** Course tenue du 1er décembre (`20261201-033606-nom-carte-et-vagues-r61`, 44 relevés à 2 000 dessins et plus) : ouverte à 2 000 lignes, ma table des listes rend **144,6 ms sur 144,7 (99,9 %)** pour 184 listes de 810 sortes, et ma table des pipelines **135,4 ms sur 135,9 (99,7 %)** pour 2 309 appels de 1 519 sortes. Chaque milliseconde a un nom, ou presque. Lecture complète dans [cache/perf-test/card-name-r61.txt](cache/perf-test/card-name-r61.txt).
- **Mon temps carte a maintenant une forme.** Sur ces mêmes images : **36 sortes de listes sur 810 font la moitié** de mes 144,7 ms ; les **50 premiers pipelines sur 1 519 font 79,3 ms (58 %)** ; **25 pipelines de 2 ms et plus chacun totalisent 37,0 ms pour 9,0 appels par image**, pendant que **1 392 pipelines sous 0,2 ms totalisent 60,1 ms pour 2 231 appels par image** ; **67 % sous mes envois de calcul, 26 % sous des programmes que ma carte ne sait pas exécuter, 7 % sous des dessins**. Une seule sorte de liste me coûte **20,93 ms par image** pour 0,6 appel, soit environ 34,9 ms l'exécution, et ses 54 pipelines étaient coupés à 116 caractères : je les énumère depuis (bullet suivant).
- **Le repli de vague de 64 fils ne m'explique pas mes 91,5 ms de calcul.** La même course rend **92 lignes pour 9 signatures distinctes, toutes de mon étage de calcul**, dominées par « mémoire partagée dans un groupe de plus de 32 fils » et « lecture et écriture de cette mémoire dans une même région conditionnelle » (9 signatures chacune), plus **449 retentatives sans sortie anticipée** et **120 lignes de bits de vague**. Neuf programmes sur 1 519 ne portent pas 91,5 ms : cette piste vaut pour la correction de ces programmes-là, pas comme mur. Course du 1er décembre au soir (`20261201-041411-detail-listes-et-traduction-r64`) : **83 lignes pour 9 signatures, toutes de calcul encore**, avec 398 retentatives — la conclusion tient.
- **Ma liste lourde a ses 54 pipelines énumérés, et ils ont un chef.** La marche de détail sortie le 1er décembre au soir croise chaque liste avec la table des pipelines : ma plus lourde sorte de liste (65,6 ms par image sur sa fenêtre) retrouve **46,4 ms (71 %) dans la table des programmes pour 66,9 appels par image**, et **un seul programme de calcul en porte 13,1 à 17,0 ms pour 1,0 appel par image** — soit environ 13 ms pour un seul envoi. Derrière lui, mes programmes les plus chers sont de deux sortes : des envois uniques de 4 à 9 ms, et des programmes à 40 microsecondes répétés **148 à 253 fois par image**. Ce ne sont pas les mêmes correctifs.
- **Ma préparation, pas ma carte, décide de la taille de mon image.** Sur les 19 relevés de la même course à 2 000 dessins et plus : **485,5 ms d'image en médiane = 223,9 ms de préparation** (dont **125,2 ms de copies pour 164,8 Mio** et 53,8 ms de textures), **127,6 ms de carte**, **100,3 ms de recopie pour 82,4 Mio**. La corrélation avec le prix de l'image est de **+0,86 pour ma préparation** et **+0,81 pour mes textures**, mais de **−0,40 pour ma carte** : quand mon image grossit, ma carte attend. Et mes copies vont à **1,3 Go/s**, ma recopie à **0,8 Go/s** — une vitesse de copie processeur, pas une vitesse de bus.
- **Mes traductions de programmes ont un nombre de millisecondes, et je ne peux pas leur reprocher une image.** La course r64 rend **2 377 programmes traduits en 706,0 secondes de processeur** sur une course d’environ 200 s. J’ai coupé mes images tenues de chaque côté de l’arrêt du compteur : **718,5 ms avant, 797,3 ms après** — donc mes images ne se sont pas améliorées quand la traduction s’est tue, pendant que mes dessins montaient de **4 249 à 6 053**. La leçon vaut deux fois : **je n’ai aucune milliseconde d’image à imputer à mes traductions**, et un split pris plus tôt dans la même course me faisait annoncer « 58 ms gagnées » — la place de la coupe décidait du signe. Le compteur reste dans mon journal, mais cette piste ne mène à rien. Lecture complète dans [cache/perf-test/card-detail-r64.txt](cache/perf-test/card-detail-r64.txt).

- **Mes demandes au surveillant d'écriture répètent plus qu'elles n'apprennent, et le commutateur qui croyait les supprimer coûte 65 ms.** Course tenue du 1er décembre (`20261201-050840-repetitions-de-mes-demandes-r66`, 25 relevés à 2 000 dessins et plus) : **381 demandes au noyau par image**, dont **221 (58,0 %) portent sur une fenêtre déjà demandée dans la même image**, et ces répétitions tiennent dans **122 fenêtres** — soit 25,0 ms de mes 36,8 ms à demander, 6,6 % de mon image. **354 de ces 381 demandes échouent** dans le noyau, et j'ai vérifié sur place que la mémoire concernée est de la mémoire mappée en lecture-écriture : elle n'est pas surveillable, donc ces échecs sont des premiers contacts, pas de la répétition à supprimer. La paire qui a jugé `GTA6_VIEW_KNOWN` (`r68`, 24 et 21 relevés, dessins égaux à 1,3 % près) refuse le levier : **432,2 → 497,2 ms d'image (+15,0 %)** pour 81 demandes échouées de moins par image, mes textures montant de 26,9 % et ma recopie de 19,1 %. Lecture dans [cache/perf-test/repetitions-r66.txt](cache/perf-test/repetitions-r66.txt) et [cache/perf-test/regime-vues-connues-r68.txt](cache/perf-test/regime-vues-connues-r68.txt).

- **Le prix du noyau suit la largeur de ma fenêtre, pas le nombre de mes appels : mon regroupement est une impasse mesurée.** Course `20261201-061133-prix-et-saut-r69` (21 rafales à 2 000 dessins et plus, médianes par image) : mes 6 tailles d'envois d'avance vont de **2 µs l'appel (1 page, 90 appels) à 156 µs (257 pages et plus, 23 appels)**, soit **×78,0 du plus petit au plus grand**. Joindre mes fenêtres en un seul appel large paie donc ce que paient les petits : **l'union ne rapporte rien**. Ce qui rapporte, c'est de sauter l'appel — et j'ai vérifié que le saut est sans perte : sur mes 29 demandes répétées par image, les pages qu'elles rapportent sont **0,0** et **les pages qu'un saut laisserait de côté sont 0,000** (maximum lu aussi, sur 21 fenêtres, 0 non nulle). Mais ce sans-perte vaut **0,1 à 0,2 ms** sur **35,8 ms à demander** et 458,1 ms d'image. **Marche A fermée.** Et ça déplace la cible : mes colonnes de taille ne décrivent que 265 appels et 6,3 ms des 381 demandes et 35,8 ms comptées — **environ 29,5 ms ne sont pas de la répétition**, elles correspondent aux 354 demandes qui échouent dans le noyau, c'est-à-dire à mes premiers contacts sur de la mémoire mappée en lecture-écriture. C'est pourquoi `GTA6_VIEW_KNOWN` a échoué : on ne gagne rien à demander moins ce qu'on ne peut pas savoir, seulement à ne plus le demander. Lecture dans [cache/perf-test/prix-et-saut-r69.txt](cache/perf-test/prix-et-saut-r69.txt).

- **« Démarrer plus tôt » a un plafond chiffré : 34,3 ms, soit 8,3 % de mon image.** Course `20261201-064448-plafond-flux-r70` (54 relevés tenus, binaire de diagnostic reconstruit par la même chaîne que ses règles, 10 486 784 octets, et je te dois l'unité que j'ai corrigée en relisant : mes temps sortaient en microsecondes sous une étiquette millisecondes). Sur 16,0 soumissions par image, **6,0 admettent un découpage propre** (37,5 %), et derrière ce découpage il reste **34,3 ms de préparation** — alors que ma carte dort de **114,0 ms** pendant que mon fil d'envoi travaille. Le gain cachable est donc le petit des deux : **34,3 ms (8,3 %)**, sans compter ni le risque d'image ni le coût du découpage. Lecture dans [cache/perf-test/plafond-flux-r70.txt](cache/perf-test/plafond-flux-r70.txt).
- **Mes gardes savent déjà ce que je demande au noyau, et c'est là que sont mes 58 ms.** La même course rend, par image : **1 047 demandes au surveillant pour 27,2 ms**, sur 4 772,3 Mio examinées dont **4 656,0 Mio inchangées (97,6 %)** ; et sur mes 64,2 ms de rafraîchissements de texture, **30,9 ms de hachage** contre 32,2 ms de lecture. Pendant ce temps **253 fautes de garde tombent déjà par image** : mes blocs de 64 KiB protégés me disent gratuitement quels octets le titre a écrits, là où 116,3 Mio seulement sur 4 772,3 Mio avaient changé. C'est déjà, chez le dépôt amont dont je me suis inspiré, la seule source de vérité : **ils n'emploient pas le surveillant d'écriture du noyau** (bullet ci-dessous). Provenance à rectifier : les interrupteurs `KYTY_CLEAN_UNTOUCHED`, `KYTY_DRAW_PREP_CLEAN_SINCE`, `KYTY_DEFER_PROTECTS` et leurs gains (**+3 % à +34 %**, et **+0,6 %** pour leur équivalent de mon découpage) viennent du **paquet U59 du fork** `superkeka/KytyPS5-Native` et de ses notes de version, pas du dépôt amont, qui ne lit aucune de ces variables. Ce sont pour moi des hypothèses de réglage, plus des preuves. Ma priorité en est changée : la marche #14 vaut environ **58 ms par image (14 %)**, contre 34,3 ms de plafond pour le découpage. Ce que je ne prétends pas encore, et qui vient juste après : que mes blocs réellement gardés se laissent décident par faute sans rien laisser passer — **réarmer la protection à chaque copie** est la condition sans laquelle une écriture suivante devient invisible. Le prix, lui, est mesuré depuis (bullet suivant).
- **Le prix d'une faute est mesuré, et ma marche #14 passe.** J'ai protégé 256 Mio en lecture seule et écrit dedans pour chronométrer ce que coûte une faute d'écriture sur mon poste, comme le paquet du fork affiche « Kyty fault cost » toutes les 60 secondes. Une faute avec son réarmement : **3,14 µs à 64 KiB, 3,77 µs à 256 KiB, 6,16 µs à 1 Mio** ; le piège seul 3,04 à 3,36 µs — **mon appel de protection ne coûte presque rien dedans** (0,58 µs à 64 KiB). Traduit en course : pour couvrir les 4 772,3 Mio que mes gardes demandent aujourd'hui, avec les 2,4 % d'octets vraiment écrits, j'attends **1 861 fautes par image à 64 KiB = 5,8 ms**, contre les **58,1 ms** que je paie à demander et hacher ; à 256 KiB ce serait **465 fautes = 1,8 ms**. Autrement dit une faute aurait le droit de coûter **31,2 µs** à mon unité pour rester rentable, je la mesure dix fois moins chère. L'autre sens de la balance est fermé aussi : à 4 KiB l'affaire devient perdante (**29 773 fautes = 95,5 ms**) — mon unité de 64 KiB est la bonne échelle, et plus fin serait pire. Ce que ce banc ne prouve pas : **mon chemin réel réarme jusqu'à huit vues d'un même bloc** (r70 compte 81 263 vues ouvertes pour 15 811 blocs gardés dans une fenêtre de 60 secondes, soit ~2 vues par faute), donc 3,14 µs est un plancher et non la mesure de mon propre handler ; et la fraction écrite que j'utilise vient du surveillant que je veux remplacer. Lecture : [prix-faute-r70.txt](cache/perf-test/prix-faute-r70.txt), banc `the_price_of_one_write_fault_and_protect` (profil optimisé, comme le jeu livré).

- **Le dépôt amont lu dans son source : leur vérité est la faute, et ils hachent deux pages au lieu d'une image.** (1er décembre, clone de `KytyPS5/KytyPS5`, 62 Mio, GPLv2 — je n'y copie aucun code, je lis leur conception.) Deux faits, dans cet ordre. **Zéro `MEM_WRITE_WATCH` dans tout le dépôt** : ils tiennent eux-mêmes l'état de chaque page de 4 KiB — deux compteurs `write_watchers` et `access_watchers` sur 2 octets, la permission en découlant (aucun accès / lecture / lecture-écriture), dans `src/graphics/host_gpu/pageManager.cpp` — et ils n'appellent la protection que **par plages contiguës de permission égale**, en une seule passe. Et leur texture ne se hache plus entière : à la première écriture signalée, l'image est **marquée puis désurveillée** (`MarkAsMaybeCpuDirty` → `UntrackImage`, `textureCache.cpp:296`) pour que le titre écrive librement ; à la demande de rafraîchissement, on ne compare que **les bords partiels de la plage** — deux pages au plus (`HashGuestEdges`, `image.cpp:712`) — parce que l'intérieur ne peut avoir changé que par faute. C'est la réponse exacte à mes 30,9 ms de hachage par image : je hache tout faute de savoir où le titre écrit ; eux le savent, et leur sécurité tient à ce que les seuls octets qu'une faute ne peut pas signaler sont ceux des pages à demi comprises dans la plage. Ma marche #14 change de forme : marquer sale par la faute, ne hacher que mes bords, réarmer à la copie.

- **Avant de construire leur chemin par faute, je joue celui que j'ai déjà écrit et jamais mesuré : `GTA6_TEX_PAGEHASH`.** (1er décembre, §6.2.) En relisant les colonnes de ma course r70, le hachage n'est pas ce que je croyais : `1047 watches 27.19 ms, 4772.3 MB checked, 4656.0 MB unchanged` et `textures 0.3 MB watched and changed, **126.4 MB hashed, 0.9 MB of them changed**` — je hache 140 fois plus d'octets que je n'en change. Et mon noyau me dit pourtant **quelles** unités de 64 KiB le titre a écrites. `texture.rs` contient depuis le 30 novembre un chemin qui ne hache que ces unités contre la carte de la dernière lecture entière (`named_pages_unchanged`, `record_pages`), et **aucune de mes courses ne l'a jamais joué** : le journal de r70 dit `maps filled 0` et `named-pages check skipped 0 MB` — le chemin n'a pas tourné une fois. C'est un jour de mesure, pas un jour de code.
- **La condition de sûreté de ce chemin est mesurée, et elle tient : le surveillant du noyau tient un bit par page de 4 KiB jusqu'à 2 GiB de commit.** (Banc ignoré `the_write_watch_granularity_by_commit_size`, profil optimisé, 1er décembre : 16 KiB, 1 MiB, 64 MiB, 512 MiB, 2 GiB → **granularité 4 096 o partout, adresse rapportée = page écrite, écart 0 octet**.) C'était le seul moyen par lequel hacher « seulement les unités nommées » aurait pu passer des octets nouveaux sans le dire : si le noyau avait répondu un bloc de 2 MiB pour une écriture tombée ailleurs dans ce bloc, ma carte par unités aurait été fausse et ma porte d'image muette. Mon unité étant 64 KiB, seize pages du noyau s'y replient : une écriture n'importe où dans mon unité désigne toujours cette unité. Le chemin livré, lui, ne dépendait pas de cette largeur — une unité nommée l'envoie hacher le texte entier. Lecture : [granularite-surveillant-r71.txt](cache/perf-test/granularite-surveillant-r71.txt).

- **`GTA6_TEX_PAGEHASH` est joué, et refusé : il tourne, mais il ne change pas son propre compteur.** (1er décembre, prefiltre `20261201-074906-hachage-par-unite-preflight-r71-avec`, paire `20261201-075214-…-r71-sans` contre `20261201-075637-…-r71-avec`, 22 relevés tenus de chaque côté.) Le chemin vit : 26 lignes avec `maps filled`, 12 avec le saut effectif. Mais sur mes images tenues, mes rafraîchissements restent à **36,2 → 35,6 ms**, mon hachage à **16,9 → 17,3 ms**, ma lecture à **9,3 → 9,3 ms**. L'écart d'image (426,9 → 357,7 ms) suit mes **fautes de page (−31 %)** et ma carte (−5,4 %), pas mes octets hachés : je ne le cite donc **pas** comme un gain. Et j'ai la raison de cette efficacité minuscule : le hachage par unités ne se branche que là où le titre a un détecteur, et **ma garde est éteinte par la règle livrée** — les relectures entières viennent des textures sans détecteur, qui sortent par le chemin noyau avant même qu'on leur demande si c'est leur tour.

- **Attendre coûte plus cher que relire : `GTA6_TEXTURE_NO_WAIT` reste à 1 — et mon chiffre de « 202 relectures par image » était faux.** Deux paires de 300 s en ordre inverse, même binaire, même graine (`20261201-080412` contre `080831`, puis `081253` contre `081713`). Avec la variante 0, mes relectures entières tombent à **zéro** — la ligne disparaît du journal, ce qui prouve que la variable est bien passée jusqu'au moteur — mais mon attente du remappage monte à **59,6 et 71,0 ms par image**, et ma préparation de **200,2 → 243,5 ms**. Ce que la relecture me coûtait : **12,8 ms** (2,2 de lecture et 10,6 de hachage). J'achetais soixante millisecondes pour en économiser treize. Surtout, mes **202 relectures par image** venaient d'une course où ma sonde de flux était allumée ; sur le binaire propre, elles sont **33,8 et 14,0 par image**. Cette correction ferme aussi le candidat suivant — remonter la question du tour avant la relecture : sa cible vaut ~12 ms, sous mon plancher de bruit de 5 %, donc je ne le construis pas. La prochaine mesure que je choisis attaque le plus gros poste de ma préparation, pas celui-là : **108 ms de copies pour 160 Mio, avec 16 979 fautes de page par image**, et un commutateur déjà écrit pour ça (`GTA6_COPY_CHUNK`, jamais jugé en jeu).


- **Mon plancher de bruit est de 10 %, et il a un nom.** Deux courses **rigoureusement identiques** (même binaire `dbf9b35a8678cb1c`, mêmes graines, même cache chaud, seul le label change) rendent 426,9 puis 385,7 ms d'image, 108,0 puis 100,1 ms de copies, 3 984 puis 4 312 dessins par image. Aucun écart d'image sous ~10 % ne veut donc rien dire ici : **je ne juge plus une variante que sur son écart d'image, seulement sur le compteur du mécanisme qu'elle est censée bouger.** C'est la règle que portent mes paires à partir du 1er décembre, et c'est ce qui a rendu les verdicts de r71, r72 et r75 possibles.

- **`GTA6_COPY_CHUNK` est joué, et il perd sur son propre terrain : le noyau n'était pas le prix.** (1er décembre, paire 300 s `20261201-085401-copie-par-piece-r75-sans` contre `20261201-085819-…-avec`, 24 et 19 relevés tenus, même binaire de diagnostic, et trois captures exactes des deux côtés.) Le mécanisme fait ce pour quoi je l'ai écrit : **9 999 copies tentées par image en pièces de 64 Kio, 11 846 pièces finies en place, 91 seulement rendues au repli du noyau — 99,2 % du trafic évite l'appel système.** Si l'appel système était le coût, mes copies baisseraient. Elles ne bougent pas : **100,10 → 101,30 ms** pour 166,85 → 169,00 Mio, soit 0,6 ms par Mio copiée dans les deux cas. Et mes fautes de page montent de **10 421 → 12 138 par image (+16,5 %)**. Ce que j'en conclus, et qui change ma cible : le temps de mes copies est le prix **des pages que le titre n'a pas devant moi** — une faute coûte la même chose que la fasse mon fil ou le noyau à ma place, et découper la plage ajoute des demandeurs sans retirer de trous. `GTA6_COPY_CHUNK` reste éteint, et la seule voie qui baisse ce poste est d'en **lire moins** (le diviseur, et la marche #14 par faute), pas de lire mieux. Ma porte de paire a eu tort pendant ce temps : elle exigeait des lignes de pièces des deux côtés, alors que le témoin éteint ne peut pas en produire — `finish-r75.ps1` a jugé les compteurs à la main sur les deux dossiers déjà joués. Lecture dans [copie-par-piece-r75.out.log](cache/perf-test/copie-par-piece-r75.out.log).

- **Ma version livrée n'était pas compilée pour la vitesse (mesuré le 1er décembre, 09:14 contre 09:20).** En cherchant ce qui séparait mon binaire mesuré de mon binaire joué, j'ai ouvert mon fichier de profils : ma version de livraison sortait avec les réglages par défaut, **seize unités de génération de code par module et aucune optimisation à l'édition de liens**. Un appel chaud de mon noyau vers mes graphiques ne pouvait donc jamais être fondu dans son appelant. Comme près de la moitié de mon image en jeu, c'est ce processus qui travaille sur le processeur — 180 ms de préparation sur 386 ms d'image à la course 75, et 254 sur 445 à celle d'après — et comme ce réglage ne touche à aucun pixel, c'était le gain le moins risqué de ma table. J'ai mis l'optimisation globale et l'unité unique, et j'ai apparié **les deux binaires eux-mêmes** sur ma machine, même graine, même cache, 300 s chacun, jugé sur **21 relevés tenus des deux côtés** (`20261201-091457-compilation-r77-avant` contre `20261201-092046-compilation-r77-apres`) : image **507,80 → 444,90 ms (−12,4 %)**, **2,00 → 2,20 FPS (+10,0 %)**, carte **181,90 → 63,90 ms (−64,9 %)**, à dessins à peine différents (**+2,3 %**). Ce qui me fait le garder malgré un écart seulement un peu au-dessus de mon plancher de bruit : le nouveau binaire **remplit plus de mémoire par image** (copies **+18,0 %** de temps pour **+19,7 %** de volume, 140,1 → 167,7 Mio, et textures 60,5 → 88,2 Mio) et rend quand même plus vite, et ma carte descend de trois quarts — un bruit de course ne déplace pas deux compteurs dans des directions opposées.
- **Et je dois la part que je ne sais pas encore séparer.** Mes deux côtés ne différaient pas que par la compilation : **ma version jouée datait de 03:50, soit vingt commits de retard dont sept touchaient mon code** — quatre y ajoutaient des compteurs, une corrigeait ma saveur de livraison, et une ouvrait ma table de carte à 2 000 lignes dans mes tests. Le partage est désormais joué, et **c'est ma compilation qui a gagné** (marche r78, 1er décembre 09:45) : j'ai construit la **même source sans l'optimisation** — retirée par variables d'environnement, jamais en éditant mon fichier de profils, pour qu'aucun réglage temporaire ne puisse être committé — et je l'ai jouée 300 s dans l'environnement exact de la paire. Trois bras : version du 03:50 sans optimisation **507,80 ms**, source actuelle sans optimisation **520,00 ms**, source actuelle avec optimisation **444,90 ms**. Mes sept commits de code n'avaient donc **rien gagné sur l'image** (**+2,4 %**, sous mon plancher de bruit) : ils avaient déplacé du temps — carte **181,90 → 88,35 ms** mais préparation **+10,1 %** — sans que l'image suive. La compilation, elle, rend **−14,4 % d'image à source égale** (−8,5 % ramenée à 1 000 dessins, contre −6,3 % pour le code). Ce que j'en retiens : le total est réel — ma paire et mon partage tombent d'accord entre −12 % et −14 % — et sa cause utile est bien ma compilation. Reste une colonne que je ne m'explique pas : entre mes deux bras courants, **ma lecture retour monte de +27,4 %** pendant que mes dessins tombent de 6,4 %, à préparation quasi égale — je ne l'attribue à rien. Ma préparation, elle, n'a pas bénéficié du réglage : **236,30 → 253,90 ms (+7,4 %)**. Et **aucune de mes images ne passe sous 67 ms** : ce n'est pas ce gain qui approche les 15 FPS.
- **Comment j'ai livré sans risque de me tromper de binaire.** Mes six portes rejouées dans les deux saveurs (formatage, trois clippy, deux suites de tests — **745 réussis, 0 échec, 15 ignorés** sur mon espace de travail et **291 réussis, 0 échec, 8 ignorés** sur ma saveur graphique en release, rebuild de 3 m 50 s sous l'optimisation globale), puis une copie verrouillée à l'empreinte : mon script refuse de poser quoi que ce soit à la racine si le binaire emballé n'est pas **exactement celui que j'ai mesuré**. Le prédécesseur est conservé, et mon `build-info.json` de la racine — qui décrivait une version de 22:45 depuis deux jours — décrit enfin le fichier qu'il accompagne (8 685 056 octets). Lecture dans [gates-r77.log](cache/perf-test/gates-r77.log). Et parce que mon verrou a hurlé à la reconstruction, j'ai compté les octets : **24 sur 8 685 056**, tous de l'horodatage (§7-11).

### 6.3 Le prix d'une lecture d'horloge (mesuré le 30 novembre)

Jusqu'au 30 novembre, chacune de mes dix portes d'horloge comptait ses lectures et écrivait une ligne de journal toutes les 10 000. Aucune de mes compilations n'y échappait, **pas même ma version livrée**, qui payait ce prix sans jamais relire son journal. Avant de couper, j'ai voulu le prix : je l'ai mesuré avec mon banc ignoré `the_price_of_one_clock_read` (profil `diag`, même machine, rejoué trois fois).

Je raisonne en course réelle, pas en nanoseconde isolée. Mes deux courses de la porte A/A du 30 novembre ont compté **3 684 296 787** et **4 303 767 714** lectures, dont **99,9999 %** par une seule porte (`QueryPerformanceCounter` ; mes neuf autres portes cumulent entre 0 et 1 572 lectures), et ont consommé **1 897,8** puis **2 027,0 secondes de processeur**, relevées par mon script de course.

| Ce que je paie | nanosecondes par lecture | secondes de processeur par course | part de mon budget mesuré |
| --- | --- | --- | --- |
| La porte de Windows seule, un fil | 21,1 – 24,8 | 91 – 105 | 4,5 – 5,2 % |
| Ma porte, recensement **éteint**, un fil | 24,4 – 27,0 | 105 – 116 | 5,2 – 5,7 % |
| Ma porte, recensement **allumé**, un fil | 28,9 – 36,6 | 125 – 158 | 6,2 – 7,8 % |
| **Supplément de mon comptage, un fil seul** | **+1,9 – +10,2** | **+8 – +44** | **0,4 – 2,2 %** |
| **Supplément au rythme de ma course, douze fils (890 ns entre deux lectures)** | **+160 – +198** | **+688 – +850** | **34 – 42 %** |
| Supplément douze fils collés sans pause (pire cas) | +230 – +266 | +990 – +1 145 | 49 – 56 % |

**Mon recensement me coûte donc entre +8 secondes (0,4 %) et +850 secondes (42 %) par course.** Mon plancher est le prix d'un fil seul, sans contention. Mon estimation haute vient du banc calibré sur le rythme réel de ma course — 13,4 millions de lectures par seconde au mur, ce que reproduisent ses douze fils. **Ce qui départe mes deux bornes, je ne l'ai pas mesuré : combien de fils du titre lisent mon horloge au même instant.** Aucune borne arithmétique ne les départe non plus : mon budget de 2 027 secondes ne plafonne qu'à 471 ns par lecture pour *tout* le travail de mon procédé, donc ma contention forte tient dans ce budget.

Je corrige ici une affirmation que j'avais publiée dans mes notes : ma première analyse disait que « 4,3 milliards de lectures tenues dans 320 secondes de temps au mur » plafonnait mon comptage à 74 ns, soit 14 % de la course. **Ce raisonnement était faux** : ma course tournait sur ~7 cœurs à la fois, donc un temps au mur ne borne pas des secondes de processeur. Je retire ce chiffre.

Mes lignes de journal comptent peu : les 430 376 lignes d'une course entière me demandent **0,9 seconde** pour être bâties et **3,6 secondes** pour être bâties et écrites (105 442 120 octets). Mon fichier de journal en pesait 181 454 835 parce que chaque ligne porte aussi son horodatage, son niveau et sa cible.

Ce que j'en ai fait : le recensement se demande maintenant avec `GTA6_CLOCK_CENSUS=1` et, sans lui, je ne touche aucun compteur sur mon chemin chaud. La paire qui départe mes 0,4 % et mes 42 % est l'item 3 du §9 : deux courses appariées avec et sans le commutateur, sur le binaire que je joue. Elle ne peut changer un pixel — compter n'écrit rien dans l'image — mais elle attend ma porte de déterminisme.

Mon détail chronologique, mes anciennes courses et mes mesures invalidées vivent dans [gta6-session-state.md](gta6-session-state.md). Ce README ne me sert pas de registre de toutes mes courses.

## 7. Mesurer sans se tromper

Mon instrument de référence est [cache/perf-test/run-direct-diag.ps1](cache/perf-test/run-direct-diag.ps1). Il refuse deux sessions `GTA6` simultanées et enregistre mon `summary.json`, mes échantillons, mes journaux, mon environnement, mes empreintes de binaire et de réglages, l'état de ma fenêtre et mes captures.

Mon script déduit la racine de mon dépôt de sa propre position et accepte `-GameDir` pour un paquet extérieur. Exemple de principe :

```powershell
$env:CARGO_TARGET_DIR = Join-Path (Get-Location) 'sdk\Build\rust-diag'
cargo build --locked --profile diag --features diagnostics --manifest-path sdk/Engine/Cargo.toml -p gta6
powershell -ExecutionPolicy Bypass -File cache/perf-test/run-direct-diag.ps1 `
  -Seconds 180 -RequireGameplayAfter 150 -Label controle -GameDir 'chemin\vers\content\Game' `
  -DataDir 'chemin\vers\sauvegardes'
```

Une course de contrôle me dit si je suis entré en jeu ; elle ne mesure pas ma performance. `-RequireGameplayAfter` surveille mes relevés réels et arrête ma course à l'échéance si aucun n'atteint `-MinimumDraws` (2 000 par défaut) ; je tente alors une capture, je grave le verdict dans `summary.json`, et mon script échoue après avoir sauvé les preuves. Si mon journal redirigé reste un moment tamponné, un titre de fenêtre qui dépasse déjà ce seuil m'empêche un arrêt prématuré ; après la fermeture, mon journal complet doit quand même contenir une lecture horodatée qualifiée avant l'échéance, sinon mon verdict échoue. J'enregistre à part le maximum observé dans mon titre de fenêtre. Sans cette option, ma durée demandée ne bouge pas. Avant une course longue, je vérifie que ma scène est réellement posée et que mes relevés dépassent environ **2 000 dessins par image**. Une course restée sur l'écran-titre est invalide, même si elle a duré plusieurs minutes.

Mes règles pour une comparaison appariée :

1. Même binaire, même scène, mêmes réglages, mêmes données de sauvegarde, et une seule variable changée.
2. Au moins **300 secondes par côté**, sur une scène tenue.
3. Captures et journal de fenêtre au premier plan.
4. Je lis mes médianes avec [cache/perf-test/pair-summary.py](cache/perf-test/pair-summary.py).
5. Je ne compile et ne lance aucun test pendant une mesure ; une seule mesure active à la fois.
6. Je compare aussi la qualité. Un gain d'image avec une perte visuelle ne s'adopte pas tout seul.
7. Pour un levier nouveau, je vérifie avant la course que le binaire choisi contient bien son commutateur et son compteur : j'ai rejeté ma course r68 comme test de ma réserve d'envois parce que le diagnostic lancé était l'ancien.
8. Tant que mon zéro inter-courses me manque, je juge un levier **dans une seule course** avec son mode `alt` (§5.2), et je compare ses fenêtres adjacentes en ramenant mon temps à 1 000 dessins, parce que ma scène se charge pendant la course.
9. **Je ne joue jamais mon exécutable brut de compilation.** Mon emballeur grave l'icône officielle dans le fichier **après** l'avoir copié : le même code brut pèse 8 441 856 octets, gravé 8 685 056 (relevés le 1er décembre sur la même minute d'horloge). Ma première marche r78 a joué le brut et son dossier de course est jeté sans chiffre. C'est aussi la fin d'une énigme que je cherchais du côté du code : mon binaire mesuré et mon binaire joué n'avaient **pas la même taille parce que l'un passait par l'emballage et l'autre non**.
10. **Deux gardes que je pose désormais dans mes scripts de course.** Un build qui se rend en moins de soixante secondes n'a rien reconstruit — je vérifie maintenant l'horodatage du fichier produit, pas seulement le code rendu. Et je ne redirige plus stderr d'une commande native dans un script en `ErrorActionPreference = Stop` : chaque ligne « Compiling … » devient une erreur terminante, ce qui a tué ma première tentative à la place de la signaler.
11. **Mon verrou d'empreinte prouve l'identité d'un fichier, pas la répétition d'un build.** Ma marche r78 a rendu, pour le même code et les mêmes réglages, un binaire de **8 685 056 octets** qui diffère de celui que j'ai livré sur **24 octets** seulement — 0,000276 % du fichier. Je les ai lus un par un : l'horodatage que le lieur écrit en tête, recopié trois fois plus loin, et l'identité de mon fichier de symboles. Aucun de ces octets n'est du code. Donc **ma reconstruction est bien reproductible sur le fond**, et mes chiffres r77 valent pour n'importe quelle reconstruction de ce commit ; mais ma garde « l'emballé doit être identique au mesuré » se déclencherait pour rien si je la rejouais après un nouveau lien. Je ne la relâche pas — je sais maintenant ce qu'elle refuse.

Mes JSON gardent l'empreinte de mes réglages, l'empreinte du binaire mesuré, ma scène et ma caméra, la date, mon commit source, mon dictionnaire `environment` et le sort de mes captures. Un compteur qui bouge sans scène et environnement identiques ne m'est pas un résultat d'optimisation.

## 8. Vérification du correctif du 30 novembre

Contrôles rejoués le 30 novembre après avoir retiré le clone de mes étapes différées :

| Contrôle | Résultat |
| --- | --- |
| `gta6-graphics` avec diagnostics | 288 réussis, 0 échec, 6 ignorés |
| `gta6-graphics` sans diagnostics | 269 réussis, 0 échec, 5 ignorés |
| `gta6-platform` | 129 réussis, 0 échec |
| Mon test d'intégration de non-plantation de DLL | 1 réussi |
| Mon clippy avec diagnostics, avertissements refusés | Réussi |
| `cargo check --release` sans diagnostics | Réussi |
| Ma compilation du profil diagnostic avec diagnostics | Réussi |
| Mon garde-fou de scène | Syntaxe PowerShell valide ; ma liste `-CaptureAt '120,145'` vérifiée en deux heures distinctes ; mon détecteur vérifié sur r67 (34 dessins, rejet) et r65 (6 277 dessins, acceptation) ; avec un faux moteur, arrêt automatique, capture et échec à 2,2 s, et réussite sans arrêt prématuré à 2 500 dessins. Le 30/11, r68 m'a prouvé un faux échec de lecture en direct : mon journal complet contenait 2 956 dessins à 138,856 s. Mon verdict relit maintenant l'horodatage des lignes et refuse une lecture postérieure à l'échéance. Le 30/11, r70 m'a révélé un arrêt prématuré vers 170 s : ma lecture en direct manquait une ligne encore tamponnée, et la relue après fermeture arrivait trop tard. Mon titre de fenêtre empêche désormais cet arrêt s'il montre déjà assez de dessins ; ma décision passe 7 cas hors jeu, dont les seuils 1 999 et 2 000 dessins, et mon journal complet reste obligatoire. |

Mes portes complètes du 1er décembre : formatage refusé, ma version livrée refusée aux avertissements, ma version diagnostique refusée aux avertissements, **745 tests réussis, 0 échec, 13 ignorés** sur mon espace de travail, et **288 réussis, 0 échec, 6 ignorés** pour mes diagnostics graphiques. Je dois ce rejeu à ma propre faute : depuis le 30 novembre, ma compilation livrée refusait deux variantes d'énumération que mes seuls diagnostics construisent, et je ne rejouais que mes saveurs diagnostiques. **Ma porte de livraison est donc restée rouge une trentaine d'heures sans que je le sache.** J'ai annoté ces deux variantes pour qu'elles n'existent que sous mes diagnostics — je n'ai rien supprimé — et je rejoue depuis toujours mes portes sans le modificateur de diagnostic avant de livrer.

Ma course r65 a confirmé mon entrée en jeu malgré une manette Windows branchée, avec une capture à 2 820 dessins ; elle ne constitue pas une comparaison de performance. Ma paire r66 a bien activé mon parallélisme, mais ses captures montrent des scènes différentes et ses deux côtés ont produit une nouvelle panne identique du titre : ses médianes ne sont pas comparables.

Ma course de contrôle r67 du 30 novembre a bien exécuté mon nouveau binaire pendant 150 secondes avec deux captures réussies, sans nouvelle panne. Elle est restée sur les écrans de sous-titres puis de luminosité : 28 lectures FPS, aucune lecture tenue à 2 000 dessins. Elle ne valide ni mon entrée en jeu, ni un gain, et je ne peux pas attribuer son échec d'entrée à mon correctif sans preuve. Aucune comparaison longue de ce lot n'est validée. Je n'ai pas reconstruit le binaire de la racine du jeu.

Ma course de contrôle **r69** a, elle, exécuté le diagnostic contenant réellement ma réserve d'envois : porte de scène tenue à **122 s**, maximum **11 200 dessins**, une capture de gameplay réussie à 150 s, **435 tampons repris** et aucune nouvelle panne ni erreur Direct3D 12 détectée. Elle valide mon chemin d'exécution et mon compteur, mais ne mesure aucun gain : ce n'est pas une paire appariée, et ma fréquence reste très loin de 15 FPS.

Ma paire **r70** est rejetée : mon garde-fou a tué les deux côtés après environ 171 s et 166 s au lieu des 360 s demandées, mes captures de 250 s et 330 s n'ont pas eu lieu, et mes deux images disponibles montrent des scènes différentes. Ma réserve a bien repris **180 tampons** côté allumé contre **0** côté éteint, sans nouveau motif fatal, mais mes deux seules lectures tenues par côté ne permettent aucun verdict de gain ni de régression. Ma correction de garde-fou est testée hors jeu.

Ma paire **r71** a duré **372,3 s et 370,6 s**, avec ses trois captures réussies, sa porte de scène tenue et aucun nouveau motif fatal. Ma réserve a repris **1 689 tampons** côté allumé contre **0** côté éteint. Elle ne me démontre toujours aucun gain : ma capture de 250 s montre le même cadrage, mais celle de 330 s oppose une scène extérieure à une scène intérieure, et mon côté allumé monte à 8 045 dessins contre 5 325. Mes médianes brutes, **288,5 ms contre 348,7 ms**, ne sont donc pas attribuables à ma réserve. Autour de mon seul cadrage commun, mes copies et mon retour mémoire diffèrent aussi, sans que mon mécanisme les explique ; il ne garde que quelques tampons arrondis à **0 Mio**. **Ma réserve tourne sans nouvelle panne sur ces courses, mais son intérêt de performance n'est pas démontré : j'arrête là ses mesures.** Mon script de course enregistre désormais aussi mes commutateurs de soumission asynchrone et d'attente des files, qui manquaient au JSON de r71.

J'ai ensuite étendu mon regroupement de descripteurs aux tas qui s'entrelacent : chaque tas ne prend plus qu'un verrou d'allocateur par liste, sans avancer la réutilisation de mes emplacements. J'ai reconstruit mon diagnostic avec ce code et mes portes de test passent. Ma course de contrôle **r72** a bien exécuté mon chemin groupé (**1 appel et 1 verrou par image**, 4 à 22 plages selon les relevés), sans nouveau motif fatal, mais elle est restée sur l'écran titre à **13 dessins au maximum** : ma porte de scène a échoué et aucune capture de gameplay n'existe. Je laisse ce levier éteint et je n'ai mesuré aucun gain. Je n'ai pas reconstruit le binaire de la racine.

Ma course de contrôle **r74** de mon candidat de copie par pièces a échoué à 120 s : **808 dessins au maximum**, jusqu'à **2 979 dessins perdus faute de pipeline**, environ **2 000 pipelines en attente** et une image à **3 073 ms**. Je n'ai lancé aucun contrôle ni candidat de 300 s. Cette course m'a aussi montré une cause de mon défaut de lancement : mon préchauffage du candidat DXIL `47` partageait le cache que je joue, puis mon script tuait le procédé avant la fin de la préparation. La course suivante, revenue au réglage `0`, a trouvé **0 shader déjà prêt** et des centaines de pipelines encore en attente. Mon script de course isole désormais chaque course dans son propre cache, et une paire partage explicitement un cache dédié entre sa contrôle, son contrôle et son candidat. Je répare mon cache de jeu à part, sans modifier la qualité ni supprimer des dessins.

J'ai vérifié dans mon code à qui j'impute le temps de carte : mes envois de calcul coûteux sont des algorithmes du titre, traduits dans des listes Direct3D 12 que je crée. `draw.rs` y lie les pipelines demandés par le titre et `host.rs` nomme la liste d'après ces pipelines ; `framelog.rs` mesure à part mes propres listes d'envoi et de comparaison. Ma table r24 à 120 lignes couvre **120,34 ms sur 121,5 ms** et elle est surtout de calcul ; r71 retrouve les mêmes pipelines dominants. Cela n'exclut pas un prélude, des copies ou des barrières que j'ajoute dans la durée d'une liste. Surtout, « N pipelines » compte mes pipelines distincts liés, pas mes envois : le nombre de pipelines ne me permet pas de déduire un coût par envoi.

Mon premier pipeline de calcul de r24, `cb6adcc6da2613ff`, me coûte **9,65 ms par image**. Ma fusion exacte de deux groupes de 32 fils existe déjà, mais ma paire contrôlée du 28/11 la **refuse comme gain** : ma grille passe bien de 57 600 à 28 800 groupes, mais ma médiane ne bouge que de **363,25 à 362,40 ms (−0,23 %)**, sans scène appariée ; et mon temps carte monte même de 3,4 ms. Je la laisse éteinte et je ne relance pas cette mesure telle quelle. Mon deuxième shader de calcul, `14264103296aa43a`, me coûte **4,14 ms** ; son DXIL utilise 64 fils, de la mémoire partagée, des barrières et des échanges entre groupes. Une fusion de groupes modifierait cette synchronisation, et je ne l'autorise pas sans réécriture équivalente. Mes deux shaders auparavant suspectés, `00e6aef268b1ef81` et `03e3e26783a5799b`, ne figurent pas dans mes 120 lignes les plus coûteuses : ce ne sont plus mes cibles immédiates.

Mes tests couvrent notamment :

- mon refus des remplissages parallèles dont les destinations se recouvrent ou croisent une source ;
- mon attente de tous les remplissages avant de reprendre mes étapes ordonnées ;
- la synchronisation de mon journal d'observation avec mon chemin rapide ;
- la fusion et l'idempotence de mes retraits de descripteurs, y compris un seul verrou pour des tas entrelacés ;
- le maintien de mon clavier de secours pendant une course scriptée, même si une manette Windows apparaît ;
- le déplacement de mes étapes sans clone, la garde de leurs ressources jusqu'à la réinitialisation et leur remise dans l'ordre, y compris pendant une annulation ;
- la reprise de mes tampons d'envoi seulement à taille exacte, le plafond de 128 Mio de ma réserve et la libération des entrées qui le dépassent ;
- ma copie par pièces de 64 Kio qui continue après une page absente et ne réserve le repli du noyau qu'à cette pièce.

Mon test de retrait groupé supposait d'abord que mon allocateur rembobine son curseur. Je l'ai corrigé pour vérifier les emplacements libérés et l'absence de double crédit : mon allocateur ne rembobine pas et ne joint pas une plage libre de part et d'autre de la fin de son anneau.

### 8.1 Module d'horloge, contrôles du 30 novembre

Après avoir rendu mon recensement optionnel et écrit son banc de prix :

| Contrôle | Résultat |
| --- | --- |
| `cargo test --locked -p gta6-platform --features diagnostics` | 141 réussis, 0 échec, 1 ignoré (mon banc de prix, que je garde hors de mes portes courantes). Ma suite de ce module passe de 129 à 142 tests avec l'horloge pilotée et le recensement optionnel ; le tableau du §8 reste le relevé de la veille au soir. |
| `cargo clippy --locked -p gta6-platform --all-targets --features diagnostics -- -D warnings` | Réussi |
| `cargo fmt --check -p gta6-platform` | Réussi |
| Mon banc ignoré `the_price_of_one_clock_read`, profil `diag` | Rejoué trois fois ; chiffres au §6.3 |

Ma **porte A/A du 30 novembre** a joué deux courses de 320 s du même binaire de diagnostic, avec un cache chaud distinct par côté, la même graine de sauvegarde, les mêmes réglages et le même script. Chaque côté a rendu quatre captures exactes **3840×2160** aux décalages **10, 40, 80 et 120** présentations après mon entrée en jeu. **Mes images ne correspondent pas d'un côté à l'autre : ma porte est en échec.** Je n'interprète donc pas les médianes de la paire (924,9 ms contre 919,6 ms, 3 301 contre 3 675 dessins).

Mes journaux de ces deux courses me donnent aussi la charge réelle de mon recensement : **3 684 296 787 lectures** comptées et **368 430 lignes** d'un côté, **4 303 767 714 lectures** et **430 377 lignes** de l'autre, pour **156 790 354** et **181 454 835 octets** de sortie standard d'erreur. Le cumul de temps de processeur que mon script de course relève sur ces deux courses va de **1 897,8** à **2 027,0 secondes**.

## 9. Suite du travail

1. ~~Valider en jeu mon correctif d'entrée scriptée avec une course de contrôle au-dessus de 2 000 dessins.~~ **Fait le 30/11 (r65)** : manette Windows acceptée, touches efficaces, scène capturée à 2 820 dessins.
2. **Décision que j'ai prise le 30 novembre : le déterminisme d'abord, la livraison ensuite.** J'ancre mon script d'entrées sur mon entrée en jeu détectée, comme je l'avais fait pour ma capture exacte (§8.1), puis je rejoue ma porte A/A jusqu'à un **différentiel nul**. Tant que ce nul me manque, je n'interprète aucun A/B et je ne déclare aucun gain.
   **Où j'en suis le 1er décembre :** ancrage fait, horloge pilotée, scène figée par Échap obtenue — et mon différentiel reste non nul (**21 382 119 octets sur 33 177 600**, et 174 dessins d'un côté contre 156, 156, 136 de l'autre sur un écran arrêté). Ma scène figée est identique à elle-même dans une course (trois captures à 480 présentations d'écart, une seule empreinte), donc je ne soupçonne plus mon instrument : c'est le **contenu** du monde au moment de l'arrêt qui n'est pas reproductible entre deux procédés. Je garde ce zéro comme porte de rétention, et je mesure désormais **à l'intérieur d'une seule course** par le mode `alt` de mes huit commutateurs (§5.2, §7-8). Ma première marche est rendue : `GTA6_REFRESH_ONCE` ne déplace pas mon mur (§6.2). Les sept autres sont jouées la même nuit.
3. ~~Je livre après cela ma version qui ne compte plus les lectures d'horloge (§6.3).~~ **Livré le 1er décembre** : portes complètes (745 tests d'espace de travail, 288 diagnostics graphiques, deux saveurs de clippy), exécutable de 9 071 616 octets copié à la racine, prédécesseur conservé. **0 ligne de mon recensement** sur 300 s hors jeu et 0 ligne sur 320 s en jeu, contre 232 741 dans ma course du 30 novembre 22:30 — preuve dans [cache/perf-test/binaire-livre-en-jeu-r63.txt](cache/perf-test/binaire-livre-en-jeu-r63.txt). Reste à faire de ce binaire une référence de vitesse : ses deux courses rendent un régime de traduction, pas une image posée.

   **Le coût que je n'avais jamais chiffré : mes traductions de programmes.** En relisant mes dossiers, aucune de mes courses tenues n'est « cache chaud » : la plus propre traduit encore **812 programmes**, mes récentes **2 300 à 2 500**, et celles qui en traduisent 800 à 1 000 rendent **426 à 531 ms** d'image contre **618 à 838 ms** pour celles qui en traduisent 2 300 à 2 500. Ce n'est pas une causalité — les cours ne marchent pas la même scène — mais c'est la première fois que mes chiffres d'image ont un compagnon constant. Ma ligne de stats compte maintenant **« N programs translated in X ms so far »**, et ma course r64 est la première à lire ces millisecondes : **2 377 programmes, 706,0 secondes de processeur**. Mais la même course m'ôte l'idée que ce soit mon mur : mes images tenues ont une médiane à **718,5 ms pendant la tempête** et **797,3 ms après qu'elle s'est tue**, pendant que mes dessins montaient de 4 249 à 6 053. Le volume de traduction suivait le prix de l'image d'un dossier à l'autre ; à l'intérieur d'une même course, il ne le suit plus. Ce qui reste vrai, c'est qu'aucune de mes courses n'est vraiment chaude.
4. Je rejuge séparément `GTA6_FILL_PARALLEL`, `GTA6_JOURNAL_WROTE_FAST` et `GTA6_DESCRIPTOR_BATCH` sur le binaire que je joue réellement ; ma paire r66 ne remplit pas cette porte.
5. Ma soumission ordonnée est déjà séparée du fil du titre : `GTA6_ASYNC_SUBMIT=1` est posé par défaut dans mon code de lancement, et mes deux journaux r71 confirment que le diagnostic mesuré l'a bien activé. Mon fil de soumission garde l'ordre de mes files et mes vols se règlent depuis mon fil de retour. Ce mécanisme est stable, mais son gain mesuré reste nul : je dois réduire le coût de ma préparation elle-même et faire chevaucher utilement la soumission suivante, sans changer l'ordre de mes écritures.
6. Je ne généralise ma préparation parallèle qu'aux opérations locales dont mon analyse de recouvrement prouve l'indépendance ; je ne parallélise jamais tout `run_deferred` avec un lot privé par fil.
7. Réutiliser mes tampons d'envoi : **codé, exécuté et testé**, mais gain en jeu non démontré ; r70 invalide, r71 complète mais non appariée. J'arrête les mesures de ma réserve et je sors la destruction des objets retirés de mes chemins chauds.
8. Je réduis mes listes dominantes sur la carte et le mouvement de mémoire restant, à qualité constante.
9. Je précompile mes pipelines dans des procédés enfants pour attaquer mes saccades de démarrage, sans confondre ce gain avec mon image soutenue. Mes cinq préchauffages du candidat `47` ont tous échoué leur porte de scène ; je laisse le candidat éteint jusqu'à tenir un cache stable et une paire appariée.
10. Je poursuis ma validation visuelle et je comble mes shaders et pipelines manquants.
11. **Ma compilation de livraison est passée en optimisation globale (1er décembre, 09:34), et son partage est rendu (09:49).** Gains mesurés sur les binaires eux-mêmes : image **−12,4 %**, carte **−64,9 %**, à +2,3 % de dessins (§6.2). ~~La marche qui sépare ma compilation de mes sept commits de code de retard~~ **FAIT** : à source égale, retirer l'optimisation rend **520,00 ms** contre **444,90 ms** — la compilation porte **−14,4 %** et mes commits **rien** (+2,4 %, sous mon plancher). **Je garde donc le réglage, et il est justifié seul.** Ce qui reste ouvert : ma préparation n'a pas bénéficié du réglage (+7,4 % sur la paire, −2,4 % sur le partage, soit plate), donc mon mur de 15 FPS attend toujours sa vraie cible, qui est le **nombre** de rafraîchissements que je redemande, pas leur qualité.

### 9.1 Mes solutions classées contre la cause nommée (1er décembre)

**La cause, telle que mes courses la décrivent aujourd'hui.** Mon image n'est pas bornée par une seule ligne mais par deux masses qui se succèdent sur mon fil d'envoi : le temps que la carte passe sur les programmes du titre que je traduis, et ma préparation. Dans ma course tenue du 1er décembre (dossier `20261201-025838-alt-bvh_hold`), les valeurs retenues de mon côté « comme d'habitude » sont **426,2 ms d'image**, dont **213,2 ms de préparation** (111,6 ms de copies pour 154,8 Mio, 60,1 ms de textures), **95,3 ms de carte** et **93,5 ms de retour**, avec **126 à 146 ms d'attente de la carte** déjà comptées dans mes envois — 16,0 à 16,5 soumissions envoyées d'avance mais seulement 1,3 à 2,8 regroupements par image, **et 0,0 vol à chaque regroupement**. Ma carte n'est pas saturée pour autant : 48 % occupée, 5 % de débit mémoire, 1 965 MHz sans bridage (relevé du 30 novembre). Le mur est donc **un mur d'ordre et de coût des programmes**, pas un mur de bus.

**Ce que j'ai fermé avec preuve, et que je ne rejoue pas :**

| Ce que j'ai nié | Mesure |
| --- | --- |
| Le volume copié n'est pas le mur | `GTA6_BACK_OWN_VIEW` : mes copies perdent **27,8 Mio** (5 fenêtres sur 5, `p = 0,029`) — donc son effet est réel — pendant que mon image ne bouge pas de façon démontrable (−80,4 ms, `p = 0,32`) et que ma colonne carte **monte** de 39,7 ms. |
| Le **nombre** de rafraîchissements n'est pas le mur | `GTA6_WINDOW_JUMP` : mes rafraîchissements tombent de **13,7 %** et mes cases appariées me rendent **+79,0 ms** (0 case sur 3 en sa faveur). `GTA6_REFRESH_ONCE` : 16 372 contre 16 374 — il ne touchait pas son propre compteur. |
| Le ray tracing du titre n'est pas le mur | Ma retenue de ses 64 programmes de parcours, jouée deux fois : sur le binaire que je joue le 30 novembre (**496,4 → 451,0 ms**, mais **4 850 dessins contre 4 174** — scène plus légère, pas un gain) et en alternance dans ma propre course le 1er décembre (`GTA6_BVH_HOLD=alt` : **+20,7 ms** de cases appariées, `p = 0,68`, image appariée −25,4 ms à `p = 0,29`). Rien. |
| Mon horloge n'est pas le mur | +2,7 ns la lecture, soit 0,6 % des 2 027 secondes de processeur d'une course (§6.3). |

**Mes solutions, dans l'ordre où je les jouerais.**

| # | Solution | Ce qu'elle vise | Gain que j'attends | Ce qui me la fait croire | Coût | Risque sur l'image | Ce qui la tue |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | **Nommer la moitié muette de mon temps carte** (`GTA6_CARD_METER_ROWS` relevé au-delà de 120 lignes sur une course tenue) | Je ne connais le coût que de 120,34 ms sur 121,5 d'une moitié de mes listes ; l'autre moitié n'a **pas de nom**. | 0 ms — c'est une mesure, pas un gain | Ma table r24 est tronquée de sa propre écriture | 0,5 jour | aucun : je ne change que le nombre de lignes que j'imprime | rien : elle ne peut qu'informer les suivantes |
| 2 | **Compter mes programmes en repli de vague** (`GTA6_WAVE_WHY=1`), croisé avec la table du n° 1 | Mes programmes écrits pour 64 fils tournent sur une carte à 32 fils ; quatre formes restent ouvertes (groupes de plusieurs vagues, mémoire partagée, sections pleine vague, `ds_(b)permute`) | 0 ms attendu ; il **chiffre** les candidats 3 et 5 | Mes deux compute les plus chers (9,65 et 4,14 ms/image) sont justement de ces formes | 1 jour | aucun : je ne change que mon journal de traduction | si aucune de mes listes lourdes n'est en repli, la piste ne vaut plus que la correction |
| 3 | **Juger enfin mon candidat de shaders `47`** sur le binaire que je joue | Mon DXIL dominant : 20 096 → 13 976 octets (−30,5 %), 309 → 234 appels, validation Direct3D 12 réussie | **−2 à −3 ms** (mon compute dominant coûte 9,65 ms/image ; le gain suit la part du programme) | Mesuré hors jeu, jamais en jeu : mes cinq préchauffages ont échoué leur porte de scène, et la cause est connue (cache partagé) | 1,5 jour | **oui** : un shader optimisé peut rendre autre chose. Porte = captures exactes identiques plus mes 400 programmes comparés avant/après | ma colonne carte inchangée en alternance |
| 4 | **Supprimer les regroupements qui restent** — la lecture de mémoire du titre juste après un envoi (`title memory read by a buffer copy` 1,0 par image, `title memory changed under shader writes` 1,5 à 2,0) | Mes **126 à 146 ms d'attente** par image, avec 0,0 vol : la carte a fini avant que je lui parle | **−40 à −130 ms**, la seule ampleur mesurée au-dessus de 100 ms | Mon compteur d'attente et ses causes sont lus dans le même journal, image par image | 3 à 5 jours | **oui** : c'est l'ordre de mes lectures-écritures. Porte = mes captures exactes et ma porte d'image | une alternance qui laisse l'image plate alors que mes regroupements tombent |
| 5 | **`GTA6_RT_SCALE=2`** — **décision qui t'appartient** | Le nombre de texels que la carte ombrage (mes cibles internes) | **−71,4 ms mesurés** (310,8 → 239,4 ms) ; `÷4` descend à 230,0 ms | C'est le seul de mes leviers qui ait déjà passé la barre des 300 s | 0 jour : codé et mesuré | **visible** : je perds le grillage fin et les mèches | ta porte de qualité la refuse aujourd'hui ; je ne la compte dans aucun cumul |

**Les marches 1 et 2 sont jouées (1er décembre, §6.2).** La 1 ne m'a donné aucun mystère, mais elle m'a rendu ma carte entière : 99,9 % de mes millisecondes ont un nom, et ce nom a une forme — **37,0 ms dans 25 énormes envois** (9 appels par image) contre **60,1 ms dans 1 392 tout petits** (2 231 appels par image). La 2 compte **neuf programmes en repli de vague, tous de calcul** : ce n'est pas la masse. Ce que j'en tire : la 4 garde sa priorité, parce que 60,1 ms de petits appels se paient aussi en allers-retours d'envoi ; la 3 ne se joue plus à l'aveugle mais sur les 25 pipelines que je nomme, dont mon envoi de calcul dominant à **9,56 ms par image** ; et il me manque une marche courte — énumérer les 54 pipelines de ma liste à **20,93 ms** — avant de toucher à quoi que ce soit d'autre.

**Ce que ma course de détail du 1er décembre au soir change à ces marches (§6.2).** L’énumération que je devais est faite : ma liste lourde a ses 54 programmes nommés, et **un seul envoi de calcul coûte 13 à 17 ms à lui tout seul** — la marche 3 ne se joue donc plus sur une moyenne, elle se joue sur ce programme-là. Mais la même course déplace le poids de ma démonstration : sur ses 19 relevés tenus, ma préparation vaut **223,9 ms d’image contre 127,6 ms de carte**, et c’est elle qui suit le prix de l’image (+0,86) pendant que ma carte le suit à l’envers (−0,40). Ma marche courte ne serait donc pas un correctif : je l’ai jouée (`GTA6_REFRESH_SPLIT=1` sur une course tenue), pour savoir si mes 125,2 ms de copies sont du temps à demander, à décider quelles pages, à lire la mémoire du titre, ou à marquer mes copies. Les quatre ne se réparent pas pareil, et à 1,3 Go/s ma copie n’est pas bornée par le bus.

**Ma marche courte est jouée (1er décembre à 04:35, dossier `20261201-043519-partage-de-mes-copies-r65`).** Elle répond à la question que je posais : mes copies ne partent **ni** à décider quelles pages (**1,5 ms**) **ni** à marquer ma copie (**0,1 ms**). Elles partent à **demander au surveillant d'écriture (50,6 ms)** et à **lire la mémoire du titre (50,8 ms)** — à parts égales. Le relevé porte sur **22 fenêtres tenues** (3 701 dessins par image en médiane) : **1 582 lectures par image**, chacune **32,0 µs à demander** et **32,1 µs à faire**. Demander me coûte donc exactement le prix de la copie, et ce n'est pas de la comptabilité maison : cette demande-là est l'appel au surveillant du système pour savoir quelles pages ont changé. Ma marche 4 a donc une cible chiffrée et un mécanisme nommé — **regrouper mes demandes** au lieu d'en payer 1 582 par image, ce qui vaut **10,1 % de mon image** avant tout gain sur les octets. Ce que je ne prétends pas : à **3,45 Go/s** pendant la lecture, ma copie n'est pas bornée par le bus, mais **18,2 ms sur 146,6 (12 %) de ma ligne de copies restent sans nom**, et la course est le binaire de diagnostic, pas celui que je livre. J'ai vérifié au passage dans mon lanceur l'état où tournent toutes mes courses : **le jeu livré envoie déjà la reprise des morceaux écrits par mes programmes sur une file de copie à part, à côté de la file directe** — c'est un réglage de départ, pas une option que je pose pour mes mesures. La seconde moitié (faire monter les octets du titre par des tampons d'attente plutôt que depuis la mémoire du PC) est **écrite mais éteinte** : elle a un commutateur, pas encore de paire jouée.

**Une lecture que j'ai due corriger en cours de route.** Ma première passe de ce partage donnait 40,1 / 1,3 / 40,5 / 0,0 ms pour 82,0 ms de morceaux face à une ligne de copies à 165,9 ms, soit 49 %. La cause n'était pas la mesure mais mon appariement : mes deux lignes ne sortent pas du même rythme — le partage rend sa ligne à chaque fenêtre du compteur (~1,8 s), la grande ligne de stats est retenue à **cinq secondes au moins**, donc 169 fenêtres partagées pour 40 lignes de stats. Appareiller « à la prochaine ligne de stats » croisait des fenêtres différentes. Mon lecteur ne garde plus que la ligne de stats de la même rafale, et rend **128,4 ms de morceaux sur 146,6 ms (88 %)**. Preuve et colonnes complètes : [refresh-split-r65.txt](cache/perf-test/refresh-split-r65.txt).

**Ce que « regrouper mes demandes » valait réellement (1er décembre, r69, §6.2).** Je m'étais donné cette cible au sortir de la marche courte : 1 582 demandes par image, les rassembler devait payer. Ma course l'a pesée des deux côtés, et les deux se ferment. Rassembler : le prix d'un appel va de **2 µs pour 1 page à 156 µs pour 257 pages et plus**, soit **×78,0** — un appel large coûte ce que coûtent les petits, donc **l'union ne rapporte rien**. Sauter : j'ai d'abord vérifié que c'était sans perte — **0,000 page laissée de côté** sur 21 fenêtres, maximum inclus — puis j'ai pesé le gain : **0,1 à 0,2 ms** sur 35,8 ms à demander. **Ma marche 4 ne passe donc pas par le regroupement**, et mes colonnes de taille me disent où est le reste : elles ne décrivent que 265 appels et 6,3 ms des 381 demandes et 35,8 ms comptées. Les **~29,5 ms restantes** sont mes premiers contacts ratés sur de la mémoire que le système refuse de surveiller. On ne gagne pas à demander moins ce qui est su refusé : on gagne à **ne plus le demander**, en obtenant la liste des blocs écrits par un autre moyen que l'appel. C'est la marche que je joue ensuite. Lecture : [prix-et-saut-r69.txt](cache/perf-test/prix-et-saut-r69.txt).

**Leurs mécanismes, dans mon ordre (1er décembre, §6.2).** Je ne commence pas par le découpage
qui fait démarrer ma carte plus tôt : son plafond est de 34,3 ms (8,3 %) et il rouvre le
risque d'image, pendant que le projet dont je m'inspire garde son équivalent éteint par
défaut avec +0,6 % annoncé dans son paquet (bilan de provenance au §6.2 : ces chiffres viennent du fork, pas de l'amont). Je commence par ce que mes propres colonnes désignent,
et qu'ils tiennent allumé : **savoir ce qui a changé par la faute d'écriture au lieu de le
demander et de le hacher** — 58,1 ms par image chez moi (30,9 de hachage, 27,2 de demandes)
pour 0,7 % d'octets vraiment changés, alors que 253 fautes de garde tombent déjà gratis.
Dans cet ordre : **un**, chronométrer une faute et un appel de protection sur mon poste,
comme ils chronomètrent le leur toutes les 60 secondes, parce que tout le reste en dépend —
**fait le 1er décembre : 3,14 µs la faute avec son réarmement à mon unité de 64 KiB, quand elle
aurait eu le droit d'en coûter 31,2 (§6.2)** ;
**deux**, marquer sale le bloc de 64 KiB qui vient de fauter, réarmer sa protection à la
copie qui la lit, et sauter hachage et demande sur les blocs non marqués — derrière un
commutateur éteint par défaut, jugé en paire de 300 s avec mes captures exactes ; **trois**,
leurs retours mémoire et leur anneau d'envois minuscules, qui visent mes 100,3 ms de recopie
à 0,8 Go/s ; **quatre** seulement, le découpage, si les trois premiers laissent ma carte
oisive. Ce qui tue le deux : une paire où mes captures diffèrent, ou un réarmement que je ne
peux pas rendre systématique.

**L'arithmétique que je te dois.**

De 282,2 ms à 66,7 ms il faut **215,5 ms**. Mes colonnes de carte, elles, vont de **95,3 ms** (ma course du 1er décembre) à **210,3 ms** (mes 12 listes lourdes du 29 novembre) : une préparation à zéro ne me donnerait donc pas 15 images par seconde. Les solutions 1 à 4 peuvent, ensemble, descendre sous 200 ms ; **la 5 seule franchirait les 15 fps, et elle est hors de ma porte de qualité.** C'est la raison pour laquelle je commence par 1 et 2 : elles coûtent un jour et me diront si la carte du titre est réductible sans toucher à un pixel.

Mon journal technique et mon plan vivant sont dans [gta6-session-state.md](gta6-session-state.md). Mon architecture est décrite dans [sdk/Docs/Engine/architecture.md](sdk/Docs/Engine/architecture.md), mes limites de résolution dans [sdk/Docs/Engine/render-scale.md](sdk/Docs/Engine/render-scale.md), et l'historique de mon fork avec mes mesures AMD du 25 novembre dans [sdk/Docs/Engine-Status.md](sdk/Docs/Engine-Status.md). Ce dernier document ne décrit pas ma référence RTX 2060 actuelle.
