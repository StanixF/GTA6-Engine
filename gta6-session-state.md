# État de session — GTA VI (couche traduction Rust) — 30/11/2026

## But actif (goal-a0238c363374676c) : ≥ 15 fps EN JEU (médiane ≤ 67 ms, vraie 4K, sans baisse de qualité). Autonomie totale.

## main @ 48a5be7 ; travail des 28-30/11 porté par les commits `a220afb` (journal partagé), `97ef766` (touches scriptées hors diagnostic), `ad0c555` (tour des textures + captures), `d151171` (pipeline mesh vers cible entière), `0054b21` (préparation parallèle sûre + README public), `ddbc337` (préflight r65 et paire r66 rejetée), `4af0115` (déplacement sans clone des étapes différées), `927e80c` (arrêt automatique sans gameplay), `6eee9a5` (pool d'uploads one-shot + preuves r69), `a3780f5` (preuves r70/r71, garde-fou de titre et état de soumission asynchrone) et `48a5be7` (un verrou de descripteurs par heap entrelacé)
- a220afb feat: shared journal read + the title's real 2560x1440 grid · a83cafc docs: résidence stable en jeu, knobs preload −22 %, carte 122 ms de listes
- f6f4f9b docs: TEXTURE_NO_WAIT plat + décomposition bind · f2d98b2 feat: EARLY_SIGNAL (plat, OFF) · 98c9180 feat: STALE_RISK (paie −22 ms, env-gated OFF)
- Portes fraîches du 30/11 sur le lot `4af0115` : fmt sans différence, `cargo check --release` sans diagnostics, clippy diagnostics `-D warnings` sans avertissement, build diagnostic réussi ; **286 tests graphiques + 129 tests plateforme + 1 test d'intégration passent, 0 échec, 6 tests graphiques ignorés**. Le test groupé des descripteurs avait d'abord échoué parce qu'il exigeait que l'allocateur rembobine son curseur annulaire ; corrigé pour vérifier les slots libres et l'idempotence, sans changer l'allocateur.

## ÉTAT MESURÉ DU 29/11 — remappage démonté et partagé par appelant : la moitié est notre copie, le regroupement est **adopté** (paire 360 s), la cible est la carte (208 ms de listes) ; objectif non atteint
- **La moitié du remappage est notre copie, pas le titre** (correction du 29/11 après-midi). `GTA6_XMEM_METER=1`
  sur `…-xmem-split-jeu-r33a` (binaire `d20de0f52f05c44a…`, 327 744 appels) donnait 141,1 s dont **136,6 s (96,8 %)
  d'appels Windows** et **77,5 s (54,9 %) de « rendre la vue d'avant »** (598 µs par vue reprise, 2 µs quand il n'y
  a rien à reprendre) : le démontage est vrai, mais il avait été lu comme « ce n'est pas notre code ». Le compteur
  sépare maintenant les appelants : sur `…-sonde-corrigée-appelants-r38a` (binaire `1e02372296a38279…`,
  438 464 appels, 29,0 s), **`map_alias` — notre copie de mappings de pages — fait 173 914 appels = 39,7 % des
  appels et 14,5 s = 50,1 % du temps** ; en jeu sur scène posée, frame 313,0 ms, `remapping:` 631 appels /
  **108,1 ms**, 2 816 draws. `…-copie-de-pages-deja-faite-r39a` (binaire `6cfad2c8dd6529b9…`, 358 336 appels)
  confirme : alias 33,0 % des appels / 44,1 % du temps, vues reprises 16,8 s = 46,8 %.
- **Faux négatif retiré : la sonde « déjà juste » était aveugle.** R36a (`44578f7402eb9480…`, 371 200 appels)
  comptait **0** remappage déjà juste, parce qu'elle cherchait une vue **clée sur l'adresse** alors que les vues
  couvrent plusieurs pages. Le contrôle r37a (`…-control-remap-deja-juste-r37a`, 248 256 appels) l'a prouvé :
  `at_base` restait 0 pendant que 42 % des appels renvoyaient une vue. Sonde corrigée (recherche **couvrante**,
  comme `unmap`) + test positif `a_remapping_of_the_same_pages_is_recognised`. **Aucune conclusion n'a été gardée
  du zéro de r36a.** Restent comme faits : `views` 133-184 k, `already committed` 70,1 % (r36a), plateau de
  mémoire, et le coût mesuré **compteur éteint** (r34a : 341 appels / **162,2 ms** par frame à 3 033 draws) —
  l'instrument n'invente donc pas les 108-190 ms.
- **Plateau, pas fuite : le titre garde son pool.** « MB libres » 43 134→30 566 (r33a), 43 583→31 127 (r32a),
  44 337→30 525 (r31a) — même plancher ~30 500, soit ~12,5 Go tenus. Jauges nouvelles (`…-r35b`) :
  **122 899 vues mappées, 114 096 pages tenues (≈7,1 Go), 0 page rendue**. `XMemFreePhysicalPages` raye
  l'inscription sans défaire les vues : désamorcer là ne reprend rien.
- **Portes restantes, dans l'ordre (§8 étape 19)** : **#1 notre copie regroupe ses vues — verdict retiré le 29/11 après-midi, puis **adopté** le soir.**
  `map_alias` posait une vue par page de 64 Kio même quand le titre demandait une plage entière
  (`kind 0`, `queue.rs:1598`) ; le regroupement est fait (test `an_aliased_range_of_consecutive_pages_is_one_view`,
  zéro « a page mapping failed »). La paire du 29/11 après-midi — `…-plage-alias-une-vue-r40a`
  (binaire `7b766d9b02cea8e8…`) contre `…-plage-alias-par-page-r40b` (binaire `6cfad2c8dd6529b9…`, mêmes touches,
  compteur allumé des deux côtés) — rendait **0,42 vue rendue par appel contre 0,37**, au lieu de la baisse attendue.
  **Mais le croisement des horodatages montre que 88-95 % des appels de ces courses précèdent la scène posée**
  (draws 3-13 pendant ~110 s sur 170 s). **En scène posée seule, le même ratio est 1,37 contre 0,56**, la bande
  draws 2 000-4 000 donnait déjà **277,4 ms de remappage contre 334,2**, et **55-68 % des appels portent une plage
  > 64 Kio** (jusqu'à 10 752 Kio) contre 6 % au régime de réservation : « les lots du titre sont page par page »
  n'était vrai que sur le menu. **Relancée en pair apparié 360 s** — `20261129-151821-plage-alias-une-vue-r41a-settle`
  contre `20261129-152435-plage-alias-par-page-r41b-settle`, mêmes binaires conservés, mêmes touches, clones de
  sauvegarde `saves-r41a` / `saves-r41b` à inventaire identique (81 fichiers, 66 184 789 octets). **Verdict rendu :
  le regroupement paie.** Sur 218,9 s de scène posée côté r41a : **frame 328,2 ms contre 409,1**, `remapping:`
  **156 appels / 59,6 ms contre 304 / 115,8**. Dans la bande dominante 4 000-5 000 draws (27 lectures contre 15) :
  **320,1 contre 370,7 ms** avec remapping 16,6 contre 36,4, préparations 150,6 contre 173,7, retours 6,6 contre
  12,0 — **et cartes presque égales (208,5 contre 215,8)** : tout le gain est du côté de notre fil d'envoi, ni
  pixel ni vue de rendu touché. **−19,8 − 23,1 − 5,4 ≈ −48,3 explique −50,6.** Une bande dit le contraire
  (3 000-4 000 : 1 lecture contre 4, +420,8 appels) et reste écrite. **Adoptée, et livrée** : la `GTA6.exe` jouée du
  29/11 12:26 UTC (`b227a029b5d8b370…`, 8 968 704 octets) datait d'avant ; portes rejouées au-dessus de la source
  (fmt 0 différence, clippy workspace et les deux paquets `--features diagnostics` à `-D warnings` 0 avertissement,
  396 tests verts / 0 échec sur les deux paquets, sortie 0) puis `build-for-install.ps1 -Configuration release` :
  la racine porte maintenant **`133b9f506d6a812f…`, 8 977 920 octets**, l'ancienne est conservée dans
  `sdk/Build/GTA6-livre-20261129-1326-b227a029b5d8b370.exe`. **#2** ne pas défaire ce qui montre déjà la
  bonne page : **fermée sur mesure** — `at_base` 0 et « déjà juste » 0 **restreints aux lectures posées**
  (19 840 / 45 760 / 50 368 appels, puis 77 504 et 63 872 sur la paire r41), aucune page rendue. **#3**, la seule
  encore ouverte et maintenant **bornée** : **faire ce démontage de vues ailleurs que sur le fil de soumission** —
  il reste **21,4 ms** de remappage sur l'image vraiment tenue (≥ 4 000 draws) de r41a, **86,7 ms** quand les draws
  montent à 5 000-6 000 (45,2-46,9 % sur l'agrégat de course) — ou l'**arène copiée** au lieu d'aliaser la section
  du titre — le détiled en place lit justement cette aliasing.
- **La cible a bougé (r41a : 29 lectures à ≥ 4 000 draws, tenues 207,5 s — régime jamais observé avant).** Sur
  326,1 ms d'image : **208,4 ms de temps carte dans « all other lists » (207 listes, 3,7 ms pièce)**, 61,5 ms
  envoyées par nous (573 listes), 45,6 ms de listes carte en tout, 39,6 ms de present, 29,5 ms d'autres listes de
  rendu, 21,4 ms de remappage. Cross-check sur 27/11 `20261127-114757-rt4-turn-plain-stalerisk3` (4 497 draws,
  276,5 ms) : **203,4 ms de listes carte**. Autrement dit, même un remappage parfaitement hors-fil ne fait que 6,6 %
  de l'image : **ce qui tient la 4K, c'est la carte sur les listes du titre** → tâche #29. La dernière ligne hôte de
  r41a le dit platement : **3,2 fps, 316,4 ms/frame, 4 797 draws/frame**.
- **Méthode gravée : un A/B se juge sur les lectures posées.** `sdk/Tools/perf/remap-phases.py` croise l'heure UTC
  des rapports du compteur et celle des lignes `usual frame` (draws par image) et rend les taux par phase : avant le
  premier relevé, chargement, montée, scène posée. La copie de pages vaut **55-69 % des appels et 54-66 % du temps
  en jeu**, plus qu'au tarif de course (33-40 % / 44-50 %). Conséquence : une course de 170 s ne suffit plus comme
  preuve, et les chiffres « toute course » du 29/11 se lisent comme du chargement.
- **`GTA6_REFRESH_ONCE` re-jugé sur le binaire du jour : toujours plat** (`…-r34a`, alternance 20 s/20 s, scène
  posée draws 4 969-4 988) : frame 333,7 ms ON / 350,9 ms OFF mais préparations 156,0 / 146,0 ms et copies
  96,2 / 90,5 ms — le gain de frame n'est pas porté par le levier. **Fermé**, comme le 27/11 ; la note qui
  disait « jamais mesuré » était fausse et est corrigée.
- Plancher du titre (`GTA6_RENDER_SCALE=0,5`) : **perdant de 91 %**, reste éteint (README §6.2 nonagesimus tertius decimus).

## ÉTAT MESURÉ DU 28/11 — 4K native demandée, objectif non atteint
- Paire appariée `20261128-052519-journal-shared-paired-control-4k` / `20261128-053325-journal-shared-paired-candidate-4k`, même binaire `59cb8fd2…eef51`, clones de sauvegarde identiques au départ, fenêtre 280-350, seule `GTA6_JOURNAL_SHARED` change (`0` → `1`).
- **Frame rapportée médiane : 326,70 → 312,05 ms, soit −14,65 ms / −4,49 % ; FPS médian 3,1 → 3,2.** Préparation −8,25 ms, copy-back −9 ms / −9,6 Mo, défauts de page 1 185,5 → 801. Gain réel, mais **245,05 ms au-dessus de la limite de 67 ms**.
- Chemin partagé prouvé : échantillon mûr à 3 978,5 lectures partagées/image, 2 443,8 répondues directement, 0,0 après recheck du verrou d'écriture. Quatre captures sur quatre dans chaque run, même scène de fenêtre, aucune signature fatale dans le candidat.
- `GTA6_JOURNAL_SHARED=1` est **gravé depuis le 29/11** dans `apply_play_defaults`
  (`Main/src/main.rs`) et livré dans `GTA6.exe` ; `=0` reste disponible dans le même binaire
  pour un A/B isolé. (Ligne du 28/11 : la décision était encore pendante — elle est prise.)
- **Périmètre 4K :** source présentée 3840×2160, sortie physique 3440×1440, zone 16:9 visible 2560×1440. À `GTA6_RT_SCALE=1`, le moteur ne réduit volontairement aucune cible. Des cibles internes 2560×1440, 1920×1088 et 2048×2048 sont observées : la source 4K est attestée, mais ni la présentation physique 4K ni le rendu intégral de toutes les passes internes en 4K ne sont encore prouvés.
- L'ancien meilleur état `RT_SCALE=0.25` à ~145 ms ci-dessous est une configuration différente, avec réduction interne. Il n'est pas la nouvelle baseline 4K et n'atteint pas non plus 67 ms.

## ÉTAT MESURÉ DU 27/11 — référence historique à RT_SCALE=0,25 (fenêtre honnête 280-350)
- **Env du meilleur état : GTA6_RT_SCALE=0.25 + GTA6_INDIRECT_WINDOW=1 (devenu le défaut le 29/11) + GTA6_TEX_TURN=1 + GTA6_COPY_PLAIN=1 + GTA6_STALE_RISK=1 → 144,6 / 169,2* / 148,4 ms médianes (3 runs) ≈ 6,7-6,9 fps.** (*dérive de fin de run connue.)
- Ventilation stalerisk3 (145 ms usual) : preparing **114,0** (copies **87,5** / 116 Mo, textures 15,1), gpuMs **3,1** (= ATTENTE du fil d'envoi, PAS l'occupation carte !), back 58,6 / 46 Mo (fil relay, à côté), draws 5 130.
- **DÉCOUVERTE CLÉ (gravée 6.2 nonagesimus undecimus) : à l'horloge de la carte, ~122 ms de listes/frame occupées (all other lists 95,5 en 201 + send-hash 15,8 + compare 10,4), idle 22,4, derrière nous 17,6. La frame de 145 ≈ le travail CARTE, pas seulement le CPU. Pour 67 ms il faut réduire le temps carte des listes traduites.**
- Settles ~0 partout (le saut WHY_STALE a tué la seule attente qui payait). Fil relay : ~7 ms de vrai travail, 65-75 ms d'attente carte — pas un mur.

## FERMÉ CE SOIR (gravé README 6.2 nonagesimus undecimus)
- **Résidence textures : RIEN à précharger ni compresser.** BCn déjà ; en jeu lâchers 0-1/5 s (les 22 000 évictions sont du chargement) ; **3 311 Mo des octets vivants = niveaux sans source titre restante** (jamais chassables) ; carte 8 691/10 920 Mo.
- **GTA6_TEXTURE_ROOM_PERCENT=94 + GTA6_TEXTURE_STAGE_MB=512 : PIRE** — 181,0 fenêtre / 183,7 run (vs 148,4-160,5), sawtooth 2-3 ms ↔ 150-570 ms, attente GPU du fil d'envoi 3,1 → 67,1 ms. Mécanique : batch de staging élargi → file de copie gorgée → soumissions en attente. Rejeté des deux bords (aucun gain de résidence en plus : room false persiste, used + card_room_kept + targets_room_kept(~3 Go−fait) > 94 %).
- CARD_ACCOUNTING seul (cardacc1) : 2,5-16 ms de note sur le fil du frame + walk 210-233 ms sur son propre fil, mais gpuMs/rythme inchangés — instrumentation utilisable pour diagnostiquer, pas pour comparer.
- Plus tôt : EARLY_SIGNAL mécanisme prouvé/frame plate ; ASYNC_PRESENT plat ; WIDE_REFRESH plat ; RT_SCALE=0.125 clamp à ÷4 ; TARGETED_STALE instable ×2 ; NO_FPS_LIMIT plat ; PAGEHASH ×3, HASH_EVERY=64, TEXTURE_PARTIAL, GPU_DETILE (catastrophe), saut de bind (l'état du titre change ~26 000 fois/frame), WINDOW_JUMP (adopté = INDIRECT_WINDOW=1).

## RECENSEMENT DISPATCH + COÛT PAR PIPELINE (27/11 soir)
- `pipemeter1` (instrumentation, pas une base A/B) : 61,8 ms/frame de spans pipeline, 1 930 binds, 1 889 pipelines ; top 48 = 26,17 ms/frame. Dans ce top : compute 21,69 ms (36 pipelines, 73,3 binds), mesh 3,51 ms (10 pipelines, 122 binds), vertex 0,97 ms. Le premier compute `14264103296aa43a` coûte 1,92 ms/frame (0,7 bind) : algorithme buffer/wave, pas un simple redimensionnement.
- `dispatchscale1` : 15 581 lignes, 5 029 signatures, 452 pipelines. Filtre conservateur = 20 signatures stables sur 13 pipelines ; seules deux apparaissent dans le top 48, pour 0,72 ms/frame connu au total. Les 11 autres ont un coût inconnu, pas nul.
- **RÉDUCTION DIRECTE DES DISPATCHES INVALIDÉE PAR DXIL** : `348e1e8c414c7eca` (320×180, UAV hôte 640×360) calcule `x=(groupId.x<<5)+threadId.x`, `y=(groupId.y<<5)+threadId.y`, puis lit la source et lit/écrit l'UAV avec ces coordonnées originales. Diviser la grille recadrerait et changerait l'échantillonnage. `Translated::stores=false` ne prouve pas l'absence de texture stores ; la classe `buffers` ne compte pas les lectures SRV ByteAddressBuffer. Le recensement ne génère que des candidats, jamais une autorisation de scaling.
- `gputime1` : 405,5 ms médian, 2,4 fps ; **0 ligne « card's time by command »**. Ce binaire n'a pas produit la table prévue : diagnostic incomplet, pas une base A/B.
- Aucun levier de dispatch validé. Le prochain candidat mesurable est `GTA6_CARD_REHASH_RUNS=1` : même ensemble de pièces hashées, passes jointes au lieu d'une passe par range ; 14,8 ms/frame de listes send-and-hash dans le meilleur run stable. Les runs historiques 105-110 étaient plats quand la carte n'était pas le facteur limitant.

## PROCHAINES ACTIONS
1. Preuve du journal partagé figée dans `cache/perf-test/thread-cache-ab-20261128/manifest.json`, le README et ce fichier.
2. ~~Décider de l'activation par défaut de `GTA6_JOURNAL_SHARED=1`~~ — **fait le 29/11** : gravé,
   `=0` conservé pour l'A/B et le retour arrière.
3. Choisir **un seul** prochain candidat sur les coûts dominants du run candidat : listes GPU « all other » ~194 ms, préparation 123 ms, copies 72,8 ms / 121,7 Mo, textures 46,75 ms / 143,45 Mo, copy-back 48 ms / 71,6 Mo.
   **Depuis le 29/11, le remappage a sa ligne (§8 étape 19) et sa cible nommée :** notre copie de pages vaut
   33-40 % des appels et **44-50 % du temps** de remappage sur une course, et **55-69 % des appels / 54-66 % du temps
   en scène posée**. La copie n'est **jamais redondante** (0 « déjà juste » et 0 vue couvrante, même restreint aux
   lectures posées) : **porte #2 fermée sur mesure**. Le regroupement en plages, lui, n'avait été jugé que sur un
   agrégat à 88-95 % antérieur à la scène : **verdict retiré**, puis **la paire 360 s r41a/r41b l'a rendu :
   adoptée** (328,2 ms contre 409,1 de frame posée, cartes égales — gain tout entier du côté de notre fil d'envoi,
   §6.2 nonagesimus quartus decimus). **Le candidat suivant est donc la porte #3, bornée à 21,4 ms** : faire ce
   démontage hors du fil de soumission (files par plage d'adresses, ou anticipation des plages pendant que la carte
   travaille), jugé sur `remapping:` et la frame **sur les seules lectures à draws > 4 000** — la bande 2 000-4 000
   n'est plus le régime tenu. L'arène copiée reste derrière, avec la preuve préalable de ce que le détiled en place
   perd en aliasing. **Mais la cible n°1 est devenue la carte : 210,3 ms dans 210 listes sur une image tenue à
   326,1 ms** (tâche #29) — aucun levier CPU ne peut atteindre les 15 fps sans elle. **Et cette masse n'est pas plate :
   12 listes portent 128,1 des 210,3 ms, dont 10 listes de compute** (22,28 ms / 65 pipelines, 16,95 / 30, 11,31 / 269,
   9,23 ms pour 6 pipelines). La table est tronquée : l'autre moitié du temps carte n'a pas de nom
   (`GTA6_CARD_METER_ROWS`). **Attribution vérifiée dans le code le 30/11 : ces dispatchs appartiennent au titre.**
   `draw.rs` lie les pipelines traduits que le titre demande et `host.rs` nomme chaque liste créée par l'hôte d'après
   ces pipelines ; `framelog.rs` mesure à part nos listes send-and-hash et compare. La table r24 à 120 lignes couvre
   **120,34 des 121,5 ms** et est massivement compute ; r71 retrouve les mêmes pipelines dominants. Les passes hôte
   ne sont donc pas les lignes compute coûteuses, même si des copies, barrières ou un prélude hôte peuvent rester
   dans leur durée. **« N pipelines » compte les pipelines distincts liés, pas les dispatchs** : le coût par dispatch
   est inconnu. **Inspection DXIL et verdict du 30/11 :** le premier compute `cb6adcc6da2613ff` coûte
   **9,65 ms/image** ; sa fusion 32→64 existe et la paire du 28/11 prouve la grille **57 600→28 800**, mais la
   médiane ne gagne que **363,25→362,40 ms (−0,23 %)** avec une scène différente et +3,4 ms de GPU : gain non
   démontré, option laissée désactivée. Le deuxième compute `14264103296aa43a` coûte **4,14 ms/image** et utilise
   64 threads, 3 entrées de mémoire partagée, des barrières et des échanges entre vagues : aucune fusion sans
   réécriture équivalente. `00e6aef268b1ef81` et `03e3e26783a5799b` sont absents des 120 lignes coûteuses et ne
   sont plus des cibles immédiates. **Ne pas répéter la paire groupe-64 telle quelle** : elle a utilisé
   `GTA6_REFRESH_ONCE=1` et un ancien diagnostic ; chercher un gain dans la masse compute restante ou dans
   l'ordonnancement des listes, sans réduire une grille par heuristique. **Barrières jugées sur r24 :** les
   listes sans pipeline coûtent **0,73 ms/image** en médiane après 150 s, malgré ~677 appels non vides de
   barrier groups/frame ; le compteur compte des appels, pas les groupes du payload. Leur coût direct n'est
   donc pas une cible majeure. `GTA6_BARRIER_TEST` retire des attentes et reste un diagnostic de temps,
   jamais un correctif de production. **Constructeur BVH :** désactivé par défaut ; r24 refuse 220 à plus de
   1 300 dispatchs/frame de ses étapes, alors que les programmes RT parcourent encore des structures non
   construites. C'est un risque de correction/stabilité (blocage GPU déjà observé en amont), pas un levier
   de performance. **Candidat suivant, tâche #41 :** la revue de qualité exclut `LOADS` du candidat gameplay : réutiliser deux lectures UAV d'un même endroit peut changer le résultat si un autre thread écrit entre elles. Le code est conservé, mais `GTA6_SHADER_OPT=47` n'active que `DEAD`, `FOLD`, `REUSE`, `FACTS` et `FIRST`. À titre d'analyse hors jeu seulement, le jeu complet `63` réduit sur `cb6adcc6da2613ff` le DXIL **20 096→13 976 octets (−30,5 %)**, les appels **309→234** et le désassemblage **2 997→1 876 lignes** ; les 2 atomics, 3 stores UAV et 1 opération de vague restent. Les deux versions `0`/`63` passent le validateur et créent leur pipeline D3D12. Les 11 tests du module passent, dont 400 programmes aléatoires × 6 jeux d'entrées comparés avant/après ; les deux tests différentiels de rendu se sont **ignorés faute de compilateur Xbox**, ils ne comptent pas comme une preuve visuelle. Le défaut du jeu reste `0` jusqu'à un A/B gameplay valide en 4K, avec captures et scène tenue. **Protocole r73 gravé** dans `cache/perf-test/pair-r73-shader-opt.ps1` : même `GTA6.exe`, clones de sauvegarde distincts, préflight solo du candidat, puis paires de 300 s `0`/`47`, `GTA6_DISPLAY_MODE=3840x2160` des deux côtés, `-RequireGameplayAfter 120`, `-MinimumDraws 2000` et captures. Le harnais conserve désormais aussi la ligne `presenting to a window` dans `summary.json`, donc source et swap chain sont lues automatiquement au lieu d'être déduites de la capture. Après chaque course, r73 refuse de poursuivre si la source n'est pas 3840×2160, si la scène tenue ou les deux captures échouent, ou si binaire, réglages et taille de sortie changent entre préflight, contrôle et candidat. La validation des 1 133 conteneurs du corpus est terminée : `0`, `47` et `63` donnent tous **1 130 valides sur 1 133**, avec exactement les trois mêmes erreurs de signature (`6695d7f5e3f6d351`, `f841ad74ec6e7367`, `63083c777948927a`). Le shader dominant en `47` passe aussi la création de son pipeline D3D12. Aucun gain gameplay n'est encore affirmé. **Préflight r73 rendu le 30/11**
   (`20261130-063521-shader-opt-r73-preflight`, candidat `47`, binaire
   `b47664b9b92fce55204041b8ea99535fe08239924e1c2dbc0f743597f116a0bb`) : la nouvelle
   valeur change l'empreinte de traduction et le nom des pipelines, donc le cache `0` n'est pas réutilisable.
   Le préflight a chargé 461 825 282 octets de pipelines puis en a sauvegardé jusqu'à 513 500 730 ;
   il est resté à **122 draws maximum**, avec **4 044 dessins perdus faute de pipeline** et
   **2 433 pipelines encore en construction**. Porte gameplay FAIL, capture sur l'écran titre ;
   **aucun contrôle ni candidat de 300 s n'a été lancé**. Protocole de préchauffage séparé gravé dans
   `cache/perf-test/warm-r73-shader-cache.ps1` : sauvegarde persistante dédiée, jusqu'à cinq courses,
   puis arrêt seulement après gameplay tenu et 90 dernières secondes sans pipeline créé, en attente
   ou dessin perdu. La paire r73 refuse désormais aussi toute activité de pipeline après 120 s.
   Premier préchauffage (`20261130-064442-shader-opt-r73-warm1`) : cache chargé à 487 243 672 octets,
   sauvegardé jusqu'à 513 500 730, **37 draws maximum**, porte FAIL ; son lecteur s'est arrêté sur
   les codes couleur ANSI insérés entre les noms de champs et leurs valeurs. Lecture corrigée par
   retrait ANSI avant extraction, y compris pour les compteurs de pipelines ; aucun temps de ce
   préchauffage n'est une mesure de performance. **Les cinq préchauffages corrigés ont tous échoué**
   (maxima **1 702, 13, 1 515, 1 154 et 1 699 draws**) : aucun marqueur `warm-done`, donc aucune
   paire r73 lancée. Le dernier (`20261130-070517-shader-opt-r73-warm5`) est resté en scène sombre
   avec **1 175 draws et 1 057 dessins perdus faute de pipeline**, tandis que **1 665 pipelines étaient
   encore en construction** à la dernière ligne. Les compteurs de fin du wrapper ne prouvent pas un
   régime stable : les lignes réelles du jeu contiennent les pertes. `47` reste donc non adopté et
   `GTA6_SHADER_OPT=0` reste le défaut.
   **Défaut visuel fourni par le fondateur le 30/11** (`Enregistrement 2026-11-30 070732.mp4`,
   98,233 s, H.264 1920×1080, conteneur 30 images/s) : **2 016 paires d'images consécutives
   identiques sur 2 947 (68,43 %)**, différence absolue médiane **0,0072**, plus long gel **3,033 s**,
   **67 intervalles figés d'au moins 0,267 s** (par exemple 14,400-16,167 s, 50,900-52,567 s et
   61,833-64,200 s). L'indicateur du jeu descend de **30 FPS sur les menus à 11 puis 4 FPS** sur les
   scènes sombres/cinématiques. Le début de l'enregistrement chevauche la fin du préchauffage froid,
   mais la vidéo continue après cette course : les pipelines froids expliquent une partie des pertes
   massives, pas nécessairement les 98 secondes. **Aucune preuve ne montre encore que la logique du
   scénario elle-même se désynchronise.** Deux hypothèses ont été vérifiées dans le code : les
   readbacks retardés sont bien recopiés dans `Host::settle` et `Host::relay_land` avant le signal de
   fin, et les présentations restent ordonnées ; l'ancien commentaire affirmant le contraire est
   corrigé. Le chemin de texture documenté peut encore publier un contenu changé sur la liste
   suivante, donc avec une image de retard ; il reste à reproduire et attribuer ce risque par une
   scène identique, sans le déclarer cause de cette vidéo.
3b. **Le jeu livré est un autre binaire que celui mesuré — et il ne se laissait pas mener.** Les courses tournaient
   sur le build diagnostic ; la `GTA6.exe` de la racine est un build release, et sa première minute au menu montre
   **1 370-1 556 pipelines hôtes « being made » contre 0 côté diagnostic** (cache de pipelines keyed par identité
   moteur : il est froid pour le release). La course de confirmation `20261129-153812-livre-r42-confirme` (360 s,
   release `133b9f506d6a812f…`) **a échoué pour une raison de code** : `scripted()` et ses deux appelants étaient
   derrière `#[cfg(feature = "diagnostics")]` dans `Modules/Platform/src/modules/gameinput.rs`, donc les touches
   scriptées n'existaient pas dans le jeu livré — 70 relevés à **13 draws/frame**, le titre n'a jamais quitté son
   écran. **Aucun chiffre « en jeu » du projet n'a donc été pris sur la `GTA6.exe` jouée.** Corrigé : lecteur lu dans
   tous les builds, parsing extrait dans `script()` + test `scripted_keys_parse_and_default_to_nothing`, portes vertes
   (0 échec, 128 tests plateforme avec et sans `diagnostics`, 268 graphismes), release reconstruit
   `d9d879b2431d03bc0b9c…` (8 989 184 octets) **copié à la racine** — `build-for-install.ps1` ne fait que préparer
   `sdk\Build\package\release`, la copie à la racine est une étape à part. Ancien livré gardé
   (`sdk/Build/GTA6-livre-20261129-1334-133b9f506d6a812f.exe`), commit `97ef766`. **Preflight rendu** :
   `20261129-155130-preflight-clefs-livre-r44` (190 s sur le binaire livré) est **entré en jeu** — 28 relevés
   ≥ 1 000 draws, **6 336 draws au pic**, images de **279,3 à 1 273,8 ms**, captures du logo puis de la cinématique
   « NINE MONTHS AGO ». **Le jeu livré n'est donc pas à 33 ms en jeu : il est entre 279 et 1 274 ms**, et **jusqu'à
   3 685 draws tombent sans pipeline hôte** sur une image. La première chaîne s'est arrêtée sur sa propre regex
   d'extraction (pas sur le jeu) ; la paire `pair-r44-livre.ps1` sur `GTA6_INDIRECT_WINDOW` seul **a rendu son
   verdict** (tâche #30) : bande posée t 210-300 s **357,3 → 289,4 ms** (−19,0 %), draws et dessins tombés égaux,
   journal d'erreurs identique, et **fidélité vérifiée sur la carte** (course avec `GTA6_INDIRECT_WINDOW_CHECK=1` :
   800 145 dessins servis d'une fenêtre re-clampés et comparés, **0 désaccord**, mais 363,5 ms — le vérificateur
   mange le gain et reste éteint). **Les fenêtres sont donc passées allumées par défaut** (`=0`/`off` pour éteindre).
   **Tâche #33 rendue (paire `pair-r45-rtscale-held.ps1`, 16:38-16:50, sur le binaire joué) : à `GTA6_RT_SCALE=2`,
   frame posée 310,8 → 239,4 ms (−23,0 %) à draws égaux, préparation 188,4 → 146,6, copies 117,7 ms/135,2 Mo →
   93,2/107,5, copie retour 85,1/74,1 → 56,5/56,1, carte 88,8 → 67,3 ; zéro incohérence signalée, zéro panique,
   32 calculs restent à la grille du titre.** Course de contrôle à ÷2 avec images (`…-echelle-deux-netrete-r48`) :
   247,9 ms médians, **0 image à ≤ 67 ms**. **÷4 joué aussi (`…-echelle-quatre-netrete-r49`, `factor=4` confirmé) :
   230,0 ms médians, soit 9,4 ms de mieux pour 4× moins de pixels ; la carte continue de payer (88,8 → 67,3 → 42,7 ms)
   mais la préparation remonte (146,6 → 154,7) et le volume de textures ne bouge pas (140,4 → 139,8 Mo). Le mur n'est
   donc pas la carte : c'est notre trafic par dessin et par ressource (#35, #18, #29).** **Coût visuel constaté à l'œil : grillage de la fenêtre fondu, mèches de
   cheveux en masse granuleuse ; invites et texte intacts.** **Le défaut reste donc ÷1** — l'acceptation dit « RT_SCALE
   libre », mais c'est un retrait visuel et il attend le mot du fondateur. **La cible n°1 est décomposée le 29/11**
   (`20261129-171154-anatomie-trafic-diag-r50`, binaire de diagnostic **seul** — le binaire joué ne porte pas ces
   jauges, vérifié dans ses octets ; régime livré ÷1, fenêtres par défaut ; 23 lectures en jeu à ≥ 2 000 dessins) :
   **19 487 rafraîchissements par image pour 8,5 soumissions, 6 980,4 Mo contrôlés dont 6 846,4 Mo inchangés
   (98,1 %)**, alors que les copies du titre ne déplacent que **6,8 Mo en 14 219 appels** et que la recopie intégrale
   « mémoire non surveillée » compte **0 plage**. Le temps du poste se partage : **27,9 ms pour 1 760 appels-kernel de
   surveillance d'écriture, 32,2 ms pour 1 367 lectures, 39,1 ms de notes de plages**, plus **36,9 ms et 1 376 défauts
   de page** de démontage/remontage de vues. **Donc : ni la bande passante, ni un défaut de recopie — le nombre de
   redemandes de la même plage dans la même soumission.** Deux leviers sans toucher un pixel, à juger séparément :
   **dédoublonner** les rafraîchissements répétés (tâche #37, la liste des pas est matérialisée avant l'exécution) et
   **étaler** les copies d'un lot sur les fils gardés (`GTA6_WIDE_REFRESH`, éteint par défaut, jamais jugé en régime
   livré : la 09:53 était hors jeu à 3 049 ms, la 10:00 sur un autre binaire). **La paire r51 est rendue : l'étalement ne paie pas** —
   `…-copies-sur-un-fil-r51a-livre` contre `…-copies-etalees-r51b-livre`, 300 s chacun, même binaire joué `5fa9ee8e…`,
   mêmes réglages `558c63ca…`, 24 lectures en jeu contre 26 (dessins 4 978 contre 5 003) : préparation
   **160,3 → 156,1 ms**, copies **99,0 → 101,1 ms**, mais **image 268,9 → 277,4 ms (+8,5)**. Le « plat » du 27/11
   tenait donc, et plus mal : **`GTA6_WIDE_REFRESH` reste éteint** (captures échouées des deux côtés, sans objet :
   rien n'est activé). **Ne reste que le dédoublonnage, écrit à ce mot** : `GTA6_FLUSH_OVERLAP` (éteint par défaut) ne
   plus faire passer à une copie que les rafraîchissements dont elle écrit la plage, la vidange de fin de soumission
   (host.rs:6886) faisant tous les autres ; règle testée par `a_copy_only_flushes_the_refreshes_it_writes_into`,
   **paire r52 rendue à 17:45 : le poste tombe, l'image non.** `…-vidange-complete-r52a-neuf` contre
   `…-vidange-sur-plage-r52b-neuf` (même binaire `6e837262…`, mêmes réglages, une variable, 29 lectures en jeu contre
   28, dessins 4 983 contre 4 963) : copies **101,2 → 59,7 ms (−41 %)**, préparation **153,1 → 153,8 (plate)**,
   image **286,1 → 275,9 ms** avec **quartile bas identique (263,1 / 263,9)**, quartile haut pire (475,1 → 484,1) et
   **moyenne pire (463,7 → 496,5)**. Donc **`GTA6_FLUSH_OVERLAP` reste éteint** : ces 41 ms étaient de l'imputation,
   pas du temps mur. **Reste : préparation ~153 ms et carte 91-95 ms médiane**, plus la **décision ÷2 (−23 %)** qui
   appartient au fondateur. **Binaire joué remplacé à 17:35** par `6e837262b4881e6f…` (portes vertes : fmt 0,
   clippy workspace et diagnostic à `-D warnings` 0, les deux suites de tests à 0 échec), l'ancien conservé en
   `sdk/Build/GTA6-livre-20261129-1735-5fa9ee8ecfb9d801.exe`. **Paire r53 lancée à 17:52 sur ce binaire joué** : le
   poste textures (**61,5 ms pour 140,4 MB**) vient d'~190 textures **sans aucun détecteur** — `GTA6_TEXTURE_GUARD=0`
   est un défaut du moteur livré, donc `writes(guarded=true)` rend `None` (`is_view` ne voit que du MEM_MAPPED) et
   elles sont hachées entières à chaque image pour **~98,5 % d'octets inchangés** ; `GTA6_TEX_TURN=1` ne les hache
   plus qu'à leur tour (une image sur 8, le compromis déjà livré des vues gardées). Déjà chiffré le 27/11 **hors du
   régime livré** (÷4, fenêtre, build de diagnostic : 188-194 → 175,9-181,0 ms, textures 50 → 12,6 ms, préparation
   140 → 99-103, **mais carte montée de 27-33 → 55-62 ms**) — rejoué sur le binaire joué à ÷1. **Verdict r53 (rendu
   à 18:03) : le tour GAGNE à la mesure** — textures entières hachées **189 → 31 par image**, octets **139,1 →
   37,2 MB**, hachage **47,3 → 11,2 ms**, préparation **169,2 → 112,1 ms (−34 %)**, et **toutes les statistiques
   d'image avancent** (plancher 250,4 → 235,6, quartile bas 269,2 → 256,4, médiane **286,7 → 279,3**, quartile haut
   432,2 → 422,4, pic 3 250 → 1 474, moyenne 509,7 → 423,8 = −17 %) — **mais la carte remonte de 88,8 → 127,8 ms** :
   le CPU libéré est repris par elle. **Rendu défaut du moteur : ACTIVÉ à 18:21 après la preuve à l'œil** — le blocage
   était le harnais, pas le jeu : les captures échouaient « GTA6 could not be brought to the foreground » depuis r44
   (Windows refuse `SetForegroundWindow` hors du verrou du premier plan, `CopyFromScreen` ne photographiait que le
   bureau) ; `TryForeground` joint maintenant la file d'entrée du thread au premier plan et tappe ALT, et
   `…-captures-corrigees-r54a` sort **4 captures sur 4** (40/70/100/120 s, tour allumé) : affiches lisibles, peau et
   hoodie complets, identiques à la même scène rendue tour éteint en r53a — **aucune texture manquante ou figée** ;
   le blanc de 100 s est le fondu du carton « NINE MONTHS AGO » (#34 tranché : fondu, pas défaut). **Confirmation
   `…-182136-defaut-tour-textures-r55-livre`** (300 s, **aucune variable d'environnement**, moteur
   `5b5c7914d07ea508…`, réglages `558c63ca…`, 30 lectures à ≥ 2 000 dessins) : jauge **17-28 textures entières par
   image** au lieu de 189, préparation **111,4 ms**, textures **19,2 ms / 23,1 MB**, carte **120,5 ms**, image
   **médiane 282,2**, plancher **224,3**, plafond **1 054,7**, dessins **4 964**, **2 captures sur 2 réussies** dont
   une scène de jeu réelle. **Conséquence : la préparation n'est plus le premier porteur, la carte l'est — #29 et #32
   passent en tête, et 282,2 ms = 3,5 fps laisse 15 fps hors de portée.** **Portée de #32 chiffrée dans le même
   journal : **CORRECTION 18:35 — j'avais compté les succès INFO comme des refus : il n'y a qu'UN refus WARN sur
   r55 et le même sur r53a, la même paire (maillage `f5e50eb2108c425b`, pixel `ce3f0432a08f1d35`) ; 1 139 pipelines
   de maillage réussis, et les 680 shaders distincts viennent de ces succès. #32 porte donc sur une seule paire,
   dont le poids réel reste à compter ; on ne peut plus affirmer que #29 et #32 sont solidaires.**
   **Cause et correctif #32 (29/11, r57-r59) :** D3D12 détaillé refuse la cible 2 `DXGI_FORMAT_R8_UINT`
   parce que le flux partagé demande le mélange sur cette cible entière. Le moteur neutralise maintenant
   seulement `BlendEnable` et `LogicOpEnable` des formats non mélangeables, conserve tous les masques
   d'écriture et laisse le mélange des cibles couleur intact. Test pur + création D3D12 réelle verts ;
   préflight r58 : paire créée, aucun refus, > 2 000 dessins, captures réussies. Portes complètes vertes ;
   release r59 mesuré 300 s sans variable : **283,9 ms**, préparation **125,8 ms** (copies **112,3 ms /
   122,1 MB**, textures **19,3 ms / 27,3 MB**), GPU **118,4 ms**, retour **73,6 ms / 76,8 MB**, **4 975
   dessins**, 30 lectures en jeu, 2 captures. **Correction de périmètre du 30/11 :** fenêtre demandée
   3840×2160, source du presenteur 3840×2160, mais fenêtre et swap chain ajustées à 1920×1080, mode
   physique rapporté 1920×1080, captures 1920×1080 ; r59 reste une référence de frame tenue, pas une
   preuve de sortie physique 4K. Contre r55 **282,2 ms**, aucun gain de fps mesurable ; la
   géométrie est restaurée, pas la vitesse. Binaire livré `b47664b9b92fce55…`, 8 997 376 octets ;
   prédécesseur conservé. **#32 clos. Prochaine cible : copies 112,3 ms + retour 73,6 ms par image.**
   **Image posée du même binaire**
   (`20261129-155757-fenetres-hors-r44a-livre`, après 220 s) : **706,5 ms par image à 10 118 draws**, copies
   **228,7 ms / 244,3 MB**, copie retour **158,7 ms / 151,4 MB**, textures **116,9 ms**, carte **ennuyée
   187,3 ms**, remappage retombé à **15,4 ms pour 3 appels**. **La cible n°1 est donc notre mouvement de mémoire
   dans `refresh_once`** (`host.rs:8655`), pas la carte ni le present. **L'image blanche de 175 s était un
   passage** : les captures 200 s et 300 s rendent réellement la scène (détenue, cour de prison au coucher du
   soleil) et sont gravées comme premières images de référence du projet dans
   `sdk/Tools/Build/render-reference/jeu-livre-20261129.*` (commit `1c7948a`).
4. Ne pas désactiver globalement les readbacks ou le copy-back : le large copy-back est déjà delta-aware et préserve les écritures concurrentes du titre.
5. Gardes fill_ahead en réserve (correctitude, ~150 lignes).
6. **Préparation locale parallèle, commit toujours ordonné (30/11).** `GTA6_FILL_PARALLEL=1` traite les suites
   consécutives de `Step::Fill` sur le pool large déjà existant, mais seulement à partir de 8 fills et 32 Kio.
   L'analyse par balayage de plages refuse toute la suite si une destination recouvre une autre destination ou
   une source ; les sources partagées restent permises. `wide_run` attend tous les travaux avant de rendre la
   main : textures, snapshots, préludes, écritures GPU, refresh et `ExecuteCommandLists` gardent leur ordre.
   Compteurs par image : groupes, fills, Mo, temps mur et groupes repliés en ordre. Portes locales du lot :
   **284 tests graphiques passent, 0 échec, 6 ignorés ; 129 tests plateforme + 1 intégration passent ;
   clippy diagnostics `-D warnings` et `cargo check --release` sans diagnostics sont verts**. Le même lot corrige la course de
   `GTA6_JOURNAL_WROTE_FAST` : une nouvelle demande write-watch publie son drapeau puis attend les copies
   entrées pendant l'inactivité ; une copie arrivée après publication passe par le verrou du journal. Deux
   tests de synchronisation couvrent les deux sens. **Paire r66 exécutée puis rejetée** : mêmes binaire et réglages,
   mais 22 et 27 lectures tenues seulement, capture de gameplay d'un côté et crédits de l'autre, et nouvelle panne
   identique du titre à 4 min 24 s et 4 min 51 s. Les médianes brutes 474,6 et 500,5 ms ne sont pas comparables.
   Le chemin ON a bien traité environ 18 groupes, 171 fills, 0,8 Mo en 0,74-0,89 ms par image : cela prouve
   l'exécution, pas un gain. **Le levier reste désactivé ; une scène appariée est requise avant de le rejuger.**
7. **Foxhound : comparaison faite, pas une preuve locale.** Le dépôt `readmet3xt-lab/foxhound` dit que les huit fils
   de traduction sont largement inactifs et que son fil de soumission prend 32-37 ms sur son RTX 4070 SUPER ; sa
   prochaine piste est une soumission en deux étapes ordonnées, la suivante étant demandée pendant l'envoi de la
   courante. Il regroupe aussi les retraits de descripteurs et les copies de tables. Sa PR #36 proposait pools
   d'upload, envoi AVX2 non temporaire et lots CPU ; au moment de la lecture, elle n'était pas fusionnée. Ses
   chiffres sur d'autres machines ne sont pas les nôtres, et DLSS/Frame Generation/natif 1440p ne satisfont pas la
   vraie 4K sans perte. **Appliqué ici sans changer l'ordre :** `GTA6_DESCRIPTOR_BATCH=1` fusionne les plages
   contiguës ou chevauchantes d'un même heap et rend tous ses retours sous un seul verrou d'allocateur,
   même si les heaps s'entrelacent dans une liste ; l'instant de réutilisation des slots ne change pas.
   Compteurs appels/plages/verrous/temps ajoutés et enregistrés par `run-direct-diag.ps1`. Tests de fusion,
   d'idempotence et d'ordre des heaps entrelacés verts. **Désactivé par défaut, aucun A/B en jeu rendu.** Le pool d'upload et la déstructuration
   d'objets hors du chemin chaud restent à faire, pas à prétendre acquis. **Clone des étapes supprimé le
   30/11 :** `run_deferred` déplace l'allocation de `Deferred::copies` au lieu de cloner chaque `Step` et
   chaque `Arc`. Une liste n'est pas soumise pendant qu'elle enregistre ; la préparation d'une texture ajoute
   du détile, pas une étape de copie. Un garde RAII remet les étapes originales avant les éventuelles étapes
   réentrantes et le fait aussi pendant un unwinding, conservant les ressources GPU jusqu'au reset. Deux
   tests couvrent le déplacement sans perte de ressource et la restauration ordonnée/réentrée/unwind.
   **Portes du correctif : 286 tests graphiques (0 échec, 6 ignorés), 129 plateforme et 1 intégration ;
   clippy diagnostics, check release et build diagnostic verts. Aucun gain de frame mesuré.**
   **Pool d'uploads one-shot ajouté le 30/11 :** chaque liste garde son buffer mappé jusqu'au reset,
   donc après toutes ses soumissions ; le pool global ne reprend qu'une taille exacte et conserve au
   plus 128 Mio. `GTA6_UPLOAD_POOL=0` rétablit create/map/drop pour l'A/B. Le compteur
   `UPLOAD_REUSED` apparaît dans la ligne mémoire et les variables de pool sont enregistrées dans
   `summary.json`. Portes du lot : **287 tests graphiques avec diagnostics (0 échec, 6 ignorés),
   268 sans diagnostics (0 échec, 5 ignorés), 129 plateforme + 1 intégration, clippy diagnostics,
   check release et build diagnostic verts**. Aucun gain gameplay mesuré.
   **Regroupement des descripteurs étendu le 30/11 :** une liste peut lier A, B, puis A à nouveau ;
   l'ancien code prenait deux fois le verrou de A. Le code nouveau relève les heaps distincts dans leur
   ordre de premier usage et ne prend qu'un verrou par heap, sans changer la durée de vie des slots.
   Test pur ajouté. Portes fraîches : **288 tests graphiques avec diagnostics (0 échec, 6 ignorés),
   269 sans diagnostics (0 échec, 5 ignorés), clippy diagnostics, check release et build diagnostic verts**.
   Diagnostic reconstruit : **10 333 184 octets, SHA-256
   `56cdc5cbf5727348f18365510af93e23b1bf00064bc4a46228ffc7bf45ac4f01`**. Le binaire r71 mesuré
   (`7abc4cbe…`, 10 342 912 octets) a été écrasé par cette reconstruction et aucune copie n'a été retrouvée ;
   les journaux et `summary.json` r70/r71 restent les preuves de course. **Préflight r72 exécuté le
   30/11** (`20261130-044305-descriptor-batch-preflight-r72`, 180 s demandées, arrêt à 121 s) : le nouveau
   diagnostic a bien pris le chemin groupé, avec **1 appel et 1 verrou par image**, 4 à 22 plages selon les
   relevés, et la soumission asynchrone active. Aucun nouveau motif fatal, une capture réussie à 120 s, mais
   l'image est restée sur l'écran titre et le maximum n'a été que de **13 draws** ; porte gameplay FAIL.
   Cela prouve l'exécution du compteur, pas l'entrée en jeu ni un gain. Le levier reste désactivé par défaut.
   **r68 rejetée comme test du pool :** le binaire lancé ne contenait ni `GTA6_UPLOAD_POOL` ni le
   nouveau compteur. La course a quand même révélé un faux échec du garde-fou : le journal complet
   contenait 2 956 draws à 138,856 s, mais la lecture en direct des 80 dernières lignes l'avait manquée.
   Le harnais relit maintenant les horodatages du journal complet, refuse les lectures après
   `-RequireGameplayAfter` et distingue une confirmation après vidage du journal. Rejeu hors jeu sur
   r68 : première lecture qualifiée retrouvée à 138,856 s, maximum 3 886 draws.
   **Préflight r69 rendu le 30/11** (`20261130-031135-upload-pool-preflight-r69`, diagnostic officiel
   reconstruit `7abc4cbe…`, réglages `558c63ca…`, `GTA6_UPLOAD_POOL=1`, 180 s) : porte gameplay PASS,
   première lecture qualifiée à 122 s, maximum 11 200 draws, une capture de gameplay réussie à 150 s et
   435 uploads repris par le pool. Aucun motif `panic`, `device removed`, `D3D12 error`, `fatal` ou
   `crash` dans le journal d'erreurs, aucun processus restant. La capture est 1920×1080 et le journal
   indique 3840×2160 : ce n'est pas une preuve de capture 4K native. **Le pool est exécuté et réutilisé,
   mais aucun gain de FPS n'est mesuré : r69 n'est pas un A/B apparié.** Sur locale française,
   `-CaptureAt 120,145` sans guillemets devient une seule valeur numérique ; le harnais rejette maintenant
   les heures hors durée et demande de les écrire `-CaptureAt '120,145'`. Syntaxe PowerShell validée et
   découpage de cette liste quotée vérifié sur l'expression du script : deux heures distinctes, 120 et 145.
   **Paire r70 exécutée puis rejetée le 30/11** (`20261130-033150-upload-pool-off-r70a` et
   `20261130-033527-upload-pool-on-r70b`) : mêmes binaire `7abc4cbe…` et réglages `558c63ca…`,
   seule variable `GTA6_UPLOAD_POOL`, mais les courses n'ont duré que 171 s et 166 s. Le flux de
   tracing redirigé n'avait pas encore exposé la ligne qualifiée à l'échéance de 150 s ; le harnais a
   arrêté le processus, puis la relue complète a retrouvé la ligne à 147 s côté OFF et 138 s côté ON.
   Le verdict est devenu `gameplay-confirmed-after-log-flush`, mais cela ne rétablit ni les 360 s ni les
   captures manquées à 250 s et 330 s. Les images disponibles sont un intérieur sombre côté OFF et une
   rue extérieure bleue côté ON : seulement deux lectures tenues par côté, donc aucun A/B exploitable.
   Le chemin ON a bien repris 180 uploads contre 0 côté OFF, sans nouveau motif fatal dans les deux
   journaux ; cela prouve l'exécution, pas un gain. **Correctif du garde-fou :** `Test-GameplayTimeout`
   lit le nombre de draws du titre de fenêtre et empêche l'arrêt si ce titre atteint déjà le seuil, même
   pendant que le journal reste tamponné. Après fermeture, la relue horodatée complète reste obligatoire
   et doit trouver la ligne avant l'échéance, sinon le verdict échoue. `observedMaxWindowDraws` est gravé
   dans `summary.json`. Syntaxe PowerShell valide et 7 cas de décision hors jeu passent, notamment
   1 999 draws rejetés et 2 000 acceptés. **Paire r71 rendue le 30/11**
   (`20261130-034517-upload-pool-off-r71a` et `20261130-035214-upload-pool-on-r71b`) :
   mêmes binaire `7abc4cbe…` et réglages `558c63ca…`, seule variable
   `GTA6_UPLOAD_POOL`, durées réelles 372,3 s et 370,6 s, trois captures réussies par côté,
   porte gameplay PASS à 107 s et 129 s, arrêts `duration-complete`, aucun nouveau motif fatal.
   Le titre de fenêtre a bien évité l'arrêt prématuré ; les maxima en titre sont 10 519 et 11 394 draws.
   Le pool a repris 1 689 uploads côté ON contre 0 côté OFF. **Résultat sans gain démontré :** à 250 s,
   les deux images ont le même cadrage de fenêtre, mais à 330 s OFF montre l'extérieur et ON montre
   l'intérieur ; les maxima journaliers sont 5 325 et 8 045 draws. Les médianes à 2 000 draws sont
   288,5 ms (42 lectures) et 348,7 ms (36 lectures), à 4 000 draws 281,5 ms (37) et 343,5 ms (30) :
   elles ne sont pas appariées et ne prouvent ni gain ni régression. Dans la fenêtre commune 230-270 s
   à plus de 4 000 draws, les sept lectures par côté donnent 260,6 ms contre 329,1 ms, avec des copies
   et un retour mémoire différents ; le pool ne les explique pas et les buffers conservés arrondissent
   à 0 Mio. **Le mécanisme s'exécute sans nouvelle panne, mais son intérêt de performance reste non
   démontré ; arrêter les mesures du pool.** Le harnais enregistre maintenant aussi
   `GTA6_ASYNC_SUBMIT`, `GTA6_QUEUE_WAIT`, `GTA6_SPLIT_WAITS`, `GTA6_CUT_WAITS` et
   `GTA6_JOIN_PARTS` ; r71 ne les avait pas encore dans son JSON.
   **Découverte confirmée par les deux journaux r71 :** la ligne explicite
   `submissions are prepared and sent by a thread of ours ... (GTA6_ASYNC_SUBMIT=1)`
   prouve que le worker asynchrone ordonné était actif dans le diagnostic mesuré, en accord avec
   `apply_play_defaults()`. La séparation préparation/envoi ne reste donc pas à créer ; le travail utile
   est de réduire cette préparation et de faire chevaucher la soumission suivante sans changer l'ordre
   des écritures. Le gain mesuré de ce mécanisme reste nul, et le binaire racine n'a pas été reconstruit.
   **Préflight r67 rendu le 30/11** (`20261130-020506-preflight-deferred-move-r67`, diagnostic
   `1c4aac67…`, réglages `558c63ca…`, 150 s, environnement réduit au plein écran) : 28 lectures FPS,
   0 lecture tenue à 2 000 draws, deux captures réussies mais sur les réglages de sous-titres puis de
   luminosité. Aucune nouvelle panne observée et aucun processus restant ; le JSON ne fournit pas de
   code de sortie exploitable. **Pas de gameplay validé, pas de gain validé, et aucune attribution de
   l'échec d'entrée au correctif sans preuve.** Le harnais possède maintenant `-RequireGameplayAfter`
   et `-MinimumDraws` : il lit les relevés en direct, capture à l'échéance, arrête la course et échoue
   après avoir sauvegardé `summary.json` si la porte n'est pas franchie. `pair-summary.py` affiche ce
   verdict. Syntaxe PowerShell validée ; détecteur rejoué hors jeu sur r67 (34 draws, rejet) et r65
   (6 277 draws, acceptation), et rendu du verdict FAIL vérifié. Essai de bout en bout avec un faux
   moteur dans `20261130-022836-gate-selftest-022836` : arrêt à 2,2 s, capture tentée, verdict FAIL,
   maximum 12 draws et processus faux arrêté. Le faux moteur à 2 500 draws dans
   `20261130-022940-gate-pass-selftest-022940` obtient PASS et va jusqu'à la durée demandée, sans
   arrêt prématuré. Aucun jeu lancé.
8. **Entrée scriptée : préflights r62 et r64 invalides, tous deux restés à 10-12 draws/frame sur l'écran-titre.**
   Un pad hôte apparu en course supprimait le pad clavier de secours. Le parcours scripté le conserve maintenant
   même avec un pad hôte, et chaque slot XInput journalise une fois son acceptation ou son refus avec type, flags
   et boutons. Test pur vert. **Préflight r65 rendu le 30/11** (`20261130-012552-preflight-input-fill-r65`,
   diagnostic `bafef2da…`, réglages `558c63ca…`, 150 s) : slot 0 accepté à 15 s alors que le titre n'avait
   initialement aucun pad ; les touches ont quand même fait charger puis entrer dans la scène. Capture à 120 s =
   chargement, 5 draws ; capture à 145 s = **jeu tenu, 2 820 draws**, fenêtre réellement au premier plan, image
   rendue. Aucun nouveau crash ajouté au journal copié. **La porte d'entrée est donc levée**, mais ce préflight
   ne mesure pas un gain et ne prouve pas 15 fps. La paire fills/descripteurs reste à juger séparément : r65 lève
   la porte d'entrée, mais r66 échoue ensuite sur l'appariement de scène et sur une panne du titre présente des
   deux côtés.
9. **README public refondu le 30/11 comme document d'état, pas comme archive de courses.** Il annonce
   clairement l'objectif manqué, la référence r59, la différence entre 4K de sortie et passes internes non
   auditées, les options adoptées/refusées/non mesurées, la construction d'un clone neuf et l'absence du jeu
   dans Git. Compteur réel du paquet local corrigé : **119 fichiers, 224 002 894 190 octets**. Le dépôt conserve
   l'illustration officielle et les captures de référence, mais aucun exécutable, archive RPF/XVD, sauvegarde ou
   donnée de cache. `run-direct-diag.ps1` déduit sa racine du dépôt et accepte `-GameDir` pour un paquet externe ;
   le commentaire de `GTA6_ASK_ONCE` est corrigé (activé par défaut). Liens du README et syntaxe PowerShell
   vérifiés ; `cargo fmt --check` et `cargo check --release` rejoués verts.
10. **Copies de mémoire par pièces de 64 Kio, candidat `GTA6_COPY_CHUNK=1` (30/11).** Une grande copie
   vers un buffer hôte est découpée sur des frontières alignées ; chaque pièce est essayée en place sous
   le gestionnaire d'exception existant, puis seule la pièce qui rencontre une page absente est terminée
   par le repli noyau creux. Les petites lectures et les destinations dans la mémoire du titre ne passent
   pas par ce chemin. `GTA6_COPY_PLAIN` reste éteint pendant l'A/B. Test ajouté : une pièce après un trou
   est bien copiée. Portes fraîches : **formatage vert, clippy diagnostics `-D warnings` vert, 265 tests
   graphiques passés, 0 échec, 6 ignorés, 24 tests WARP filtrés, `cargo check --release` vert**. Diagnostic
   conservé hors du dossier de build : **10 353 152 octets, SHA-256
   `a3e02817a592b1668f1f2004b6f52e8ed36ff76bfbb080903e3763ccb9ecf102`** ; le `GTA6.exe` livré à la
   racine n'a pas changé. Protocole `cache/perf-test/pair-r74-copy-chunk.ps1` : préflight candidat de 180 s,
   puis contrôle `0` et candidat `1` de 300 s, clones frais de `saves-r59`, source 3840×2160, porte après
   120 s à 2 000 draws, deux captures par course, aucun pipeline créé/attendu/perdu après la porte. Le
   lecteur exige aussi les compteurs de pièces côté candidat et leur absence côté contrôle. **Paire lancée
   le 30/11 ; aucun verdict de gain tant qu'elle n'est pas terminée et relue.**

## Run dirs du jour (cache/perf-test/, gitignorés) — fenêtre 280-350
**29/11 :** 130013-balayage-plancher-par-defaut-r31a (154,0 en jeu, base livrée) · 134704-xmem-meter-jeu-r32a ·
**135602-xmem-split-jeu-r33a (remappage démonté)** · 140525-refresh-once-alt-en-jeu-r34a (plat) ·
141518 / 141732 preflights du compteur nommé (r35a/r35b, 60 s et 110 s) ·
142553-remappage-evitable-jeu-r36a (**sonde aveugle**, 371 200 appels à 0) ·
143902-control-remap-deja-juste-r37a (l'aveuglement est prouvé) ·
144234-sonde-corrigée-appelants-r38a (**notre copie = 39,7 % des appels, 50,1 % du temps**) ·
144715-copie-de-pages-deja-faite-r39a (jamais en course, draws max 749) ·
**150238-plage-alias-une-vue-r40a / 150543-plage-alias-par-page-r40b (paire appariée 170 s : verdict retiré, la scène
posée y durait 6-22 s)** · **151821-plage-alias-une-vue-r41a-settle puis 152435-plage-alias-par-page-r41b-settle
(360 s, mêmes binaires, clones de sauvegarde) : porte #1 **adoptée** — frame posée 328,2 contre 409,1 ms,
`remapping:` 156/59,6 contre 304/115,8, cartes égales** · **en cours : 153702-livre-r42pref (préflight 45 s du jeu
livré release) puis 153812-livre-r42-confirme (360 s sur la `GTA6.exe` de la racine, `133b9f506d6a812f…`)**.
**28/11 : 052519-journal-shared-paired-control-4k (326,70)** · **053325-journal-shared-paired-candidate-4k (312,05, −4,49 %)** · 044852-copy-plain-paired-control-4k (308,50) · 045920-copy-plain-paired-candidate-4k (316,55, rejeté).
**27/11 :** 113359-stalerisk (144,6) · 114051-stalerisk2 (169,2 dérive) · **114757-stalerisk3 (148,4)** · 115624-stalerisk-profile (154,6, mur nommé) · 120547-asyncpres1 (146,1) · 121209-asyncpres2 (150,9) · 122607-earlysig1 (145,0 INVALIDE) · 123901-earlysig2 (146,0) · 125120-earlysig3 (148,5) · 130103-texnowait1 (145,5) · 130642-texnowait2 (137,4, non reproduit) · 131303-texnowait3 (148,9) · 132257-cardacc1 (153,5, instrumentation) · 132945-preload1 (181,0 PIRE + sawtooth) · 134815-gputime1 (405,5, table commande absente) · 162557-pipemeter1 (instrumentation) · 170948-dispatchscale1 (instrumentation).
Matin : 092906-turn (175,9) · 110012-plain2 (172,7) · 110647-plain3 (170,1) · 111515-nofps (180,3).

## Commandes opératoires (inchangées)
- Run : `powershell -File cache/perf-test/run-direct-diag.ps1 -Seconds 360 -Label <nom> -Keys '150:Enter:1.5,180:Enter:1.5,210:Enter:1.5,240:Enter:1.5'` via tools.process.start (chemins SLASHS PS), env du meilleur état + extra. JAMAIS de build/test en parallèle d'un run.
- Orphelin : `powershell -Command '$p = Get-Process GTA6 -ErrorAction SilentlyContinue; if ($p) { $p | Select-Object -ExpandProperty Id } else { Write-Output clean }'` (SIMPLE quotes bash).
- Analyse : `python cache/perf-test/thread-cache-ab-20261128/analyze.py --from 280 --to 350 <run-dir>` ; `python cache/perf-test/parse-usual.py <dir>/stderr.log` ; settles : `grep -a "of the waiting for the card in settles"` ; relay : `grep -a "the relay per frame"` ; horloge carte : ligne « usual frame » (champs « by its own clock ») ; **phases du remappage : `python sdk/Tools/perf/remap-phases.py <run-dir>`** (croise les horodatages des rapports du compteur et des lignes `usual frame`, rend les taux avant le premier relevé / chargement / montée / scène posée).
- Portes depuis `sdk/Engine` : fmt -p gta6-graphics ; clippy `-p gta6-graphics --all-targets --features diagnostics -- -D warnings` ; cargo test --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp'. Build diag : `powershell -File cache/perf-test/build-diag.ps1` (~40 s).
- Profil CPU : -Profile -ProfileHz 500 -ProfileAfter 60 -ProfileFor 280 -ProfileEvery 280 → cpu-profile.txt (+ .folded).
- Code : timing()/GPU_TIMING host.rs ~1817-1822,2503 ; slowest ~7151 ; SUBMISSION_US (cpu/gpu wait) ~9338 ; imprimante cadence ~9563 ; card_accounting resource.rs ~1654 ; room/room_percent resource.rs ~1485/1576 ; stage MB draw.rs ~2218 ; copystat.rs lignes ~1370-1484.
