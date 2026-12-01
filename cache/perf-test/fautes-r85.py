"""Ou sont mes fautes de page dans une image longue, binaire livre.

La ligne « long frame » de mon journal framelog compte deja les fautes de page
du procede sur la fenetre de l'image (`faults: N page`) et mes tampons d'attente
de texture (`staging N made M reused`). Je veux savoir si mes images longues
sont payees par les fautes, par le remappage, ou par les copies — et donc ce que
la prochaine marche doit attaquer. Je rends les mediantes, les maximums et la
correlation de chaque poste avec la duree de l'image.

Usage : python fautes-r85.py <dossier-de-course> [...]
"""
import re
import statistics
import sys

CHAMPS = {
    'image': r'long frame \d+ at [0-9.]+ s: ([0-9]+) ms',
    'fautes': r'faults: ([0-9]+) page',
    'garde': r'faults: [0-9]+ page, ([0-9]+) guard',
    'remap-appels': r'remapping: ([0-9.]+) calls',
    'remap-ms': r'remapping: [0-9.]+ calls ([0-9.]+) ms',
    'staging-faits': r'staging ([0-9]+) made',
    'staging-reutilises': r'staging [0-9]+ made ([0-9]+) reused',
    'televersements': r'([0-9]+) uploads',
    'copies-ms': r'copies ([0-9.]+) ms',
    'copies-MB': r'copies [0-9.]+ ms ([0-9.]+) MB',
    'process-us': r'process: ([0-9]+) user',
    'process-kernel': r'process: [0-9]+ user ([0-9]+) kernel',
    'carte-inactive': r'card: idle ([0-9.]+) ms',
    'attente-carte': r'waiting for the card ([0-9.]+)',
    'preparation': r'preparing ([0-9.]+)',
}
LECTURE = {k: re.compile(p) for k, p in CHAMPS.items()}


def lire(dossiers):
    lignes = []
    for d in dossiers:
        texte = open(d + '/stderr.log', encoding='utf-8', errors='ignore').read()
        texte = re.sub(r'\x1b\[[0-9;]*m', '', texte).replace('\x00', '')
        lignes += [l for l in texte.splitlines() if 'long frame ' in l]
    vals = {k: [] for k in LECTURE}
    for l in lignes:
        for k, rx in LECTURE.items():
            m = rx.search(l)
            vals[k].append(float(m.group(1)) if m else float('nan'))
    return vals


def corr(a, b):
    paires = [(x, y) for x, y in zip(a, b) if x == x and y == y]
    if len(paires) < 8:
        return float('nan')
    xs, ys = zip(*paires)
    mx, my = statistics.mean(xs), statistics.mean(ys)
    num = sum((x - mx) * (y - my) for x, y in paires)
    den = (sum((x - mx) ** 2 for x in xs) * sum((y - my) ** 2 for y in ys)) ** 0.5
    return num / den if den else float('nan')


def rendre(dossiers):
    v = lire(dossiers)
    n = len(v['image'])
    print("MES FAUTES DE PAGE DANS LES IMAGES LONGUES — binaire livre, aucune sonde.")
    print("%d images longues sur %d dossiers." % (n, len(dossiers)))
    print("%-20s %12s %12s %12s %14s" % ('poste', 'mediane', '1er quart', '3e quart', 'max'))
    for k in CHAMPS:
        x = [y for y in v[k] if y == y]
        if not x:
            print('%-20s %12s' % (k, 'absent'))
            continue
        q = statistics.quantiles(x, n=4)
        print("%-20s %12.0f %12.0f %12.0f %14.0f" % (k, statistics.median(x), q[0], q[2], max(x)))
    print()
    print("CORRELATION AVEC LA DUREE DE L'IMAGE (r de Pearson sur %d images) :" % n)
    for k in ('fautes', 'remap-ms', 'remap-appels', 'staging-faits', 'televersements',
              'copies-MB', 'process-us', 'process-kernel', 'preparation', 'carte-inactive'):
        print("  image / %-16s %+.3f" % (k, corr(v['image'], v[k])))
    print()
    print("CORRELATION AVEC LE NOMBRE DE FAUTES :")
    for k in ('remap-ms', 'remap-appels', 'staging-faits', 'televersements', 'copies-MB'):
        print("  fautes / %-16s %+.3f" % (k, corr(v['fautes'], v[k])))
    fa, im, us, ke = v['fautes'], v['image'], v['process-us'], v['process-kernel']
    ok = [i for i in range(n) if fa[i] == fa[i] and im[i] > 0 and ke[i] == ke[i]]
    par_faute = [ke[i] * 1000 / fa[i] for i in ok if fa[i] > 1000]
    if par_faute:
        print()
        print("Chiffre brut : mediane %.2f microsecondes de temps noyau du procede par faute"
              % statistics.median(par_faute))
        print("  (le noyau est compte sur tous les fils de la fenetre, comme les fautes :")
        print("   ce rapport est une echelle, pas la part d'un seul fil).")
    giga = [fa[i] * 4096 / 2**30 for i in ok]
    if giga:
        print("Volume de premiere touche : mediane %.2f Gio par image longue, max %.1f Gio."
              % (statistics.median(giga), max(giga)))
    pre = [i for i in ok if fa[i] == fa[i] and im[i] > 0]
    if pre:
        print("Fautes par seconde d'image : mediane %.0f."
              % statistics.median([fa[i] / (im[i] / 1000) for i in pre]))
    made, reu = v['staging-faits'], v['staging-reutilises']
    taux = [reu[i] / (made[i] + reu[i]) * 100 for i in range(n)
            if made[i] == made[i] and (made[i] + reu[i]) > 0]
    if taux:
        print("Tampons d'attente : mediane %.0f %% reutilises (%.0f faits, %.0f reutilises)."
              % (statistics.median(taux), statistics.median([m for m in made if m == m]),
                 statistics.median([r for r in reu if r == r])))


if __name__ == '__main__':
    rendre(sys.argv[1:])
