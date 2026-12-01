"""Lit mes lignes de cadence et les compare seulement quand le meme moment du jeu est atteint.

Nee de la paire A/A r92 (1er decembre): deux cotes identiques, meme binaire, meme
cache, aucune variable entre eux. Le cote A est entre en jeu a la 81e seconde, le
cote B est mort a ma porte sans jamais y entrer. Mes lecteurs anteriores (aa-read.py,
cadence-paire.py) appariaient par volume de dessins et ne voyaient rien venir quand
un des deux cotes n'avait pas de lecture qualifiee.

Ce que j'ajoute ici: la PHASE. Une ligne de cadence porte « (N host pipelines being
made) ». Tant que N n'est pas nul, mon fil de programmes traduit encore: ce n'est pas
le jeu que je veux mesurer. Donc trois ensembles par course:

  tout         toutes les lignes `gta6_graphics::host` qui portent un fps
  jeu          draws >= SEUIL (2 000 par defaut)
  jeu calme    draws >= SEUIL et pipelines en cours == 0

Et pour la paire: l'ecart median sur « jeu calme » apparie par volume de dessins.
"""

import os
import re
import statistics
import sys

BASE = re.compile(
    r"gta6_graphics::host:\s*(?P<fps>[0-9.]+) fps,\s*(?P<ms>[0-9.]+) ms/frame"
    r".*?\((?P<prep>[0-9.]+) preparing:\s*copies (?P<cop>[0-9.]+) ms (?P<copmb>[0-9.]+) MB,"
    r" textures (?P<tex>[0-9.]+) ms (?P<texmb>[0-9.]+) MB; (?P<gpu>[0-9.]+) on the GPU;"
    r" (?P<back>[0-9.]+) copying back (?P<backmb>[0-9.]+) MB\)"
    r"\s*,\s*(?P<draws>[0-9]+) draws/frame"
)
PIPES = re.compile(r"\((?P<pipes>[0-9]+) host pipelines being made\)")
TRANS = re.compile(r"(?P<trans>[0-9]+) programs translated in (?P<transms>[0-9]+) ms so far")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
FIELDS = ["ms", "prep", "cop", "copmb", "tex", "texmb", "gpu", "back", "backmb", "draws"]


def decode(raw):
    for enc in ("utf-8", "utf-16", "latin-1"):
        try:
            return raw.decode(enc)
        except UnicodeDecodeError:
            continue
    return raw.decode("utf-8", "replace")


def number(match, key):
    value = match.group(key)
    return int(value) if value.isdigit() else float(value)


def read(path):
    if os.path.isdir(path):
        path = os.path.join(path, "stderr.log")
    rows = []
    with open(path, "rb") as handle:
        for chunk in handle.read().splitlines():
            line = ANSI.sub("", decode(chunk))
            hit = BASE.search(line)
            if not hit:
                continue
            row = {key: number(hit, key) for key in FIELDS if hit.group(key) is not None}
            pipes = PIPES.search(line)
            if pipes is not None:
                row["pipes"] = int(pipes.group("pipes"))
            trans = TRANS.search(line)
            if trans is not None:
                row["trans"] = int(trans.group("trans"))
                row["transms"] = int(trans.group("transms"))
            rows.append(row)
    return rows


def med(rows, key):
    vals = [r[key] for r in rows if r.get(key) is not None]
    return statistics.median(vals) if vals else None


def show(name, rows, seuil):
    jeu = [r for r in rows if (r.get("draws") or 0) >= seuil]
    calme = [r for r in jeu if r.get("pipes") == 0]
    print("--- %s" % name)
    print("    lignes de cadence %d | jeu (>= %d dessins) %d | jeu calme %d"
          % (len(rows), seuil, len(jeu), len(calme)))
    for label, subset in (("tout", rows), ("jeu", jeu), ("jeu calme", calme)):
        if not subset:
            print("    %-9s : aucune lecture" % label)
            continue
        cols = ["image", "dessins", "preparation", "copies", "textures", "carte", "en cours"]
        keys = ["ms", "draws", "prep", "cop", "tex", "gpu", "pipes"]
        cells = []
        for col, key in zip(cols, keys):
            value = med(subset, key)
            cells.append("%s %s" % (col, "-" if value is None else ("%.1f" % value)))
        print("    %-9s : %s" % (label, " | ".join(cells)))
    return calme


def pair(a_rows, b_rows, seuil, tol):
    a = [r for r in a_rows if (r.get("draws") or 0) >= seuil and r.get("pipes") == 0]
    b = [r for r in b_rows if (r.get("draws") or 0) >= seuil and r.get("pipes") == 0]
    used, diffs = set(), []
    for ra in a:
        best, bi = None, None
        for i, rb in enumerate(b):
            if i in used or rb.get("draws") is None or ra.get("draws") is None:
                continue
            gap = abs(rb["draws"] - ra["draws"])
            if gap <= tol and (best is None or gap < best):
                best, bi = gap, i
        if bi is not None:
            used.add(bi)
            diffs.append(b[bi]["ms"] - ra["ms"])
    print("=== appariement en jeu calme (tolerance %d dessins): %d paires" % (tol, len(diffs)))
    if not diffs:
        print("    AUCUNE PAIRE: les deux cotes ne se croisent jamais dans la meme phase.")
        return
    med_diff = statistics.median(diffs)
    med_a = statistics.median([r["ms"] for r in a])
    neg = sum(1 for d in diffs if d < 0)
    print("    mediane A %.1f ms | mediane B %.1f ms | ecart median %.1f ms (%.1f %%)"
          % (med_a, med_a + med_diff, med_diff, 100.0 * med_diff / med_a if med_a else 0.0))
    # neg = paires ou B est plus RAPIDE (diff < 0) ; les etiquettes etaient inversees
    # le 1er decembre, ce qui faisait lire « B plus lent 0 fois » sur une paire ou B
    # etait plus lent sur les deux.
    print("    sens: B plus lent %d fois / B plus rapide %d fois sur %d"
          % (len(diffs) - neg, neg, len(diffs)))


def main():
    if len(sys.argv) < 2:
        print("usage: phase-paire.py DOSSIER [DOSSIER] [seuil] [tolerance]")
        return
    seuil = int(sys.argv[3]) if len(sys.argv) > 3 else 2000
    tol = int(sys.argv[4]) if len(sys.argv) > 4 else 5
    paths = sys.argv[1:3]
    rows = [read(p) for p in paths]
    for name, data in zip(paths, rows):
        show(os.path.basename(name.rstrip(os.sep)), data, seuil)
    if len(rows) == 2:
        pair(rows[0], rows[1], seuil, tol)


if __name__ == "__main__":
    main()
