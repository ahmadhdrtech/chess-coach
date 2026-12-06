"""Bangun font dokumen ekspor "Chess Coach Sans" = Poppins + simbol dari DejaVu Sans.

Poppins (SIL OFL 1.1) tidak punya panah, centang, dan bintang yang dipakai di dokumen
review; glyph itu disalin dari DejaVu Sans (lisensi Bitstream Vera / bebas) lalu
diskalakan ke 1000 unit/em. Hasil diganti nama agar tidak tertukar dengan Poppins asli.

    python tools/build_fonts.py
"""
import copy
import sys
from fontTools.ttLib import TTFont
from fontTools.ttLib.scaleUpem import scale_upem

SYMBOLS = "←→↑↓↺≡★☆✓✔✕✗▶◀▼▲━▌■□●○♔♕♖♗♘♙♚♛♜♝♞♟−≤≥×÷•…–—"


def merge(base_path, donor_path, out_path, family, style):
    base = TTFont(base_path)
    donor = TTFont(donor_path)
    scale_upem(donor, base["head"].unitsPerEm)
    bcmap = base.getBestCmap()
    dcmap = donor.getBestCmap()
    glyf, hmtx = base["glyf"], base["hmtx"]
    dglyf, dhmtx = donor["glyf"], donor["hmtx"]
    order = base.getGlyphOrder()
    added = {}

    def copy_glyph(dname):
        if dname in added:
            return added[dname]
        new = "cc_" + dname
        g = copy.deepcopy(dglyf[dname])
        if g.isComposite():
            for comp in g.components:
                comp.glyphName = copy_glyph(comp.glyphName)
        glyf[new] = g
        hmtx[new] = dhmtx[dname]
        added[dname] = new
        return new

    n = 0
    for ch in SYMBOLS:
        cp = ord(ch)
        if cp in bcmap or cp not in dcmap:
            continue
        new = copy_glyph(dcmap[cp])
        for t in base["cmap"].tables:
            if t.isUnicode():
                t.cmap[cp] = new
        n += 1
    order = list(glyf.glyphOrder)
    base.setGlyphOrder(order)
    base["maxp"].numGlyphs = len(order)
    if "post" in base and base["post"].formatType == 2.0:
        base["post"].extraNames = []
        base["post"].mapping = {}
    for rec in base["name"].names:
        if rec.nameID in (1, 16):
            rec.string = family
        elif rec.nameID == 4:
            rec.string = f"{family} {style}"
        elif rec.nameID == 6:
            rec.string = f"{family.replace(' ', '')}-{style}"
    base.save(out_path)
    print(f"{out_path}: +{n} simbol")


if __name__ == "__main__":
    root = sys.argv[1] if len(sys.argv) > 1 else "."
    f = f"{root}/assets/fonts"
    merge(f"{f}/Poppins-Regular.ttf", f"{root}/assets/DejaVuSans.ttf", f"{f}/ChessCoachSans-Regular.ttf", "Chess Coach Sans", "Regular")
    merge(f"{f}/Poppins-SemiBold.ttf", f"{root}/assets/DejaVuSans-Bold.ttf", f"{f}/ChessCoachSans-SemiBold.ttf", "Chess Coach Sans", "SemiBold")
    merge(f"{f}/Poppins-Italic.ttf", f"{root}/assets/DejaVuSans.ttf", f"{f}/ChessCoachSans-Italic.ttf", "Chess Coach Sans", "Italic")
    merge(f"{f}/Poppins-MediumItalic.ttf", f"{root}/assets/DejaVuSans-Bold.ttf", f"{f}/ChessCoachSans-SemiBoldItalic.ttf", "Chess Coach Sans", "SemiBoldItalic")
