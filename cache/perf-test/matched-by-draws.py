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
COLONNES = ['image', 'preparation', 'copies', 'textures', 'carte', 'retour', 'dessins']


def lire(dossier):
    texte = open(dossier + '/stderr.log', encoding='utf-8', errors='ignore').read().replace('\x00', '')
    lu = []
    for m in LIGNE.finditer(texte):
        vals = [float(m.group(i)) for i in range(2, 9)]
        if vals[6] >= 2000:
            lu.append(dict(zip(COLONNES, vals)))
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


if __name__ == '__main__':
    random.seed(7)
    rendre('sans', 'avec', lire(sys.argv[1]), lire(sys.argv[2]))
