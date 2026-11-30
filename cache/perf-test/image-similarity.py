"""Degre de ressemblance entre deux captures exactes 4K : meme scene ou image
differente. Descend chaque image en 64x36 et compare canal par canal (ecart
moyen, correlation), plus la moyenne de luminance des deux cotes."""
from __future__ import annotations

import sys

from PIL import Image

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")


def small(path: str) -> list[float]:
    im = Image.open(path).convert("RGB").resize((64, 36), Image.BILINEAR)
    return [float(v) for v in im.tobytes()]


def compare(a: str, b: str, label: str) -> None:
    pa, pb = small(a), small(b)
    n = len(pa)
    mean_a = sum(pa) / n
    mean_b = sum(pb) / n
    mad = sum(abs(x - y) for x, y in zip(pa, pb)) / n
    ma = sum(pa) / n
    mb = sum(pb) / n
    va = sum((x - ma) ** 2 for x in pa) / n
    vb = sum((x - mb) ** 2 for x in pb) / n
    cov = sum((x - ma) * (y - mb) for x, y in zip(pa, pb)) / n
    corr = cov / (va**0.5 * vb**0.5) if va > 0 and vb > 0 else 0.0
    print(f"{label}: ecart moyen={mad:6.2f}/255  correlation={corr:+.3f}  "
          f"luminance A={mean_a:6.1f} B={mean_b:6.1f}")


if __name__ == "__main__":
    compare(sys.argv[1], sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else "A/B")
