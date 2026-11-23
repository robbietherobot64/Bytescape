#!/usr/bin/env python3
"""One-time type extraction (needs fonttools: /tmp/bkvenv/bin/python).

Press Start 2P is a rectilinear pixel font — every contour is axis-aligned
rectangles on a uniform grid. This extracts native-resolution pixel bitmaps
for the brand (the "b" mark + "bytescape" wordmark) from the real outlines
into scripts/brand-fonts/extracted.json, which brandkit.py consumes.
"""
import json
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import RecordingPen

ROOT = Path(__file__).resolve().parent.parent
FONT = ROOT / "scripts/brand-fonts/PressStart2P-Regular.ttf"
OUT = ROOT / "scripts/brand-fonts/extracted.json"


def glyph_grid(font, ch):
    gs = font.getGlyphSet()
    cmap = font.getBestCmap()
    name = cmap[ord(ch)]
    pen = RecordingPen()
    gs[name].draw(pen)
    pts = []
    for op, args in pen.value:
        for a in args:
            if isinstance(a, tuple) and len(a) == 2 and isinstance(a[0], (int, float)):
                pts.append(a)
    if not pts:
        return None, 0
    # native pixel unit = GCD of all coordinate deltas
    import math
    xs = sorted({p[0] for p in pts})
    ys = sorted({p[1] for p in pts})
    deltas = [b - a for a, b in zip(xs, xs[1:])] + [b - a for a, b in zip(ys, ys[1:])]
    cell = 0
    for dv in deltas:
        if dv > 0:
            cell = math.gcd(cell, dv)
    x0, x1 = xs[0], xs[-1]
    y0, y1 = ys[0], ys[-1]
    w = round((x1 - x0) / cell)
    h = round((y1 - y0) / cell)
    # Even-odd fill: mark cells whose centers are inside any contour polygon.
    contours = []
    cur = []
    for op, args in pen.value:
        if op == "moveTo":
            cur = [args[0]]
        elif op == "lineTo":
            cur.append(args[0])
        elif op == "closePath":
            if cur:
                contours.append(cur)
                cur = []
    if cur:
        contours.append(cur)

    def inside(px, py):
        cnt = 0
        for poly in contours:
            n = len(poly)
            for i in range(n):
                x1_, y1_ = poly[i]
                x2_, y2_ = poly[(i + 1) % n]
                if (y1_ > py) != (y2_ > py):
                    xi = x1_ + (py - y1_) * (x2_ - x1_) / (y2_ - y1_)
                    if xi > px:
                        cnt += 1
        return cnt % 2 == 1

    rows = []
    for gy in range(h):
        row = ""
        for gx in range(w):
            cx = x0 + (gx + 0.5) * cell
            cy = y1 - (gy + 0.5) * cell  # font y-up → grid y-down
            row += "#" if inside(cx, cy) else "."
        rows.append(row)
    return rows, gs[name].width / cell, y0 / cell


def main():
    font = TTFont(FONT)
    out = {"cell_note": "press start 2p native pixels", "glyphs": {}}
    for ch in "abcdefghijklmnopqrstuvwxyz0123456789.,!?'-+&":
        rows, adv, y0c = glyph_grid(font, ch)
        if rows is None:
            continue
        out["glyphs"][ch] = {"rows": rows, "advance": adv, "y0": round(y0c)}
    b_rows, b_adv = out["glyphs"]["b"]["rows"], out["glyphs"]["b"]["advance"]
    print("b glyph:")
    for r in b_rows:
        print("   " + r.replace("#", "██").replace(".", "··"))
    print("advance:", b_adv)
    OUT.write_text(json.dumps(out, indent=1))
    print("wrote", OUT)


if __name__ == "__main__":
    main()
