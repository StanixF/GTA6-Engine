"""Anatomie de mes images longues, lues dans le binaire livre.

Ma ligne `framelog` « long frame » nomme ainsi une image qui depasse de moitie
l'image habituelle et de quarante millisecondes au moins (`long_over`,
framelog.rs). Elle existe dans le binaire que le fondateur joue : ce ne sont pas
des compteurs de diagnostic. Pour chaque poste que la ligne nomme, je rends
mediane, quartiles et maximum sur les dossiers que je lui donne, puis ce que le
remappage represente dans l'image.

Usage : python longues-images.py <dossier-de-course> [...]
"""
import re
import statistics
import sys

CHAMPS = {
    'image': r'long frame \d+ at [0-9.]+ s: ([0-9]+) ms',
    'present': r'in the present call ([0-9.]+)',
    'lignes-et-reglage': r'lines and settling ([0-9.]+)',
    'soumission-travail': r'submit thread: at work ([0-9.]+) ms',
    'preparation': r'preparing ([0-9.]+)',
    'attente-carte': r'waiting for the card ([0-9.]+)',
    'carte-inactive': r'card: idle ([0-9.]+) ms',
    'rafraich-textures': r'textures: refresh ([0-9.]+) ms',
    'remappage-appels': r'remapping: ([0-9.]+) calls',
    'remappage-ms': r'remapping: [0-9.]+ calls ([0-9.]+) ms',
    'remappage-attente-lecteurs': r'remapping: [0-9.]+ calls [0-9.]+ ms \(([0-9.]+) waiting',
    # Marche r85 : ce que MES LECTEURS de mémoire du titre attendent qu'un
    # remappage lache. Sans ces quatre colonnes, le paragraphe « attente » ne
    # disait que le monde des ecrivains.
    'lecture-attente-ms': r'readers waited ([0-9.]+) ms',
    'lecture-pausees': r'readers waited [0-9.]+ ms in ([0-9.]+) of',
    'lecture-appels': r'readers waited [0-9.]+ ms in [0-9.]+ of ([0-9.]+) reads',
    'lecture-renvoyees': r'([0-9.]+) turned away',
    # Marche r87 : ce que MON regroupage de scatter a réellement regroupé. Un
    # nombre de plages proche du nombre d'entrées dit que les adresses du titre
    # ne se suivent pas et que mon correctif n'a rien à joindre.
    'regroupage-entrees': r'scatter joined ([0-9.]+) pages into',
    'regroupage-plages': r'scatter joined [0-9.]+ pages into ([0-9.]+) runs',
    'regroupage-vues': r'runs needing ([0-9.]+) views',
    'lectures-disque': r'disk: ([0-9]+) reads',
    'octets-disque-MB': r'disk: [0-9]+ reads ([0-9.]+) MB',
    'temps-ouvriers-disque': r'disk: [0-9]+ reads [0-9.]+ MB ([0-9.]+) worker ms',
    'fautes-de-page': r'faults: ([0-9]+) page',
    'fautes-garde': r'faults: [0-9]+ page, ([0-9]+) guard',
    'dessins': r'\| ([0-9]+) draws \|',
}
LECTURE = {k: re.compile(p) for k, p in CHAMPS.items()}


def lire(dossier):
    texte = open(dossier + '/stderr.log', encoding='utf-8', errors='ignore').read()
    texte = re.sub(r'\x1b\[[0-9;]*m', '', texte).replace('\x00', '')
    lignes = [l for l in texte.splitlines() if 'long frame ' in l]
    vals = {k: [] for k in LECTURE}
    for l in lignes:
        for k, rx in LECTURE.items():
            m = rx.search(l)
            if m:
                vals[k].append(float(m.group(1)))
    return lignes, vals


def rendre(dossiers):
    print("ANATOMIE DE MES IMAGES LONGUES sur le binaire livre (celui que le fondateur joue).")
    print("Marche r83, 1er decembre 2026, 11:50. Colonnes lues dans les lignes « long frame » de")
    print("mon journal framelog ; ces lignes ne sont pas reservees au build de diagnostic.")
    print()
    tout = {k: [] for k in LECTURE}
    total = 0
    for d in dossiers:
        lignes, vals = lire(d)
        total += len(lignes)
        print("%-40s %3d images longues" % (d, len(lignes)))
        for k, v in vals.items():
            tout[k] += v
    print()
    print("TOTAL : %d images longues sur %d dossiers" % (total, len(dossiers)))
    print("%-26s %10s %10s %10s %10s" % ('poste', 'mediane', '1er quart', '3e quart', 'max'))
    for k in CHAMPS:
        v = tout[k]
        if not v:
            print("%-26s %10s" % (k, 'absent'))
            continue
        q = statistics.quantiles(v, n=4)
        print("%-26s %10.1f %10.1f %10.1f %10.1f" % (k, statistics.median(v), q[0], q[2], max(v)))
    im, rm, app = tout['image'], tout['remappage-ms'], tout['remappage-appels']
    ratios = [r / i * 100 for r, i in zip(rm, im) if i > 0]
    part = statistics.quantiles(ratios, n=4)
    print()
    print(f"Le remappage represente {statistics.median(ratios):.1f} % de mon image longue "
          f"(mediane des ratios ; quartiles {part[0]:.1f} et {part[2]:.1f}).")
    aq = statistics.quantiles(app, n=4)
    print(f"Appels de remappage : mediane {statistics.median(app):.0f} par image longue "
          f"(1er quart {aq[0]:.0f}, 3e quart {aq[2]:.0f}, max {max(app):.0f}).")
    print(f"A la mediane des deux colonnes : {statistics.median(rm) / statistics.median(app):.2f} ms l'appel.")
    print(f"Attente des ECRIVAINS dans ce verrou : mediane "
          f"{statistics.median(tout['remappage-attente-lecteurs']):.1f} ms -- mes remappages ne "
          f"s'attendent pas les uns les autres : le temps compte est le travail, pas la "
          f"concurrence entre ecrivains.")
    lc = tout['lecture-attente-ms']
    if lc:
        par = [w / i * 100 for w, i in zip(lc, im) if i > 0]
        q = statistics.quantiles(par, n=4)
        print(f"Attente de MES LECTEURS (marche r85) : mediane {statistics.median(lc):.1f} ms par "
              f"image longue, soit {statistics.median(par):.1f} % de l'image (quartiles "
              f"{q[0]:.1f} et {q[2]:.1f}) ; {statistics.median(tout['lecture-pausees']):.0f} lectures "
              f"bloquees sur {statistics.median(tout['lecture-appels']):.0f} par image ; "
              f"{statistics.median(tout['lecture-renvoyees']):.0f} renvoyees par try_read.")
        if statistics.median(par) >= 10.0:
            print("VERDICT : mes lecteurs attendent mon remappage — il est bien sur le chemin "
                  "critique de l'image, pas seulement sur le fil qui le fait.")
        else:
            print("VERDICT : mes lecteurs n'attendent presque pas mon remappage — ce temps est "
                  "sur le fil qui le fait, pas sur le chemin critique de l'image (comme le "
                  "regroupement refuse de la marche r83).")
    else:
        print("Attente de MES LECTEURS : colonne absente — ce binaire ne porte pas encore les "
              "quatre compteurs de la marche r85.")
    print(f"Fautes de page : mediane {statistics.median(tout['fautes-de-page']):.0f} par image longue "
          f"(max {max(tout['fautes-de-page']):.0f}).")
    print(f"Disque : mediane {statistics.median(tout['octets-disque-MB']):.1f} Mio par image longue, "
          f"{statistics.median(tout['temps-ouvriers-disque']):.0f} ms de temps d'ouvrier "
          f"(lectures paralleles, pas du temps mural).")
    print(f"Carte inactive : mediane {statistics.median(tout['carte-inactive']):.0f} ms pendant des images "
          f"de {statistics.median(im):.0f} ms.")


if __name__ == '__main__':
    rendre(sys.argv[1:])
