"""Surveille les marqueurs des courses de la nuit et rend ce qui change.

Usage : python watch-night.py  (boucle jusq'a ce que les trois rig aient rendu)
Lit en UTF-16LE (journal PowerShell) les lignes qui decident : verdict du prefiltre,
retour d'une course, marqueur arrete, fin de chaine. Une ligne = une notification.
"""
import os
import re
import sys
import time

PERF = os.path.dirname(os.path.abspath(__file__))
FILES = [
    "hachage-par-unite-r71.out.log",
    "sans-attente-r72.out.log",
    "tour-avant-relecture-r73.out.log",
]
KEYS = re.compile(
    r"PREFLIGHT|MARQUEUR|=== .*(returned|done)|lignes tenues|relectures noyau|"
    r"COURSES|paire \d|captures:|differentiel",
    re.I,
)
DONE = re.compile(r"=== r7[123] done", re.I)


def read(path):
    if not os.path.exists(path):
        return ""
    with open(path, "rb") as fh:
        raw = fh.read()
    for enc in ("utf-16le", "utf-8"):
        text = raw.decode(enc, errors="replace")
        if "start" in text[:200] or len(text) > 40 and "\x00" not in text:
            return text.lstrip("ï»¿\ufeff")
    return raw.decode("utf-8", errors="replace")


def main():
    seen = set()
    finished = set()
    while True:
        for name in FILES:
            for line in read(os.path.join(PERF, name)).splitlines():
                line = line.strip()
                if not line or line in seen or not KEYS.search(line):
                    continue
                seen.add(line)
                print(f"[{name[:14]}] {line}", flush=True)
                m = DONE.search(line)
                if m:
                    finished.add(name[:10])
        if len(finished) == 3:
            print("TOUS-LES-RIGS-RENDS", flush=True)
            return 0
        time.sleep(25)


sys.exit(main())
