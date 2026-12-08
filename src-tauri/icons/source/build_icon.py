"""Builds the "Swap" app icon SVGs (text as outlines) from the canvas design (200x200 grid, scaled to 1024)."""
# Usage: python3 build_icon.py full|small|tiny OUT.svg [--inter PATH] [--noto PATH]
#   full  -> icon.svg        (master, 48 px and up)
#   small -> icon-small.svg  (24 and 32 px ICO entries, 32x32.png)
#   tiny  -> icon-16.svg     (16 px ICO entry)
import argparse
import re
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTCollection, TTFont

REPO = Path(__file__).resolve().parents[3]
INTER = REPO / "ui/node_modules/@fontsource/inter/files/inter-latin-700-normal.woff"
NOTO = Path("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc")

def noto_sc(path):
    for f in TTCollection(str(path)).fonts:
        if f["name"].getDebugName(1) == "Noto Sans CJK SC":
            return f
    raise SystemExit("Noto Sans CJK SC Bold not found")

def text_path(font, text, x, y, size, anchor="middle"):
    """SVG path data for `text` with its baseline at y, centred on x like text-anchor=middle (no kerning)."""
    cmap, gs, hmtx = font.getBestCmap(), font.getGlyphSet(), font["hmtx"]
    upm = font["head"].unitsPerEm
    s = size / upm
    names = [cmap[ord(c)] for c in text]
    width = sum(hmtx[n][0] for n in names) * s
    pen_x = x - width / 2 if anchor == "middle" else x
    out = []
    for n in names:
        pen = SVGPathPen(gs)
        gs[n].draw(TransformPen(pen, (s, 0, 0, -s, pen_x, y)))
        out.append(pen.getCommands())
        pen_x += hmtx[n][0] * s
    return " ".join(out)

def fmt(d):
    # Round coordinates to 2 decimals to keep the file small.
    return re.sub(r"-?\d+\.\d+", lambda m: f"{float(m.group()):.2f}".rstrip("0").rstrip("."), d)

def svg(variant, inter_path=INTER, noto_path=NOTO):
    inter, noto = TTFont(str(inter_path)), noto_sc(noto_path)
    if variant == "full":
        en = fmt(text_path(inter, "EN", 62, 86, 46))
        zh = fmt(text_path(noto, "中", 140, 164, 54))
        sw, border = 9, '<rect x="1" y="1" width="198" height="198" rx="44" fill="#FFFFFF" stroke="#D2D2D7" stroke-width="2"/>'
        arrows = f'''<path d="M112 50c30 0 46 16 46 44" stroke="#0A64D6"/>
    <path d="M146 84l12 14 12-14" stroke="#0A64D6"/>
    <path d="M88 150c-30 0-46-16-46-44" stroke="#1D1D1F"/>
    <path d="M30 116l12-14 12 14" stroke="#1D1D1F"/>'''
    elif variant == "tiny":
        # 16 px: the glyphs fill the tile; short thick arrows in the free corners; solid rim.
        en = fmt(text_path(inter, "EN", 70, 98, 84))
        zh = fmt(text_path(noto, "中", 134, 186, 92))
        sw, border = 20, '<rect x="3" y="3" width="194" height="194" rx="40" fill="#FFFFFF" stroke="#A8A8B0" stroke-width="6"/>'
        arrows = f'''<path d="M140 30c22 0 34 10 34 30" stroke="#0A64D6"/>
    <path d="M156 58l18 20 18-20" stroke="#0A64D6"/>
    <path d="M60 170c-22 0-34-10-34-30" stroke="#1D1D1F"/>
    <path d="M8 142l18-20 18 20" stroke="#1D1D1F"/>'''
    else:
        # Small sizes (16/32): bigger glyphs, thicker strokes, tile edge drawn as a solid light rim.
        en = fmt(text_path(inter, "EN", 64, 92, 62))
        zh = fmt(text_path(noto, "中", 138, 172, 72))
        sw, border = 16, '<rect x="2" y="2" width="196" height="196" rx="44" fill="#FFFFFF" stroke="#B8B8C0" stroke-width="4"/>'
        arrows = f'''<path d="M118 40c34 0 48 14 48 40" stroke="#0A64D6"/>
    <path d="M150 74l16 18 16-18" stroke="#0A64D6"/>
    <path d="M82 160c-34 0-48-14-48-40" stroke="#1D1D1F"/>
    <path d="M18 126l16-18 16 18" stroke="#1D1D1F"/>'''
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <title>Translator app icon: Swap</title>
  <!-- Designed on a 200x200 grid; text is converted to outlines (Inter Bold, Noto Sans CJK SC Bold). -->
  <g transform="scale(5.12)">
    {border}
    <path fill="#0A64D6" d="{en}"/>
    <path fill="#1D1D1F" d="{zh}"/>
    <g fill="none" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round">
    {arrows}
    </g>
  </g>
</svg>
'''

if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("variant", choices=["full", "small", "tiny"])
    ap.add_argument("out")
    ap.add_argument("--inter", default=INTER, help="Inter Bold (700) .woff/.ttf")
    ap.add_argument("--noto", default=NOTO, help="NotoSansCJK-Bold.ttc (Noto Sans CJK SC Bold is picked from it)")
    a = ap.parse_args()
    Path(a.out).write_text(svg(a.variant, a.inter, a.noto))
