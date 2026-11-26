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
LANES = ("v_permlane", "_dpp", "v_readlane", "v_readfirstlane", "ballot", "ccrop", "swapperm")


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
    cross = lds = 0
    for f in sample:
        _, ins = disassemble(f)
        ops.update(ins)
        if any(any(s in m for s in LANES) for m in ins):
            cross += 1
        if any(m.startswith("ds_") or m == "s_barrier" for m in ins):
            lds += 1
    print("echantillon:", len(sample), "| instructions decodees:", sum(ops.values()))
    print("avec cross-lane:", cross, "(%.0f%%)" % (100 * cross / max(len(sample), 1)))
    print("avec LDS ou s_barrier:", lds, "(%.0f%%)" % (100 * lds / max(len(sample), 1)))
    print("top mnemoniques:", ops.most_common(14))
    print("cross-lane detaille:", [(k, v) for k, v in ops.most_common(500) if any(s in k for s in LANES)][:10])


if __name__ == "__main__":
    main()
