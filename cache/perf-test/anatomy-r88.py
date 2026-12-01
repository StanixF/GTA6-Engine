"""Qui pilote mes images longues ? Correlations intra-course sur le binaire livre.

Je prends chaque ligne « long frame » du binaire livre (sans sonde) et je demande,
pour chaque poste que je mesure, a quel point il suit l'image d'une frame a l'autre
dans la MEME course (coefficient de Pearson). Un poste qui ne corr ele pas ne peut
pas etre la cause de la dure e, meme s'il est gros en moyenne.

Usage : python anatomy-r88.py <dossier> [...]
"""
import re, sys, statistics as st, math

CHAMPS = {
    'image':    r'long frame \d+ at [0-9.]+ s: ([0-9]+) ms',
    'fil-temps': r'render thread: ran ([0-9.]+) ms',
    'present':  r'in the present call ([0-9.]+)',
    'lignes':   r'lines and settling ([0-9.]+)',
    'copy-show': r'copy and show ([0-9.]+)',
    'soumission': r'in submit calls ([0-9.]+)',
    'listes':   r'in list calls ([0-9.]+)',
    'cadence':  r'paced ([0-9.]+)',
    'preparation': r'preparing ([0-9.]+)',
    'attente-carte': r'waiting for the card ([0-9.]+)',
    'copies':   r'copies ([0-9.]+) ms',
    'recopie':  r'copy-back ([0-9.]+) ms',
    'carte-inactive': r'card: idle ([0-9.]+) ms',
    'derriere': r'\(([0-9.]+) behind us\)',
    'rafraich': r'textures: refresh ([0-9.]+) ms',
    'remappage': r'remapping: \d+ calls ([0-9.]+) ms',
    'tuyaux':   r'pipelines: \d+ made, \d+ loaded, ([0-9.]+) ms waited',
    'disque':   r'disk: \d+ reads [\d.]+ MB ([0-9.]+) worker ms',
    'defauts':  r'faults: (\d+) page',
    'dessins':  r'\| (\d+) draws \|',
}
RG = {k: re.compile(v) for k, v in CHAMPS.items()}


def lire(dossier):
    t = open(dossier + '/stderr.log', encoding='utf-8', errors='ignore').read().replace('\x00', '')
    t = re.sub(r'\x1b\[[0-9;]*m', '', t)
    out = []
    for line in t.split('\n'):
        if 'long frame' not in line:
            continue
        vals = {}
        for k, rx in RG.items():
            m = rx.search(line)
            if m:
                vals[k] = float(m.group(1))
        if 'image' not in vals or 'dessins' not in vals or vals['dessins'] < 2000:
            continue
        out.append(vals)
    return out


def pearson(a, b):
    n = len(a)
    if n < 5:
        return float('nan')
    ma, mb = sum(a) / n, sum(b) / n
    sa = math.sqrt(sum((x - ma) ** 2 for x in a))
    sb = math.sqrt(sum((x - mb) ** 2 for x in b))
    if sa == 0 or sb == 0:
        return float('nan')
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / (sa * sb)


for dossier in sys.argv[1:]:
    L = lire(dossier)
    if not L:
        print('%s : aucune image longue' % dossier)
        continue
    img = [x['image'] for x in L]
    print('=== %s : %d images (>=2000 dessins), mediane %.0f ms, ecart-type %.0f'
          % (dossier, len(L), st.median(img), st.stdev(img)))
    lignes = []
    for k in CHAMPS:
        if k == 'image':
            continue
        v = [x.get(k) for x in L]
        if any(y is None for y in v):
            continue
        r = pearson(img, v)
        lignes.append((abs(r) if r == r else -1, k, r, st.median(v), max(v)))
    for _, k, r, med, mx in sorted(lignes, reverse=True):
        print('  r = %+0.2f  %-16s mediane %8.1f ms  max %9.1f' % (r, k, med, mx))
    # ce qui reste quand on retire tout ce que je nomme
    cle = ['present', 'soumission', 'listes', 'cadence']
    reste = [x['image'] - sum(x.get(k, 0.0) for k in cle) for x in L]
    print('  reste hors present+soumission+listes+cadence : mediane %.0f ms (max %.0f)'
          % (st.median(reste), max(reste)))
