"""Compare two exact captures of the SAME course, pixel by pixel.

Written for the paused-scene question of 01/12: if two captures taken 40
presentations apart while the title is paused are identical, the world really
stops and a paused scene can become the reference scene of the A/A gate. If they
differ, this says how much and WHERE (bounding box + row profile), which tells a
full-world simulation apart from an animated menu overlay.

Usage: python diff-pair.py A.png B.png
"""
from __future__ import annotations

import sys

import numpy as np
from PIL import Image


def load(path: str) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert("RGBA"), dtype=np.uint8)


def main() -> int:
    a = load(sys.argv[1])
    b = load(sys.argv[2])
    if a.shape != b.shape:
        print(f"SHAPE_MISMATCH {a.shape} vs {b.shape}")
        return 1
    diff = a != b
    per_pixel = diff.any(axis=2)
    total = per_pixel.size
    changed = int(per_pixel.sum())
    bytes_changed = int(diff.sum())
    rows = np.flatnonzero(per_pixel.any(axis=1))
    cols = np.flatnonzero(per_pixel.any(axis=0))
    ia = a.astype(np.int16)
    ib = b.astype(np.int16)
    delta = np.abs(ia - ib)
    print(f"A={sys.argv[1]}")
    print(f"B={sys.argv[2]}")
    print(f"size={a.shape[1]}x{a.shape[0]} pixels={total}")
    print(f"changed_pixels={changed} ({100.0 * changed / total:.3f} %)")
    print(f"changed_bytes={bytes_changed} ({100.0 * bytes_changed / a.size:.4f} % of channels)")
    print(f"max_channel_delta={int(delta.max())} mean_channel_delta_on_changed={delta[diff].mean() if bytes_changed else 0:.2f}")
    if rows.size:
        print(f"rows_touched={rows.size} span={rows.min()}..{rows.max()}")
        print(f"cols_touched={cols.size} span={cols.min()}..{cols.max()}")
        # Row profile in 12 bands so a menu strip and a full-screen change read
        # differently without printing 2160 numbers.
        bands = np.array_split(per_pixel.sum(axis=1).astype(np.int64), 12)
        print("row_bands(pixels_changed)=" + " ".join(str(int(x.sum())) for x in bands))
    else:
        print("IDENTICAL — zero pixel differs")
    return 0 if changed == 0 else 2


if __name__ == "__main__":
    raise SystemExit(main())
