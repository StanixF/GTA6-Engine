# Audit de nettoyage — moteur GTA VI

Mesuré le 26 novembre 2026 à 02 h 30, sur l'arbre `D:\Grand Theft Auto VI`. Tout chiffre ci-dessous provient d'une commande jouée sur ce poste ; la section 10 nomme ce qui n'a pas été mesuré.

## Verdict

**Prémisse fausse.** Le projet n'est pas un fouillis de milliers de fichiers : le code source tient en **422 fichiers dans 67 dossiers** (`sdk` hors `Build\` et `target\`). Les ~59 500 fichiers du projet sont des artefacts, pas du moteur.

Trois choses bloquent le mandat tel qu'il est écrit :

1. **Aucun dépôt Git.** `git rev-parse` échoue à la racine, dans `sdk` et dans `sdk\Engine`. Rien ne permet de revenir en arrière après une suppression. Une purge de masse sans contrôle de version n'est pas un risque « faible », c'est une perte définitive.
2. **Aucun harnais de non-régression visuelle.** La invariant demandée — « exactement les mêmes résultats de rendu » — n'est vérifiable par rien aujourd'hui. `capture.rs` écrit des PNG « to see what reaches the screen » à moitié résolution (`Modules/Graphics/src/capture.rs:1-3`), en plus derrière la feature `diagnostics` et la variable `GTA6_CAPTURE`. Une recherche `golden|reference image|pixel.*compare|diff.*png` sur tout `Modules` et `Main` retourne **zéro résultat**. Personne ne peut donc certifier qu'une suppression n'a rien changé.
3. **La session « Boss » écrit dans le même arbre en ce moment.** 7 fichiers ont été modifiés après le 26/11 00:00 (`Graphics/src/host.rs`, `draw` non, `texture.rs`, `pipeline.rs`, `pipeline/host.rs`, `pipeline/make.rs`, `Formats/src/texture.rs`, `copystat.rs`). Toute conclusion de cet audit a une date et périmera sur ces fichiers.

Ce qui est réellement récupérable, chiffré :

| Gisement | Fichiers | Octets | Risque |
|---|---:|---:|---|
| Caches cargo redondants (`Engine\target`, `Build\rust-diag`) | 16 049 | 10,2 Go | nul — reconstruit |
| `Build\publication` (31 copies datées) + `package` + `smoke` + `autodetect-proof` | 185 | ≈290 Mo | très faible |
| Runtime C++ legacy hors launcher | 88 | 36 050 lignes (dont 22 211 de tests C++) | moyen — à prouver d'abord |
| Sous-systèmes derrière un commutateur éteint par défaut | ~12 fichiers | ~4 500 lignes | élevé sans image de référence |
| Outillage CLI lié dans le binaire de jeu | 6 fichiers | 3 753 lignes | moyen |
| `Build\legacy-root` | 3 | 3 Mo | nul |

Total réaliste **sans toucher au comportement** : ~10 Go et ~16 200 fichiers de données dérivées, et **8 200 à 41 000 lignes** selon qu'on accepte ou non de couper l'ancien runtime C++.

## 1. Périmètre mesuré

```
content        213 624 MB   109 fichiers   <- le jeu, intouchable
sdk             32 574 MB  48 700 fichiers
cache            2 297 MB  10 780 fichiers
saves              63 MB      22 fichiers   <- progression utilisateur
root + autres       5 MB      21 fichiers
```

Deux relevés à 40 minutes d'écart donnent `sdk` à 31 964 puis 32 574 Mo et `Build\rust-diag` de 8 791 à 9 643 fichiers : **l'arbre grossit pendant l'audit**, preuve que la session concurrente compile dans le même répertoire. Les chiffres d'artefacts sont des instantanés, pas des constantes.

Le code lui-même :

| Corps | Fichiers | LOC | Rôle |
|---|---:|---:|---|
| Rust `Modules` + `Main` + `Builder` | 152 | 138 143 | le moteur, l'exécutable livré |
| dont code de test inline `#[cfg(test)]` | 106 fichiers porteurs | 23 644 | jamais dans le binaire |
| dont `*_tests.rs` + `*/tests/` | 8 | 4 823 | 309 seulement en intégration |
| C++ `Engine\Runtime` | 88 | 36 050 | **22 211 dans `test\`** (62 %), 13 839 ailleurs |

Le ratio test/code est donc de **20,6 %** en Rust. Ce n'est pas de la dette, c'est le prix d'un moteur qui prouve ce qu'il fait — mais cela explique une partie du temps de compilation, et le fait que 106 fichiers sur 152 mélangent production et test.

## 2. Fichiers orphelins

Mesure : chaque nom de fichier `.rs` confronté à l'ensemble des déclarations `mod X;` / `#[path]` du workspace.

**Résultat : 3 fichiers non déclarés, tous légitimes.** Ce sont les tests d'intégration (`Modules/Loader/tests/load_probe.rs` 264 lignes, `Modules/Loader/tests/title_dlls.rs` 16, `Modules/Platform/tests/no_dll_planting.rs` 29), que Cargo découvre par convention de répertoire, pas par `mod`.

J'ai refait le comptage deux fois. Ma première passe annonçait 17 modules « sans appelant » (`tiles.rs`, `memory.rs`, `shadow.rs`…). **C'était faux** : mon expression régulière excluait les chemins `crate::tiles::`. Vérifié par grep direct : `tiles::` a 18 références externes, `shadow::` 111, `framelog::` 58, `copystat::` 85. Aucun module du crate graphique n'est orphelin.

Côté C++, 6 fichiers de test ne sont cités dans aucune cible (`Runtime/test/test_pe_loader_bounds.cpp`, `test_runtime_types.cpp`, `vk_command_replay_test.cpp`, `vk_compute_test.cpp`, `vk_harness.cpp`, `vk_store_test.cpp`). Ce sont les seuls vrais orphelins de l'arbre source.

Côté shaders : la traduction DXIL est pilotée par les conteneurs du titre, pas par un dossier de shaders sources. Le seul chemin où un shader compilé n'est jamais utilisé est le cache disque (`cache\shaders`, 1 414 Mo, 10 620 shards blake3) — dérivé, auto-retraduit s'il manque (`shader_cache.rs:104` `None => translate(container)`).

**Conclusion partielle : il n'y a pas de fichiers morts à cueillir. Le nettoyage ne passera pas par la suppression de fichiers isolés.**

## 3. Code mort

Le mort réel n'est pas dans les fichiers, il est dans les configurations de compilation et les commutateurs.

### 3.1 Jamais lié dans aucun binaire

14 noms de variables lus dans le code n'apparaissent dans **aucun** des trois binaires présents (livré, release rebuild, diag) : `xgamesave.rs` (3), `Main/run.rs` (2), `bcpack.rs` (2), `xma.rs` (2), `Loader/threads.rs` (2), `tiles.rs` (1), `profile/tests.rs` (1), `thunks.rs` (1). Ce sont des crochets de test dont plus rien ne dépend.

### 3.2 Une abstraction promise et jamais remplie

`sdk\Engine\Modules\Title\src\lib.rs:18` :

```rust
/// Builds we support. Empty until the executable is available.
pub const KNOWN_BUILDS: &[KnownBuild] = &[];
pub fn identify(blake3_hex: &str) -> Option<&'static KnownBuild> { … }
```

Le jeu est présent (`content\Game\game_scarlett_master.exe`, paquet validé à 109 fichiers). `identify()` retourne donc `None` à chaque appel, depuis `Main/src/run.rs:25`. Le type `KnownBuild`, la table et la recherche sont morts par construction — soit on remplit la table avec l'empreinte réelle du build, soit on supprime les 25 lignes.

### 3.3 Commutateurs : le vrai cimetière

234 variables `GTA6_*` déclarées dans le code. Test de présence nom par nom dans les binaires (ma première méthode par regex était fausse, les chaînes fusionnent dans `.rdata` ; j'ai rejoué en recherche littérale) :

- **184 présentes dans le `GTA6.exe` livré** ;
- 36 de plus dans le build `diag` ;
- 14 jamais liées.

Donc 184 chemins alternatifs voyagent dans le binaire de production. Les sous-systèmes entiers derrière un commutateur éteint par défaut, vérifiés ligne à ligne :

| Fichier | LOC | Commutateur | Preuve du défaut |
|---|---:|---|---|
| `Graphics/src/shadow.rs` | 4 636 | partiellement `GTA6_KEEP_SNAPSHOTS`, `WIDE_*`, `MERGE_*` | actif, mais 5 variantes internes |
| `Graphics/src/indirect.rs` | 2 842 | `GTA6_INDIRECT_WINDOW_CHECK` off | agent + grep |
| `Graphics/src/inplace.rs` | 1 820 | `GTA6_INPLACE` → `unwrap_or(0)` | `inplace.rs:94-101` |
| `Graphics/src/queue2.rs` | 1 218 | `GTA6_QUEUE2` off | doc `queue2.rs:1-2` « off by default » |
| `Graphics/src/tiles.rs` | 1 865 | partiel `GTA6_LEVELS_ON_DEMAND` off | agent |
| `Graphics/src/spread.rs` | 295 | `GTA6_SPREAD` → `_ => 0` | `spread.rs:41-44` |
| `Graphics/src/plaincopy.rs` | 352 | `GTA6_COPY_PLAIN` off | `plaincopy.rs:62` |
| `Graphics/src/cardmeter.rs` | 421 | `GTA6_CARD_METER` = diagnostics | `cardmeter.rs:100-103` |
| `Graphics/src/ambient.rs` | 247 | actif à 0,6 | voir §7.1 — **attention, change l'image** |

Les points d'entrée de `queue2` sont tous de la forme `if let Some(second) = crate::queue2::second().filter(…)` (`host.rs:4697`, `4731`, `5148`, `5758`, `10294`) : avec le défaut, la branche n'existe pas à l'exécution.

### 3.4 Hors `diagnostics` : 5 630 lignes déjà absentes du jeu

Classification des déclarations de modules par attribut (méthode corrigée : je ne regarde que la chaîne continue d'attributs directement au-dessus du `mod`, sinon le `cfg` du voisin est attribué au mauvais fichier) :

- 4 modules sous `cfg(feature = "diagnostics")` : `profile.rs` 2 961, `copystat.rs` 1 483, `capture.rs` 962, `Loader/stacks.rs` 224 → **5 630 lignes qui ne sont pas dans le binaire livré** ;
- 25 modules sous `cfg(windows)` (36 365 lignes) — tous retenus, on est sur Windows ;
- 43 modules sans condition (34 515 lignes).

Ces 5 630 lignes ne coûtent rien en production. Elles coûtent en révision et en temps de compilation de la feature `diag`, et surtout elles sont la seule instrumentation disponible (§9).

## 4. Doublons

### 4.1 Duplication textuelle : quasi nulle

Hachage normalisé des corps de fonction de 12 lignes et plus, sur les 138 000 lignes : **6 groupes**, 7 exemplaires surnuméraires, ~90 lignes au total. Le plus net : `process_times`/`thread_times` (20 lignes) écrits trois fois — `copystat.rs`, `framelog.rs`, et un second dans `copystat.rs`.

Aucun fichier rigoureusement identique. **L'accusation de « copies mémoire / implémentations équivalentes » ne tient pas au niveau du texte.**

### 4.2 Duplication architecturale : réelle et chère

Ce ne sont pas des copies, ce sont **plusieurs stratégies concurrentes pour la même corvée**, chacune gardée vivante par un commutateur :

- **Copier la mémoire du titre vers la carte** : `shadow.rs` (copies persistantes + pages sales), `inplace.rs` (la mémoire du titre ouverte comme mémoire de la carte, zéro copie, éteint par défaut), `plaincopy.rs` (copie naïve avec retour, éteint par défaut). Trois fichiers, 6 808 lignes, une seule stratégie active par lancement.
- **Les files GPU** : `queue.rs` (1 772 lignes, les files COM du titre) + `queue2.rs` (1 218 lignes, files de copie supplémentaires, éteintes). Le second n'est pas un remplacement, c'est une branche.
- **Les instruments de compte** : `framelog.rs` (761), `copystat.rs` (1 483), `cardmeter.rs` (421) tiennent chacun sa propre table de compteurs avec ses constantes de nom. `copystat.rs:1075-1077` appelle `framelog::add` — ils sont chaînés, pas redondants, mais trois vocabulares de mesure coexistent.
- **Deux signatures publiques pour un réglage** : `pipeline.rs:877 pub fn use_pipeline_cache(dir)` ne fait que déléguer à `pipeline/library.rs:61`. Wrapper pur.
- **Trois arbres cargo** pour le même workspace : `Engine\target` (4 256 Mo / 6 406 fichiers), `Build\rust` (20 096 Mo / 31 511), `Build\rust-diag` (5 769 Mo / 8 791). Vérifié par MD5 : leurs `GTA6.exe` sont trois binaires différents. Cause : `Engine\.cargo\config.toml` pose `target-dir = "../Build/rust"` en **relatif**, résolu depuis le répertoire courant, et `cache\perf-test\build-diag.ps1:3` écrase `CARGO_TARGET_DIR`. 30 121 Mo de cache pour un moteur qui n'a besoin que d'un arbre (deux au plus : release + diag).

### 4.3 Rust **et** C++ sur le même terrain

`Engine\Runtime\shims\d3d12_xs_rootsig.cpp` + `src\root_signature.cpp` d'un côté, `Modules\Shader` et `Modules\Graphics\src\root.rs` de l'autre : la racine D3D12, les descripteurs (`descriptor_table.h`, `gfx10_descriptors.h` contre `Graphics\src\descriptor*`), le détilement (`resource_tiling.h` contre `Graphics\src\tiles.rs`) et le chargement PE (`pe_loader.cpp` contre `Modules\PE` + `Modules\Loader`) existent **dans les deux langages**.

`package.ps1:297-298` ne livre que deux exécutables : `GTA6.exe` (Rust) et `Launcher.exe` (C++, `Runtime\launcher\main.cpp`). Le cible CMake `gta6rt` → `GTA6Runtime.exe` n'est citée **nulle part** hors de son propre `Runtime\README.md` et du script qui le fabrique. `Build\legacy-root\` contient d'ailleurs un `GTA6Runtime.exe` — et zéro référence à `legacy-root` dans tout le dépôt.

**Don : 13 839 lignes de C++ de production doublurées, plus 22 211 lignes de tests C++ qui testent le chemin non livré.** C'est le plus gros gisement de lignes de tout l'audit. À confirmer par le fondateur avant d'y toucher, parce que ces tests C++ sont peut-être le seul endroit où certaines hypothèses GPU sont jouées isolément.

## 5. Graphe de dépendances

Niveaux réels, **aucun cycle** :

```
Core ─┐  (config, logging, policy « ensure_outside_repo »)
PE  ──┤
      ├── Loader ──┐
Formats ───────────┼── Platform ── Main (GTA6.exe)
Pipeline ──────────┤                │
Shader ────────────┴── Graphics ─────┘   (+ Main → Shader[feature host])
Title ──────────────────────────────────── Main
Builder (xtask, isolé)
```

`Cargo.toml` vérifié crate par crate : Graphics → {Formats, Pipeline, Shader} ; Platform → {Graphics, Loader, PE, Formats} ; Main → {Core, PE, Loader, Platform, Shader+host, Title}. **Zéro dépendance circulaire, donc rien à casser pour fusionner.**

Trois raccords discutables :

1. **`Graphics` ré-exporte des crochets mémoire-titre.** `lib.rs:78-85` : `pub use host::on_failure`, `pub use inplace::{title_memory_freeing, …}`, `pub use watch::{title_memory_written, writing as kernel_will_write}`. La couche GPU connaît la gestion mémoire du titre, et `Platform/src/modules/xmem.rs` vient lire ces symboles dans Graphics. Le sens de la dépendance est défendable (Graphics possède les pages) mais la ré-exportation en fait une API implicite.
2. **`Pipeline` est un crate de 182 lignes pour un trait et un cache, avec un seul implanteur** (`Graphics/src/shader_cache.rs:16,116`). Deux crates (`Title` 243, `Core` 424) sont de vraies couches ; `Pipeline` est de la cérémonie comptable — le fondre dans `Graphics` supprime un crate, un `Cargo.toml`, un `Cargo.lock` d'entrée.
3. **`gta6-title::KNOWN_BUILDS` vide** (§3.2) : le crate existe, son identifiant ne sert à rien.

Couplage interne à Graphics : le module le plus appelé est `object.rs` (111 références qualifiées hors de son fichier), puis `resource.rs` (60), `host.rs` (49 dont 33 depuis `Platform/modules/kernel.rs`). `host.rs` à **10 551 lignes** est le vrai monorefichier : 30 variables d'environnement lues dedans, 96 attributs `cfg(diagnostics)`. Aucun couple de fichiers en appel mutuel détecté.

## 6. Dossiers classés

| Dossier | Verdict | Motif mesuré |
|---|---|---|
| `content\` | **essentiel — intouchable** | 109 fichiers, 208,62 Gio, paquet validé |
| `sdk\Engine\Modules\{Core,PE,Loader,Formats,Shader,Graphics,Platform}` | **essentiel** | chemin jeu, 0 orphelin |
| `sdk\Engine\Modules\Title` | **simplifiable** | 243 lignes, table de builds vide |
| `sdk\Engine\Modules\Pipeline` | **fusionnable dans Graphics** | 182 lignes, un seul client |
| `sdk\Engine\Main` | **à scinder** | 2 327 lignes mélangeant le jeu (`run.rs` 400) et 4 sous-commandes d'outillage (1 509) — les deux sont dans le même exe |
| `sdk\Engine\Builder` | **essentiel hors production** | xtask de 286 lignes, jamais lié |
| `sdk\Engine\Runtime\launcher` | **essentiel** | produit `Launcher.exe`, livré |
| `sdk\Engine\Runtime\{src,shims}` | **potentiellement supprimable** | cible `gta6rt` non référencée hors son README ; 13 839 lignes ; **à prouver avant** |
| `sdk\Engine\Runtime\test` | **potentiellement supprimable avec le-dessus** | 55 fichiers, 22 211 lignes, 6 jamais compilés |
| `sdk\ThirdParty\TaskQueue` | **simplifiable** | ne sert que `gta6rt` et les shims C++ ; 22 fichiers |
| `sdk\Tools\Build` | **essentiel** | 11 scripts, dont 8 hachés dans `build-info.json` |
| `sdk\Tools\Generator` | **à trier** | 6 générateurs ; lesquels sont rejoués ? (non vérifié) |
| `sdk\Docs` | **simplifiable** | 11 fichiers ; `Formats/src/lib.rs:3-6` annonce « Planned: BCPack, XMA » alors que les deux sont en production |
| `sdk\Build\rust` | garder **un** arbre | 20 096 Mo |
| `sdk\Build\rust-diag` | **fusionnable** avec `rust` | 5 769 Mo ; sa seule définition vit dans `cache\perf-test\build-diag.ps1` |
| `sdk\Engine\target` | **supprimable** | 4 256 Mo ; héritage d'avant le `target-dir` partagé — vérifier qu'aucun script ne le cite encore |
| `sdk\Build\publication` (31 dirs) + `publication-backups` | **à réduire à 1 + 1** | 563 Mo ; `package.ps1:417-432` ne demande que le précédent |
| `sdk\Build\legacy-root`, `smoke`, `autodetect-proof`, `package` | **supprimables** | 3+5+4+5 fichiers, aucun lien unique |
| `cache\{shaders,pipelines,images}` | **dérivé, purgeable** | 1 795 Mo, se re-traduit tout seul |
| `cache\{perf-test,profiles}` | **NE PAS TOUCHER** | scripts et mesures uniques, non reproductibles |
| `saves\`, `cfg\`, `assets\`, `licenses\`, `README.md` | **essentiels / seule copie** | progression, scénarios de profil, artwork source de l'icône (hash exigé) |
| `NVIDIA Corporation\umdlogs`, `logs\`, `crash_logs` | **supprimables** | 0 à 4 fichiers, journaux |

## 7. Systèmes qui coûtent en maintenance

### 7.1 Un système temporaire devenu permanent, et qui touche l'image

`Modules\Graphics\src\ambient.rs`, 247 lignes, commentaire d'en-tête :

> « Grand Theft Auto VI's indirect diffuse light comes from probes it fills by tracing rays, **which do not run here yet** … whatever the sun does not reach directly is black. Right after that program, **its output is replaced by a constant** … `shortcut:` the same light everywhere, from everywhere; **gone once rays run**. »

Le moteur compile donc un HLSL de secours (`D3DCompile`, `SOURCE` à `ambient.rs:56`) et écrase l'entrée du titre `CS_ScreenProbes_TemporalResolve_*` (`pipeline.rs:160-161` le reconnaît par signature, `draw.rs:2369-2377` l'appelle). Conséquence directe pour le mandat : **l'« identité visuelle » à préserver n'est pas la sortie du titre, c'est la sortie du titre + cette compensation.** Un nettoyage qui touche `ambient.rs` change l'image ; un nettoyage qui le garde conserve un bidouillage auto-déclaré. À trancher par le fondateur, pas par moi.

Le marqueur d'auteur `shortcut:` apparaît **164 fois** dans le code — c'est un catalogue greppable de toutes les compensations en place (`Formats/src/texture.rs` : pas d'adressage XOR ni MSAA, pas de HTILE/CMASK/FMASK/DCC).

### 7.2 Deux cents interrupteurs sans registre

234 variables, lues à la volée par `std::env::var` dispersés (`host.rs` en lit 30, `draw.rs` 18, `shadow.rs` 13, `diff_tests.rs` 12), **sans helper central ni registre**. 186 des 234 n'apparaissent dans aucun `.md`, `.toml`, `.ps1` ou `.json` du dépôt. Le `README.md` n'en documente que 5 + la série `GTA6_PROFILE_*`. Une A/B de performance est donc rejouable uniquement par quelqu'un qui connaît la variable de mémoire.

### 7.3 L'outillage dans le binaire de jeu

Le `GTA6.exe` livré contient les sous-commandes `inspect`, `census`, `translate`, `warm`, `shader-info`, `--disasm` (présence des chaînes vérifiée dans le binaire). LOC liées pour cela : `Main/src/{translate 1005, shader 227, inspect 153, census 124}` + `Shader/src/emit/host.rs` 1 460 + `Shader/src/gfx10/sp3.rs` 784 = **3 753 lignes**. `emit/host.rs` est correctement isolé par `feature = "host"` (`emit/mod.rs:87-88`), mais `Main/Cargo.toml:15` l'allume **sans condition** — donc le jeu l'embarque. `sp3.rs` n'a **aucun gate** : 784 lignes d'impression SP3 liées pour un seul appelant, la commande `ShaderInfo --disasm` (`Main/src/shader.rs:223`).

### 7.4 Ce qui est « legacy » sans être mort

49 occurrences de `legacy` dans le code, presque toutes dans le crate Shader (`emit/lower.rs` 34, `bitcode/opt.rs` 5). Il s'agit de la fidélité aux instructions RDNA2 (`v_mul_legacy`, `legacyF16ToF32`, `cbufferLoadLegacy`) — **c'est ce qui donne des résultats identiques**. À ne pas confondre avec de la compatibilité historique : je ne recommande aucune suppression ici, et j'appelle ce piège parce qu'un tri automatique les marquerait.

### 7.5 Faux positifs à ne pas nettoyer

`Modules\Shader\src\emit\bitcode\census.rs` (174 lignes) n'est pas sous `cfg(test)` alors qu'il ne sert que l'outillage : il est lié, et son coût d'exécution dépend de `GTA6_SHADER_CENSUS` (`census.rs:4-6`, `emit/bitcode.rs:383`). Idem `bvh.rs` dont le module `tests` interne est bien gate (`bvh.rs:286-287`) alors que le reste du fichier est production.

## 8. Impact de chaque suppression

| Action | Mémoire vive | VRAM | Temps de build | Complexité | Risque de régression |
|---|---|---|---|---|---|
| Supprimer `Engine\target` + `Build\rust-diag`, un seul `target-dir` | 0 | 0 | −9,8 Go de disque, I/O d'explorer/antivirus, **coût : un rebuild complet** (durée non mesurée ici) | 2 chemins de build → 1 | **nul** (reconstruit) |
| Purger `publication` à 1 + 1, `legacy-root`, `smoke`, `autodetect-proof`, `package` | 0 | 0 | négligeable | −34 dossiers | **nul** — vérifier `publication-backups` dernier |
| Vider `cache\shaders` + `pipelines` + `images` | −? | −? | 0 | — | **nul sur le rendu** ; premier lancement = re-traduction complète, plusieurs minutes (warm-up prévu `shader_cache.rs:86-96`) |
| Retirer `Title::KnownBuild`/`identify` | 0 | 0 | marginal | −25 lignes | **nul** (toujours `None`) |
| Fondre `Pipeline` dans `Graphics` | 0 | 0 | marginal (−1 crate) | −1 crate, −1 dossier, −2 fichiers | **faible** — 2 sites à réécrire (`shader_cache.rs:16,116`) |
| Couper un sous-système éteint (`queue2`, `inplace`, `spread`, `plaincopy`, variants `indirect`/`tiles`) | 0 (déjà non exécuté) | 0 | −3 à −8 % de compilation du crate Shader/Graphics (estimation, **non mesurée**) | −4 500 à −6 800 lignes, −12 fichiers | **moyen à élevé** : ce sont des leviers de performance actifs. La session « Boss » teste justement `GTA6_LEVELS_ON_DEMAND`, `GTA6_CARD_BUFFERS*`, `GTA6_KEEP_SNAPSHOTS*` aujourd'hui. Supprimer = perdre l'outil du chantier en cours |
| Supprimer le `gta6rt` C++ + ses tests (hors launcher) | 0 | 0 | suppression d'un build MSVC complet | −13 839 lignes C++, −22 211 lignes de tests, −22 fichiers TaskQueue, −1 dossier | **élevé sans preuve** : il faut d'abord établir qu'aucune sonde de perf ne s'appuie sur `GTA6Runtime.exe`. Référence actuelle : seulement `Runtime\README.md` |
| Sortir l'outillage CLI de `GTA6.exe` | 0 | 0 | −3 753 lignes liées dans le binaire de jeu | 1 binaire → 2 entrées | **moyen** : les scripts `profile.ps1`/`workspace.ps1` appellent ces sous-commandes ; à rediriger vers le binaire outil |

Rien ici ne fait gagner de FPS : les chemins éteints ne s'exécutent pas. Le nettoyage sert la maintenabilité, le temps de compilation et la clarté du profilage. **À dire plainly : si l'objectif est 30 FPS, ce chantier est un concurrent du chantier de performance, pas un accélérateur.** Les goulots mesurés de la session « Boss » sont la sérialisation CPU→GPU→copy-back (363 ms dont 162 ms de préparation hôte), pas le code non exécuté.

## 9. Plan de nettoyage

### Phase 0 — Portes avant toute suppression (½ jour, obligatoire)

1. **Initialiser Git** sur `sdk` (pas sur `content`, 208 Gio), avec `.gitignore` sur `Build\`, `target\`, `cache\`, `saves\`. Premier commit = état validé `d3eaaa0f…` du 25/11.
2. **Figure de référence de rendu.** Jouer une scène deterministe en build `diag` avec `GTA6_CAPTURE=<dossier>` et consommer les PNG dans un comparateur pixel (seuil + masque) commité dans le dépôt. Sans cette porte, les phases 2 à 5 sont interdites : aucune suppression ne serait prouvable.
3. **Registre des commutateurs.** Un tableau `docs/switches.md` généré par script (234 noms, défaut, fichier, porté ou non par une figure de test). Coût : une après-midi. Bénéfice : toute la suite devient découvable.
4. Vérifier que la session « Boss » est arrêtée ou sur une branche séparée avant toute écriture.

### Phase 1 — Suppression sans risque (½ jour, ~10 Go, ~15 400 fichiers)

Purger, dans cet ordre et commit par commit : `sdk\Engine\target` → `sdk\Build\rust-diag` → `sdk\Build\publication` (garder le plus récent) → `sdk\Build\package`, `smoke`, `autodetect-proof` → `sdk\Build\legacy-root` → `logs\`, `crash_logs\`, `NVIDIA Corporation\` → les 6 fichiers de test C++ jamais compilés → `Title::KNOWN_BUILDS`/`identify`.

Porte de sortie : `build-for-install.ps1`, `package.ps1 -VerifyOnly`, `cargo test -p gta6 --locked --offline`, `test-apply-icon.ps1` tous verts. Ne pas toucher à `cache\perf-test`, `cache\profiles`, `saves\`, `cfg\`, `assets\`.

### Phase 2 — Simplification des modules (2 à 3 jours)

Un seul `target-dir` absolu (corriger le relatif `../Build/rust`), et la cible diag dérivée du même arbre (`--profile diag`) au lieu d'un `CARGO_TARGET_DIR` improvisé dans un script de cache. Fusion de `gta6-pipeline` dans `gta6-graphics`. Réécriture de `Formats/src/lib.rs` (supprimer les mentions « Planned » périmées). Passage de `sp3.rs` sous `#[cfg(any(test, feature = "tooling"))]`, et du feature `host` de `gta6-shader` sous une feature `tooling` de `Main` éteinte en build release de jeu.

Porte de sortie : même quadrette + `GTA6.exe` comparable à la figure de référence.

### Phase 3 — Fusion des systèmes redondants (3 à 5 jours, une stratégie par corvée)

`queue.rs` + `queue2.rs` en une seule politique de soumission ; `shadow.rs` / `inplace.rs` / `plaincopy.rs` : une stratégie retenue, les autres derrière le registre de Phase 0, une décision datée par le fondateur, puis suppression. Une seule table de compteurs pour `framelog` / `copystat` / `cardmeter`. Supprimer le wrapper `pipeline::use_pipeline_cache`.

Règle : chaque fusion se joue **après** une figure de référence identique, et se commit séparément.

### Phase 4 — Nettoyage profond (5 à 10 jours)

Décision sur le C++ `gta6rt`. Si confirmé non utilisé : retirer `Runtime\src`, `Runtime\shims`, `Runtime\test`, `ThirdParty\TaskQueue`, la cible `gta6rt` du CMake, `GTA6TLS.dll`, et la ligne `native.manifest`/`native.launcher` des `keyInputs` (⚠ la modification de `package.ps1:354-355` casse la réconciliation de `build-info.json` — à faire dans le même commit). Sinon : acter que le C++ est un banc d'essai, le sortir de `sdk\Engine\Runtime` vers un dossier propre et le documenter comme non livré.

En parallèle : découper `host.rs` (10 551 lignes) et `lower.rs` (12 155 lignes) sur leurs coutures naturelles (mesure : `host.rs` porte 30 commutateurs, `lower.rs` 34 mentions legacy) ; sortir les 23 644 lignes de tests inline dans `tests/` quand le module testé le permet, pour que la revue de production ne porte plus que sur le code lié.

### Phase 5 — Architecture cible

```
sdk\
  Engine\
    Modules\ Core PE Loader Formats Shader Graphics Platform
    Game\      GTA6.exe  (jeu seul : run + moteur, zéro CLI, zéro outillage)
    Tool\      gta6tool.exe (inspect, census, translate, warm, shader-info, sp3)
  Tools\Build\  (scripts, dont un seul registre de profils)
  Docs\
  Bench\       (ce qui est aujourd'hui orphelin dans cache\perf-test)
  Build\       (rust\ — un arbre, profils release|diag|test)
cache\         (shaders|pipelines|images — purgeable, jamais versionné)
content\ saves\ cfg\ assets\            (inchangés)
```

Cible chiffrée : 422 fichiers de source → ~330 après phase 4 ; 138 143 + 36 050 LOC → ~110 000 si le C++ part ; 3 arbres cargo → 1 ; 31 répertoires publiés → 1 ; 234 commutateurs → un registre, et seulement les chemins prouvés utiles.

## 10. Non mesuré, et ce qui reste à prouver

- **Durée de rebuild** après purge des caches : non chronométrée. Annoncer un chiffre serait une invention.
- **Part exacte du temps de compilation** attribuée aux modules diagnostics et aux sous-systèmes éteints : estimation 3 à 8 %, non jouée.
- **Le défaut de 220 des 234 commutateurs** : 14 seulement ont été lus ligne à ligne. Le classement « 60 opt-in » de mon script est heuristique (même ligne, `is_some()`), pas une preuve.
- **Ce que couvre réellement la suite de 643 tests déclarés** (dénombrement `#[test]`/`#[tokio::test]` par grep, pas une exécution fraîche) vis-à-vis des chemins derrière commutateur : non instrumenté. Un `cargo llvm-cov` sur une session de jeu dirait quelles lignes ne sont jamais exécutées — c'est l'outil qui manque le plus à ce chantier, et il est impossible tant que deux agents écrivent dans le même arbre.
- **`Tools\Generator\*.py`** (6 générateurs) : lesquels sont rejoués, lesquels ont produit un fichier figé dans le dépôt — non vérifié.
- **Les 11 fichiers de `sdk\Docs`** : lesquels décrivent un chemin encore présent — non vérifié ligne à ligne.
- **Les stubs DLL de `Platform`** : lesquels sont réellement atteints par le titre, lesquels ne sont là que pour satisfaire un chargement. Un agent lancé sur ce périmètre a épuisé son budget (150 tours, 158 appels) **sans rendre de rapport** ; je n'ai vérifié moi-même que le fait que quatre DLL sont chargées et que les imports sont résolus sans manque. Le tri atteignable/non atteignable reste à faire.
- **La surface `cfg(windows)`** : 36 365 lignes ne compilent que sous Windows. Si un port hors Windows n'est pas au programme, c'est un candidat de taille — mais je n'ai aucune preuve d'intention dans le dépôt.
- **L'exhaustivité de mon extraction de `lower.rs`** : je n'ai listé que les déclarations ancrées en colonne 0 ; des items publics dans des `impl` imbriqués ont pu m'échapper.

## 11. Recommandation

Ne pas lancer de purge de fichiers. Le projet n'en a pas besoin, et les trois premières mesures demandées (orphelins, code mort, doublons textuels) reviennent presque vides — c'est le signe d'un arbre déjà tenu.

Ce qui doit se faire, dans l'ordre : **Git**, puis une **figure de rendu de référence**, puis le **registre des 234 commutateurs**, puis Phase 1 (10 Go sans risque). Avant la phase 3, il faut aussi décider si ce chantier passe avant la performance : aujourd'hui le moteur est à 2,8 FPS mesurés et le nettoyage ne changera pas ce chiffre.
