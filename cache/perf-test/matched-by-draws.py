"""Apparier mes lectures d'une paire par volume de dessins.

Une course ne tient pas la meme scene d'un bras a l'autre : je corrige en
jugeant, pour chaque lecture d'un cote, la lecture la plus proche de l'autre
cote en dessins/image (fenetre de +/-% autorise). Je rends les medianes des
ecarts, le nombre de cases, et un test du signe bootstrap sur l'image.
"""
import re
import sys
import statistics
import random

FENETRE = 0.15
LIGNE = re.compile(
    r'([0-9.]+) fps, ([0-9.]+) ms/frame \(([0-9.]+) preparing: copies ([0-9.]+) ms [0-9.]+ MB, '
    r'textures ([0-9.]+) ms.*?([0-9.]+) on the GPU; ([0-9.]+) copying back.*?([0-9.]+) draws/frame')
RAW = ['image', 'preparation', 'copies', 'textures', 'carte', 'retour', 'dessins']
# Mon image se decompose, dans ma ligne de journal, en trois fenetres de
# soumission qui se suivent (preparation sur le processeur, attente de la carte,
# recopie) : tout ce qui reste n'est pas dans une soumission. C'est la ou vit
# mon titre a lui-meme, mon present, et ce que je ne compte pas encore.
COLONNES = RAW + ['hors']


def lire(dossier):
    texte = open(dossier + '/stderr.log', encoding='utf-8', errors='ignore').read().replace('\x00', '')
    lu = []
    for m in LIGNE.finditer(texte):
        vals = [float(m.group(i)) for i in range(2, 9)]
        if vals[6] >= 2000:
            d = dict(zip(RAW, vals))
            d['hors'] = d['image'] - d['preparation'] - d['carte'] - d['retour']
            lu.append(d)
    return lu


def apparier(sans, avec):
    cases = []
    for b in avec:
        meilleure, ecart = None, None
        for a in sans:
            d = abs(a['dessins'] - b['dessins']) / b['dessins']
            if d <= FENETRE and (ecart is None or d < ecart):
                meilleure, ecart = a, d
        if meilleure:
            cases.append((meilleure, b))
    return cases


def bootstrap_p(deltas, fois=20000):
    pos = sum(1 for d in deltas if d < 0)
    neg = sum(1 for d in deltas if d > 0)
    if pos + neg == 0:
        return 1.0
    mieux = min(pos, neg)
    hasards = 0
    for _ in range(fois):
        s = sum(random.choice(deltas) for _ in deltas)
        if (s < 0 and mieux == pos) or (s > 0 and mieux == neg):
            hasards += 1
    return max(1, hasards) / fois


def rendre(nom_a, nom_b, sans, avec):
    cases = apparier(sans, avec)
    print("cases appariees : %d (bras %s : %d lignes, bras %s : %d lignes)"
          % (len(cases), nom_a, len(sans), nom_b, len(avec)))
    if len(cases) < 3:
        print("pas assez de cases")
        return
    for cle in COLONNES:
        da = statistics.median([a[0][cle] for a in cases])
        db = statistics.median([a[1][cle] for a in cases])
        gains = [(b[cle] - a[cle]) / a[cle] * 100 for a, b in cases if a[cle] > 0]
        sous = sum(1 for g in gains if g < 0)
        p = bootstrap_p(gains) if cle in ('image', 'preparation', 'copies') else float('nan')
        print("  %-10s %10.2f -> %10.2f (%+6.1f %% mediane brute) | cases en baisse %d/%d | p ~= %.3f"
              % (cle, da, db, (db - da) / da * 100, sous, len(gains), p))


def rendre_cases(cases, titre):
    med = []
    for cle in COLONNES:
        gains = [(b[cle] - a[cle]) / a[cle] * 100 for a, b in cases if a[cle] > 0]
        if not gains:
            continue
        da = statistics.median([a[cle] for a, _ in cases])
        db = statistics.median([b[cle] for a, b in cases])
        sous = sum(1 for g in gains if g < 0)
        p = bootstrap_p(gains) if cle in ('image', 'preparation', 'copies') else float('nan')
        med.append((cle, da, db, sous, len(gains), p))
    print("--- %s (%d cases)" % (titre, len(cases)))
    hors_pos = sum(1 for a, _ in cases if a['hors'] > 0)
    print("  (lines hors soumission > 0 : %d/%d cote sans, %d/%d cote avec)"
          % (hors_pos, len(cases),
             sum(1 for _, b in cases if b['hors'] > 0), len(cases)))
    for cle, da, db, sous, n, p in med:
        print("  %-10s %10.2f -> %10.2f (%+6.1f %% apparie) | cases en baisse %d/%d | p ~= %.3f"
              % (cle, da, db, (db - da) / da * 100, sous, n, p))


def lire_paire(sans, avec):
    return apparier(lire(sans), lire(avec))


if __name__ == '__main__':
    random.seed(7)
    noms = sys.argv[1:]
    if len(noms) == 2:
        rendre('sans', 'avec', lire(noms[0]), lire(noms[1]))
    else:
        # Deux paires ou plus : je rends chaque paire, puis toutes leurs cases
        # reunies. Une seule paire ne me donnait que 18 cases ; deux me font
        # passer le seuil ou le confirmer, sans melanger leurs scenes.
        pools = []
        for i in range(0, len(noms) - 1, 2):
            cases = lire_paire(noms[i], noms[i + 1])
            rendre_cases(cases, "paire %d (%s / %s)" % (i // 2 + 1, noms[i], noms[i + 1]))
            pools += cases
        rendre_cases(pools, "POOLE sur %d paires" % (len(noms) // 2))
