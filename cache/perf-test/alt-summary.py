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
    print(f"COMPTEUR OFF {statistics.fmean(r[4] for r in off):,.0f} refreshements/image   "
          f"ON {statistics.fmean(r[4] for r in on):,.0f}   "
          f"-> {100.0 * (1 - statistics.fmean(r[4] for r in on) / max(1.0, statistics.fmean(r[4] for r in off))):.1f} % en moins")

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

    print("\nCette lecture dit l'ampleur du bloc, rien n'est retenu : la confirmation se joue "
          "sur le binaire livre, et la porte A/A doit tomber a zero avant qu'un gain se cite.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 2000))
