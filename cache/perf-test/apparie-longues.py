"""Apparier mes IMAGES LONGUES d'une paire, avec mes fenetres de present.

`matched-by-draws.py` lit ma ligne par image (celle du module `host`) et n'y
connait pas l'appel de present. Or le 1er decembre, en relisant le journal du
bras sans sonde de la marche r86, j'ai trouve que la moitie de mes images
longues se passe DEDANS : `in the present call` 427,6 ms sur 805,0 ms d'image,
dont 420,0 ms de « lines and settling » et 5,9 ms seulement de « copy and show ».
Ce script-la apparie donc les lignes « long frame » par volume de dessins (mes
regles : +/-% de dessins, plancher 2 000, test du signe bootstrap) et rend mes
fenetres de present a cote de l'image, pour qu'un levier se juge sur son propre
compteur et pas seulement sur le resultat.

Usage : python apparie-longues.py <dossier-sans> <dossier-avec> [pair2 ...]
"""
import re
import sys
import statistics
import random

FENETRE = 0.15
PLANCHER = 2000
LIGNE = re.compile(
    r'long frame \d+ at [0-9.]+ s: ([0-9]+) ms \|.*?in the present call ([0-9.]+) '
    r'\(lines and settling ([0-9.]+), copy and show ([0-9.]+)\), in submit calls ([0-9.]+)'
    r'.*?preparing ([0-9.]+), waiting for the card ([0-9.]+); copies ([0-9.]+) ms.*?'
    r'copy-back ([0-9.]+) ms.*?card: idle ([0-9.]+) ms.*?textures: refresh ([0-9.]+) ms.*?'
    r'remapping: ([0-9.]+) calls ([0-9.]+) ms.*?\| ([0-9]+) draws \|')
COLONNES = ['image', 'present', 'lignes-et-reglage', 'copy-et-show', 'appels-soumission',
            'preparation', 'attente-carte', 'copies', 'recopie', 'carte-inactive',
            'rafraich-textures', 'remappage-appels', 'remappage', 'dessins']
# Ce que l'apparieur compare avec un p : le poste que je joue ET l'image.
AVEC_P = {'image', 'present', 'lignes-et-reglage', 'preparation', 'copies', 'remappage'}


def lire(dossier):
    texte = open(dossier + '/stderr.log', encoding='utf-8', errors='ignore') \
        .read().replace('\x00', '')
    texte = re.sub(r'\x1b\[[0-9;]*m', '', texte)
    lu = []
    for m in LIGNE.finditer(texte):
        vals = [float(m.group(i)) for i in range(1, 15)]
        if vals[13] < PLANCHER:
            continue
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
    # Test unilaterale oriente : je cherche une BAISSE. Je melange les signes des
    # ecarts et je compte les tirages ou la somme descend aussi bas que celle que
    # j'ai observee. Une suite de cas egaux (1 seul en baisse) ne doit donc JAMAIS
    # sortir significative, ce que le test bilatere min(pos, neg) me faisait faire.
    observe = sum(deltas)
    if observe >= 0:
        return 1.0
    hasards = 0
    for _ in range(fois):
        s = sum(d if random.getrandbits(1) else -d for d in deltas)
        if s <= observe:
            hasards += 1
    return max(1, hasards) / fois


def rendre(cases, titre):
    print('--- %s : %d cases appariees' % (titre, len(cases)))
    if len(cases) < 3:
        print('    pas assez de cases')
        return
    for cle in COLONNES:
        da = statistics.median([a[cle] for a, _ in cases])
        db = statistics.median([b[cle] for _, b in cases])
        gains = [(b[cle] - a[cle]) / a[cle] * 100 for a, b in cases if a[cle] > 0]
        if not gains or da <= 0:
            continue
        sous = sum(1 for g in gains if g < 0)
        p = bootstrap_p(gains) if cle in AVEC_P else float('nan')
        print('  %-18s %8.1f -> %8.1f (%+6.1f %%) | cases en baisse %2d/%2d | p ~= %.3f'
              % (cle, da, db, (db - da) / da * 100, sous, len(gains), p))
    parts = [b['present'] / b['image'] * 100 for _, b in cases if b['image'] > 0]
    sans_parts = [a['present'] / a['image'] * 100 for a, _ in cases if a['image'] > 0]
    print('  part du present dans l\'image : %.1f %% -> %.1f %% (mediane des parts)'
          % (statistics.median(sans_parts), statistics.median(parts)))


if __name__ == '__main__':
    random.seed(7)
    noms = sys.argv[1:]
    if len(noms) % 2:
        print('donne les dossiers deux par deux : sans avec [sans2 avec2 ...]')
        sys.exit(1)
    pool = []
    for i in range(0, len(noms), 2):
        cases = apparier(lire(noms[i]), lire(noms[i + 1]))
        rendre(cases, 'paire %d (%s / %s)' % (i // 2 + 1, noms[i], noms[i + 1]))
        pool += cases
    if len(noms) > 2:
        rendre(pool, 'POOLE sur %d paires' % (len(noms) // 2))
