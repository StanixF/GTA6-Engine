"""Resume mes portes de livraison depuis un journal melange ANSI + UTF-16.

Ma chaine ecrit ses marqueurs en ANSI (Add-Content) et la sortie de cargo en
UTF-16LE (redirection `*>>` de PowerShell 5.1) dans le MEME fichier : un grep
simple rate la moitie des lignes. Je normalise d'abord (une sequence UTF-16LE
de 4 caracteres ou plus devient de l'ASCII, les octets nuls orphelins sautent),
puis je decoupe sur mes marqueurs `=== nom start/exit` et je rends, par etape,
les suites, passes, echecs et ignores.

Usage : python gate-summary.py <journal-des-etapes> [journal-des-marqueurs]
"""
import re
import sys


def normaliser(b):
    s = re.sub(rb'(?:[\x20-\x7e]\x00){4,}',
               lambda m: m.group(0).decode('utf-16-le').encode('cp1252', errors='ignore'), b)
    return s.replace(b'\x00', b' ').decode('cp1252', errors='ignore')


RESULTAT = re.compile(r'test result: (\w+)\.\s+(\d+) passed;\s+(\d+) failed;\s+(\d+) ignored')
MARQUEUR = re.compile(r'=== (\S+) (start|exit) (-?\d+)')


def etapes(t):
    pts = [(m.group(1), m.group(2), m.group(3), m.start()) for m in MARQUEUR.finditer(t)]
    out = []
    for i, (nom, kind, code, pos) in enumerate(pts):
        if kind != 'start':
            continue
        nxt = pts[i + 1][3] if i + 1 < len(pts) else len(t)
        fin = next((p for p in pts if p[0] == nom and p[1] == 'exit' and p[3] > pos), None)
        corps = t[pos:nxt]
        hits = RESULTAT.findall(corps)
        out.append((nom, fin[2] if fin else None, hits))
    return out


def main():
    journal = sys.argv[1]
    texte = normaliser(open(journal, 'rb').read())
    vu = 0
    for nom, code, hits in etapes(texte):
        if hits:
            passes = sum(int(a) for _, a, _, _ in hits)
            echecs = sum(int(b) for _, _, b, _ in hits)
            ignores = sum(int(c) for _, _, _, c in hits)
            rouge = [h for h in hits if h[0] != 'ok']
            print("%-22s exit %s | %d suites, %d passes, %d echecs, %d ignores%s"
                  % (nom, code, len(hits), passes, echecs, ignores,
                     "  ROUGE: " + str(rouge) if rouge else ""))
            if nom.startswith('test'):
                vu += passes
        else:
            print("%-22s exit %s | (aucune suite de tests)" % (nom, code))
    print("total des tests passes des etapes 'test' : %d" % vu)
    if len(sys.argv) > 2:
        marq = normaliser(open(sys.argv[2], 'rb').read())
        compte = len(re.findall(r'=== \S+ exit 0 end', marq))
        print("marqueurs exit 0 dans le journal des marqueurs : %d" % compte)
        for mot in ('portes vertes', 'GATES-FAILED', 'MARQUEURS-INSUFFISANTS', 'livre ', 'BUILD-FAILED',
                    'NO-PACKAGED-EXE', 'ARRETE'):
            for ligne in marq.splitlines():
                if mot in ligne:
                    print("  " + ligne.strip())


if __name__ == '__main__':
    main()
