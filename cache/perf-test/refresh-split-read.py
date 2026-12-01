"""Lire une course jouee avec GTA6_REFRESH_SPLIT=1 (refresh-split-r65.ps1).

Ce que la lecture doit rendre : pour les fenetres tenues (2 000 dessins et plus),
les quatre morceaux de mes copies et ce qu'ils representent dans le prix de l'image.

  demander au surveillant d'ecriture  -> « asking the write watch »
  decider quelles pages               -> « deciding which pages »
  lire la memoire du titre            -> « reading title memory »
  marquer ma copie                    -> « marking the copy »
  ce que demandent d'avance mes envois -> « asking ahead »
  les copies propres des listes        -> « in the lists' own copies »
  les notes qui vont avec              -> « of notes with them »

Usage : python refresh-split-read.py <dossier-de-course>
"""

from __future__ import annotations

import re
import statistics
import sys
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")

SPLIT = re.compile(
    r"refreshes split per frame: ([\d.]+) ms asking the write watch, ([\d.]+) ms deciding "
    r"which pages, ([\d.]+) ms reading title memory, ([\d.]+) ms marking the copy, in ([\d.]+) "
    r"reads of it; ([\d.]+) ms asking ahead, ([\d.]+) ms in the lists' own copies, ([\d.]+) ms "
    r"of notes with them"
)
STATS = re.compile(
    r"gta6_graphics::host: ([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: "
    r"copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; ([\d.]+) on the GPU; "
    r"([\d.]+) copying back ([\d.]+) MB\), (\d+) draws/frame"
)
NAMES = [
    "demander au surveillant", "decider quelles pages", "lire la memoire du titre",
    "marquer ma copie", "demander d'avance", "copies propres des listes", "notes avec",
]
STAT_NAMES = ["image", "preparation", "copies ms", "copies MB", "textures ms", "carte",
              "recopie ms", "recopie MB", "dessins"]
STAT_IDX = [2, 3, 4, 5, 6, 8, 9, 10, 11]


def med(v: list[float]) -> float:
    return statistics.median(v) if v else float("nan")


def main(run: str) -> int:
    root = Path(run)
    log = root / "stderr.log"
    if not log.exists():
        print(f"pas de {log}")
        return 1
    lines = [ANSI.sub("", l) for l in log.read_text(encoding="utf-8", errors="replace").splitlines()]

    stats = [(i, [float(m.group(k)) for k in STAT_IDX]) for i, l in enumerate(lines) if (m := STATS.search(l))]
    splits = [(i, [float(m.group(k)) for k in range(1, 9)][:4] +
              [float(m.group(6)), float(m.group(7)), float(m.group(8))])
              for i, l in enumerate(lines) if (m := SPLIT.search(l))]
    print(f"course {root.name}")
    print(f"{len(stats)} lignes de stats, {len(splits)} lignes de partage (GTA6_REFRESH_SPLIT=1)")
    if not splits:
        print("AUCUNE ligne de partage : le commutateur etait absent du lancement.")
        return 1

    # Chaque ligne de partage precede sa ligne de stats dans la meme rafale : on l'apparie
    # a la premiere ligne de stats qui suit, et on ne garde que les fenetres tenues.
    held_stats = [s for s in stats if s[1][-1] >= 2000]
    pairs = []
    for i, parts in splits:
        nxt = [s for s in held_stats if s[0] > i]
        if nxt:
            pairs.append((parts, nxt[0][1]))
    if not pairs:
        print("AUCUN partage apparie a une fenetre tenue (2 000 dessins et plus).")
        return 1

    print(f"\n--- {len(pairs)} fenetres partagees ET tenues")
    cols = list(zip(*[p for p, _ in pairs]))
    tot = sum(med(c) for c in cols[:4])
    for name, c in zip(NAMES, cols):
        v = med(c)
        part = f" ({100.0 * v / tot:.0f} % des quatre)" if name in NAMES[:4] else ""
        print(f"  {name:26s} mediane {v:7.1f} ms   min {min(c):6.1f}   max {max(c):7.1f}{part}")
    print(f"  {'somme des quatre':26s} mediane {tot:7.1f} ms")

    st = list(zip(*[s for _, s in pairs]))
    print()
    for name, v in zip(STAT_NAMES, st):
        print(f"  {name:13s} mediane {med(v):8.1f}   min {min(v):8.1f}   max {max(v):8.1f}")
    frame = med(st[0])
    print(f"\n  les quatre morceaux representent {100.0 * tot / max(frame, 0.001):.0f} % "
          f"de mes {frame:.1f} ms d'image ; mes copies de la ligne de stats medisent "
          f"{med(st[2]):.1f} ms pour {med(st[3]):.1f} Mio "
          f"({med(st[3]) / max(med(st[2]) / 1000.0, 0.001) / 1000:.2f} Go/s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1]))
