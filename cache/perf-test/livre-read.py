#!/usr/bin/env python3
"""Lire une course jouee sur le binaire LIVRE : entree en jeu, silence du recensement, prix de l'image.

Trois questions, dans cet ordre, parce que la troisieme ne vaut que si les deux premieres sont tenues :

  1. le procede est-il entre en jeu ? (dessins par image ; mes courses tenues depassent 2 000)
  2. mon recensement d'horloge est-il vraiment tu ? (les lignes `gta6_platform::modules::clock`
     tombaient toutes les 10 000 lectures : 232 741 lignes dans ma course du 30/11 22:30,
     0 dans une version qui ne compte pas)
  3. si oui, que coute mon image ? (mediane brute, puis normalisee par 1 000 dessins, parce que
     la scene se charge pendant la course)

Usage : python livre-read.py <dossier-de-course> [draws minimum]
"""
from __future__ import annotations

import json
import re
import statistics
import sys
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")
FRAME = re.compile(r"\| frame (?P<n>\d+): (?P<ms>[\d.]+) ms, (?P<d>\d+) draws;")
STATS = re.compile(
    r"gta6_graphics::host: (?P<fps>[\d.]+) fps, (?P<frame>[\d.]+) ms/frame "
    r"\((?P<prep>[\d.]+) preparing: copies (?P<copies>[\d.]+) ms (?P<copiesmb>[\d.]+) MB, "
    r"textures (?P<textures>[\d.]+) ms (?P<texturesmb>[\d.]+) MB; (?P<gpu>[\d.]+) on the GPU; "
    r"(?P<back>[\d.]+) copying back (?P<backmb>[\d.]+) MB\), (?P<draws>\d+) draws/frame"
)
COLUMNS = ("frame", "prep", "copies", "copiesmb", "textures", "texturesmb", "gpu", "back", "backmb", "draws")


def med(values):
    return statistics.median(values) if values else float("nan")


def main(run: str, floor: int = 2000) -> int:
    root = Path(run)
    log = root / "stderr.log"
    if not log.exists():
        print(f"ABSENT {log}")
        return 2
    text = ANSI.sub("", log.read_bytes().decode("utf-8", "replace"))

    summary = {}
    if (root / "summary.json").exists():
        summary = json.loads((root / "summary.json").read_text(encoding="utf-8-sig"))
    if summary:
        print(f"course {root.name}")
        print(f"binaire {summary.get('engine')}  {summary.get('engineBytes')} octets  {str(summary.get('engineSha256'))[:16]}...")
        gate = summary.get("gameplayCheck") or {}
        print(f"porte de scene : requise apres {gate.get('requireAfterSeconds')} s a {gate.get('minimumDraws')} dessins "
              f"-> {'REUSSIE' if gate.get('passed') else 'ECHEUEE'} (maximum observe {gate.get('observedMaxDraws')} dessins)")

    frames = [(float(m["ms"]), int(m["d"])) for m in FRAME.finditer(text)]
    census = sum(1 for line in text.splitlines() if "::modules::clock:" in line)
    heavy = [ms for ms, draws in frames if draws >= floor]
    draws = [d for _, d in frames if d]

    print(f"\nrecensement : {census:,} lignes de la cible clock (attendu 0 ; 232 741 dans la course du 30/11 22:30)")
    if frames:
        print(f"images au journal : {len(frames):,}  dessins de {min(draws)} a {max(draws)}")
        print(f"image : mediane {med([m for m, _ in frames]):.1f} ms sur toute la course")
        if heavy:
            print(f"        mediane {med(heavy):.1f} ms sur {len(heavy):,} images a {floor} dessins et plus "
                  f"= {1000.0 / med(heavy):.1f} images par seconde")
        else:
            print(f"        AUCUNE image a {floor} dessins : cette course ne dit rien d'une marche reelle.")

    rows = [{c: float(m[c]) for c in COLUMNS} for m in STATS.finditer(text)]
    held = [r for r in rows if r["draws"] >= floor]
    print(f"\nlignes de stats : {len(rows)} ({len(held)} en jeu)")
    if held:
        print("colonne         mediane")
        for column in COLUMNS:
            print(f"{column:>10} {med([r[column] for r in held]):12.1f}")
    return 0 if heavy and census == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 2000))
