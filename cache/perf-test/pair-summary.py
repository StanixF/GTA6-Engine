"""Médianes et percentiles 95 comparés de deux courses, sur les seules lectures « en jeu ».

Usage : python pair-summary.py DOSSIER_A DOSSIER_B [seuil_draws]
Lit summary.json (sha du moteur, environnement, captures) puis deux familles de
lignes du journal, ANSI retirés :

1. `N fps, X ms/frame (...), D draws/frame, dropped Z`  - la trame budget ;
2. `wait_fence=... | frame N: X ms, D draws; fence ...`  - l'anatomie d'une image.

Aucune moyenne hors jeu : une lecture dont les draws sont sous le seuil est
écartée, parce qu'un menu ne dit rien du coût d'une scène jouée.
"""
import json
import re
import statistics
import sys
import os

if hasattr(sys.stdout, "reconfigure"):
    # Les logs sont de l'UTF-8 ; une console Windows en cp1252 rendrait les
    # accents illisibles et ferait douter d'un chiffre bien mesuré.
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

STRIP = re.compile(r'\x1b\[[0-9;]*m')
LINE = re.compile(
    r'([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: '
    r'copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; '
    r'([\d.]+) on the GPU; ([\d.]+) copying back ([\d.]+) MB\), '
    r'(\d+) draws/frame, dropped (\d+)',
)
FIELDS = ('frame', 'preparing', 'copies_ms', 'copies_mb', 'textures_ms',
          'textures_mb', 'gpu', 'back_ms', 'back_mb', 'draws', 'dropped')

# Une ligne wait_fence en entier. Les noms sont ceux du journal, pas ceux du
# code : ils survivent a un renommage de compteur tant que la ligne est lisible.
WAIT = re.compile(
    r'wait_fence=([\d.]+) ms, present=([\d.]+) ms, readback_wait=([\d.]+) ms \| '
    r'frame (\d+): ([\d.]+) ms, ([\d.]+) draws; '
    r'fence (\d+) calls in the frame path '
    r'\(submit ([\d.]+), readback ([\d.]+), relay ([\d.]+), copy queue ([\d.]+), '
    r'verification ([\d.]+)\), '
    r'(\d+) background calls \(([\d.]+) ms: settle ([\d.]+), relay worker ([\d.]+), '
    r'card clock ([\d.]+)\); '
    r'present: line ([\d.]+), show ([\d.]+), DXGI ([\d.]+) ms in (\d+) calls; '
    r'readback: (\d+) Maps \(runtime ([\d.]+) ms in (\d+), probes ([\d.]+) ms in (\d+)\)',
)
WAIT_FIELDS = (
    'wait_fence', 'present_total', 'readback_wait', 'draws', 'frame_ms',
    'fence_calls', 'fence_submit', 'fence_readback', 'fence_relay',
    'fence_copy', 'fence_verify', 'bg_calls', 'bg_total', 'bg_settle',
    'bg_relay_worker', 'bg_card_clock', 'present_line', 'present_show',
    'present_dxgi', 'dxgi_calls', 'maps', 'map_runtime_ms', 'map_runtime_n',
    'map_probe_ms', 'map_probe_n',
)
# Seules ces origines entrent dans le tableau compare : ce sont les postes ou la
# correction candidate est censee bouger.
KEY = ('frame', 'preparing', 'copies_ms', 'textures_ms', 'gpu', 'back_ms',
       'draws', 'wait_fence', 'fence_readback', 'fence_copy', 'present_total',
       'present_dxgi', 'readback_wait', 'bg_card_clock')


def p95(values):
    """Percentile 95 au rang le plus proche - la queue compte autant que le milieu."""
    ordered = sorted(values)
    if not ordered:
        return float('nan')
    rank = max(0, -(-95 * len(ordered) // 100) - 1)
    return ordered[rank]


def rows(folder):
    path = os.path.join(folder, 'summary.json')
    sm = json.load(open(path, encoding='utf-8-sig'))
    log = os.path.join(folder, 'stderr.log')
    fps, waits = [], []
    with open(log, encoding='utf-8', errors='replace') as handle:
        for line in handle:
            clean = STRIP.sub('', line)
            m = LINE.search(clean)
            if m:
                fps.append(tuple(float(g) for g in m.groups()))
                continue
            m = WAIT.search(clean)
            if m:
                # draws arrive en 4e et 5e groupe : on remet l'ordre des champs.
                g = m.groups()
                order = (g[0], g[1], g[2], g[5], g[4], g[6]) + g[7:]
                waits.append(tuple(float(v) for v in order))
    return sm, fps, waits


def report(folder, floor):
    sm, fps, waits = rows(folder)
    held = [r for r in fps if r[10] >= floor]
    held_waits = [r for r in waits if r[3] >= floor]
    print(f"--- {os.path.basename(folder)}")
    print(f"    moteur {sm['engineSha256'][:16]} réglages {sm['settingsSha256'][:16]} "
          f"lecture {len(fps)} en jeu {len(held)} | wait_fence {len(waits)} en jeu {len(held_waits)}")
    env = {k: v for k, v in sm['environment'].items() if v}
    print(f"    environnement posé : {env if env else 'aucun'}")
    print('    captures :', ', '.join(
        f"{c['seconds']}s {'OK' if c['success'] else 'RATE (' + (c['failure'] or '?')[:28] + ')'}"
        for c in sm['captures']) or 'aucune')
    exact = sm.get('exactCaptures') or []
    if exact:
        print('    captures exactes :', ', '.join(
            f"#{e.get('frame')} {'OK' if e.get('success', True) else 'RATE'}"
            for e in exact) or 'aucune')
    gate = sm.get('gameplayCheck')
    if gate and gate['requireAfterSeconds']:
        first = gate['firstQualifiedSecond']
        print(f"    porte gameplay : {'PASS' if gate['passed'] else 'FAIL'} "
              f"à {gate['requireAfterSeconds']}s, seuil {gate['minimumDraws']} draws, "
              f"première lecture {first if first is not None else 'aucune'}, "
              f"maximum {gate['observedMaxDraws']}, arrêt {gate['stopReason']}")
    if not held:
        print('    AUCUNE lecture en jeu au seuil - chiffre inutilisable')
        return {}
    stats = {}
    for i, name in enumerate(FIELDS, 1):
        values = [r[i] for r in held]
        stats[name] = (statistics.median(values), p95(values))
        print(f"    {name:11s} médiane {statistics.median(values):8.1f}  "
              f"p95 {p95(values):8.1f}  min {min(values):8.1f}  max {max(values):8.1f}")
    if not held_waits:
        print('    aucune ligne wait_fence en jeu - instrumentation absente du binaire mesuré')
    else:
        for i, name in enumerate(WAIT_FIELDS):
            if name == 'draws':
                continue
            values = [r[i] for r in held_waits]
            stats['wait:' + name] = (statistics.median(values), p95(values))
            print(f"    {name:15s} médiane {statistics.median(values):8.3f}  "
                  f"p95 {p95(values):8.3f}  max {max(values):8.3f}")
    return stats


def compare(stats_a, stats_b, name_a, name_b):
    if not stats_a or not stats_b:
        print('\nA/B impossible : une des deux courses n’a aucune lecture en jeu.')
        return
    shared = [k for k in KEY if k in stats_a and k in stats_b]
    waits = [k for k in stats_a if k.startswith('wait:') and k in stats_b]
    shared += sorted(waits)
    print(f"\n=== comparé sur les lectures en jeu (médianes, puis p95) ===")
    print(f"{'poste':22s}{'A':>11s}{'B':>11s}{'écart':>10s}"
          f"{'A p95':>11s}{'B p95':>11s}{'écart p95':>11s}")
    for key in shared:
        med_a, p_a = stats_a[key]
        med_b, p_b = stats_b[key]
        delta = (med_b - med_a) / med_a * 100 if med_a else float('nan')
        delta_p = (p_b - p_a) / p_a * 100 if p_a else float('nan')
        print(f"{key:22s}{med_a:11.1f}{med_b:11.1f}{delta:9.1f}%"
              f"{p_a:11.1f}{p_b:11.1f}{delta_p:10.1f}%")
    print(f"A = {os.path.basename(name_a)}   B = {os.path.basename(name_b)}")
    print('Un écart sous 5 % est du bruit : ne pas l’interpreter comme un gain.')


if __name__ == '__main__':
    floor = float(sys.argv[3]) if len(sys.argv) > 3 else 2000.0
    folders = sys.argv[1:3]
    all_stats = [report(folder, floor) for folder in folders]
    if len(folders) == 2:
        compare(all_stats[0], all_stats[1], folders[0], folders[1])
