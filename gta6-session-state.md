# État de session — GTA VI (couche traduction Rust) — 28/11/2026

## But actif (goal-a0238c363374676c) : ≥ 15 fps EN JEU (médiane ≤ 67 ms, fenêtre 280-350, RT_SCALE libre). Autonomie totale.

## main @ a83cafc ; travail du 28/11 non commité (journal partagé, instrumentation dispatch, correctifs shader/card/diag)
- a83cafc docs: résidence stable en jeu, knobs preload −22 %, carte 122 ms de listes
- f6f4f9b docs: TEXTURE_NO_WAIT plat + décomposition bind · f2d98b2 feat: EARLY_SIGNAL (plat, OFF) · 98c9180 feat: STALE_RISK (paie −22 ms, env-gated OFF)
- Gates vertes tout du long : fmt; clippy -p gta6-graphics --all-targets --features diagnostics -- -D warnings; tests 256/0/6 (--test-threads=1 --skip 'queue2::tests::warp'; logs UTF-16LE).

## ÉTAT MESURÉ DU 28/11 — 4K native demandée, objectif non atteint
- Paire appariée `20261128-052519-journal-shared-paired-control-4k` / `20261128-053325-journal-shared-paired-candidate-4k`, même binaire `59cb8fd2…eef51`, clones de sauvegarde identiques au départ, fenêtre 280-350, seule `GTA6_JOURNAL_SHARED` change (`0` → `1`).
- **Frame rapportée médiane : 326,70 → 312,05 ms, soit −14,65 ms / −4,49 % ; FPS médian 3,1 → 3,2.** Préparation −8,25 ms, copy-back −9 ms / −9,6 Mo, défauts de page 1 185,5 → 801. Gain réel, mais **245,05 ms au-dessus de la limite de 67 ms**.
- Chemin partagé prouvé : échantillon mûr à 3 978,5 lectures partagées/image, 2 443,8 répondues directement, 0,0 après recheck du verrou d'écriture. Quatre captures sur quatre dans chaque run, même scène de fenêtre, aucune signature fatale dans le candidat.
- `GTA6_JOURNAL_SHARED=1` est **gravé depuis le 29/11** dans `apply_play_defaults`
  (`Main/src/main.rs`) et livré dans `GTA6.exe` ; `=0` reste disponible dans le même binaire
  pour un A/B isolé. (Ligne du 28/11 : la décision était encore pendante — elle est prise.)
- **Périmètre 4K :** source présentée 3840×2160, sortie physique 3440×1440, zone 16:9 visible 2560×1440. À `GTA6_RT_SCALE=1`, le moteur ne réduit volontairement aucune cible. Des cibles internes 2560×1440, 1920×1088 et 2048×2048 sont observées : la sortie est 4K, mais le rendu intégral de toutes les passes internes en 4K n'est pas encore prouvé.
- L'ancien meilleur état `RT_SCALE=0.25` à ~145 ms ci-dessous est une configuration différente, avec réduction interne. Il n'est pas la nouvelle baseline 4K et n'atteint pas non plus 67 ms.

## ÉTAT MESURÉ DU 27/11 — référence historique à RT_SCALE=0,25 (fenêtre honnête 280-350)
- **Env du meilleur état : GTA6_RT_SCALE=0.25 + GTA6_INDIRECT_WINDOW=1 + GTA6_TEX_TURN=1 + GTA6_COPY_PLAIN=1 + GTA6_STALE_RISK=1 → 144,6 / 169,2* / 148,4 ms médianes (3 runs) ≈ 6,7-6,9 fps.** (*dérive de fin de run connue.)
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
4. Ne pas désactiver globalement les readbacks ou le copy-back : le large copy-back est déjà delta-aware et préserve les écritures concurrentes du titre.
5. Gardes fill_ahead en réserve (correctitude, ~150 lignes).

## Run dirs du jour (cache/perf-test/, gitignorés) — fenêtre 280-350
**28/11 : 052519-journal-shared-paired-control-4k (326,70)** · **053325-journal-shared-paired-candidate-4k (312,05, −4,49 %)** · 044852-copy-plain-paired-control-4k (308,50) · 045920-copy-plain-paired-candidate-4k (316,55, rejeté).
**27/11 :** 113359-stalerisk (144,6) · 114051-stalerisk2 (169,2 dérive) · **114757-stalerisk3 (148,4)** · 115624-stalerisk-profile (154,6, mur nommé) · 120547-asyncpres1 (146,1) · 121209-asyncpres2 (150,9) · 122607-earlysig1 (145,0 INVALIDE) · 123901-earlysig2 (146,0) · 125120-earlysig3 (148,5) · 130103-texnowait1 (145,5) · 130642-texnowait2 (137,4, non reproduit) · 131303-texnowait3 (148,9) · 132257-cardacc1 (153,5, instrumentation) · 132945-preload1 (181,0 PIRE + sawtooth) · 134815-gputime1 (405,5, table commande absente) · 162557-pipemeter1 (instrumentation) · 170948-dispatchscale1 (instrumentation).
Matin : 092906-turn (175,9) · 110012-plain2 (172,7) · 110647-plain3 (170,1) · 111515-nofps (180,3).

## Commandes opératoires (inchangées)
- Run : `powershell -File cache/perf-test/run-direct-diag.ps1 -Seconds 360 -Label <nom> -Keys '150:Enter:1.5,180:Enter:1.5,210:Enter:1.5,240:Enter:1.5'` via tools.process.start (chemins SLASHS PS), env du meilleur état + extra. JAMAIS de build/test en parallèle d'un run.
- Orphelin : `powershell -Command '$p = Get-Process GTA6 -ErrorAction SilentlyContinue; if ($p) { $p | Select-Object -ExpandProperty Id } else { Write-Output clean }'` (SIMPLE quotes bash).
- Analyse : `python cache/perf-test/thread-cache-ab-20261128/analyze.py --from 280 --to 350 <run-dir>` ; `python cache/perf-test/parse-usual.py <dir>/stderr.log` ; settles : `grep -a "of the waiting for the card in settles"` ; relay : `grep -a "the relay per frame"` ; horloge carte : ligne « usual frame » (champs « by its own clock »).
- Portes depuis `sdk/Engine` : fmt -p gta6-graphics ; clippy `-p gta6-graphics --all-targets --features diagnostics -- -D warnings` ; cargo test --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp'. Build diag : `powershell -File cache/perf-test/build-diag.ps1` (~40 s).
- Profil CPU : -Profile -ProfileHz 500 -ProfileAfter 60 -ProfileFor 280 -ProfileEvery 280 → cpu-profile.txt (+ .folded).
- Code : timing()/GPU_TIMING host.rs ~1817-1822,2503 ; slowest ~7151 ; SUBMISSION_US (cpu/gpu wait) ~9338 ; imprimante cadence ~9563 ; card_accounting resource.rs ~1654 ; room/room_percent resource.rs ~1485/1576 ; stage MB draw.rs ~2218 ; copystat.rs lignes ~1370-1484.
