"""R72 — ce que le sans-attente me coûte, par image, et où il passe.

Usage : python nowait-r72.py DOSSIER [DOSSIER]

Lit `stderr.log` (ANSI retire) de chaque course et rend des medianes :

1. la trame budget (fps, image, preparation, copies, textures, carte, retour, dessins) sur
   les lignes tenues (dessins >= 2 000) ;
2. `copies per frame` : ce que le surveillant nomme et ce que je hache quand meme ;
3. `texture refreshes per frame` : les 4 colonnes d'attente — dont
   `waiting for title memory to hold still`, celle que le sans-attente vide — puis lecture,
   hachage, detile, et les trois colonnes `hashed MB by path` ;
4. `texture refreshes that did not wait ...: N read through the kernel, M left for the next
   refresh` : les 202 lectures entieres par image de r70, nommees.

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
    r"([\d.]+) MB unchanged.*?textures ([\d.]+) MB watched and changed, ([\d.]+) MB hashed, "
    r"([\d.]+) MB of them changed",
)
REFRESH = re.compile(
    r"texture refreshes per frame, all threads: ([\d.]+) ms, of them ([\d.]+) ms waiting for a "
    r"texture another thread is refreshing, ([\d.]+) ms asking the write watch and the guards, "
    r"([\d.]+) ms waiting for title memory to hold still.*?"
    r"the work is ([\d.]+) ms reading, ([\d.]+) ms hashing, ([\d.]+) ms detiling.*?"
    r"write-watch ([\d.]+), guard ([\d.]+), partly mapped ([\d.]+).*?"
    r"skipped ([\d.]+) MB, maps filled ([\d.]+), dropped ([\d.]+).*?whole ([\d.]+) textures",
)
UNLOCKED = re.compile(
    r"did not wait for title memory to hold still, per frame.*?: ([\d.]+) read through the "
    r"kernel, ([\d.]+) left for the next refresh",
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
        "textures surveillees MB",
        "textures hachees MB",
        "textures changees MB",
    ],
    "refresh": [
        "rafraichissements ms",
        "attente verrou texture ms",
        "demander+gardes ms",
        "attente remappage ms",
        "lecture ms",
        "hachage ms",
        "detile ms",
        "MB par voie surveillant",
        "MB par voie garde",
        "MB partiellement mappe",
        "nommees saute MB",
        "cartes remplies",
        "cartes jetees",
        "gardes hachees en tier",
    ],
    "unlocked": ["lectures noyau entieres", "laissee pour la suite"],
}
KEYS = {"budget": BUDGET, "copies": COPIES, "refresh": REFRESH, "unlocked": UNLOCKED}


def rows(path):
    text = open(path, "r", encoding="utf-8", errors="replace").read()
    out = {k: [] for k in NAMES}
    for line in text.splitlines():
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        m = BUDGET.search(line)
        if m:
            d = BUDGET_DRAWS.search(line[m.end() :])
            draws = float(d.group(1)) if d else 0.0
            if draws >= FLOOR:
                out["budget"].append([float(x) for x in m.groups()] + [draws])
            continue
        for key in ("copies", "refresh", "unlocked"):
            m = KEYS[key].search(line)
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
            print(f"  {key}: aucune ligne tenue")
            continue
        print(f"  {len(tab)} ligne(s) tenue(s) pour {key} :")
        for i, name in enumerate(names):
            v = med(tab, i)
            out[f"{key}.{name}"] = v
            print(f"    {name:>26} : {v:,.2f}".replace(",", " "))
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
            print(f"  {k:>38} : {a:,.2f} -> {b:,.2f}{pct}".replace(",", " "))
    return 0


sys.exit(main())
