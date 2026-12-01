"""Lire une course jouee avec GTA6_VIEW_KNOWN=alt (view-known-r67.ps1).

Le harnais bascule toutes les vingt secondes et ecrit chaque bascule :

  « view memory stays known while its guard is open ... : ON »
  « view memory stays known while its guard is open ... : off, as usual »

Donc une seule scene, un seul processus, deux regimes. Ce que la lecture doit rendre :
par regime, l'image, sa preparation, mes copies et le detail de mes demandes au
surveillant d'ecriture — parce que la promesse du regime ON est seulement de ne plus
payer les demandes qui echouent, sans rien changer d'autre.

Appariement : comme dans refresh-split-read.py, une ligne de partage n'est apariee
qu'a la ligne de stats de la MEME rafale (la ligne de stats ne tombe qu'une fenetre
sur ~4). Les compteurs de rafale sont des moyennes depuis la rafale precedente, donc
la regime retenue est celle qui court quand la ligne de stats sort.

Usage : python view-known-read.py <dossier-de-course>
"""

from __future__ import annotations

import re
import statistics
import sys
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")
TOGGLE = re.compile(r"view memory stays known while its guard is open[^:]*: (.+)$")
STATS = re.compile(
    r"gta6_graphics::host: ([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: "
    r"copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; ([\d.]+) on the GPU; "
    r"([\d.]+) copying back ([\d.]+) MB\), (\d+) draws/frame"
)
SPLIT = re.compile(
    r"refreshes split per frame: ([\d.]+) ms asking the write watch, ([\d.]+) ms deciding "
    r"which pages, ([\d.]+) ms reading title memory, ([\d.]+) ms marking the copy, in ([\d.]+) "
    r"reads of it"
)
REPET = re.compile(
    r"of those askings: ([\d.]+) a frame asked a window already asked in the same frame, of "
    r"([\d.]+) a frame in all; ([\d.]+) of ([\d.]+) pages a frame had been asked already"
)
WATCH = re.compile(r"([\d.]+) watches ([\d.]+) ms")
FAIL = re.compile(r"write-watch askings per frame that failed in the kernel: ([\d.,]+); "
                  r"not made because the range is known guarded view memory: ([\d.,]+)")
GUARDS = re.compile(r"guards ([\d.]+) ms")
TAIL = re.compile(r"write-watch askings of a millisecond or more: ([\d.]+) a frame, "
                  r"([\d.]+) ms a frame")
MIN_DRAWS = 2000
NUM = lambda s: float(s.replace(",", ""))
FIELDS = [
    ("image ms", "stats", 0), ("preparation ms", "stats", 1), ("copies ms", "stats", 2),
    ("copies MB", "stats", 3), ("textures ms", "stats", 4), ("carte ms", "stats", 5),
    ("recopie ms", "stats", 6), ("dessins", "stats", 7),
    ("demander ms", "split", 0), ("decider ms", "split", 1), ("lire ms", "split", 2),
    ("demandes au noyau", "repet", 1), ("fenetres deja demandees", "repet", 0),
    ("watches reussis", "watch", 0), ("watches ms", "watch", 1),
    ("ratees au noyau", "fail", 0), ("refusees avant appel", "fail", 1),
    ("gardes ms", "guards", 0), ("demandes >= 1 ms", "tail", 0), ("leur temps ms", "tail", 1),
]


def main(run: str) -> int:
    root = Path(run)
    log = root / "stderr.log"
    if not log.exists():
        print(f"pas de {log}")
        return 1
    lines = [ANSI.sub("", l) for l in
             log.read_text(encoding="utf-8", errors="replace").splitlines()]

    phase = "?"
    toggles = 0
    burst: dict[str, list[float]] = {}
    rows: list[tuple[str, dict]] = []
    for line in lines:
        if (m := TOGGLE.search(line)) is not None:
            phase = "ON" if m.group(1).strip().startswith("ON") else "off"
            toggles += 1
            continue
        if (m := STATS.search(line)) is not None:
            if NUM(m.group(11)) >= MIN_DRAWS:
                rows.append((phase, {**burst, "stats": [NUM(m.group(k)) for k in
                                 (2, 3, 4, 5, 6, 8, 9, 11)]}))
            burst = {}
            continue
        for key, pat in (("split", SPLIT), ("repet", REPET), ("watch", WATCH),
                         ("fail", FAIL), ("guards", GUARDS), ("tail", TAIL)):
            if (m := pat.search(line)) is not None:
                burst[key] = [NUM(g) for g in m.groups()]
                break

    print(f"course {root.name}")
    print(f"{toggles} bascules de regime, {len(rows)} rafales tenues a {MIN_DRAWS} dessins et plus")
    if not rows:
        print("AUCUNE rafale tenue : la course n'a pas rendu de scene jouee.")
        return 1
    by = {}
    for ph, r in rows:
        by.setdefault(ph, []).append(r)
    print("  regimes vus : " + ", ".join(f"{k} ({len(v)} rafales)" for k, v in sorted(by.items())))

    def med(ph: str, key: str, idx: int) -> float:
        v = [r[key][idx] for r in by.get(ph, []) if key in r and idx < len(r[key])]
        return statistics.median(v) if v else float("nan")

    print(f"\n{'':26s} {'sans':>10s} {'avec':>10s} {'ecart':>10s}")
    for name, key, idx in FIELDS:
        a = med("off", key, idx)
        b = med("ON", key, idx)
        d = f"{b - a:+.1f}" if a == a and b == b else "  —"
        print(f"  {name:24s} {a:10.1f} {b:10.1f} {d:>10s}")

    frame_off, frame_on = med("off", "stats", 0), med("ON", "stats", 0)
    if frame_off == frame_off and frame_on == frame_on:
        gain = 100.0 * (frame_off - frame_on) / frame_off
        print(f"\n  l'image passe de {frame_off:.1f} a {frame_on:.1f} ms : {gain:+.1f} %.")
        print(f"  verdict : {'le regime avec gagne' if gain > 5 else 'aucun gain net' if gain > -5 else 'le regime avec perd'}"
              f" (seuil 5 %).")
    print("\n  LIMITE : vingt secondes par regime, soit ~4 rafales ; les medianes par regime"
          "\n  restent brouillees par ce que le titre fait pendant la fenetre. Une victoire ici"
          "\n  se confirme par une paire de courses (off, puis avec) avant tout choix.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1]))
