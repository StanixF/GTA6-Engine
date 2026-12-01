"""R71 — ce que l'interrupteur « hacher les unites nommees » change, par image.

Usage : python pagehash-r71.py DOSSIER [DOSSIER]
Lit `stderr.log` (ANSI retire) de chaque course et rend des medianes sur les lignes
tenues (dessins >= 2 000), plus les compteurs du hachage :

1. la trame budget : `N fps, X ms/frame (P preparing: copies C ms M MB, textures T ms
   K MB; G on the GPU; B copying back ...), D draws/frame` ;
2. `copies per frame: ... N watches W ms, A MB checked, U MB unchanged ... textures
   X MB watched and changed, Y MB hashed, Z MB of them changed` ;
3. `texture refreshes per frame, all threads: ... the work is R ms reading, H ms
   hashing, D ms detiling; ... the named-pages check skipped S MB, maps filled F`.

Avec deux dossiers, la derniere colonne est l'ecart (deuxieme moins premier).
"""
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
    r"([\d.]+) MB unchanged.*?textures ([\d.]+) MB watched and changed, ([\d.]+) MB hashed, "
    r"([\d.]+) MB of them changed",
)
REFRESH = re.compile(
    r"texture refreshes per frame, all threads: ([\d.]+) ms.*?"
    r"([\d.]+) ms asking the write watch and the guards.*?"
    r"the work is ([\d.]+) ms reading, ([\d.]+) ms hashing, ([\d.]+) ms detiling.*?"
    r"the named-pages check skipped ([\d.]+) MB, maps filled ([\d.]+)",
)


def rows(path):
    text = open(path, "r", encoding="utf-8", errors="replace").read()
    out = {"budget": [], "copies": [], "refresh": []}
    for line in text.splitlines():
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        m = BUDGET.search(line)
        if m:
            d = BUDGET_DRAWS.search(line[m.end() :])
            vals = [float(x) for x in m.groups()]
            draws = float(d.group(1)) if d else 0.0
            if draws >= FLOOR:
                out["budget"].append(vals + [draws])
            continue
        for key, pat in (("copies", COPIES), ("refresh", REFRESH)):
            m = pat.search(line)
            if m:
                out[key].append([float(x) for x in m.groups()])
                break
    return out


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
        "textures surveillees MB",
        "textures hachees MB",
        "textures changees MB",
    ],
    "refresh": [
        "rafraichissements ms",
        "demander+gardes ms",
        "lecture ms",
        "hachage ms",
        "detile ms",
        "nommees saute MB",
        "cartes remplies",
    ],
}


def med(tab, i):
    vals = [r[i] for r in tab if i < len(r)]
    return statistics.median(vals) if vals else None


def show(folder):
    import os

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
            print(f"  {key}: aucune ligne tenue")
            continue
        print(f"  {len(tab)} ligne(s) tenue(s) pour {key} :")
        for i, name in enumerate(names):
            v = med(tab, i)
            out[f"{key}.{name}"] = v
            print(f"    {name:>24} : {v:,.2f}".replace(",", " "))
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
            if a is None or b is None:
                continue
            pct = f"  ({(b - a) * 100.0 / a:+.1f} %)" if a else ""
            print(f"  {k:>34} : {a:,.2f} -> {b:,.2f}{pct}".replace(",", " "))
    return 0


sys.exit(main())
