"""Recense les blocs shader natfs du titre avec llvm-mc (AMDGCN, gfx1030).

Le paquet LLVM officiel pour Windows ne contient PAS la cible AMDGPU: ce script
se joue dans un Linux (WSL) ou llvm-mc est compile avec amdgcn. Il lit les blocs
dumpes par la couche (GTA6_PIPELINE_DUMP=<dir>), verifie la marque de fin de
programme, puis compte les mnemoniques.

  python3 sdk/Tools/perf/gcn-census.py cache/diag/blocks --sample 200 --seed 11

Sans cross-lane, une traduction mecanique reste envisageable; avec (dpp,
permlane, readlane, ballot), chaque programme wave64 devient deux moities wave32
communiquant par LDS, et le cout change d'ordre de grandeur.
"""
import argparse, collections, glob, io, os, random, subprocess

END = b"\x00\x00\x81\xbf"  # s_endpgm (0xBF810000) en petit boutien
# Trois categories separees : le cross-lane cher (dpp, permlane, ballot, ccrop) casse la
# traduction wave64 -> wave32 ; la simple lecture de voie (readfirstlane, readlane) est une
# extraction de valeur uniforme, emulable ; les acces LDS et les barrieres ont un equivalent
# HLSL natif (memoire de groupe, barriere) et ne sont PAS du cross-lane.
HARD = ("v_permlane", "_dpp", "ballot", "ccrop", "swapperm")
LANE_READ = ("v_readfirstlane", "v_readlane")
LDS = ("ds_", "s_barrier")


def disassemble(path):
    b = io.open(path, "rb").read()
    hexs = "\n".join(" ".join("%02x" % x for x in b[i:i + 4]) for i in range(0, len(b) - 3, 4))
    out = subprocess.run(
        ["llvm-mc", "-triple=amdgcn", "-mcpu=gfx1030", "--hex", "-disassemble"],
        input=hexs, capture_output=True, text=True,
    ).stdout
    ins = []
    for line in out.split("\n"):
        s = line.strip()
        if not s or s.endswith("^") or "warning" in s or "error" in s:
            continue
        ins.append(s.split()[0])
    return b, ins


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("directory")
    ap.add_argument("--sample", type=int, default=200)
    ap.add_argument("--seed", type=int, default=11)
    a = ap.parse_args()
    files = [f for f in glob.glob(os.path.join(a.directory, "*.bin")) if END in io.open(f, "rb").read()]
    print("blocs avec marqueur de fin de programme:", len(files))
    random.seed(a.seed)
    sample = random.sample(files, min(a.sample, len(files)))
    ops = collections.Counter()
    cls = collections.Counter()
    for f in sample:
        _, ins = disassemble(f)
        ops.update(ins)
        hard = any(any(s in m for s in HARD) for m in ins)
        lane = any(any(s in m for s in LANE_READ) for m in ins)
        lds = any(m.startswith("ds_") or m == "s_barrier" for m in ins)
        if hard:
            cls["A cross-lane cher"] += 1
        elif lane:
            cls["B lecture de voie seule"] += 1
        elif lds:
            cls["C LDS ou barriere seulement"] += 1
        else:
            cls["D arithmetique pure"] += 1
    print("echantillon:", len(sample), "| instructions decodees:", sum(ops.values()))
    for k in sorted(cls):
        print("%-30s %4d  %5.1f%%" % (k, cls[k], 100 * cls[k] / max(len(sample), 1)))
    print("top mnemoniques:", ops.most_common(14))
    print("cross-lane cher detaille:", [(k, v) for k, v in ops.most_common(600) if any(s in k for s in HARD)][:10])


if __name__ == "__main__":
    main()
