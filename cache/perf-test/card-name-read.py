"""Lire la course qui nomme le temps de carte (card-name-r61.ps1).

Ce que la lecture doit rendre, dans l'ordre :

  1. la sante de la course : est-elle entree en jeu (draws/image), et combien
     d'images sont au-dessus de la porte des 2 000 dessins ;
  2. la table des LISTES du titre : le total annonce, les lignes rendues, la
     COUVERTURE (somme des lignes / total). C'est la que se lit la moitie muette ;
  3. la table des PIPELINES : meme chose, plus la repartition par nature
     (compute / mesh / dessins) que le compteur rend deja ;
  4. le volume long : combien de pipelines font la premiere moitie du temps ;
  5. les vagues de 64 lanes : combien de programmes, a quel etage, et pour
     quelles raisons -- croise avec les etages qui portent le temps de carte.

Usage : python card-name-read.py <dossier-de-course>
"""

from __future__ import annotations

import re
import statistics
import sys
from collections import Counter
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;]*m")

LIST_HEAD = re.compile(
    r"card time of the title's lists by what they bind, per frame over (\d+) frames: "
    r"([\d.]+) ms in ([\d.]+) lists of (\d+) kinds"
)
LIST_ROW = re.compile(
    r"cardmeter: \s+card\s+([\d.]+) ms a frame in\s+([\d.]+) lists: (.+)$"
)
PIPE_HEAD = re.compile(
    r"card time by pipeline \(from where it is bound to where the next is\), per frame over "
    r"(\d+) frames: ([\d.]+) ms in ([\d.]+) bindings of (\d+) pipelines"
)
PIPE_ROW = re.compile(
    r"cardmeter: \s+pipeline\s+([\d.]+) ms a frame in\s+([\d.]+) bindings "
    r"\(\s*([\d.]+) us each\): (.+)$"
)
KIND_ROW = re.compile(
    r"cardmeter: \s+of it\s+([\d.]+) ms a frame is (.+?) \((\d+) %,\s*([\d.]+) bindings a frame,"
    r"\s*([\d.]+) us each\)"
)
DETAIL_ROW = re.compile(
    r"cardmeter: \s+largest list\s+([\d.]+) ms,\s+(\d+) pipelines "
    r"\(GTA6_CARD_METER_LIST_DETAIL\): (.+)$"
)
WAVE = re.compile(r"WAVE64-WHY stage=(\w+) group=(\d+) lds=(true|false) \[(.*?)\]")
FRAME = re.compile(r"\| frame (\d+): ([\d.]+) ms, (\d+) draws;")
STATS = re.compile(r"gta6_graphics::host: ([\d.]+) fps, ([\d.]+) ms/frame.*?(\d+) draws/frame")


def med(values: list[float]) -> float:
    return statistics.median(values) if values else float("nan")


def tables(lines: list[str]) -> list[dict]:
    """Les tables du compteur, dans l'ordre d'apparition, avec leurs lignes."""
    found: list[dict] = []
    current: dict | None = None

    def close() -> None:
        nonlocal current
        if current and current["rows"]:
            found.append(current)
        current = None

    for line in lines:
        hit = LIST_HEAD.search(line)
        if hit:
            close()
            current = {
                "kind": "listes",
                "frames": int(hit.group(1)),
                "total": float(hit.group(2)),
                "count": float(hit.group(3)),
                "kinds": int(hit.group(4)),
                "rows": [],
                "by_kind": [],
            }
            continue
        hit = PIPE_HEAD.search(line)
        if hit:
            close()
            current = {
                "kind": "pipelines",
                "frames": int(hit.group(1)),
                "total": float(hit.group(2)),
                "count": float(hit.group(3)),
                "kinds": int(hit.group(4)),
                "rows": [],
                "by_kind": [],
            }
            continue
        if current is None:
            continue
        hit = DETAIL_ROW.search(line)
        if hit:
            # La marche de detail nomme TOUS les pipelines de la plus lourde instance de la
            # liste qui precede. Elle suit sa ligne de table, donc elle se range sous cette
            # derniere ; sans elle, une liste a 54 pipelines ne se lisait qu'au travers du
            # nom de table, coupe a 116 caracteres.
            if current["rows"]:
                current.setdefault("details", []).append(
                    (current["rows"][-1][2], float(hit.group(1)), int(hit.group(2)),
                     [n.strip() for n in hit.group(3).split(" | ")])
                )
            continue
        hit = LIST_ROW.search(line) if current["kind"] == "listes" else None
        if hit:
            current["rows"].append((float(hit.group(1)), float(hit.group(2)), hit.group(3)))
            continue
        hit = PIPE_ROW.search(line) if current["kind"] == "pipelines" else None
        if hit:
            current["rows"].append((float(hit.group(1)), float(hit.group(2)), hit.group(4)))
            continue
        hit = KIND_ROW.search(line) if current["kind"] == "pipelines" else None
        if hit:
            current["by_kind"].append((float(hit.group(1)), hit.group(2), int(hit.group(3))))
            continue
    close()
    return found


def report_table(table: dict, top: int) -> None:
    rows = table["rows"]
    total = table["total"]
    covered = sum(ms for ms, _, _ in rows)
    mute = total - covered
    # Le total comme les lignes sont rendus a la dixieme de milliseconde pres :
    # une table complete peut donc rendre 100,5 %. On le dit au lieu de le cacher.
    said = f"{100.0 * covered / max(total, 0.001):.1f} %"
    verdict = (
        "table complete : chaque milliseconde a un nom"
        if abs(mute) <= 0.15
        else f"il manque {mute:.1f} ms a nommer"
    )
    print(
        f"\n--- {table['kind']} sur {table['frames']} images : {total:.1f} ms par image"
        f" dans {table['count']:.0f} ({table['kinds']} sortes), {len(rows)} lignes rendues"
    )
    print(f"    COUVERTURE {covered:.1f} sur {total:.1f} ms = {said} -> {verdict}")
    # Combien de lignes font la premiere moitie du temps : c'est le volume long.
    half, used = 0.0, 0
    for ms, _, _ in rows:
        half += ms
        used += 1
        if half >= total / 2.0:
            break
    print(f"    les {used} premieres lignes sur {len(rows)} font la moitie du temps")
    # La coupe qui decide du correctif : le temps est-il dans PEU d'appels ENORMES
    # (un programme de calcul qui tient la carte 3 ms) ou dans DES MILLIERS de
    # petits (un probleme de trafic) ? Les deux ne se reparent pas pareil.
    big = [(ms, n, name) for ms, n, name in rows if ms >= 1.0 and n <= 2.0]
    many = [(ms, n, name) for ms, n, name in rows if ms >= 1.0 and n > 2.0]
    print(
        f"    GROS APPELS : {len(big)} lignes font {sum(x[0] for x in big):.1f} ms"
        f" ({100.0 * sum(x[0] for x in big) / max(total, 0.001):.0f} % du temps de carte)"
        f" a 2 appels par image ou moins"
    )
    print(
        f"    APPELS NOMBREUX : {len(many)} lignes font {sum(x[0] for x in many):.1f} ms"
        f" a plus de 2 appels par image"
    )
    print(
        f"    queue : {sum(1 for ms, _, _ in rows if ms < 0.1)} lignes sous 0,1 ms"
        f" font {sum(ms for ms, _, _ in rows if ms < 0.1):.1f} ms au total"
    )
    # Le cout UNITAIRE decide du correctif : un appel a 12 ms n'a rien a voir avec
    # un appel a 30 us, meme si les deux rendent le meme total par image.
    slow = [(ms, n, 1000.0 * ms / max(n, 0.001)) for ms, n, _ in rows if 1000.0 * ms / max(n, 0.001) >= 2000.0]
    fast = [(ms, n, 1000.0 * ms / max(n, 0.001)) for ms, n, _ in rows if 1000.0 * ms / max(n, 0.001) < 200.0]
    print(
        f"    appels a 2 ms et plus PIECE : {len(slow)} lignes,"
        f" {sum(x[0] for x in slow):.1f} ms/image, {sum(x[1] for x in slow):.1f} appels/image"
    )
    print(
        f"    appels sous 0,2 ms PIECE : {len(fast)} lignes,"
        f" {sum(x[0] for x in fast):.1f} ms/image, {sum(x[1] for x in fast):.0f} appels/image"
    )
    print(
        "    cumul : "
        + ", ".join(
            f"top {n} = {sum(ms for ms, _, _ in rows[:n]):.1f} ms"
            f" ({100.0 * sum(ms for ms, _, _ in rows[:n]) / max(total, 0.001):.0f} %)"
            for n in (5, 10, 20, 50)
            if len(rows) >= n
        )
    )
    for ms, count, name in rows[:top]:
        per = 1000.0 * ms / max(count, 0.001)
        print(f"    {ms:7.2f} ms  {count:7.1f} appels  {per:7.1f} us  {name[:78]}")
    if table["by_kind"]:
        print("    par nature :")
        for ms, kind, pct in table["by_kind"]:
            print(f"      {ms:7.1f} ms  {pct:3d} %  {kind}")


def waves(lines: list[str]) -> None:
    retries = sum(1 for line in lines if "WAVE64-RETRY" in line)
    own = sum(1 for line in lines if "WAVE64-OWN-BITS" in line)
    hits = [WAVE.search(line) for line in lines]
    hits = [h for h in hits if h]
    print(
        f"\n--- autres marques de vague : {retries} lignes WAVE64-RETRY (retentative en 32 lanes"
        f" sans sorties anticipees), {own} lignes WAVE64-OWN-BITS"
    )
    if not hits:
        print("--- vagues de 64 lanes : AUCUNE ligne WAVE64-WHY (commutateur absent ?)")
        return
    seen: set[tuple] = set()
    reasons: Counter = Counter()
    stage_programs: Counter = Counter()
    stage_reasons: Counter = Counter()
    groups: Counter = Counter()
    for h in hits:
        stage, group, lds, why = h.group(1), int(h.group(2)), h.group(3), h.group(4)
        key = (stage, group, lds, why)
        if key in seen:
            continue
        seen.add(key)
        stage_programs[stage] += 1
        groups[group] += 1
        for reason in [r.strip() for r in why.split(",") if r.strip()] or ["(aucune raison nommee)"]:
            reasons[reason] += 1
            stage_reasons[(stage, reason)] += 1
    print(
        f"\n--- vagues de 64 lanes : {len(hits)} lignes, {len(seen)} SIGNATURES distinctes"
        f" (etage + taille de groupe + reasons) -- un meme programme peut repasser par la,"
        f" et deux programmes differents peuvent partager une signature : le compte des"
        f" programmes eux-memes demande un nom, que la ligne ne porte pas"
        f" (groupes : {', '.join(f'{g} lanes x{n}' for g, n in sorted(groups.items()))})"
    )
    print("    par etage : " + ", ".join(f"{s} x{n}" for s, n in stage_programs.most_common()))
    print("    par raison :")
    for reason, count in reasons.most_common():
        print(f"      {count:4d} signatures  {reason}")
    print("    etage x raison :")
    for (stage, reason), count in sorted(stage_reasons.items()):
        print(f"      {stage:3s} {reason:45s} {count:4d}")


def crossing(found: list[dict]) -> None:
    """Croise chaque liste detaillee avec ce que coutent ses pipelines dans la table d'a cote.

    La table des listes dit QUELLE liste coute, celle des pipelines dit QUEL programme coute.
    Le croisement repond la question qui reste : la liste lourde est-elle lourde d'un seul
    programme cher, ou de dizaines d'appels moyens ? Une pipeline absente de la table est dite
    telle : cela veut dire qu'elle n'a ete liee que dans cette instance, pas qu'elle est gratuite.
    """
    costs: dict[str, tuple[float, float]] = {}
    for table in found:
        if table["kind"] != "pipelines":
            continue
        for ms, calls, name in table["rows"]:
            best = costs.get(name)
            if best is None or ms > best[0]:
                costs[name] = (ms, calls)
    detailed = [(ms, nom, noms) for table in found for nom, ms, _, noms in table.get("details", [])]
    if not detailed:
        return
    detailed.sort(key=lambda row: -row[0])
    print("\nCROISEMENT liste -> pipelines (marche de detail)")
    print(f"  {len(detailed)} listes detaillees ; somme de leurs millisecondes "
          f"{sum(ms for ms, _, _ in detailed):.1f} par image")
    for ms, nom, noms in detailed[:6]:
        known = [(costs[n][0], costs[n][1], n) for n in noms if n in costs]
        missing = [n for n in noms if n not in costs]
        total = sum(c for c, _, _ in known)
        head = nom if len(nom) <= 60 else nom[:57] + "..."
        print(f"\n  {ms:7.2f} ms/image  {len(noms)} pipelines lies  {head}")
        print(f"      retrouve dans la table des pipelines : {total:.2f} ms "
              f"({100.0 * total / max(ms, 0.001):.0f} % de cette liste) sur "
              f"{sum(k for _, k, _ in known):.1f} appels par image")
        for c, k, n in sorted(known, reverse=True)[:6]:
            print(f"      {c:7.2f} ms {k:8.1f} appels  {n}")
        if len(known) > 6:
            reste = sum(c for c, _, _ in known[6:])
            print(f"      {reste:7.2f} ms sur {len(known) - 6} autres pipelines nommes")
        if missing:
            print(f"      {len(missing)} pipelines lies sans ligne de table (ex: {missing[0]})")


def main(run: str) -> int:
    root = Path(run)
    log = root / "stderr.log"
    if not log.exists():
        print(f"pas de {log}")
        return 1
    lines = [ANSI.sub("", line) for line in log.read_text(encoding="utf-8", errors="replace").splitlines()]

    frames = [FRAME.search(line) for line in lines]
    frames = [f for f in frames if f]
    draws = [int(f.group(3)) for f in frames]
    ms = [float(f.group(2)) for f in frames]
    heavy = [float(f.group(2)) for f in frames if int(f.group(3)) >= 2000]
    stats = [STATS.search(line) for line in lines]
    stats = [s for s in stats if s]
    # Selon les versions du journal, les dessins se lisent sur la ligne d'image ou
    # sur la ligne de stats des cinq secondes : les deux comptent.
    if not draws:
        draws = [int(s.group(3)) for s in stats]
    if not ms:
        ms = [float(s.group(2)) for s in stats]
    if not heavy:
        heavy = [float(s.group(2)) for s in stats if int(s.group(3)) >= 2000]
    print(f"course {root.name}")
    print(
        f"{len(frames)} lignes d'image, {len(stats)} lignes de stats : dessins de "
        f"{min(draws) if draws else 0} a {max(draws) if draws else 0}, mediane {med(draws):.0f}"
    )
    print(
        f"image : mediane {med(ms):.1f} ms sur toute la course, {med(heavy):.1f} ms"
        f" sur les {len(heavy)} images a 2 000 dessins et plus"
        f" ({len(stats)} lignes de stats)"
    )

    found = tables(lines)
    if not found:
        print("\nAUCUNE table de compteur de carte dans ce journal (GTA6_CARD_METER absent ?)")
    for table in found:
        report_table(table, 14)
    if len(found) > 1:
        cov = [
            100.0 * sum(ms for ms, _, _ in t["rows"]) / max(t["total"], 0.001) for t in found
        ]
        print(f"\n{len(found)} tables lues ; couverture moyenne {statistics.fmean(cov):.1f} %")

    crossing(found)
    waves(lines)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1]))
