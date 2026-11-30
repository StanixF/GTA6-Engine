"""Statistiques par canal des captures exactes, et apercu 640x360 pour lecture
humaine. Sert a savoir ce que la capture contient reellement (image vide,
couche alpha seule, scene vraie)."""
from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image, ImageStat

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

for arg in sys.argv[1:]:
    path = Path(arg)
    im = Image.open(path)
    stat = ImageStat.Stat(im)
    chans = "".join(
        f"{c}=min{lo}/max{hi}/moy{moy:6.1f} "
        for c, (lo, hi), moy in zip(im.getbands(), stat.extrema, stat.mean)
    )
    distinct = len(set(im.convert("RGB").resize((96, 54), Image.BILINEAR).getdata()))
    print(f"{path.parent.name}/{path.name} {im.size} {im.mode} {chans} couleurs_apercu={distinct}")
    preview = path.with_name(path.stem + "-preview.png")
    im.convert("RGB").resize((640, 360), Image.BILINEAR).save(preview)
    print("   apercu:", preview)
