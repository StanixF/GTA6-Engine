"""Lire mon compteur de remappage (GTA6_XMEM_METER) sur le binaire livre.

Chaque lot rendu dit, pour 64 appels : le prix moyen par appel, sa
decomposition (les appels d'hote = decomposer le blanc + poser la vue +
l'engager + reprendre les vues, + lister mes pages + prevenir le cote GPU),
et ce qui etait deja fait (une vue montrait deja cette adresse, ou exactement
les pages demandees).

Je rends trois choses :
  1. la part du temps de course passee sous mon verrou de remappage ;
  2. ou va ce temps (queue de distribution : quels lots le font, pas la masse) ;
  3. ce qui etait evitable (redondance, et la part de MA copie de pages).

Je reconcile avec mes lignes d'image (framelog), sur la FENETRE qu'elles
couvrent : le compteur tourne des le debut du processus, le journal d'image
seulement des qu'il y a des images. Comparer les deux sans fenetre commune
serait faux.

Une seule course, aucune comparaison : j'ouvre une anatomie.
"""
import re
import sys
import statistics
from datetime import datetime

HEURE = re.compile(r'(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})\.')
M = re.compile(
    r'title memory remap meter: ([0-9.]+) calls, ([0-9.]+) ms each '
    r'\(([0-9.]+) ms the host\'s mapping calls = ([0-9.]+) ms splitting the placeholder '
    r'\+ ([0-9.]+) ms mapping the view \+ ([0-9.]+) ms committing it '
    r'\+ ([0-9.]+) ms taking views back, ([0-9.]+) ms our page listing, '
    r'([0-9.]+) ms telling the GPU side\); ([0-9.]+) views returned, '
    r'([0-9.]+) pages unlisted, ([0-9.]+) of them asked for one page at a time, '
    r'widest call ([0-9.]+) KiB, ([0-9.]+) of the maps came in already '
    r'committed; ([0-9.]+) views mapped and ([0-9.]+) physical pages held, '
    r'([0-9.]+) pages given back since the last report, ([0-9.]+) of the calls found a '
    r'view showing that address and ([0-9.]+) of them showed already the exact '
    r'pages being asked for; ([0-9.]+) of the calls came from our own page-mapping copy '
    r'and are worth ([0-9.]+) ms of the ([0-9.]+) ms, ([0-9.]+) of them asked the '
    r'destination to show what it already shows')
# calls ms hote decompose pose engage reprise listing annonce vues non_listees
# une_seule large_ki deja_engagees vues_tenues pages_tenues rendues a_base montrees
# alias alias_ms total_ms identiques
CHAMPS = ['appels', 'ms', 'hote', 'decompose', 'pose', 'engage', 'reprise', 'listing',
          'annonce', 'vues', 'non_listees', 'une_seule', 'large_ki', 'deja_engagees',
          'vues_tenues', 'pages_tenues', 'rendues', 'a_base', 'montrees',
          'alias', 'alias_ms', 'total_ms', 'identiques']
LIGNE_IMAGE = re.compile(r'remapping: ([0-9.]+) calls ([0-9.]+) ms \(([0-9.]+) waiting for readers\)')
DEBUT_FIN = re.compile(r'(frame times: \d+ frames in)')


def normaliser(b):
    s = re.sub(rb'(?:[\x20-\x7e]\x00){4,}',
               lambda m: m.group(0).decode('utf-16-le').encode('cp1252', errors='ignore'),
               b)
    return s.replace(b'\x00', b' ').decode('cp1252', errors='ignore')


def heure(l):
    m = HEURE.search(l)
    return m.group(1) if m else None


def lire(dossier):
    texte = normaliser(open(dossier + '/stderr.log', 'rb').read())
    lots, framelog = [], []
    for l in texte.splitlines():
        m = M.search(l)
        if m:
            d = dict(zip(CHAMPS, [float(g) for g in m.groups()]))
            d['t'] = heure(l)
            lots.append(d)
            continue
        m = LIGNE_IMAGE.search(l)
        if m:
            framelog.append((heure(l), float(m.group(1)), float(m.group(2)), float(m.group(3))))
    return lots, framelog, texte


def rendre(dossier):
    lots, framelog, texte = lire(dossier)
    print("=== %s" % dossier)
    if not lots:
        print("AUCUNE LIGNE de compteur : le commutateur n'etait pas pose")
        return
    appels = sum(d['appels'] for d in lots)
    total = sum(d['total_ms'] for d in lots)
    bornes = [d['t'] for d in lots if d['t']]
    print("lots %d | appels %d | remappage %.1f s au total | %.3f ms l'appel en moyenne"
          % (len(lots), appels, total / 1000, total / appels))
    if bornes and framelog:
        debut = min(x[0] for x in framelog if x[0])
        fin = max(x[0] for x in framelog if x[0])
        dans = [d for d in lots if d['t'] and debut <= d['t'] <= fin]
        a = sum(d['appels'] for d in dans)
        t = sum(d['total_ms'] for d in dans)
        secs = (datetime.fromisoformat(fin) - datetime.fromisoformat(debut)).total_seconds()
        img = sum(x[2] for x in framelog if x[0] and debut <= x[0] <= fin)
        print("fenetre couverte par mes lignes d'image : %s -> %s (%.0f s)" % (debut, fin, secs))
        print("  compteur sur cette fenetre : %.0f appels, %.1f s = %.1f %% du temps reel"
              % (a, t / 1000, t / 1000 / secs * 100))
        print("  mes lignes d'image sur la meme fenetre : %.0f appels, %.1f s (attente %.1f ms)"
              % (sum(x[1] for x in framelog if x[0] and debut <= x[0] <= fin), img / 1000,
                 sum(x[3] for x in framelog if x[0] and debut <= x[0] <= fin)))
        print("  ecart compteur/image : %.1f %%. Attente du verrou : %.3f %% du temps compte. "
              "Mon verrou est d'ecriture exclusive : deux remappages ne peuvent pas se "
              "chevaucher, donc leur somme est aussi du temps reel."
              % ((img - t) / max(t, 1e-9) * 100,
                 sum(x[3] for x in framelog) / max(img, 1e-9) * 100))
    # Queue de distribution : ce sont les gros lots qui font le temps.
    ordonnes = sorted(lots, key=lambda d: -d['total_ms'])
    demi = 0
    n = 0
    for d in ordonnes:
        demi += d['total_ms']
        n += 1
        if demi >= total / 2:
            break
    print("moitie de mon temps de remappage : %d lots sur %d (%.1f %%)"
          % (n, len(lots), n / len(lots) * 100))
    q = statistics.quantiles([d['ms'] for d in lots], n=100)
    print("prix par appel (moyenne du lot) : mediane %.3f ms | 75e %.3f | 95e %.3f | 99e %.3f | max %.3f"
          % (statistics.median([d['ms'] for d in lots]), q[74], q[94], q[98], max(d['ms'] for d in lots)))
    for cle in ['hote', 'decompose', 'pose', 'engage', 'reprise', 'listing', 'annonce']:
        s = sum(d[cle] * d['appels'] for d in lots)
        print("  %-10s %9.1f s (%4.1f %% du remappage) | %6.1f µs l'appel"
              % (cle, s / 1000, s / total * 100, s / appels))
    print("  %-10s %9.1f s (%4.1f %% du remappage)"
          % ('reste', (total - sum(d['hote'] * d['appels'] for d in lots)) / 1000,
             (total - sum(d['hote'] * d['appels'] for d in lots)) / total * 100))
    # Redondance : ce que je pouvais ne pas faire.
    base = sum(d['a_base'] for d in lots)
    montr = sum(d['montrees'] for d in lots)
    alias = sum(d['alias'] for d in lots)
    alias_ms = sum(d['alias_ms'] for d in lots)
    idem = sum(d['identiques'] for d in lots)
    print("redondance : %.0f appels sur %.0f trouvaient une vue a l'adresse (%.2f %%) ; "
          "%.0f montraient deja exactement les pages (%.2f %%)"
          % (base, appels, base / appels * 100, montr, montr / appels * 100))
    print("MA copie de pages (map_alias) : %.0f appels (%.1f %%), %.1f s (%.1f %% du temps), "
          "%.0f d'entre eux redemandaient ce que la destination montre deja"
          % (alias, alias / appels * 100, alias_ms / 1000, alias_ms / total * 100, idem))
    # Tailles : par appel.
    for cle, nom in [('vues', 'vues reprises'), ('non_listees', 'pages non listees'),
                     ('une_seule', 'pages demandees une par une'),
                     ('deja_engagees', 'poses deja engagees'), ('rendues', 'pages rendues')]:
        s = sum(d[cle] for d in lots)
        print("  %-26s %.0f au total, %.2f par appel" % (nom, s, s / appels))
    large = statistics.mean([d['large_ki'] for d in lots])
    print("  plus large appel : %.0f KiB en moyenne sur les lots" % large)
    tenues = [d['vues_tenues'] for d in lots]
    print("  vues restees posees : mediane %.0f | max %.0f ; pages physiques tenues : mediane %.0f | max %.0f"
          % (statistics.median(tenues), max(tenues),
             statistics.median([d['pages_tenues'] for d in lots]),
             max(d['pages_tenues'] for d in lots)))


if __name__ == '__main__':
    for d in sys.argv[1:]:
        rendre(d)
        print()
