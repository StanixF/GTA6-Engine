"""R79 - juger mon diviseur de rendu avec les chiffres ET les images.

Usage : python quality-r79.py DOSSIER_UN DOSSIER_DEUX [DOSSIER_SORTIE]

Chaque course rend ses captures exactes sous `exact-capture/frame-<presentation>.png`,
mais le numero de presentation depend de l'instant ou le titre entre en jeu : deux
courses ne portent donc pas les memes noms. J'apparie **par rang** (1re avec 1re, 2e
avec 2e), ce qui correspond aux memes offsets relatifs demandes au harnais (60, 160,
260 apres l'entree).

Pour chaque paire, un seul fichier de decision :
  rangee 1 : l'image au diviseur 1, entiere ;
  rangee 2 : l'image au diviseur 2, entiere ;
  rangee 3 : la difference amplifiee x4 ;
  rangee 4 : le MEME agrandissement x3 du centre aux deux reglages, c'est la que
            le « grillage fin et meches » se voit ou non.

Les metadonnees comptees : pixels distincts a trois seuils, ecart moyen, et taille
reelle des deux fichiers (si le diviseur change la taille du tampon de rendu, c'est
visible ici).

Lit uniquement des PNG ; ne touche a aucune course et ne lance rien.
"""
import os
import re
import sys

from PIL import Image, ImageChops, ImageDraw, ImageStat

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

W = 1440
LABEL = 26
CROP = (240, 135)
ZOOM = 3


def captures(folder):
    root = os.path.join(folder, "exact-capture")
    if not os.path.isdir(root):
        hits = [
            os.path.join(base, name)
            for base, _, names in os.walk(folder)
            for name in names
            if name.endswith(".png") and "capture" in base.replace("\\", "/")
        ]
    else:
        hits = [
            os.path.join(root, name)
            for name in os.listdir(root)
            if name.endswith(".png")
        ]
    def number(path):
        m = re.search(r"(\d+)", os.path.basename(path))
        return int(m.group(1)) if m else -1
    return sorted(hits, key=number)


def band(img, text):
    ratio = W / img.width
    h = max(1, round(img.height * ratio))
    out = img.resize((W, h), Image.LANCZOS)
    canvas = Image.new("RGB", (W, h + LABEL), (12, 12, 14))
    canvas.paste(out, (0, LABEL))
    d = ImageDraw.Draw(canvas)
    d.text((8, 6), text, fill=(235, 235, 240))
    return canvas


def zoomed(img):
    left = max(0, (img.width - CROP[0]) // 2)
    top = max(0, (img.height - CROP[1]) // 2)
    crop = img.crop((left, top, left + CROP[0], top + CROP[1]))
    return crop.resize((CROP[0] * ZOOM, CROP[1] * ZOOM), Image.NEAREST)


def stats(a, b):
    if a.size != b.size:
        b = b.resize(a.size, Image.LANCZOS)
    diff = ImageChops.difference(a, b)
    gray = diff.convert("L")
    hist = gray.histogram()
    total = sum(hist)
    over = lambda t: sum(hist[t:]) / total * 100.0
    return {
        "moyen": ImageStat.Stat(gray).mean[0],
        "gt8": over(9),
        "gt25": over(26),
        "gt60": over(61),
        "reel": over(2),
    }


def main():
    if len(sys.argv) < 3:
        print("usage : python quality-r79.py DOSSIER_UN DOSSIER_DEUX [DOSSIER_SORTIE]")
        return 2
    da, db = sys.argv[1], sys.argv[2]
    out = sys.argv[3] if len(sys.argv) > 3 else os.path.join(os.path.dirname(os.path.abspath(da.rstrip(os.sep))), "r79-qualite")
    os.makedirs(out, exist_ok=True)
    ca, cb = captures(da), captures(db)
    print("captures : diviseur 1 -> %d, diviseur 2 -> %d" % (len(ca), len(cb)))
    if not ca or not cb:
        print("ARRETE : il manque des captures exactes d'un cote")
        return 1
    for i, (pa, pb) in enumerate(zip(ca, cb), start=1):
        a = Image.open(pa).convert("RGB")
        b = Image.open(pb).convert("RGB")
        st = stats(a, b)
        print(
            "paire %d : %s (%dx%d) contre %s (%dx%d) | ecart moyen %.2f |"
            " pixels differents >2/255 %.2f %%  >8 %.2f %%  >25 %.2f %%  >60 %.2f %%"
            % (
                i,
                os.path.basename(pa), a.width, a.height,
                os.path.basename(pb), b.width, b.height,
                st["moyen"], st["reel"], st["gt8"], st["gt25"], st["gt60"],
            )
        )
        da_px = os.path.getsize(pa)
        db_px = os.path.getsize(pb)
        diff = ImageChops.difference(a, b)
        if b.size != a.size:
            diff = diff.resize(a.size, Image.LANCZOS)
        diff = diff.point(lambda x: min(255, x * 4))  # amplification x4 par canal
        rows = [
            band(a, "diviseur 1 - %s - %dx%d - %d octets" % (os.path.basename(pa), a.width, a.height, da_px)),
            band(b, "diviseur 2 - %s - %dx%d - %d octets" % (os.path.basename(pb), b.width, b.height, db_px)),
            band(diff, "difference amplifiee - %d %% des pixels bougent, %d %% au-dela de 8/255" % (round(st["reel"], 1), round(st["gt8"], 1))),
        ]
        za, zb = zoomed(a), zoomed(b)
        croprow = Image.new("RGB", (W, za.height + LABEL), (12, 12, 14))
        gap = W - za.width - zb.width
        croprow.paste(za, (max(2, gap // 3), LABEL))
        croprow.paste(zb, (max(2, gap // 3) + za.width + max(2, gap // 3), LABEL))
        d = ImageDraw.Draw(croprow)
        d.text((8, 6), "centre agrandi x%d - a gauche diviseur 1, a droite diviseur 2", fill=(235, 235, 240))
        rows.append(croprow)
        y = sum(r.height for r in rows)
        canvas = Image.new("RGB", (W, y), (8, 8, 10))
        top = 0
        for r in rows:
            canvas.paste(r, (0, top))
            top += r.height
        target = os.path.join(out, "comparatif-%d.png" % i)
        canvas.save(target)
        print("         rendu : %s (%dx%d)" % (target, canvas.width, canvas.height))
    return 0


if __name__ == "__main__":
    sys.exit(main())
