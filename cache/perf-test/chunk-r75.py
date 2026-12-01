"""R75 — ce que la copie par pieces de 64 KiB change, par image.

Usage : python chunk-r75.py DOSSIER [DOSSIER]
Lit `stderr.log` (ANSI retire) de chaque course et rend des medianes sur les lignes
tenues (dessins >= 2 000) pour la trame budget, la ligne des copies, et le compteur
propre au commutateur :

1. `{fps} fps, {ms} ms/frame ({cpu} preparing: copies {c} ms {mb} MB, textures ..., {g} on
   the GPU; {b} copying back {bb} MB), {d} draws/frame` ;
2. `copies per frame: ... N page faults; M watches X ms, A MB checked, U MB unchanged ...` ;
3. `copies of title memory tried in 64 KiB pieces per frame (GTA6_COPY_CHUNK=1): C, B MB;
   P pieces made in place, K pieces finished through the kernel's sparse copy`.

Avec deux dossiers, la derniere section est l'ecart (deuxieme moins premier).
"""
import os
import re
import statistics
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

FLOOR = 2000.0

BUDGET = re.compile(
    r"([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB, "
    r"textures ([\d.]+) ms ([\d.]+) MB; ([\d.]+) on the GPU; ([\d.]+) copying back ([\d.]+) MB",
)
BUDGET_DRAWS = re.compile(r", ([\d.]+) draws/frame")
COPIES = re.compile(
    r"copies per frame: .*?(\d+) page faults; (\d+) watches ([\d.]+) ms, ([\d.]+) MB checked, "
    r"([\d.]+) MB unchanged",
)
CHUNK = re.compile(
    r"GTA6_COPY_CHUNK=1\): ([\d.]+), ([\d.]+) MB; ([\d.]+) pieces made in place, "
    r"([\d.]+) pieces finished through the kernel",
)

NAMES = {
    "budget": [
        "fps",
        "image ms",
        "preparation ms",
        "copies ms",
        "copies MB",
        "textures ms",
        "textures MB",
        "carte ms",
        "retour ms",
        "retour MB",
        "dessins/image",
    ],
    "copies": [
        "fautes de page",
        "demandes surveillant",
        "demander ms",
        "examine MB",
        "inchange MB",
    ],
    "chunk": [
        "copies par piece",
        "copies MB",
        "pieces en place",
        "pieces par le noyau",
    ],
}


def rows(path):
    text = open(path, "r", encoding="utf-8", errors="replace").read()
    out = {"budget": [], "copies": [], "chunk": []}
    for line in text.splitlines():
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        m = BUDGET.search(line)
        if m:
            d = BUDGET_DRAWS.search(line[m.end() :])
            draws = float(d.group(1)) if d else 0.0
            if draws >= FLOOR:
                out["budget"].append([float(x) for x in m.groups()] + [draws])
            continue
        for key, pat in (("copies", COPIES), ("chunk", CHUNK)):
            m = pat.search(line)
            if m:
                out[key].append([float(x) for x in m.groups()])
                break
    return out


def med(tab, i):
    vals = [r[i] for r in tab if i < len(r)]
    return statistics.median(vals) if vals else None


def show(folder):
    log = os.path.join(folder, "stderr.log")
    if not os.path.exists(log):
        print(f"pas de stderr.log dans {folder}")
        return None
    data = rows(log)
    out = {}
    print(f"\n=== {os.path.basename(folder.rstrip(os.sep))}")
    for key, names in NAMES.items():
        tab = data[key]
        if not tab:
            print(f"  {key}: aucune ligne")
            continue
        print(f"  {len(tab)} ligne(s) pour {key} :")
        for i, name in enumerate(names):
            v = med(tab, i)
            out[f"{key}.{name}"] = v
            print(f"    {name:>22} : {v:,.2f}".replace(",", " "))
    return out


def main():
    folders = sys.argv[1:]
    if not folders:
        print(__doc__)
        return 1
    got = [show(f) for f in folders]
    if len(got) == 2 and got[0] and got[1]:
        print("\n=== ecart (deuxieme moins premier)")
        for k in got[0]:
            a, b = got[0][k], got[1][k]
            if a is None or b is None or not a:
                continue
            print(f"  {k:>30} : {a:,.2f} -> {b:,.2f}  ({(b - a) * 100.0 / a:+.1f} %)".replace(",", " "))
    return 0


sys.exit(main())
