"""Structure des octets d'une capture noire : qui a ecrit quoi, ou."""
import sys, collections
from PIL import Image
Image.MAX_IMAGE_PIXELS = None
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

for path in sys.argv[1:]:
    im = Image.open(path)
    w, h = im.size
    b = bytearray(im.tobytes())
    hist = collections.Counter(b)
    nz = [i for i, v in enumerate(b) if v]
    print(f"\n{path.split(chr(92))[-1]}  {w}x{h}  octets={len(b)}")
    print("  valeurs:", ", ".join(f"{v}:{c}" for v, c in hist.most_common(8)))
    print(f"  non nuls: {len(nz)} ({100*len(nz)/len(b):.4f} %)")
    if nz:
        byt = [i % 4 for i in nz]
        print("  canaux touches:", collections.Counter(byt).most_common())
        rows = collections.Counter((i // 4) // w for i in nz)
        cols = collections.Counter((i // 4) % w for i in nz)
        print(f"  lignes avec du non-nul: {len(rows)} / {h}  premiere={min(rows)} derniere={max(rows)}")
        print(f"  colonnes avec du non-nul: {len(cols)} / {w}  premiere={min(cols)} derniere={max(cols)}")
        print("  6 lignes les plus denses:", rows.most_common(6))
