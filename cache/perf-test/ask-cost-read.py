#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""Lit une course r69 : ce que le noyau facture, et ce qu'un saut coûterait.

Deux questions, une seule course. Le regroupement de mes demandes (marche A) ne
peut se faire que d'une des deux façons, et la quelle dépend de la forme du prix
du noyau :

  * prix plat par appel : joindre des fenêtres en un appel large est gratuit, la
    seule économie est de faire moins d'appels -> l'union paie ;
  * prix proportionnel aux pages : un appel large coûte ce que coûtent les
    petits, l'union ne rapporte rien et seule la suppression d'un appel paie.

Et supprimer un appel n'est sans perte que si l'appel supprimé n'aurait rien
trouvé : la ligne « repeated a window this frame had already reset » compte,
pour les demandes qui répètent une fenêtre déjà vidée dans l'image, les pages
que le noyau a trouvées et pas la précédente. C'est ce qu'un saut laisserait
inutilement copier a l'image suivante — donc une image différente.

Usage : python ask-cost-read.py <dossier-de-course>
"""

import re
import statistics
import sys
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")

STATS = re.compile(
    r"gta6_graphics::host: ([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: "
    r"copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; ([\d.]+) on the GPU; "
    r"([\d.]+) copying back ([\d.]+) MB\), (\d+) draws/frame"
)
SPLIT = re.compile(r"refreshes split per frame: ([\d.]+) ms asking the write watch")
LOSS = re.compile(
    r"of those askings, ([\d.]+) a frame repeated a window this frame had already reset: "
    r"they brought back ([\d.]+) pages a frame and ([\d.]+) of them a frame were pages that "
    r"reset had not found.*; ([\d.]+) a frame \(([\d.]+) %\) found nothing new"
)
BUCKET = re.compile(r"(\d+(?:-\d+)?\+?)p: ([\d.]+) calls ([\d.]+) ms \(([\d.]+) us a call\)")
SIZE = re.compile(r"asking price by window size \(refreshes:(.*?); submissions ahead:(.*?)\)\s*$")
MIN_DRAWS = 2000
LABELS = ["1 page", "2-4", "5-16", "17-64", "65-256", "257+"]
BY_LABEL = {"1": 0, "2-4": 1, "5-16": 2, "17-64": 3, "65-256": 4, "257+": 5}


def med(v):
    return statistics.median(v) if v else float("nan")


def shaped(text):
    """Une ligne de prix par taille -> {index de tranche: (appels, ms, us/appel)}.

    Le moteur ne print une tranche que si elle a des appels : la tranche est
    donc reconnue a son etiquette, pas a sa place dans la ligne.
    """
    out = {}
    for m in BUCKET.finditer(text):
        i = BY_LABEL.get(m.group(1))
        if i is None:
            continue
        out[i] = (float(m.group(2)), float(m.group(3)), float(m.group(4)))
    return out


def main(run):
    root = Path(run)
    log = root / "stderr.log"
    if not log.exists():
        print(f"pas de {log}")
        return 1
    lines = [ANSI.sub("", l)
             for l in log.read_text(encoding="utf-8", errors="replace").splitlines()]

    stats, losses, costs = [], [], []
    pend_ask = None
    pend_loss = None
    pend_cost = None
    n_stats = n_held = 0
    for line in lines:
        if (m := SPLIT.search(line)) is not None:
            pend_ask = float(m.group(1))
            pend_loss = None
            pend_cost = None
            continue
        if (m := LOSS.search(line)) is not None:
            pend_loss = [float(m.group(k)) for k in range(1, 6)]
            continue
        if (m := SIZE.search(line)) is not None:
            pend_cost = (m.group(1), m.group(2))
            continue
        if (m := STATS.search(line)) is None:
            continue
        n_stats += 1
        frame = float(m.group(2))
        draws = float(m.group(11))
        if draws >= MIN_DRAWS:
            n_held += 1
            if pend_loss is not None:
                losses.append(pend_loss)
            if pend_cost is not None:
                costs.append(pend_cost)
            stats.append((frame, draws, pend_ask))
        pend_ask = None
        pend_loss = None
        pend_cost = None

    print(f"course {root.name}")
    print(f"{n_stats} lignes de stats, {n_held} rafales tenues a {MIN_DRAWS} dessins et plus, "
          f"{len(losses)} avec leur ligne de repetitions, {len(costs)} avec leur prix par taille")
    if not losses or not costs:
        print("\nAUCUNE course jouable : mes deux nouvelles lignes ne sont pas sorties "
              "appariees a une rafale tenue.")
        return 2

    frames = [s[0] for s in stats]
    draws = [s[1] for s in stats]
    asking = [s[2] for s in stats if s[2] is not None]
    cov = [l[0] for l in losses]
    brought = [l[1] for l in losses]
    missed = [l[2] for l in losses]
    clean = [l[3] for l in losses]

    print("\n--- ce qu'un saut d'appel coûterait a l'image (médianes par image)")
    print(f"  image                                    {med(frames):8.1f} ms")
    print(f"  dessins                                  {med(draws):8.0f}")
    print(f"  demander au surveillant                  {med(asking):8.1f} ms")
    print(f"  demandes repetant une fenetre videe       {med(cov):8.1f}")
    print(f"  pages qu'elles rapportent                 {med(brought):8.1f}")
    print(f"  pages qu'un saut laisserait de cote       {med(missed):8.3f}")
    share = 100.0 * med(clean) / med(cov) if med(cov) else float("nan")
    print(f"  demandes sans rien de nouveau             {med(clean):8.1f} ({share:.1f} %)")

    print("\n--- le prix du noyau selon la taille de la fenetre")
    for name, idx in (("rafraichissements", 0), ("envois d'avance", 1)):
        rows = {}
        for pair in costs:
            for i, row in shaped(pair[idx]).items():
                rows.setdefault(i, []).append(row)
        print(f"  {name}:")
        for i in sorted(rows):
            calls = [r[0] for r in rows[i]]
            ms = [r[1] for r in rows[i]]
            us = [r[2] for r in rows[i]]
            print(f"    {LABELS[i]:9s} {med(calls):7.0f} appels {med(ms):7.1f} ms  "
                  f"{med(us):7.0f} us l'appel   (n={len(rows[i])})")

    # Le verdict de la forme : plat ou proportionnel.
    def slope(idx):
        by = {}
        for pair in costs:
            for i, (calls, _ms, us) in shaped(pair[idx]).items():
                if calls >= 1.0 and us > 0:
                    by.setdefault(i, []).append(us)
        mid = [(i, statistics.median(v)) for i, v in sorted(by.items()) if len(v) >= 3]
        if len(mid) < 3:
            return None, None
        ratio = mid[-1][1] / mid[0][1] if mid[0][1] else None
        return ratio, ", ".join(f"{LABELS[i]} {y:.0f} us" for i, y in mid)

    for name, idx in (("rafraichissements", 0), ("envois d'avance", 1)):
        ratio, curve = slope(idx)
        if ratio is None:
            print(f"  {name}: pas assez de tailles differentes pour juger la forme")
            continue
        shape = ("plat" if ratio < 1.5 else
                 "proportionnel a la taille" if ratio > 3.0 else "monte doucement")
        print(f"  {name}: du plus petit au plus grand = x{ratio:.1f} -> {shape}")
        print(f"    courbe : {curve}")

    # Ce que la suppression des repetitions vaudrait, au prix moyen de leurs appels.
    calls_sum = 0.0
    us_sum = 0.0
    for pair in costs:
        for calls, _ms, us in shaped(pair[0]).values():
            calls_sum += calls
            us_sum += calls * us
    mean_us = us_sum / calls_sum if calls_sum else float("nan")
    low_us = min((r[2] for pair in costs for r in shaped(pair[0]).values()), default=float("nan"))
    high = med(cov) * mean_us / 1e3
    low = med(cov) * low_us / 1e3
    print(f"\n  supprimer {med(cov):.0f} demandes repetees par image vaudrait, au prix moyen de "
          f"{mean_us:.0f} us l'appel, {high:.1f} ms (borne haute) et, au prix du plus petit appel "
          f"vu ({low_us:.0f} us), {low:.1f} ms (borne basse) — sur {med(asking):.1f} ms demander "
          f"et {med(frames):.1f} ms d'image ({100.0*low/med(frames):.1f} a "
          f"{100.0*high/med(frames):.1f} % de l'image)")

    print("\n  VERDICT : ", end="")
    if med(missed) < 0.5 and share > 95.0:
        print("les demandes repetees ne trouvent rien que la fenetre ne sache deja : "
              "les sauter ne change aucune image. Le regroupement se joue par suppression "
              "d'appel.")
    elif med(missed) >= 0.5:
        print("les demandes repetees trouvent des pages neuves : les sauter changerait "
              "l'image. Le regroupement ne peut se faire qu'en union d'appels, et "
              "l'union ne vaut que si le prix du noyau est plat.")
    else:
        print(f"partiel : {med(missed):.2f} page par image de reste, "
              f"{share:.1f} % des repetitions sans rien de nouveau.")

    print("\n  LIMITE : la ligne de stats ne tombe qu'une fenetre de compteur sur ~4 ; "
          "les fenetres sans jumelle ne sont pas comptees ici. Une mediane de pages "
          "manquantes peut etre nulle alors que la queue de distribution ne l'est pas : "
          "voir le max ci-dessous.")
    print(f"    max de pages manquees dans une fenetre tenue : {max(missed):.1f}, "
          f"sur {len(missed)} fenetres, {sum(1 for v in missed if v > 0)} non nulles")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
