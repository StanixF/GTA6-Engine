"""Médianes comparées de deux courses, sur les seules lectures « en jeu ».

Usage : python pair-summary.py DOSSIER_A DOSSIER_B [seuil_draws]
Lit summary.json (sha du moteur, environnement, captures) puis les lignes
`N fps, X ms/frame (...)` du journal, ANSI retirés. Aucune moyenne hors jeu.
"""
import json
import re
import statistics
import sys
import os

STRIP = re.compile(r'\x1b\[[0-9;]*m')
LINE = re.compile(
    r'([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: '
    r'copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; '
    r'([\d.]+) on the GPU; ([\d.]+) copying back ([\d.]+) MB\), '
    r'(\d+) draws/frame, dropped (\d+)',
)
FIELDS = ('frame', 'preparing', 'copies_ms', 'copies_mb', 'textures_ms',
          'textures_mb', 'gpu', 'back_ms', 'back_mb', 'draws', 'dropped')


def rows(folder):
    path = os.path.join(folder, 'summary.json')
    sm = json.load(open(path, encoding='utf-8-sig'))
    log = os.path.join(folder, 'stderr.log')
    out = []
    with open(log, encoding='utf-8', errors='replace') as handle:
        for line in handle:
            m = LINE.search(STRIP.sub('', line))
            if m:
                out.append(tuple(float(g) for g in m.groups()))
    return sm, out


def report(folder, floor):
    sm, data = rows(folder)
    held = [r for r in data if r[10] >= floor]
    print(f"--- {os.path.basename(folder)}")
    print(f"    moteur {sm['engineSha256'][:16]} réglages {sm['settingsSha256'][:16]} "
          f"lecture {len(data)} en jeu {len(held)}")
    env = {k: v for k, v in sm['environment'].items() if v}
    print(f"    environnement posé : {env if env else 'aucun'}")
    print('    captures :', ', '.join(
        f"{c['seconds']}s {'OK' if c['success'] else 'RATE (' + (c['failure'] or '?')[:28] + ')'}"
        for c in sm['captures']) or 'aucune')
    gate = sm.get('gameplayCheck')
    if gate and gate['requireAfterSeconds']:
        first = gate['firstQualifiedSecond']
        print(f"    porte gameplay : {'PASS' if gate['passed'] else 'FAIL'} "
              f"à {gate['requireAfterSeconds']}s, seuil {gate['minimumDraws']} draws, "
              f"première lecture {first if first is not None else 'aucune'}, "
              f"maximum {gate['observedMaxDraws']}, arrêt {gate['stopReason']}")
    if not held:
        print('    AUCUNE lecture en jeu au seuil - chiffre inutilisable')
        return
    for i, name in enumerate(FIELDS, 1):
        values = [r[i] for r in held]
        print(f"    {name:11s} médiane {statistics.median(values):8.1f}  "
              f"min {min(values):8.1f}  max {max(values):8.1f}")


if __name__ == '__main__':
    floor = float(sys.argv[3]) if len(sys.argv) > 3 else 2000.0
    for arg in sys.argv[1:3]:
        report(arg, floor)
