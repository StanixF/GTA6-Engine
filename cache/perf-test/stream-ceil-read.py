#!/usr/bin/env python3
"""R70 : lit le plafond de « demarrer plus tot » dans un dossier de course.

Trois lignes se suivent chaque seconde du journal (host.rs, frame()) :
  stream ceiling, submissions <kind>: N a frame over L lists, X ms of the preparing loop of
    Y ms preparing in all; C a frame admit a cut, at list K on average with B ms of preparing
    and MB MB of copies behind it; R a frame admit none, and the watching costs P ms
  the card's clock per frame: nothing of ours queued IDLE ms (...), BEHIND ms of that while
    the submitting thread was working ...; the submitting thread stood waiting for the card STOOD ms
  F fps, MS ms/frame (CPU preparing: ...; GPU on the GPU; ...), DRAWS draws/frame, ...

La course ne juge pas l'image : elle dit combien de preparation serait encore en cours
derriere un decoupage propre, et donc ce que la carte pourrait faire au lieu de dormir.
"""
import pathlib
import re
import statistics
import sys

FRAME = re.compile(
    r"([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing:.*?; ([\d.]+) on the GPU.*?, (\d+) draws/frame"
)
CARD = re.compile(
    r"nothing of ours queued ([\d.]+) ms.*?, ([\d.]+) ms of that while the submitting thread"
    r".*?stood waiting for the card ([\d.]+) ms"
)
CEIL = re.compile(
    r"stream ceiling, submissions (sent ahead|waited for): ([\d.]+) a frame over ([\d.]+) lists, "
    r"([\d.]+) ms of the preparing loop of ([\d.]+) ms preparing in all; ([\d.]+) a frame admit a "
    r"cut, at list ([\d.]+) on average with ([\d.]+) ms of preparing and ([\d.]+) MB of copies "
    r"behind it; ([\d.]+) a frame admit none, and the watching costs ([\d.]+) ms"
)


def median(rows, i):
    vals = [r[i] for r in rows if r[i] is not None]
    return statistics.median(vals) if vals else None


def variants(raw):
    """Le journal melange de l'ANSI (le script de course) et de l'UTF-16 (les sorties
    redirigees) dans le meme fichier, sans ordre garanti : je decode trois fois et je
    choisis le decodage qui voit le plus de mes lignes de mesure, au lieu de deviner."""
    return {
        "utf-8": raw.decode("utf-8", errors="ignore"),
        "sans octets nuls": raw.replace(b"\x00", b"").decode("utf-8", errors="ignore"),
        "utf-16": raw.decode("utf-16-le", errors="ignore"),
    }


def pick(texts):
    best, score = "", -1
    for name, text in texts.items():
        seen = sum(1 for line in text.splitlines() if CEIL.search(line) or FRAME.search(line))
        if seen > score:
            best, score = name, seen
    return best, texts[best], score


def show(name, rows, i):
    v = median(rows, i)
    print(f"  {name:<44} {'' if v is None else f'{v:.1f}'}")


def main(folder):
    run = pathlib.Path(folder)
    log = run / "stderr.log"
    if not log.exists():
        print(f"PAS DE JOURNAL : {log}")
        return 1
    texts = variants(log.read_bytes())
    chosen, text, seen = pick(texts)
    counts = {n: sum(1 for l in t.splitlines() if CEIL.search(l)) for n, t in texts.items()}
    print(f"  decodage retenu : {chosen} ({seen} lignes de mesure), lignes de plafond "
          f"{max(counts.values())} {counts}")
    pending = []
    card = None
    kinds = {"sent ahead": [], "waited for": []}
    for line in text.splitlines():
        line = line.strip()
        m = CEIL.search(line)
        if m:
            g = m.groups()
            pending.append((g[0], [float(x) for x in g[1:]]))
            continue
        m = CARD.search(line)
        if m:
            card = [float(x) for x in m.groups()]
            continue
        m = FRAME.search(line)
        if m and pending:
            f = [float(x) for x in m.groups()]
            idle, behind, stood = card if card else (None, None, None)
            gpu = f[3]
            for kind, v in pending:
                # v: samples lists loop whole clean cut preparing-behind mb none cost
                if v[0] <= 0:
                    continue
                kinds[kind].append(
                    {
                        "draws": f[4],
                        "ms": f[1],
                        "gpu": gpu,
                        "behind_card": behind,
                        "stood": stood,
                        "samples": v[0],
                        "lists": v[1],
                        "loop": v[2],
                        "whole": v[3],
                        "clean": v[4],
                        "cut": v[5] if v[4] > 0 else None,
                        "after": v[6],
                        "mb": v[7],
                        "none": v[8],
                        "cost": v[9],
                    }
                )
            pending = []
            card = None
    held = {k: [r for r in v if r["draws"] >= 2000] for k, v in kinds.items()}
    for kind in ("sent ahead", "waited for"):
        rows = held[kind] or kinds[kind]
        print(f"=== {kind} : {len(rows)} releves tenus" + ("" if rows else ", aucun"))
        if not rows:
            continue
        tag = " (images > 2 000 dessins)" if held[kind] else " (tous releves)"
        print(f"  {tag}")
        show("image", rows, "ms")
        show("dessins par image", rows, "draws")
        show("attends pour la carte (ligne image)", rows, "gpu")
        show("carte idle pendant mon fil d'envoi", rows, "behind_card")
        show("mon fil d'envoi debout pour la carte", rows, "stood")
        show("envois par image", rows, "samples")
        show("listes par envoi", rows, "lists")
        show("boucle de preparation (ms)", rows, "loop")
        show("toute la preparation (ms)", rows, "whole")
        show("listes avant le decoupage propre", rows, "cut")
        show("preparation derriere le decoupage (ms)", rows, "after")
        show("copies derriere le decoupage (MB)", rows, "mb")
        show("envois avec un decoupage propre", rows, "clean")
        show("envois sans aucun decoupage", rows, "none")
        show("ce que le compteur coute (ms)", rows, "cost")
        after = median(rows, "after")
        idle = median(rows, "behind_card")
        clean = median(rows, "clean")
        samples = median(rows, "samples")
        if after is None or idle is None or not samples:
            print("  plafond : non calcule (chiffres manquants)")
            continue
        share = 100.0 * (clean or 0.0) / samples
        prize = min(after, idle)
        print(
            f"  --> plafond : {share:.0f} % des envois admettent un decoupage, {after:.1f} ms "
            f"de preparation derriere lui, {idle:.1f} ms de carte qui dort -> au plus "
            f"{prize:.1f} ms par image cachables ({100.0 * prize / median(rows, 'ms'):.1f} % de "
            f"l'image)"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
