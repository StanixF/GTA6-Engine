#!/usr/bin/env python3
"""Rend le verdict du sondage « le film d'introduction bouge-t-il ? ».

Une course, deux familles d'images : les captures exactes RGBA que ma porte
juge, et les captures d'ecran du bureau que le harness prend au premier plan.
Les cinq empreintes de pixels des captures exactes disent si MA source bouge ;
les empreintes des captures d'ecran disent si LE JEU bouge. Le croisement des
deux départage les deux hypotheses du sondage.
"""
from __future__ import annotations

import glob
import hashlib
import json
import os
import re
import sys


def digest(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()[:16]


def main(run: str) -> int:
    capdir = os.path.join(run, "exact-capture")
    rows = []
    for meta in sorted(glob.glob(os.path.join(capdir, "*-exact.json"))):
        with open(meta, encoding="utf-8") as handle:
            data = json.load(handle)
        png = meta[: -len("-exact.json")] + ".png"
        rows.append(
            {
                "frame": data.get("frame"),
                "offset": data.get("play_offset"),
                "entry": data.get("entry_frame"),
                "pixels": data.get("pixels_blake3", "")[:16],
                "png": digest(png) if os.path.exists(png) else None,
            }
        )
    rows.sort(key=lambda row: row["frame"] or 0)
    print("captures exactes (la source que ma porte juge) :")
    for row in rows:
        print(
            f"  image {row['frame']}  ecart {row['offset']}  entree {row['entry']}  "
            f"pixels {row['pixels']}  png {row['png']}"
        )
    distinct = {row["pixels"] for row in rows if row["pixels"]}
    print(f"  empreintes de pixels distinctes : {len(distinct)} sur {len(rows)}")

    screens = sorted(glob.glob(os.path.join(run, "screen-*.png")), key=os.path.getmtime)
    print("captures d'ecran du bureau (ce que l'ecran montre vraiment) :")
    for path in screens:
        print(f"  {os.path.basename(path)}  png {digest(path)}")
    screen_hashes = {digest(path) for path in screens}
    print(f"  images d'ecran distinctes : {len(screen_hashes)} sur {len(screens)}")

    frames = []
    with open(os.path.join(run, "stderr.log"), "rb") as handle:
        text = re.sub(r"\x1b\[[0-9;]*m", "", handle.read().decode("utf-8", "replace"))
    for line in text.splitlines():
        match = re.search(r"\| frame (\d+): ([\d.]+) ms, (\d+) draws", line)
        if match:
            frames.append((int(match.group(1)), float(match.group(2)), int(match.group(3))))
    entry = None
    for line in text.splitlines():
        if "play entry seen" in line:
            entry = int(re.search(r"frame=(\d+)", line).group(1))
    late = [row for row in frames if entry and row[0] >= entry]
    if late:
        draws = {row[2] for row in late}
        print(
            f"  en jeu : {len(late)} lectures, dessins vus {len(draws)} valeurs, "
            f"max {max(draws)}, min {min(draws)}"
        )
    crash = [line for line in text.splitlines() if "unhandled exception" in line]
    print(f"  arret fatal du titre : {len(crash)}" + (f" | {crash[-1][:120]}" if crash else ""))

    if not rows:
        print("VERDICT : aucune capture exacte, le sondage n'a rien rendu.")
        return 1
    moving_work = len({row[2] for row in (late or [])}) > 2
    if len(distinct) == 1 and len(screen_hashes) > 1:
        print(
            "VERDICT : hypothese B — l'ecran change mais mes captures exactes "
            "restituent la MEME image. Ma porte jugerait du faux ; capture a reparer."
        )
        return 2
    if len(distinct) == 1 and len(screen_hashes) == 1 and moving_work:
        print(
            "VERDICT : hypothese A — l'ecran ne bouge pas alors que le travail soumis "
            "bouge : le film du titre est arrete, la scene n'est pas tenable."
        )
        return 3
    if len(distinct) > 1:
        print("VERDICT : mes captures exactes changent d'une image a l'autre ; la source bouge.")
        return 0
    print("VERDICT : l'ecran est fige comme mes captures ; le titre n'avance pas.")
    return 3


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("usage: probe-frozen-report.py <dossier de course>", file=sys.stderr)
        raise SystemExit(1)
    raise SystemExit(main(sys.argv[1]))
