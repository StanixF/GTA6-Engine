"""Porte visuelle : compare les captures exactes RGBA de deux courses.

Usage : python exact-gate.py DOSSIER_A DOSSIER_B [--engine-must-match]

Lit `exactCaptures` de chaque summary.json, apparie image par image, et joue la
comparaison zéro tolérance de `sdk/Tools/Build/compare-render.py` (manifeste
d'abord, puis les quatre canaux). Verdict global :

- PASS         : chaque image appariée est identique au bit près ;
- FAIL         : au moins une image a changé - la correction est annulée ;
- INCONCLUSIF  : images non appariées, scène/format différents, ou manifeste
  manquant - aucune conclusion possible, donc rien n'est retenu.

Un A/A exige le même SHA de moteur : `--engine-must-match` le vérifie.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import sys
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

TOOL = (Path(__file__).resolve().parents[2] / "sdk" / "Tools" / "Build" / "compare-render.py")


def load_comparer():
    spec = importlib.util.spec_from_file_location("compare_render", TOOL)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def captures(folder: Path) -> dict:
    summary = json.loads((folder / "summary.json").read_text(encoding="utf-8-sig"))
    entries = summary.get("exactCaptures") or []
    # En capture relative, l'ordinal absolu varie d'une course a l'autre par
    # construction : l'appariement se fait par l'ecart a l'entree en jeu.
    keyed = {}
    for e in entries:
        key = e.get("playOffset")
        key = int(e["frame"]) if key is None else int(key)
        keyed[key] = e
    return {"summary": summary, "by_frame": keyed}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder_a", type=Path)
    parser.add_argument("folder_b", type=Path)
    parser.add_argument("--engine-must-match", action="store_true")
    args = parser.parse_args()

    comparer = load_comparer()
    a, b = captures(args.folder_a), captures(args.folder_b)
    frames = sorted(set(a["by_frame"]) | set(b["by_frame"]))
    verdicts, problems = [], []

    engine_a = a["summary"].get("engineSha256", "")
    engine_b = b["summary"].get("engineSha256", "")
    if args.engine_must_match and engine_a != engine_b:
        problems.append(
            f"moteurs différents ({engine_a[:16]} contre {engine_b[:16]}) : ce n'est pas un A/A"
        )
    env_a = {k: v for k, v in (a["summary"].get("environment") or {}).items() if v}
    env_b = {k: v for k, v in (b["summary"].get("environment") or {}).items() if v}
    # Trois variables designent les dossiers de la course elle-meme : leurs
    # valeurs DOIVENT differer (sauvegarde fraiche, cache copie, captures fraiches).
    # Leur contenu est verifie separement par empreinte. Tout le reste de
    # l'espace GTA6_* doit etre identique.
    for run_scoped in ("GTA6_DATA_DIR", "GTA6_CAPTURE", "GTA6_CACHE_DIR"):
        env_a.pop(run_scoped, None)
        env_b.pop(run_scoped, None)
    if env_a != env_b:
        problems.append(f"environnements distincts : {sorted(set(env_a.items()) ^ set(env_b.items()))}")

    # Le point de depart doit etre le meme : meme sauvegarde, meme cache avant la
    # course. Les empreintes comparent chemin relatif + taille + date + SHA.
    for name, label in (("sceneManifest", "sauvegarde"), ("cacheBeforeRun", "cache avant course")):
        ma = a["summary"].get(name) or {}
        mb = b["summary"].get(name) or {}
        if ma.get("fingerprint") != mb.get("fingerprint"):
            problems.append(
                f"{label} distincte au depart : {ma.get('files')} fichiers/{ma.get('bytes')} octets "
                f"contre {mb.get('files')} fichiers/{mb.get('bytes')} octets"
            )
    if a["summary"].get("sceneId") != b["summary"].get("sceneId"):
        problems.append(
            f"identifiants de scene distincts : {a['summary'].get('sceneId')} contre {b['summary'].get('sceneId')}"
        )

    print(f"A {args.folder_a.name}  moteur {engine_a[:16]}  {len(a['by_frame'])} captures exactes")
    print(f"B {args.folder_b.name}  moteur {engine_b[:16]}  {len(b['by_frame'])} captures exactes")
    for name, label in (("sceneManifest", "sauvegarde"), ("cacheBeforeRun", "cache avant course")):
        ma = a["summary"].get(name) or {}
        mb = b["summary"].get(name) or {}
        same = "identique" if ma.get("fingerprint") == mb.get("fingerprint") else "DISTINCTE"
        print(f"Départ {label:18} {ma.get('files')} fichiers, {ma.get('bytes')} octets : {same}")
    print(f"{'image':>8}  {'verdict':12}  {'octets':>8}  {'pixels':>8}  détail")

    for frame in frames:
        ea, eb = a["by_frame"].get(frame), b["by_frame"].get(frame)
        if ea is None or eb is None:
            where = "A" if eb is None else "B"
            verdicts.append("INCONCLUSIVE")
            problems.append(f"image {frame} absente de {where}")
            print(f"{frame:>8}  {'INCONCLUSIVE':12}  {'-':>8}  {'-':>8}  manquante côté {where}")
            continue
        result = comparer.compare_exact(
            Path(ea["png"]), Path(eb["png"]), Path(ea["manifest"]), Path(eb["manifest"])
        )
        verdict = result.get("verdict")
        if verdict is None:
            verdict = "PASS" if result["changed_bytes"] == 0 else "FAIL"
        verdicts.append(verdict)
        detail = result.get("reason", "")
        if verdict == "FAIL":
            problems.append(f"image {frame} modifiée : {result['changed_bytes']} octets")
        elif verdict == "INCONCLUSIVE":
            problems.append(f"image {frame} non prouvable : {detail[:60]}")
        print(f"{frame:>8}  {verdict:12}  {result.get('changed_bytes', '-'):>8}  "
              f"{result.get('changed_pixels', '-'):>8}  {detail[:48]}")

    if not frames:
        verdict = "INCONCLUSIVE"
        problems.append("aucune capture exacte dans les deux dossiers")
    elif problems:
        verdict = ("FAIL" if "FAIL" in verdicts else
                   "INCONCLUSIVE" if "INCONCLUSIVE" in verdicts else "PASS")
        if verdict == "PASS":
            # Égalité d'images mais contexte divergent : la comparaison ne prouve rien.
            verdict = "INCONCLUSIVE"
    else:
        verdict = "PASS"

    print()
    for problem in problems:
        print(f"  - {problem}")
    print(f"\nVERDICT IMAGE : {verdict} sur {len(frames)} image(s) appariée(s)")
    if verdict == "PASS":
        print("Aucun octet différent, manifestes d'accord : la porte zéro tolérance tient.")
    else:
        print("Rien ne peut être retenu sur cette comparaison.")
    return {"PASS": 0, "FAIL": 1, "INCONCLUSIVE": 3}[verdict]


if __name__ == "__main__":
    raise SystemExit(main())
