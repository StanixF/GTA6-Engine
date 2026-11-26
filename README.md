# GTA VI — port local Xbox Series X

Ce dossier contient un port local expérimental de GTA VI pour Windows, à partir de la copie Xbox Series X de l'utilisateur. Ce n'est ni un produit officiel Rockstar ni un jeu terminé : le titre démarre et affiche ses menus, mais les performances en jeu et plusieurs chemins d'émulation restent en cours de travail.

Le paquet de jeu valide est `content\Game`. Il contient 109 fichiers, 224 001 114 630 octets (208,62 Gio), dont `game_scarlett_master.exe`. Les imports de l'exécutable et des quatre DLL effectivement chargées par le titre sont résolus sans import manquant. Aucun autre repack n'est intégré.

## Lancer le jeu

Double-cliquez sur le raccourci **GTA VI** du Bureau ou sur `GTA6.exe`.

- `GTA6.exe` démarre directement le jeu, sans argument.
- Le jeu s'ouvre en plein écran sans bordure sur le moniteur principal.
- `GTA6.exe` porte l'icône officielle du jeu en sept tailles : 16, 24, 32, 48, 64, 128 et 256 pixels.
- Le binaire est une application graphique Windows et le raccourci n'utilise aucun script ni wrapper `cmd`/PowerShell. Le contrôle de lancement direct n'a observé aucune fenêtre de console visible.
- Dans cette copie source, les données du titre restent sous `saves` et les caches dérivés sous `cache`, à côté de `GTA6.exe`. En l'absence de variable d'environnement explicite, chaque dossier présent est utilisé individuellement ; pour tout dossier absent, le repli est `%LOCALAPPDATA%\GTA6\data` pour `saves` et `%LOCALAPPDATA%\GTA6\cache` pour `cache`. Les variables d'environnement explicites restent prioritaires.

Dans cette copie source, le jeu est lu directement depuis `D:\Grand Theft Auto VI\content\Game`. Une seconde installation n'est pas nécessaire.

## Launcher : installer et maintenir, pas jouer

`Launcher.exe` sert uniquement à :

- compiler le moteur ;
- choisir le dossier de la copie Xbox source ;
- installer éventuellement une version complète dans le dossier choisi, avec les 208,6 Gio de jeu ;
- écrire la configuration de l'installation ;
- créer ou rafraîchir le raccourci Bureau ;
- effectuer la maintenance et les mises à jour du moteur.

Le raccourci créé cible toujours le `GTA6.exe` installé, jamais le launcher. Le launcher ne lance pas le jeu.

## Configuration

Le moteur cherche `GTA6.toml` dans son dossier de travail. Les variables d'environnement prennent le pas sur le fichier :

| Variable | Effet |
| --- | --- |
| `GTA6_GAME_DIR` | Dossier contenant `game_scarlett_master.exe`. |
| `GTA6_CONFIG` | Chemin explicite du fichier TOML. |
| `GTA6_CACHE_DIR` | Dossier des caches dérivés. |
| `GTA6_DATA_DIR` | Dossier des sauvegardes du titre. |
| `GTA6_FULLSCREEN` | `1` par défaut ; `0` pour une fenêtre de diagnostic. |

Sans `GTA6.toml`, le lancement direct cherche aussi `content\Game` à côté de `GTA6.exe`.

## Diagnostics

La limite Xbox d'origine reste active par défaut dans cette version. Pour mesurer le plafond réel sans modifier les sauvegardes, lancer une version diagnostics avec :

```powershell
$env:GTA6_NO_FPS_LIMIT = '1'
$env:GTA6_FULLSCREEN = '1'
.\GTA6.exe
```

Pour revenir au mode normal, fermer le jeu, effacer `GTA6_NO_FPS_LIMIT`, puis relancer. `GTA6_NO_FPS_LIMIT` est un commutateur de diagnostic : il ne réécrit pas les réglages du titre.

Les profils CPU, traces de render targets et captures de frames nécessitent une compilation avec la feature `diagnostics`. Le profil interne se pilote avec `GTA6_PROFILE`, `GTA6_PROFILE_AFTER`, `GTA6_PROFILE_FOR`, `GTA6_PROFILE_EVERY`, `GTA6_PROFILE_OUT`, `GTA6_PROFILE_HZ`, `GTA6_PROFILE_MAX_THREADS` et `GTA6_PROFILE_BUDGET`.

## Compiler et vérifier

Depuis la racine du dossier :

```powershell
.\sdk\Tools\Build\build-for-install.ps1
.\sdk\Tools\Build\package.ps1 -Configuration release
.\sdk\Tools\Build\package.ps1 -VerifyOnly
.\sdk\Tools\Build\test-apply-icon.ps1
```

`build-for-install.ps1` compile le moteur release et prépare le paquet sans l'écraser. `package.ps1` vérifie d'abord les quatre artefacts, puis publie les fichiers gérés de façon transactionnelle et conserve l'ancienne version dans `sdk\Build\publication-backups`.

Tests du crate principal :

```powershell
cd sdk\Engine
cargo test -p gta6 --locked --offline
```

## État mesuré

Vérification du paquet publié le 26 novembre 2026 :

- `GTA6.exe` : SHA-256 `d3eaaa0fa8e260c5fb65ecea6ba598ddb7459ce95190058bd741f24b50a6f88e`.
- Sous-système PE : `2` (application graphique Windows).
- Icône incorporée : SHA-256 `999ef27eb71fab2b4dfc743e1aaa686069179d740f0aead08881298e5abbae5e`.
- Manifeste : quatre artefacts vérifiés, x64, tailles et empreintes contrôlées.
- Plein écran : sonde physique du 26 novembre 2026, fenêtre popup en premier plan sur `0,0 → 3440,1440`, client `3440×1440`, couverture exacte du moniteur, aucune minimisation, conscience DPI Per-Monitor V2 (`2`).
- Ratio 16:9 : la capture physique `3440×1440` mesure exactement 440 colonnes noires à gauche et 440 à droite, soit une image centrale de `2560×1440`. La sonde retourne `verified: true`.
- Aucune fenêtre visible de `cmd`, PowerShell ou `conhost` après le lancement direct lors de la validation du mode sans console.
- Empreinte des réglages du titre avant/après la sonde physique : `558c63ca0073281e52487c52238be017ced26837d62e49f896f00acf537a4d22`, inchangée.
- Tests relancés pour cette livraison : deux tests du crate principal, huit tests de présentation sur WARP et 204 tests graphiques sur le GPU réel en parallèle passent. La sonde et sa capture sont conservées dans `cache\perf-test\aspect-runtime-probe-20261125.json` et `cache\perf-test\aspect-runtime-3440x1440-20261125.png`.
- `cargo fmt --all -- --check`, le Clippy strict du crate graphique et le Clippy strict du crate principal sans ses dépendances passent.
- Les 109 tests de plateforme avaient déjà passé lors de la validation historique du plein écran ; ils n'ont pas été rejoués pour ce correctif DPI.
- La suite graphique complète passe aussi sur WARP en série. Sur WARP en parallèle, le pilote logiciel a reproduit une suppression de périphérique ; ce défaut n'apparaît pas dans la suite parallèle sur le GPU réel et les tests de présentation WARP isolés passent.
- Revue indépendante du correctif DPI et du calcul du viewport : verdict `PASS`, aucun blocage dans le périmètre relu.

## Performances et limites connues

- Les menus tournent autour de 30 FPS avec la limite Xbox active.
- Le gameplay mesuré reste très instable : généralement 4 à 5 FPS, avec des chutes sous 1 FPS. Les traces ont aussi relevé 0,2 FPS, soit environ 5 231,6 ms pour une seule image.
- Les phases de lancement et de chargement provoquent encore des blocages importants.
- Le profil CPU incrimine surtout la préparation côté hôte, la traduction et le chargement des shaders, la création de pipelines, les transferts et hachages de textures, les copies mémoire, le copy-back et la synchronisation des descripteurs.
- Le fonctionnement « uniquement GPU » n'est pas atteint. Déplacer textures, descripteurs et copies sur le GPU est un chantier prioritaire, pas une propriété déjà acquise.
- Un profil diagnostics allégé, interrompu par son délai maximal après 25,0 secondes, a présenté 3 319 images, soit une moyenne calculée d'environ 132,8 FPS ; le journal contient aussi des échantillons instantanés de 92,7 à 144 FPS. Cela n'est ni une session de gameplay complète ni la preuve de 30 ou 60 FPS stables.
- L'écran principal a une résolution native mesurée de 3440×1440 (21:9), avec une échelle Windows de 125 %. Le processus est désormais Per-Monitor V2 avant la création de la fenêtre : le backbuffer fait directement 3440×1440 pixels physiques, sans rééchantillonnage DWM. La sortie interne du titre reste en 3840×2160 (16:9) et est présentée sans étirement dans un viewport centré de 2560×1440 à `(440,0)`, avec 440 pixels physiques noirs de chaque côté.
- Une attente résiduelle côté thread principal, autour de `title+0x569f0`, reste à isoler. Elle ne doit pas être neutralisée globalement : les fences D3D12 dépendent aussi des attentes Windows.
- Le render scale coordonné, la réduction des transferts de textures, la compression/conversion et la stabilité longue session restent à livrer.

Budget à respecter : 30 FPS = 33,3 ms par image ; 60 FPS = 16,7 ms par image. Aucun de ces deux objectifs n'est actuellement démontré en jeu.

## Visuel

L'icône et la jaquette proviennent de l'illustration officielle publiée par Rockstar : [GTA VI — Artwork & Wallpapers](https://www.rockstargames.com/VI/media/artwork-wallpapers).
