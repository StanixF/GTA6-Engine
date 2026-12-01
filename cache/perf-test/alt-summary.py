#!/usr/bin/env python3
"""Judge GTA6_REFRESH_ONCE=alt inside ONE course: same process, same walk, no pair.

Pourquoi intra-course : la porte A/A entre deux courses ne tombe pas a zero (le monde ne
s'arrete pas au meme endroit : 21,4 millions d'octets differents sur 33,2 pour une scene en
pause, et 174 dessins d'un cote contre 156/136 de l'autre). `GTA6_REFRESH_ONCE=alt` tourne
vingt secondes avec, vingt sans, chaque bascule etant dite dans le journal : les deux etats
sont donc observes dans le MEME process sur la MEME marche, ce qu'aucune paire ne promet.

Ce que la lecture rend, fenetre par fenetre :
  * le temps d'image (ligne framelog `| frame N: X ms, D draws;`),
  * le normalisateur ms/1000 dessins, parce que la scene se charge pendant la course et que
    les dessins grimpent (observe : 3 733 -> 5 329) -- comparer des millisecondes brutes
    entre la troisieme et la sixieme fenetre comparerait le chargement,
  * les compteurs de mechanisme (ligne `deferred steps per frame: fills N, refreshes M, ...`),
    parce que la question n'est pas seulement « plus vite » mais « le bloc des refreshements
    existe-t-il » : si les refreshements tombent de 90 % et que l'image ne bouge pas, le mur
    n'est pas la.

Les trois premieres secondes de chaque fenetre sont ecartees : une bascule rend tout courant
a recopier, ce n'est pas l'etat cherche.

Usage : python alt-summary.py <dossier-de-course> [draws minimum]
"""
from __future__ import annotations

import random
import re
import statistics
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")
SWITCH = re.compile(
    r"^(?P<t>\S+Z).+\(GTA6_(?P<var>[A-Z0-9_]+)=alt\): (?P<s>.+)$"
)
FRAME = re.compile(r"^(?P<t>\S+Z).*\| frame (?P<n>\d+): (?P<ms>[\d.]+) ms, (?P<d>\d+) draws;")
DEFER = re.compile(
    r"^(?P<t>\S+Z).*deferred steps per frame: fills (?P<fills>\d+), refreshes (?P<ref>\d+), "
    r"gpu-writes (?P<gw>\d+), read-backs (?P<rb>\d+), writes (?P<writes>\d+), textures (?P<tex>\d+), "
    r"detiles (?P<det>\d+), runs (?P<runs>\d+), hosts (?P<hosts>\d+)"
)
WARMUP = timedelta(seconds=3)

# La ligne de stats toutes les cinq secondes : c'est elle qui dit OU le temps part, et si
# `refresh_once` recopie vraiment moins. Le compteur `deferred steps ... refreshes` ne le dit
# pas : il compte les pas enregistres, pas les recopies evitees.
STATS = re.compile(
    r"^(?P<t>\S+Z).*gta6_graphics::host: (?P<fps>[\d.]+) fps, (?P<frame>[\d.]+) ms/frame "
    r"\((?P<prep>[\d.]+) preparing: copies (?P<copies>[\d.]+) ms (?P<copiesmb>[\d.]+) MB, "
    r"textures (?P<textures>[\d.]+) ms (?P<texturesmb>[\d.]+) MB; (?P<gpu>[\d.]+) on the GPU; "
    r"(?P<back>[\d.]+) copying back (?P<backmb>[\d.]+) MB\), (?P<draws>\d+) draws/frame"
    r".*heap buffers [\d.]+ passes (?P<heap>[\d.]+) ms",
)
COLUMNS = ("frame", "prep", "copies", "copiesmb", "textures", "texturesmb", "gpu", "back", "backmb", "heap", "draws")


def moment(raw: str) -> datetime:
    return datetime.strptime(raw, "%Y-%m-%dT%H:%M:%S.%fZ").replace(tzinfo=timezone.utc)


def med(values: list[float]) -> float:
    return statistics.median(values) if values else float("nan")


def q(values: list[float], part: float) -> float:
    """Quantile interpole : la dispersion d'une case compte autant que sa mediane.

    Deux cases peuvent avoir la meme mediane et un signal oppose : l'une serre, l'autre
    s'etale de 300 ms. Sans l'intervalle, l'ecart des medians se lit comme un gain.
    """
    if not values:
        return float("nan")
    ordered = sorted(values)
    if len(ordered) == 1:
        return ordered[0]
    position = (len(ordered) - 1) * part
    low = int(position)
    high = min(low + 1, len(ordered) - 1)
    return ordered[low] + (ordered[high] - ordered[low]) * (position - low)


def lines(path: Path):
    with path.open(encoding="utf-8", errors="replace") as handle:
        for line in handle:
            yield ANSI.sub("", line.rstrip("\n"))


def main(run: str, floor: int = 2000) -> int:
    root = Path(run)
    log = root / "stderr.log"
    if not log.exists():
        print(f"ABSENT {log}")
        return 2

    switches: list[tuple[datetime, bool]] = []
    names: set[str] = set()
    frames: list[tuple[datetime, float, int]] = []
    steps: list[tuple[datetime, dict]] = []
    stats: list[tuple[datetime, dict]] = []
    for line in lines(log):
        hit = SWITCH.match(line)
        if hit:
            switches.append((moment(hit["t"]), hit["s"].startswith(("ON", "JOINED"))))
            names.add(hit["var"])
            continue
        hit = FRAME.match(line)
        if hit:
            frames.append((moment(hit["t"]), float(hit["ms"]), int(hit["d"])))
            continue
        hit = STATS.match(line)
        if hit:
            stats.append((moment(hit["t"]), {c: float(hit[c]) for c in COLUMNS}))
            continue
        hit = DEFER.match(line)
        if hit:
            steps.append((moment(hit["t"]), {k: int(hit[k]) for k in ("fills", "ref", "writes", "tex", "det")}))

    if len(switches) < 3:
        print("PAS ASSEZ DE BASCULES : la course n'a pas alterne (commutateur absent ou course trop courte).")
        return 2
    if len(names) != 1:
        print(f"COMMUTATEURS alternes dans cette course : {', '.join(sorted(names)) or 'aucun'} -- "
              "une seule alternance par course, sinon les fenetres se melangent.")
        return 2

    last_seen = max([f[0] for f in frames] + [s[0] for s in steps] + [s[0] for s in stats])
    windows = [
        {"on": state, "start": start,
         "end": switches[i + 1][0] if i + 1 < len(switches) else last_seen,
         "ms": [], "draws": [], "ref": [], "fills": [], "writes": [], "tex": [], "det": [],
         "cols": {c: [] for c in COLUMNS}}
        for i, (start, state) in enumerate(switches)
    ]
    for win in windows:
        cut = win["start"] + WARMUP
        for when, ms, draws in frames:
            if cut <= when < win["end"] and draws >= floor:
                win["ms"].append(ms)
                win["draws"].append(draws)
        for when, vals in stats:
            if cut <= when < win["end"] and vals["draws"] >= floor:
                for column in COLUMNS:
                    win["cols"][column].append(vals[column])
        for when, vals in steps:
            if cut <= when < win["end"]:
                win["ref"].append(vals["ref"])
                win["fills"].append(vals["fills"])
                win["writes"].append(vals["writes"])
                win["tex"].append(vals["tex"])
                win["det"].append(vals["det"])

    print(f"course {root.name}   commutateur GTA6_{next(iter(names))}   bascules {len(switches)}   "
          f"images au journal {len(frames)}   lignes de pas {len(steps)}")
    print(f"ecartes : les 3 premieres secondes de chaque fenetre, et les images sous {floor} dessins")
    print()
    print("etat  debut   images  ms/image  ms/1000 dessin   dessins   refreshements   fills   ecritures")
    kept = []
    for position, win in enumerate(windows):
        if len(win["ms"]) < 8:
            print(f"{'ON ' if win['on'] else 'off'}  {win['start'].strftime('%H:%M:%S')}  "
                  f"{len(win['ms']):5d}  EFAUTE (trop peu d'images en jeu)")
            continue
        ms = med(win["ms"])
        draws = med(win["draws"])
        per = 1000.0 * ms / draws
        kept.append((win["on"], ms, per, draws, med(win["ref"]), position))
        print(f"{'ON ' if win['on'] else 'off'}  {win['start'].strftime('%H:%M:%S')}  {len(win['ms']):5d} "
              f"{ms:9.1f} {per:13.2f} {draws:10.0f} {med(win['ref']):13.0f} {med(win['fills']):7.0f} "
              f"{med(win['writes']):9.0f}")

    on = [row for row in kept if row[0]]
    off = [row for row in kept if not row[0]]
    if not on or not off:
        print("\nUNE SEULE MOITIE observee en jeu : rien a comparer.")
        return 2

    print()
    print(f"BRUT     OFF {statistics.fmean(r[1] for r in off):7.1f} ms   "
          f"ON {statistics.fmean(r[1] for r in on):7.1f} ms   "
          f"-> {statistics.fmean(r[1] for r in on) - statistics.fmean(r[1] for r in off):+.1f} ms")
    print(f"NORME    OFF {statistics.fmean(r[2] for r in off):7.2f} ms/1000 dessin   "
          f"ON {statistics.fmean(r[2] for r in on):7.2f} ms/1000 dessin   "
          f"-> {statistics.fmean(r[2] for r in on) - statistics.fmean(r[2] for r in off):+.2f}")
    r_off, r_on = statistics.fmean(r[4] for r in off), statistics.fmean(r[4] for r in on)
    change = 100.0 * (r_on - max(1.0, r_off)) / max(1.0, r_off)
    print(f"COMPTEUR OFF {r_off:,.0f} refreshements/image   "
          f"ON {r_on:,.0f}   "
          # Le sens s'imprime avec le signe : ecrire « en moins » pour une hausse
          # a fausse une lecture le 1/12 (SPREAD montait de 21,8 % et se lisait en baisse).
          f"-> {change:+.1f} % "
          + ("en moins" if change <= 0 else "EN PLUS - le commutateur ne reduit pas son propre compteur"))

    pairs_ms, pairs_per = [], []
    for i, row in enumerate(kept[:-1]):
        nxt = kept[i + 1]
        if row[0] == nxt[0] or nxt[5] != row[5] + 1:
            continue
        pairs_ms.append(nxt[1] - row[1] if nxt[0] else row[1] - nxt[1])
        pairs_per.append(nxt[2] - row[2] if nxt[0] else row[2] - nxt[2])
    if pairs_ms:
        faster = sum(1 for p in pairs_ms if p < 0)
        print(f"\npaires adjacentes ON/off ({len(pairs_ms)}) : "
              f"{', '.join(f'{p:+.0f}' for p in pairs_ms)} ms -> moyenne {statistics.fmean(pairs_ms):+.1f} ms, "
              f"{faster}/{len(pairs_ms)} en faveur de ON")
        faster = sum(1 for p in pairs_per if p < 0)
        print(f"normalise :  {', '.join(f'{p:+.1f}' for p in pairs_per)} ms/1000 dessin -> "
              f"moyenne {statistics.fmean(pairs_per):+.2f}, {faster}/{len(pairs_per)} en faveur de ON")

    # OU part le temps, etat par etat : c'est la reponse a « le mur est-il la ».
    print("\nANATOMIE (medianes des lignes de stats, >= 2 lignes par fenetre)")
    head = "etat  debut   " + "".join(f"{c:>10}" for c in ("frame", "prep", "copies", "MB", "textures", "gpu", "back", "heap", "draws"))
    print(head)
    keys = ("frame", "prep", "copies", "copiesmb", "textures", "gpu", "back", "heap", "draws")
    per_state: dict[bool, dict[str, list[float]]] = {True: {c: [] for c in keys}, False: {c: [] for c in keys}}
    for win in windows:
        if len(win["cols"]["frame"]) < 2:
            continue
        row = {c: med(win["cols"][c]) for c in keys}
        print(f"{'ON ' if win['on'] else 'off'}  {win['start'].strftime('%H:%M:%S')}  "
              + "".join(f"{row[c]:10.1f}" for c in keys))
        for c in keys:
            per_state[win["on"]][c].append(row[c])

    if per_state[True]["frame"] and per_state[False]["frame"]:
        print("\ncolonne      OFF       ON     ecart")
        for c in keys:
            o = statistics.fmean(per_state[False][c])
            n = statistics.fmean(per_state[True][c])
            print(f"{c:>10} {o:8.1f} {n:9.1f} {n - o:+8.1f}")
        print("\nSi `copies` et `MB` ne bougent pas entre OFF et ON, le commutateur ne recopie "
              "rien de moins : le bloc qu'il visait n'est pas la, ou ne se declenche pas sur "
              "cette marche.")

    # Comparaison APPAREE par poids de scene : la scene se charge pendant la course, ses
    # dessins grimpent, et `ms/1000 dessin` linearise mal un cout qui ne l'est pas. On range
    # donc les images de chaque etat dans des cases de 500 dessins, on ne compare que les cases
    # ou les deux etats ont assez d'images, et on pondere par la plus petite des deux populations.
    print("\nAPPAREILLEMENT PAR POIDS DE SCENE (cases de 500 dessins, >= 5 images des deux cotes)")
    bins: dict[int, dict[str, list[float]]] = {}
    for win in windows:
        cut = win["start"] + WARMUP
        for when, ms, draws in frames:
            if cut <= when < win["end"] and draws >= floor:
                slot = bins.setdefault(draws // 500, {"on": [], "off": []})
                slot["on" if win["on"] else "off"].append(ms)
    deltas: list[tuple[int, float, int]] = []
    comparable: dict[int, dict[str, list[float]]] = {}
    print("  cases      images      OFF [q1-q3]              ON [q1-q3]                ecart")
    for key in sorted(bins):
        slot = bins[key]
        if len(slot["on"]) < 5 or len(slot["off"]) < 5:
            continue
        comparable[key] = slot
        o, n = med(slot["off"]), med(slot["on"])
        deltas.append((key, n - o, min(len(slot["on"]), len(slot["off"]))))
        print(f"  {key * 500:5d}-{key * 500 + 499} {len(slot['off']):4d}/{len(slot['on']):4d}"
              f" {o:8.1f} [{q(slot['off'], .25):6.1f}-{q(slot['off'], .75):6.1f}]"
              f" {n:8.1f} [{q(slot['on'], .25):6.1f}-{q(slot['on'], .75):6.1f}] {n - o:+8.1f}")
    if deltas:
        total = sum(weight for _, _, weight in deltas)
        weighted = sum(delta * weight for _, delta, weight in deltas) / total
        better = sum(1 for _, delta, _ in deltas if delta < 0)
        print(f"  -> {len(deltas)} cases comparees, {better}/{len(deltas)} en faveur de ON ; "
              f"ecart pondere {weighted:+.1f} ms, mediane des ecarts {med([d for _, d, _ in deltas]):+.1f} ms")

        # Le tableau precede montre des cases ou l'ecart interquartiles depasse l'ecart des
        # medians : la scene pese pareil, mais l'affluence du poste non. Une moyenne de cases
        # ne dit donc pas si le signal depasse le bruit -> epreuve par permutation : dans chaque
        # case on melange les etiquettes ON/off des memes images (le meme poids de scene, le meme
        # ordre d'arrivee) et on recalcule l'ecart pondere. `p` est la part de melanges qui font
        # au moins aussi bien que l'observation. p grand = ce que la course raconte pourrait etre
        # le hasard des fenetres. Graine fixe : la meme lecture rend le meme chiffre.
        rng = random.Random(20261201)
        trials = 4000
        worse = 0
        null: list[float] = []
        pools = [(list(s["on"]) + list(s["off"]), len(s["on"]), len(s["off"])) for s in comparable.values()]
        weights = [min(len(s["on"]), len(s["off"])) for s in comparable.values()]
        wsum = sum(weights)
        for _ in range(trials):
            acc = 0.0
            for (pool, n_on, n_off), weight in zip(pools, weights):
                shuffled = pool[:]
                rng.shuffle(shuffled)
                acc += weight * (med(shuffled[n_on:]) - med(shuffled[:n_on]))
            null.append(acc / wsum)
            if acc / wsum <= weighted:
                worse += 1
        null.sort()
        print(f"  epreuve ({trials} melanges) : ecart attendu par hasard {null[0]:+.1f} a {null[-1]:+.1f} ms, "
              f"95e percentile rapide {null[int(.05 * trials)]:+.1f} ms ; "
              f"p = {worse / trials:.4f} pour 'ON est plus vite'")
        print("  " + ("SIGNAL AU-DESSUS DU BRUIT (p < 0,05)" if worse / trials < 0.05
                      else "BRUIT : l'ecart observe est dans ce que le melange produit -- rien n'est retenu"))
    else:
        print("  AUCUNE case comparable : les deux etats n'ont jamais rendu le meme poids de scene.")

    # L'anatomie, apparee ligne a ligne. Les lignes de stats tombent toutes les cinq secondes :
    # rangees en cases de 500 dessins, elles ne laissent qu'une ou deux cases avec assez de monde
    # des deux cotes, et la table reste muette. L'appariement 1-a-1 fait le meme travail avec peu de
    # lignes : chaque ligne ON est mariee a la ligne off la plus proche en poids de scene (<= 400
    # dessins d'ecart, une ligne mariee une seule fois), et chaque colonne se juge sur la suite des
    # ecarts apparies. L'epreuve est un retournement de signe : dans une paire, permuter ON et off
    # ne change rien si le commutateur ne change rien.
    print("\nANATOMIE APPAREE (paires ON/off a 400 dessins pres, retournement de signe)")
    rows: list[tuple[bool, float, dict]] = []
    for win in windows:
        cut = win["start"] + WARMUP
        for when, vals in stats:
            if cut <= when < win["end"] and vals["draws"] >= floor:
                rows.append((win["on"], vals["draws"], vals))
    ons = [r for r in rows if r[0]]
    offs = [r for r in rows if not r[0]]
    taken: set[int] = set()
    pairs: list[tuple[dict, dict, float]] = []
    for anchor in sorted(ons, key=lambda r: -r[1]):
        best = None
        for index, other in enumerate(offs):
            if index in taken:
                continue
            gap = abs(other[1] - anchor[1])
            if gap <= 400 and (best is None or gap < best[0]):
                best = (gap, index)
        if best:
            taken.add(best[1])
            pairs.append((anchor[2], offs[best[1]][2], best[0]))
    ANATOMY = ("frame", "prep", "copies", "copiesmb", "textures", "gpu", "back", "heap")
    if len(pairs) < 3:
        print(f"  {len(pairs)} paire seulement : les lignes de stats ne se marient pas --")
        print("   aucune colonne ne peut etre confirmee sur cette course (allonger la course, pas le juge).")
    else:
        print(f"  {len(pairs)} paires sur {len(ons)} lignes ON et {len(offs)} lignes off, "
              f"gap de poids median {med([gap for _, _, gap in pairs]):.0f} dessins")
        print("  colonne      OFF       ON     ecart       p   sens")
        rng = random.Random(20261201)
        trials = 4000
        for column in ANATOMY:
            diffs = [a[column] - b[column] for a, b, _ in pairs]
            obs = statistics.fmean(diffs)
            worse = 0
            for _ in range(trials):
                acc = 0.0
                for value in diffs:
                    acc += value if rng.getrandbits(1) else -value
                if acc / len(diffs) <= obs:
                    worse += 1
            p = worse / trials
            print(f"  {column:>9} {statistics.fmean(b[column] for _, b, _ in pairs):8.1f} "
                  f"{statistics.fmean(a[column] for a, _, _ in pairs):8.1f} {obs:+8.1f} {p:7.3f}   "
                  f"{sum(1 for d in diffs if d < 0)}/{len(diffs)} vers ON")
        print("  (p par retournement de signe dans la paire ; p petit = la colonne bouge vraiment.")
        print("   `draws` sert a marier, pas a juger. Une image plus vite sans colonne qui baisse")
        print("   n'est pas un mecanisme prouve : c'est l'affluence du poste qui a change.)")

    print("\nCette lecture dit l'ampleur du bloc, rien n'est retenu : la confirmation se joue "
          "sur le binaire livre, et la porte A/A doit tomber a zero avant qu'un gain se cite.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 2000))
