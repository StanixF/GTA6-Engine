# Nettoyage et archivage — 30/11/2026

## Objet

Préserver l’état de départ du chantier de performance GTA VI sans toucher à `content/`, sans supprimer de source et sans déplacer un fichier utile au build ou au lancement.

## Archive créée

`_archive/gta6-performance-20261130/` (ignorée par Git) contient :

- `worktree.patch` : diff binaire du travail non committé au HEAD `61aad98a1480f6f8ad33487073d7097825a76f22` ;
- `git-status.txt` et `head.txt` : état Git figé ;
- `source-untracked/` : copie des fichiers non suivis `pix.rs`, `timing.rs`, `optiscaler.ps1` et du dossier `optiscaler/` ;
- `binaries/GTA6-root.exe` : binaire racine de 8 997 376 octets, horodaté au 29/11 22:45 ;
- `binaries/GTA6-diag.exe` : binaire diagnostic de 10 387 456 octets, horodaté au 30/11 10:33 ;
- `optiscaler-runtime/` : copie du runtime de 165 Mo utilisé par la passe diagnostic ;
- `scene/saves-optiscaler-gameplay-preflight/` : copie de la graine de sauvegarde ;
- `binary-sha256.txt` et `optiscaler-sha256.txt` : empreintes des fichiers copiés.

Taille totale mesurée de l’archive : 186 Mo.

## Classification

| Classe | Exemples | Traitement |
|---|---|---|
| Source | fichiers `.rs`, scripts de build et de test | conservés et modifiés uniquement dans le worktree |
| Binaire lancé | `GTA6.exe`, binaire diagnostic | copiés avant reconstruction ; rollback conservé |
| Runtime tiers | OptiScaler et FidelityFX | conservé, désactivé par défaut |
| Preuve | `summary.json`, journaux, captures | conservés sous `cache/perf-test/` |
| Cache régénérable | shaders, images, pipelines | jamais supprimé ; chaque course utilise un chemin explicite |
| Sauvegarde utilisateur | `saves/`, clones de test | jamais modifiée ; une copie neuve par course |
| Contenu du jeu | `content/` | hors périmètre, aucune lecture-écriture du chantier |

## Contrôles effectués

- Les deux binaires archivés sont identiques octet pour octet aux fichiers source (`cmp` réussi).
- La graine archivée contient 8 fichiers, comme la graine source.
- Le diff et les non suivis sont préservés avant tout changement.
- `_archive/` est ajouté à `.gitignore`.
- Le défaut `GTA6_OPTISCALER` passe de `1` à `0`.
- Aucun fichier de `content/` n’a été modifié.
- Aucun fichier utile n’a été supprimé ou déplacé.

## Point encore à prouver

La graine est issue d’une course 4K ayant atteint le gameplay (103 s, 6 136 draws maximum), mais ses images historiques sont en 1920×1080 et ne prouvent pas encore l’égalité RGBA. La porte A/A 4K reste à établir avant toute comparaison de candidat.
