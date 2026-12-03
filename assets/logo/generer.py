"""Génère les images du logo à partir de sa géométrie (voir logo.svg).

Usage (nécessite Pillow) :  python assets/logo/generer.py
Sorties : assets/velka.ico, assets/logo/mark-white.png (logo blanc, fond transparent),
          assets/logo/app-icon-256.png (icône d'application).
"""
from pathlib import Path
from PIL import Image, ImageDraw

RACINE = Path(__file__).resolve().parent.parent
SS = 8  # suréchantillonnage pour des bords lisses
TRIANGLES = [[(28, 18), (73.5, 44), (28, 44)], [(20, 56), (65.5, 56), (20, 82)]]
DECALAGE_X = 3
EPAISSEUR = 8


def marque(taille, echelle, centre, couleur=(255, 255, 255, 255)):
    """Logo seul sur fond transparent. `echelle` = pixels par unité du viewBox 100x100."""
    g = taille * SS
    img = Image.new("RGBA", (g, g), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    k = echelle * SS

    def px(p):
        return ((p[0] + DECALAGE_X - 50) * k + centre[0] * SS, (p[1] - 50) * k + centre[1] * SS)

    r = EPAISSEUR / 2 * k
    for tri in TRIANGLES:
        pts = [px(p) for p in tri]
        d.polygon(pts, fill=couleur)
        for i, a in enumerate(pts):
            b = pts[(i + 1) % 3]
            d.line([a, b], fill=couleur, width=int(round(2 * r)))
            d.ellipse([a[0] - r, a[1] - r, a[0] + r, a[1] + r], fill=couleur)
    return img.resize((taille, taille), Image.LANCZOS)


def icone(taille):
    """Carré noir arrondi (rx 230/1024) avec le logo blanc (échelle 7,5/1024)."""
    g = taille * SS
    fond = Image.new("RGBA", (g, g), (0, 0, 0, 0))
    ImageDraw.Draw(fond).rounded_rectangle([0, 0, g - 1, g - 1], radius=int(g * 230 / 1024), fill=(11, 11, 15, 255))
    fond = fond.resize((taille, taille), Image.LANCZOS)
    m = marque(taille, taille * 7.5 / 1024, (taille / 2, taille / 2))
    fond.alpha_composite(m)
    return fond


FOND = (11, 11, 15, 255)


def carre(largeur, hauteur, logo):
    """Aplat noir plein (sans coins arrondis) avec le logo blanc centré, `logo` = largeur du viewBox en pixels."""
    img = Image.new("RGBA", (largeur, hauteur), FOND)
    m = marque(max(largeur, hauteur), logo / 100, (max(largeur, hauteur) / 2, max(largeur, hauteur) / 2))
    img.alpha_composite(m, (int((largeur - m.width) / 2), int((hauteur - m.height) / 2)))
    return img


def sur_blanc(img):
    """Image sans transparence sur fond blanc (images BMP de l'installateur)."""
    fond = Image.new("RGBA", img.size, (255, 255, 255, 255))
    fond.alpha_composite(img)
    return fond.convert("RGB")


def main():
    marque(256, 2.56, (128, 128)).save(RACINE / "logo" / "mark-white.png", optimize=True)
    # Icône d'écran d'accueil iPhone et iPad du site (carré plein : iOS arrondit lui-même les coins).
    carre(180, 180, 180 * 0.75).save(RACINE / "logo" / "apple-touch-icon.png", optimize=True)
    # Installateur Windows (Inno Setup) : petite image en haut des pages, grande image à gauche de la page de fin,
    # aux tailles de 100 %, 150 %, 200 % et 250 % de l'affichage.
    installeur = RACINE.parent / "installer"
    for k, s in [(1, 55), (15, 83), (2, 110), (25, 138)]:
        sur_blanc(icone(s)).save(installeur / f"petite-{k}.bmp")
    for k, (w, h) in [(1, (164, 314)), (2, (328, 628))]:
        carre(w, h, w * 0.55).convert("RGB").save(installeur / f"grande-{k}.bmp")
    icone(256).save(RACINE / "logo" / "app-icon-256.png", optimize=True)
    tailles = [16, 24, 32, 48, 64, 128, 256]
    images = [icone(s) for s in tailles]
    images[-1].save(RACINE / "velka.ico", format="ICO", sizes=[(s, s) for s in tailles], append_images=images[:-1])


main()
