"""Lire une course jouee avec GTA6_REFRESH_SPLIT=1 (refresh-split-r65.ps1).

Ce que la lecture doit rendre : pour les fenetres tenues (2 000 dessins et plus),
les morceaux de mes copies et ce qu'ils representent dans le prix de l'image.

  demander au surveillant d'ecriture  -> « asking the write watch »
  decider quelles pages               -> « deciding which pages »
  lire la memoire du titre            -> « reading title memory »
  marquer ma copie                    -> « marking the copy »
  ce que demandent d'avance mes envois -> « asking ahead »
  les copies propres des listes        -> « in the lists' own copies »
  les notes qui vont avec              -> « of notes with them »

Attention a l'appariement, trouvee en lisant la course r65 : les deux lignes ne
sortent pas du meme rythme. La ligne de partage se rend a chaque fenetre du
compteur (~1,8 s), la grande ligne de stats est retenue a cinq secondes au moins
(`host.rs`, `self.logged.elapsed() >= from_secs(5)`). Sur r65 : 169 fenetres
partagees pour 40 lignes de stats. Appareiller une ligne de partage a « la
prochaine ligne de stats qui suit » prend donc la fenetre d'apres, et croise des
fenetres qui n'ont rien a voir entre elles (ma premiere lecture de r65 donnait
40,1 / 1,3 / 40,5 / 0,0 ms pour 82,0 ms au lieu de 50,6 / 1,5 / 50,8 / 0,1 ms
pour 128,2 ms). On garde l'ordre du journal : une ligne de partage n'est
appariee qu'a la ligne de stats de la MEME rafale, c'est-a-dire a celle qui la
suit immediatement sans autre ligne de partage entre les deux.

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
MIN_DRAWS = 2000


def med(v: list[float]) -> float:
    return statistics.median(v) if v else float("nan")


def main(run: str) -> int:
    root = Path(run)
    log = root / "stderr.log"
    if not log.exists():
        print(f"pas de {log}")
        return 1
    lines = [ANSI.sub("", l) for l in log.read_text(encoding="utf-8", errors="replace").splitlines()]

    # Une seule passe dans le journal : la ligne de partage en attente n'est
    # gardee que si la ligne de stats qui suit est celle de sa rafale.
    pairs: list[tuple[list[float], list[float], float]] = []
    pending: list[float] | None = None
    n_split = n_stats = n_held = 0
    for line in lines:
        if (m := SPLIT.search(line)) is not None:
            n_split += 1
            # 0 demander, 1 decider, 2 lire, 3 marquer, 4 lectures, 5 demander
            # d'avance, 6 copies des listes, 7 notes.
            parts = [float(m.group(k)) for k in range(1, 9)]
            pending = parts
            continue
        if (m := STATS.search(line)) is None:
            continue
        n_stats += 1
        stats = [float(m.group(k)) for k in STAT_IDX]
        if stats[-1] >= MIN_DRAWS:
            n_held += 1
            if pending is not None:
                reads = pending[4]
                parts = [pending[0], pending[1], pending[2], pending[3], pending[5],
                         pending[6], pending[7]]
                pairs.append((parts, stats, reads))
        pending = None

    print(f"course {root.name}")
    print(f"{n_split} fenetres partagees, {n_stats} lignes de stats ({n_held} tenues a "
          f"{MIN_DRAWS} dessins et plus) ; la ligne de stats est retenue a 5 s au moins, "
          f"le partage sort a chaque fenetre.")
    if not pairs:
        print("AUCUN partage apparie a une fenetre tenue de la meme rafale.")
        return 1

    cols = list(zip(*[p for p, _, _ in pairs]))
    reads = [r for _, _, r in pairs]
    st = list(zip(*[s for _, s, _ in pairs]))
    named = NAMES
    print(f"\n--- {len(pairs)} fenetres tenues et partagees (meme rafale)")
    tot = sum(med(c) for c in cols)
    for name, c in zip(named, cols):
        v = med(c)
        print(f"  {name:26s} mediane {v:7.1f} ms   min {min(c):6.1f}   max {max(c):6.1f}"
              f"   ({100.0 * v / tot:4.1f} % des morceaux)")
    print(f"  {'somme des morceaux':26s} mediane {tot:7.1f} ms")
    print(f"  {'lectures par image':26s} mediane {med(reads):7.0f}   min {min(reads):6.0f}"
          f"   max {max(reads):6.0f}")

    print()
    for name, v in zip(STAT_NAMES, st):
        print(f"  {name:13s} mediane {med(v):8.1f}   min {min(v):8.1f}   max {max(v):8.1f}")

    frame, copies, copies_mb = med(st[0]), med(st[2]), med(st[3])
    ask, read, nreads = med(cols[0]), med(cols[2]), med(reads)
    print(f"\n  ce que mon partage rend de la ligne « copies » : {tot:.1f} ms sur {copies:.1f} ms "
          f"({100.0 * tot / max(copies, 0.001):.0f} %) — le reste n'a pas de nom.")
    print(f"  dans mon image de {frame:.1f} ms : demander {100.0 * ask / frame:.1f} %, "
          f"lire {100.0 * read / frame:.1f} %, decider {100.0 * med(cols[1]) / frame:.1f} %, "
          f"marquer {100.0 * med(cols[3]) / frame:.1f} %.")
    print(f"  une lecture coute {1000.0 * ask / max(nreads, 1):.1f} us a demander et "
          f"{1000.0 * read / max(nreads, 1):.1f} us a lire, sur {nreads:.0f} lectures par image.")
    print(f"  mes {copies_mb:.1f} Mio de copies partent a "
          f"{copies_mb / max(read / 1000.0, 0.001) / 1000:.2f} Go/s pendant la lecture, et a "
          f"{copies_mb / max(copies / 1000.0, 0.001) / 1000:.2f} Go/s sur la ligne entiere.")
    print("\n  LIMITE : la ligne de stats ne tombe qu'une fenetre sur ~4 ; les fenetres "
          "sans jumelle ne sont pas comptees ici.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1]))
