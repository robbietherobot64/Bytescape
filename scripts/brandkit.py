#!/usr/bin/env python3
"""Bytescape brand kit generator v2 — "old web, done right".

Aesthetic family: MySpace/GeoCities color + Windows XP-era icon craft +
terminal-green chrome variants. All art derives from pixel grids:
wordmark/mark grids are extracted from real Press Start 2P outlines
(scripts/extract_type.py → scripts/brand-fonts/extracted.json), icon grids
are designed here. A consistent auto-bevel pass (light top/left, dark
bottom/right) gives the XP-era finish.

Emits:
  apps/web/public/brand/       SVG/PNG/GIF assets + kit page assets
  apps/web/src/components/brand/pixelart.generated.ts

Run:  python3 scripts/brandkit.py
"""

from __future__ import annotations

import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "apps/web/public/brand"
ICONS_DIR = BRAND / "icons"
GEN_TS = ROOT / "apps/web/src/components/brand/pixelart.generated.ts"
EXTRACTED = ROOT / "scripts/brand-fonts/extracted.json"

# ── Palette ─────────────────────────────────────────────────────────────
INK = "#0a0a0a"
GREEN = "#00ff41"       # terminal phosphor
LUNA = "#4a90f7"        # XP luna blue
LUNA_DARK = "#1c62d3"
AMBER = "#ffcc00"
PINK = "#ff3ea5"
CYAN = "#00e5ff"
VIOLET = "#b388ff"
WHITE = "#ffffff"

# global icon palette chars (icons may override)
PAL = {
    "w": "#ffffff", "l": "#dcdcdc", "g": "#a0a0a0", "d": "#6a6a6a", "k": "#2b2b2b",
    "b": "#4a90f7", "B": "#1c62d3", "c": "#7fdcf0", "s": "#bfeaf5",
    "y": "#ffd23f", "Y": "#dd9c14", "o": "#f08a24", "t": "#d9a063", "T": "#a9713c",
    "r": "#e84545", "R": "#a82020", "p": "#ff5fb0", "v": "#8a6ef0",
    "m": "#46b45e", "M": "#2c7c3c", "G": "#3ec95f",
}

def shade(hexs: str, toward: str, amt: float) -> str:
    h = hexs.lstrip("#")
    t = toward.lstrip("#")
    r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
    tr, tg, tb = (int(t[i:i + 2], 16) for i in (0, 2, 4))
    r = round(r + (tr - r) * amt)
    g = round(g + (tg - g) * amt)
    b = round(b + (tb - b) * amt)
    return f"#{r:02x}{g:02x}{b:02x}"


# ── Grid canvas ────────────────────────────────────────────────────────
class Canvas:
    def __init__(self, w: int = 32, h: int = 32):
        self.w, self.h = w, h
        self.px: dict[tuple[int, int], str] = {}

    def rect(self, x: int, y: int, w: int, h: int, ch: str) -> None:
        for dy in range(h):
            for dx in range(w):
                self.px[(x + dx, y + dy)] = ch

    def circle(self, cx: int, cy: int, r: int, ch: str) -> None:
        for y in range(cy - r, cy + r + 1):
            for x in range(cx - r, cx + r + 1):
                if (x - cx) ** 2 + (y - cy) ** 2 <= r * r + r * 0.6:
                    self.px[(x, y)] = ch

    def ring(self, cx: int, cy: int, r: int, ch: str, inner: int) -> None:
        for y in range(cy - r, cy + r + 1):
            for x in range(cx - r, cx + r + 1):
                d2 = (x - cx) ** 2 + (y - cy) ** 2
                if inner * inner - inner * 0.6 <= d2 <= r * r + r * 0.6:
                    self.px[(x, y)] = ch

    def cut_circle(self, cx: int, cy: int, r: int) -> None:
        for y in range(cy - r, cy + r + 1):
            for x in range(cx - r, cx + r + 1):
                if (x - cx) ** 2 + (y - cy) ** 2 <= r * r + r * 0.6:
                    self.px.pop((x, y), None)

    def tri_down(self, cx: int, top: int, half_w: int, rows: int, ch: str) -> None:
        """Isosceles triangle pointing down, apex at bottom."""
        for i in range(rows):
            hw = round(half_w * (1 - i / rows))
            self.rect(cx - hw, top + i, hw * 2 + 1, 1, ch)

    def tri_right(self, cy: int, left: int, half_h: int, cols: int, ch: str) -> None:
        for i in range(cols):
            hh = round(half_h * (1 - i / cols))
            self.rect(left + i, cy - hh, 1, hh * 2 + 1, ch)

    def validate(self, name: str) -> None:
        for (x, y) in self.px:
            if not (0 <= x < self.w and 0 <= y < self.h):
                raise SystemExit(f"icon {name}: pixel ({x},{y}) out of bounds")


# ── Icon designs (32×32) ───────────────────────────────────────────────
def icon_feed() -> Canvas:
    c = Canvas()
    c.rect(3, 3, 26, 26, "w")           # page
    c.rect(6, 6, 17, 4, "b")            # headline photo block
    c.rect(24, 6, 2, 4, "g")            # headline caption
    for row in (13, 16, 19, 22):        # text lines
        c.rect(6, row, 19, 2, "g")
    c.rect(6, 25, 11, 2, "g")
    return c

def icon_notifications() -> Canvas:
    c = Canvas()
    c.rect(15, 3, 3, 3, "Y")            # handle
    rows = [
        (5, 13, 18), (6, 11, 20), (7, 10, 21), (8, 9, 22), (9, 9, 22),
        (10, 8, 23), (11, 8, 23), (12, 7, 24), (13, 7, 24),
        (14, 6, 25), (15, 6, 25), (16, 6, 25), (17, 6, 25),
        (18, 5, 26), (19, 5, 26), (20, 5, 26), (21, 5, 26),
        (22, 4, 27), (23, 4, 27),
    ]
    for y, x0, x1 in rows:
        c.rect(x0, y, x1 - x0 + 1, 1, "y")
    c.rect(3, 24, 26, 2, "Y")           # rim — clearly wider than the body
    c.rect(14, 27, 4, 2, "Y")           # clapper
    return c

def icon_groups() -> Canvas:
    c = Canvas()
    # back person (right)
    c.circle(22, 9, 4, "l")
    c.rect(17, 15, 11, 3, "p")
    c.rect(16, 18, 13, 8, "p")
    # front person (left)
    c.circle(11, 10, 5, "w")
    c.rect(5, 17, 13, 3, "b")
    c.rect(4, 20, 15, 7, "b")
    return c

def icon_forums() -> Canvas:
    c = Canvas()
    c.rect(3, 5, 26, 18, "m")           # balloon
    c.rect(7, 23, 6, 3, "m")
    c.rect(6, 26, 3, 2, "m")            # tail
    for x in (8, 14, 20):               # dots
        c.rect(x, 12, 3, 3, "w")
    return c

def icon_exchange() -> Canvas:
    c = Canvas()
    # coin stack: two base coins, one on top
    c.circle(10, 21, 7, "y")
    c.ring(10, 21, 7, "Y", 6)
    c.circle(22, 21, 7, "y")
    c.ring(22, 21, 7, "Y", 6)
    c.circle(16, 11, 7, "y")
    c.ring(16, 11, 7, "Y", 6)
    # shine highlights (top-left)
    c.rect(13, 8, 2, 2, "w")
    c.rect(12, 9, 1, 2, "w")
    c.rect(7, 18, 2, 2, "w")
    c.rect(19, 18, 2, 2, "w")
    return c

def icon_events() -> Canvas:
    c = Canvas()
    c.rect(9, 2, 3, 6, "g")             # rings
    c.rect(21, 2, 3, 6, "g")
    c.rect(3, 5, 26, 6, "r")            # header
    c.rect(3, 11, 26, 17, "w")          # body
    for gy in (14, 18, 22):             # day dots
        for gx in (6, 10, 14, 18, 22):
            c.rect(gx, gy, 2, 2, "g")
    for i in range(3):                  # red X on one day
        c.rect(14 + i, 18 + i, 2, 2, "r")
        c.rect(18 - i, 18 + i, 2, 2, "r")
    return c

def icon_account() -> Canvas:
    c = Canvas()
    c.ring(11, 10, 7, "y", 3)           # bow
    c.rect(9, 16, 4, 13, "y")           # shaft
    c.rect(13, 19, 5, 3, "y")           # teeth
    c.rect(13, 24, 4, 3, "y")
    return c

def icon_settings() -> Canvas:
    c = Canvas()

    def gear(cx: int, cy: int, r: int, teeth: int) -> None:
        c.ring(cx, cy, r, "g", max(2, r - 4))
        for i in range(teeth):
            a = 2 * math.pi * i / teeth
            tx = round(cx + (r - 1) * math.cos(a))
            ty = round(cy + (r - 1) * math.sin(a))
            c.rect(tx - 1, ty - 1, 3, 3, "g")

    gear(12, 12, 9, 8)
    gear(24, 23, 6, 8)
    c.cut_circle(12, 12, 3)
    c.cut_circle(24, 23, 2)
    return c

def icon_profile() -> Canvas:
    c = Canvas()
    c.rect(3, 5, 26, 22, "w")           # card
    c.rect(3, 5, 26, 5, "b")            # header strip
    c.rect(6, 12, 9, 11, "s")           # photo
    c.circle(10, 15, 2, "B")
    c.rect(8, 18, 5, 4, "B")
    for row in (13, 17, 21):            # info lines
        c.rect(18, row, 8, 2, "g")
    return c

def icon_chat() -> Canvas:
    c = Canvas()
    c.rect(11, 4, 17, 11, "w")          # back bubble
    c.rect(25, 15, 3, 2, "w")
    c.rect(4, 11, 17, 11, "b")          # front bubble
    c.rect(7, 22, 5, 3, "b")
    c.rect(7, 25, 2, 2, "b")            # tail
    for x in (7, 11, 15):               # dots
        c.rect(x, 15, 2, 3, "w")
    return c

def icon_vault() -> Canvas:
    c = Canvas()
    c.rect(3, 3, 26, 26, "Y")           # frame
    c.rect(7, 7, 18, 18, "c")           # sky
    c.circle(12, 11, 2, "y")            # sun
    c.rect(7, 19, 18, 6, "m")           # hill band
    c.circle(16, 18, 5, "m")            # hill
    c.rect(7, 7, 18, 2, "s")            # sky light band
    return c

def icon_import() -> Canvas:
    c = Canvas()
    c.rect(13, 0, 6, 11, "b")           # thick shaft (6 wide, rows 0-10)
    c.rect(8, 11, 16, 1, "b")           # head rows 11-16: 16,12,8,6,4,2 wide
    c.rect(10, 12, 12, 1, "b")
    c.rect(12, 13, 8, 1, "b")
    c.rect(13, 14, 6, 1, "b")
    c.rect(14, 15, 4, 1, "b")
    c.rect(15, 16, 2, 1, "b")           # tip touches the flap
    c.rect(5, 17, 22, 3, "T")           # flap
    c.rect(4, 20, 24, 10, "t")          # box
    c.rect(15, 20, 2, 10, "T")          # tape
    return c

def icon_logout() -> Canvas:
    c = Canvas()
    c.rect(4, 3, 15, 26, "T")           # frame
    c.rect(6, 5, 11, 22, "r")           # door
    c.rect(15, 15, 2, 2, "y")           # knob
    c.rect(21, 15, 5, 3, "m")           # arrow shaft
    c.tri_right(16, 24, 6, 6, "m")      # arrow head
    return c

ICONS = {
    "Feed": icon_feed,
    "Notifications": icon_notifications,
    "Groups": icon_groups,
    "Forums": icon_forums,
    "Exchange": icon_exchange,
    "Events": icon_events,
    "Account": icon_account,
    "Settings": icon_settings,
    "Profile": icon_profile,
    "Chat": icon_chat,
    "Vault": icon_vault,
    "Import": icon_import,
    "Logout": icon_logout,
}


# ── Bevel + render pipeline ────────────────────────────────────────────
def bevel_pixels(canvas: Canvas, palette: dict[str, str]) -> list[tuple[int, int, str]]:
    """Auto-bevel: light shade on top/left silhouette edges, dark on bottom/right."""
    out = []
    for (x, y), ch in canvas.px.items():
        base = palette[ch]
        top_open = (x, y - 1) not in canvas.px
        left_open = (x - 1, y) not in canvas.px
        bot_open = (x, y + 1) not in canvas.px
        right_open = (x + 1, y) not in canvas.px
        if top_open or left_open:
            color = shade(base, "#ffffff", 0.42)
        elif bot_open or right_open:
            color = shade(base, "#000000", 0.30)
        else:
            color = base
        out.append((x, y, color))
    return out


def downscale(pixels: list[tuple[int, int, str]], factor: int) -> list[tuple[int, int, str]]:
    """Average factor×factor blocks (bevel-aware: keep darkest edge contrast)."""
    buckets: dict[tuple[int, int], list[str]] = {}
    for x, y, c in pixels:
        key = (x // factor, y // factor)
        buckets.setdefault(key, []).append(c)
    out = []
    for (bx, by), colors in buckets.items():
        rs = gs = bs = 0
        for c in colors:
            h = c.lstrip("#")
            r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
            rs += r; gs += g; bs += b
        n = len(colors)
        out.append((bx, by, f"#{rs // n:02x}{gs // n:02x}{bs // n:02x}"))
    return out


def run_merge(pixels: list[tuple[int, int, str]]) -> list[tuple[int, int, int, str]]:
    """Merge same-color horizontal neighbors into (x, y, w, color) runs."""
    by_row: dict[int, list[tuple[int, str]]] = {}
    for x, y, c in pixels:
        by_row.setdefault(y, []).append((x, c))
    runs = []
    for y in sorted(by_row):
        row = sorted(by_row[y])
        x0, c0 = row[0]
        w = 1
        for x, c in row[1:]:
            if x == x0 + w and c == c0:
                w += 1
            else:
                runs.append((x0, y, w, c0))
                x0, c0, w = x, c, 1
        runs.append((x0, y, w, c0))
    return runs


# ── Wordmark + mark from extracted font grids ──────────────────────────
def load_type() -> tuple[dict, int]:
    data = json.loads(EXTRACTED.read_text())
    return data["glyphs"], 7  # baseline row in grid space

def wordmark_grid() -> tuple[list[tuple[int, int]], int, int, int]:
    """(pixels, width, height, cursor_x) — PS2P 'bytescape' + block cursor."""
    glyphs, B = load_type()
    pixels = []
    x = 0
    for ch in "bytescape":
        g = glyphs[ch]
        rows = g["rows"]
        top = B - g["y0"] - len(rows)
        for gy, row in enumerate(rows):
            for gx, c in enumerate(row):
                if c == "#":
                    pixels.append((x + gx, top + gy))
        x += int(round(g["advance"]))
    text_w = x - 1
    cx = text_w + 2
    for dy in range(1, 8):
        for dx in range(3):
            pixels.append((cx + dx, dy))
    return pixels, cx + 3, 9, cx

def mark_grid() -> tuple[list[tuple[int, int]], int, int]:
    glyphs, _ = load_type()
    rows = glyphs["b"]["rows"]
    pixels = []
    for gy, row in enumerate(rows):
        for gx, c in enumerate(row):
            if c == "#":
                pixels.append((gx, gy))
    return pixels, len(rows[0]), len(rows)

def star_pixels(cx: int, cy: int, size: int) -> list[tuple[int, int]]:
    """4-point sparkle centered at (cx, cy); size = arm length from center."""
    pts = set()
    for i in range(-size, size + 1):
        t = max(0, abs(i) - (size - 2))
        half = max(0, 1 - t)
        pts.add((cx + i, cy))
        pts.add((cx, cy + i))
        if half:
            pts.add((cx + i, cy - 1))
            pts.add((cx + i, cy + 1))
            pts.add((cx - 1, cy + i))
            pts.add((cx + 1, cy + i))
    return sorted(pts)


# ── Emitters ───────────────────────────────────────────────────────────
def write(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)
    print(f"  wrote {path.relative_to(ROOT)}")

def svg_doc(w: int, h: int, body: str, title: str) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" '
        f'width="{w}" height="{h}" shape-rendering="crispEdges" role="img" aria-label="{title}">\n'
        f"  <title>{title}</title>\n  {body}\n</svg>\n"
    )

def runs_svg(runs: list[tuple[int, int, int, str]], cell: int = 1) -> str:
    return "\n    ".join(
        f'<rect x="{x * cell}" y="{y * cell}" width="{w * cell}" height="{cell}" fill="{c}"/>'
        for x, y, w, c in runs
    )

MARK_UID = 0
def emit_mark_svgs() -> None:
    mp, mw, mh = mark_grid()
    runs = run_merge([(x, y, "#ffffff") for x, y in mp])
    dark = shade(LUNA_DARK, "#000000", 0.25)
    body = (
        '<defs><linearGradient id="bsTile" x1="0" y1="0" x2="0" y2="1">\n'
        f'      <stop offset="0" stop-color="{LUNA}"/><stop offset="1" stop-color="{LUNA_DARK}"/>\n'
        '    </linearGradient></defs>\n'
        '    <rect x="0" y="0" width="48" height="48" rx="10" fill="url(#bsTile)"/>\n'
        '    <rect x="1" y="1" width="46" height="46" rx="9" fill="none" stroke="#ffffff" stroke-opacity="0.35"/>'
    )
    # beveled b: white with luna-dark bottom/right edge
    gx0 = (48 - mw * 4) // 2
    gy0 = (48 - mh * 4) // 2
    glyph = []
    pset = set(mp)
    for x, y in mp:
        top_open = (x, y - 1) not in pset
        left_open = (x - 1, y) not in pset
        bot_open = (x, y + 1) not in pset
        right_open = (x + 1, y) not in pset
        edge = (bot_open or right_open) and not (top_open or left_open)
        glyph.append((x, y, dark if edge else "#ffffff"))
    gruns = run_merge(glyph)
    body += f'\n    <g transform="translate({gx0},{gy0})">\n    ' + runs_svg(gruns, 4) + "\n    </g>"
    write(BRAND / "logo-mark.svg", svg_doc(48, 48, body, "Bytescape mark"))
    write(BRAND / "favicon.svg", svg_doc(48, 48, body, "Bytescape"))
    # mono mark (currentColor, flat)
    mono = runs_svg(run_merge([(x, y, "currentColor") for x, y in mp]), 1)
    write(BRAND / "logo-mark-mono.svg", svg_doc(mw, mh, mono, "Bytescape mark (mono)"))

def emit_wordmark_svgs() -> None:
    px, w, h, cx = wordmark_grid()
    runs = run_merge([(x, y, "currentColor") for x, y in px])
    body = runs_svg(runs, 1)
    write(BRAND / "wordmark-mono.svg", svg_doc(w, h, body, "bytescape wordmark (mono)"))
    letters = [(x, y, GREEN) for x, y in px if x < cx]
    lr = runs_svg(run_merge(letters), 1)
    cursor = (
        f'<rect x="{cx}" y="1" width="3" height="7" fill="{GREEN}" class="brand-caret">'
        f'<animate attributeName="opacity" values="1;1;0;0" dur="1.06s" repeatCount="indefinite"/></rect>'
    )
    write(BRAND / "wordmark-animated.svg", svg_doc(w, h, lr + "\n    " + cursor, "bytescape wordmark (blinking)"))
    # MySpace treatment: white text, hard pink + cyan shadows, sparkles
    shadow2 = runs_svg(run_merge([(x + 4, y + 2, CYAN) for x, y in px]), 1)
    shadow1 = runs_svg(run_merge([(x + 2, y + 2, PINK) for x, y in px]), 1)
    fg = runs_svg(run_merge([(x, y, WHITE) for x, y in px]), 1)
    stars = runs_svg(run_merge(
        [(x, y, AMBER) for x, y in star_pixels(2, -3, 3) if -4 <= y]
    ), 1)
    write(
        BRAND / "wordmark-myspace.svg",
        svg_doc(w + 6, h + 4, shadow2 + "\n    " + shadow1 + "\n    " + fg, "bytescape wordmark (myspace)"),
    )
    white = runs_svg(run_merge([(x, y, WHITE) for x, y in px]), 1)
    write(BRAND / "wordmark.svg", svg_doc(w, h, white, "bytescape wordmark"))
    # lockups: colored tile + white wordmark
    tile = '<rect x="0" y="0" width="48" height="48" rx="10" fill="url(#bsTile)"/>'
    mp2, mw2, mh2 = mark_grid()
    dark2 = shade(LUNA_DARK, "#000000", 0.25)
    pset2 = set(mp2)
    glyph2 = []
    for x, y in mp2:
        top_open = (x, y - 1) not in pset2
        left_open = (x - 1, y) not in pset2
        bot_open = (x, y + 1) not in pset2
        right_open = (x + 1, y) not in pset2
        edge = (bot_open or right_open) and not (top_open or left_open)
        glyph2.append((x, y, dark2 if edge else "#ffffff"))
    gr2 = runs_svg(run_merge(glyph2), 4)
    defs = (
        '<defs><linearGradient id="bsTile" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{LUNA}"/><stop offset="1" stop-color="{LUNA_DARK}"/>'
        "</linearGradient></defs>"
    )
    scale = 2
    lw = 48 + 12 + w * scale
    lh = 48
    lock_body = (
        defs + "\n    " + tile
        + f'\n    <g transform="translate({(48 - mw2 * 4) // 2},{(48 - mh2 * 4) // 2})">{gr2}</g>'
        + f'\n    <g transform="translate(60,{(48 - h * scale) // 2})">{runs_svg(run_merge([(x, y, WHITE) for x, y in px]), scale)}</g>'
    )
    write(BRAND / "lockup.svg", svg_doc(lw, lh, lock_body, "Bytescape lockup"))
    sw = max(48, w * scale)
    sh = 48 + 10 + h * scale
    stack_body = (
        defs + "\n    " + f'<g transform="translate({(sw - 48) // 2},0)">{tile}</g>'
        + f'\n    <g transform="translate({(sw - 48) // 2 + (48 - mw2 * 4) // 2},{(48 - mh2 * 4) // 2})">{gr2}</g>'
        + f'\n    <g transform="translate({(sw - w * scale) // 2},{58})">{runs_svg(run_merge([(x, y, WHITE) for x, y in px]), scale)}</g>'
    )
    write(BRAND / "lockup-stacked.svg", svg_doc(sw, sh, stack_body, "Bytescape lockup (stacked)"))

def emit_icon_svgs() -> None:
    for name, fn in ICONS.items():
        c = fn()
        c.validate(name)
        px = bevel_pixels(c, PAL)
        runs = run_merge(px)
        write(ICONS_DIR / f"{name.lower()}.svg", svg_doc(32, 32, runs_svg(runs, 1), f"Bytescape {name}"))
        sm = run_merge(downscale(px, 2))
        write(ICONS_DIR / f"{name.lower()}-sm.svg", svg_doc(16, 16, runs_svg(sm, 1), f"Bytescape {name} (small)"))


# ── Raster (PNG/GIF) ───────────────────────────────────────────────────
def emit_raster() -> None:
    from PIL import Image, ImageDraw

    def rgba(hexs: str, a: int = 255) -> tuple:
        h = hexs.lstrip("#")
        return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)

    mp, mw, mh = mark_grid()

    def draw_mark_tile(size: int, path: Path) -> None:
        im = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        r = size // 5
        # vertical luna gradient inside rounded rect
        top, bot = rgba(LUNA), rgba(LUNA_DARK)
        mask = Image.new("L", (size, size), 0)
        ImageDraw.Draw(mask).rounded_rectangle([0, 0, size - 1, size - 1], radius=r, fill=255)
        grad = Image.new("RGBA", (size, size))
        gd = ImageDraw.Draw(grad)
        for yy in range(size):
            t = yy / max(1, size - 1)
            col = tuple(round(top[i] + (bot[i] - top[i]) * t) for i in range(4))
            gd.rectangle([0, yy, size, yy], fill=col)
        im.paste(grad, (0, 0), mask)
        d.rounded_rectangle([1, 1, size - 2, size - 2], radius=r, outline=(255, 255, 255, 90))
        cell = max(1, round(size * 0.78 / mw))
        off = (size - cell * mw) // 2
        pset = set(mp)
        for x, y in mp:
            top_open = (x, y - 1) not in pset
            left_open = (x - 1, y) not in pset
            bot_open = (x, y + 1) not in pset
            right_open = (x + 1, y) not in pset
            edge = (bot_open or right_open) and not (top_open or left_open)
            col = rgba(shade(LUNA_DARK, "#000000", 0.25)) if edge else (255, 255, 255, 255)
            d.rectangle([off + x * cell, off + y * cell,
                         off + x * cell + cell - 1, off + y * cell + cell - 1], fill=col)
        im.save(path)
        print(f"  wrote {path.relative_to(ROOT)}")

    for size in (16, 32, 180):
        name = {16: "favicon-16.png", 32: "favicon-32.png", 180: "apple-touch-icon.png"}[size]
        draw_mark_tile(size, BRAND / name)

    # ── 88×31 badges (MySpace glitter) ──
    px, w, h, cx = wordmark_grid()

    def badge_frame(blink: bool, line2: str | None, flavor: str, top_line: str | None = None) -> Image.Image:
        im = Image.new("RGBA", (88, 31))
        d = ImageDraw.Draw(im)
        # gradient bg
        c1, c2 = (rgba(VIOLET), rgba(PINK)) if flavor == "vp" else (rgba(LUNA), rgba(VIOLET))
        for xx in range(88):
            t = xx / 87
            col = tuple(round(c1[i] + (c2[i] - c1[i]) * t) for i in range(4))
            d.rectangle([xx, 0, xx, 30], fill=col)
        d.rectangle([0, 0, 87, 30], outline=(255, 255, 255, 220))
        y0 = 14 if top_line else (4 if line2 else 10)

        def draw_text(x: int, y: int, text: str) -> None:
            cx2 = x
            for ch in text:
                g = TYPE_GLYPHS.get(ch)
                if g:
                    for gy, row in enumerate(g):
                        for gx, cc in enumerate(row):
                            if cc == "#":
                                d.rectangle([cx2 + gx, y + gy, cx2 + gx, y + gy], fill=(255, 255, 255, 255))
                cx2 += 8

        def draw_word(x_off: int, y_off: int, color):
            for x, y in px:
                if x >= cx:
                    continue
                d.rectangle([x_off + x, y_off + y, x_off + x, y_off + y], fill=color)

        # hard drop shadows then white text
        draw_word(7, y0 + 2, rgba("#7a2ea8"))
        draw_word(5, y0 + 2, rgba("#c2185b"))
        draw_word(3, y0, (255, 255, 255, 255))
        if blink:
            d.rectangle([3 + cx, y0 + 1, 3 + cx + 2, y0 + 7], fill=(255, 255, 255, 255))
        # sparkles
        for sx, sy in ((82, 6), (4, 24), (83, 25)):
            for dx, dy in star_pixels(0, 0, 2):
                xx, yy = sx + dx, sy + dy
                if 1 <= xx <= 86 and 1 <= yy <= 29:
                    d.rectangle([xx, yy, xx, yy], fill=rgba(AMBER))
        if top_line:
            draw_text((88 - len(top_line) * 8) // 2 + 1, 3, top_line)
        if line2:
            draw_text((88 - len(line2) * 8) // 2 + 1, 20, line2)
        return im

    f1 = badge_frame(True, "open web", "vp")
    f2 = badge_frame(False, "open web", "vp")
    f1.save(BRAND / "badge-88x31.gif", save_all=True, append_images=[f2], duration=533, loop=0, disposal=2)
    f1.save(BRAND / "badge-88x31.png")
    g1 = badge_frame(True, None, "bv", top_line="made with")
    g2 = badge_frame(False, None, "bv", top_line="made with")
    g1.save(BRAND / "badge-88x31-made-with.gif", save_all=True, append_images=[g2], duration=533, loop=0, disposal=2)
    g1.save(BRAND / "badge-88x31-made-with.png")
    print("  wrote badges (gif + png)")

# glyph rows for badge sub-lines (from extracted type)
TYPE_GLYPHS: dict[str, list[str]] = {}


# ── TS data for the app ────────────────────────────────────────────────
def emit_ts() -> None:
    wp, ww, wh, wcx = wordmark_grid()
    mp, mw, mh = mark_grid()
    icon_blocks = []
    for name, fn in ICONS.items():
        px = bevel_pixels(fn(), PAL)
        sm = downscale(px, 2)
        entries = []
        for x, y, w, color in run_merge(sm):
            entries.append(f"[{x},{y},{w},\"{color}\"]")
        icon_blocks.append(f'  "{name}": [\n    {", ".join(entries)}\n  ]')
    icon_full = []
    for name, fn in ICONS.items():
        px = bevel_pixels(fn(), PAL)
        entries = [f"[{x},{y},{w},\"{color}\"]" for x, y, w, color in run_merge(px)]
        icon_full.append(f'  "{name}": [\n    {", ".join(entries)}\n  ]')
    wm_entries = [f"[{x},{y},{w}]" for x, y, w, _c in run_merge([(x, y, "c") for x, y in wp])]
    mk_entries = [f"[{x},{y},{w}]" for x, y, w, _c in run_merge([(x, y, "c") for x, y in mp])]
    ts = f"""\
// AUTO-GENERATED by scripts/brandkit.py — DO NOT EDIT BY HAND.
// Brand pixel data: PS2P-derived wordmark/mark + XP-beveled module icons.
// Runs are [x, y, w] (wordmark/mark) or [x, y, w, color] (icons).

export const WORDMARK = {{
  width: {ww},
  height: {wh},
  cursorX: {wcx},
  runs: [{", ".join(wm_entries)}] as ReadonlyArray<readonly [number, number, number]>,
}} as const;

export const MARK_B = {{
  width: {mw},
  height: {mh},
  runs: [{", ".join(mk_entries)}] as ReadonlyArray<readonly [number, number, number]>,
}} as const;

export const MODULE_ICONS: Record<string, ReadonlyArray<readonly [number, number, number, string]>> = {{
{",\n".join(icon_blocks)},
}};

export const MODULE_ICONS_FULL: Record<string, ReadonlyArray<readonly [number, number, number, string]>> = {{
{",\n".join(icon_full)},
}};
"""
    GEN_TS.parent.mkdir(parents=True, exist_ok=True)
    GEN_TS.write_text(ts)
    print(f"  wrote {GEN_TS.relative_to(ROOT)}")


# ── Contact sheet ──────────────────────────────────────────────────────
def render_contact_sheet(path: Path) -> None:
    from PIL import Image, ImageDraw

    def rgba(hexs: str, a: int = 255) -> tuple:
        h = hexs.lstrip("#")
        return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)

    W, H = 1180, 900
    im = Image.new("RGBA", (W, H), rgba("#181820"))
    d = ImageDraw.Draw(im)

    # marks
    for i, size in enumerate((256, 64, 32, 16)):
        tile = Image.open(BRAND / {256: "logo-mark.svg", 64: "favicon-32.png", 32: "favicon-32.png", 16: "favicon-16.png"}[size]) if False else None
        # render via PIL renderer
        tmp = BRAND / "_tmp_mark.png"
        _render_mark_png(size, tmp)
        t = Image.open(tmp).convert("RGBA")
        im.paste(t, (24 + i * 280, 30), t)
        d.text((24 + i * 280, 30 + size + 8), f"mark {size}px", fill=(255, 255, 255, 255))

    # wordmarks
    wp, ww, wh, wcx = wordmark_grid()

    def draw_word(img_draw, x0, y0, cell, color, shadows=None):
        def put(px, py, col):
            img_draw.rectangle([x0 + px * cell, y0 + py * cell,
                                x0 + px * cell + cell - 1, y0 + py * cell + cell - 1], fill=col)
        if shadows:
            for dx, dy, sc in shadows:
                for x, y in wp:
                    put(x + dx, y + dy, sc)
        for x, y in wp:
            put(x, y, color)

    draw_word(d, 24, 340, 4, rgba(GREEN))
    d.text((24, 340 + wh * 4 + 10), "wordmark mono (terminal green)", fill=(255, 255, 255, 255))
    draw_word(d, 24, 440, 4, (255, 255, 255, 255), shadows=[(1, 1, rgba(PINK)), (2, 1, rgba(CYAN))])
    d.text((24, 440 + wh * 4 + 10), "wordmark myspace (glitter shadows)", fill=(255, 255, 255, 255))

    # icons at 64 / 32 / 16
    x = 24
    y = 560
    for name, fn in ICONS.items():
        px = bevel_pixels(fn(), PAL)
        # draw at 64 and small
        for k, (scale, tag) in enumerate(((2, 64), (1, 32))):
            for dx, dy, color in px:
                s = scale
                d.rectangle([x + k * 72 + dx * s, y + dy * s,
                             x + k * 72 + dx * s + s - 1, y + dy * s + s - 1], fill=rgba(color))
        sm = downscale(px, 2)
        for dx, dy, color in sm:
            d.rectangle([x + 148 + dx, y + dy, x + 148 + dx, y + dy], fill=rgba(color))
        d.text((x, y + 72), name, fill=(255, 255, 255, 255))
        x += 180
        if x > W - 160:
            x = 24
            y += 110

    # badges
    bx = 24
    for gif in ("badge-88x31.png", "badge-88x31-made-with.png"):
        p = BRAND / gif
        if p.exists():
            b = Image.open(p).convert("RGBA").resize((88 * 2, 31 * 2), Image.NEAREST)
            im.paste(b, (bx, H - 90), b)
            bx += 200

    im.save(path)
    print(f"  contact sheet → {path}")


def _render_mark_png(size: int, path: Path) -> None:
    from PIL import Image, ImageDraw
    mp, mw, mh = mark_grid()
    im = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    r = max(1, size // 5)
    top, bot = (int(LUNA[1:3], 16), int(LUNA[3:5], 16), int(LUNA[5:7], 16), 255), \
               (int(LUNA_DARK[1:3], 16), int(LUNA_DARK[3:5], 16), int(LUNA_DARK[5:7], 16), 255)
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, size - 1, size - 1], radius=r, fill=255)
    grad = Image.new("RGBA", (size, size))
    gd = ImageDraw.Draw(grad)
    for yy in range(size):
        t = yy / max(1, size - 1)
        col = tuple(round(top[i] + (bot[i] - top[i]) * t) for i in range(4))
        gd.rectangle([0, yy, size, yy], fill=col)
    im.paste(grad, (0, 0), mask)
    d.rounded_rectangle([1, 1, size - 2, size - 2], radius=r, outline=(255, 255, 255, 90))
    cell = max(1, round(size * 0.78 / mw))
    off = (size - cell * mw) // 2
    pset = set(mp)
    for x, y in mp:
        top_open = (x, y - 1) not in pset
        left_open = (x - 1, y) not in pset
        bot_open = (x, y + 1) not in pset
        right_open = (x + 1, y) not in pset
        edge = (bot_open or right_open) and not (top_open or left_open)
        col = (78, 132, 224, 255) if edge else (255, 255, 255, 255)
        d.rectangle([off + x * cell, off + y * cell,
                     off + x * cell + cell - 1, off + y * cell + cell - 1], fill=col)
    im.save(path)


def main() -> None:
    glyphs, _ = load_type()
    for ch, g in glyphs.items():
        TYPE_GLYPHS[ch] = g["rows"]
    print("── emitting assets ──")
    emit_mark_svgs()
    emit_wordmark_svgs()
    emit_icon_svgs()
    emit_raster()
    emit_ts()
    render_contact_sheet(Path("/tmp/brand-preview.png"))
    print("done.")


if __name__ == "__main__":
    main()
