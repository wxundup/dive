"""Makes the logo and the comparison picture of the README, as SVG with the letters of General Sans as outlines. Needs fonttools and brotli.

    python docs/media/brand.py
"""
from html import escape
from pathlib import Path

from fontTools.misc.transform import Transform
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ORANGE, INK, WHITE = "#ff5426", "#0b2630", "#ffffff"
MEDIA = Path(__file__).parent
FONTS = {w: TTFont(MEDIA.parents[1] / "ui" / "fonts" / f"general-sans-{w}.woff2") for w in (500, 600)}


def advance(text, size, weight):
    font = FONTS[weight]
    cmap, wide = font.getBestCmap(), font["hmtx"]
    return sum(wide[cmap[ord(c)]][0] for c in text) * size / font["head"].unitsPerEm


def outline(text, x, y, size, weight):
    """The path of a line that starts at x and stands on y."""
    font = FONTS[weight]
    cmap, glyphs, k = font.getBestCmap(), font.getGlyphSet(), size / font["head"].unitsPerEm
    pen = SVGPathPen(glyphs, ntos=lambda n: f"{n:.1f}".rstrip("0").rstrip("."))
    for c in text:
        glyphs[cmap[ord(c)]].draw(TransformPen(pen, Transform(k, 0, 0, -k, x, y)))
        x += glyphs[cmap[ord(c)]].width * k
    return pen.getCommands()


def lines(text, room, size, weight):
    out = [""]
    for word in text.split():
        longer = f"{out[-1]} {word}".strip()
        if advance(longer, size, weight) > room and out[-1]:
            out.append(word)
        else:
            out[-1] = longer
    return out


def logo(name, ink):
    """The word with the dot of Dive as the dot of its i."""
    size, base = 120, 104
    before = advance("D", size, 600)
    stem = advance("ı", size, 600)
    wide = advance("Dıve", size, 600)
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide:.0f} 116" role="img" aria-label="Dive"><path fill="{ink}" d="{outline("Dıve", 0, base, size, 600)}"/><circle cx="{before + stem / 2:.1f}" cy="20" r="13" fill="{ORANGE}"/></svg>\n'
    (MEDIA / f"{name}.svg").write_text(svg, encoding="utf-8")


NAMES = ["Dive", "OpenAI Skydive", "Freefall", "Opensky"]
ROWS = [
    ("It listens", ["For its name, or while you hold a key", "After a click or a shortcut", "While you hold a key, or live", "While its bar is open"]),
    ("Who hears you", ["Nobody but your computer", "OpenAI", "OpenAI, unless you change it", "Your computer, unless you change it"]),
    ("Works beside you", ["Up to four tasks at once, out of sight", "No, your mouse takes over", "In the app it works on", "Yes, until you type"]),
    ("Models", ["Claude, ChatGPT, OpenRouter, your own", "OpenAI", "Any, also on your computer", "Many, also on your computer"]),
    ("Price", ["Not on sale yet, runs on your plan or key", "From $100 a month", "Free, open source", "Free, open source"]),
]


def compare():
    wide, left, first, own, col = 1280, 44, 236, 300, 236
    top, head, row = 36, 92, 100
    high = top + head + row * len(ROWS) + 36
    at = lambda i: first + 28 if i == 0 else first + own + 32 + (i - 1) * col
    spoken = " ".join(f"{label}: " + ", ".join(f"{n}: {c}" for n, c in zip(NAMES, cells)) + "." for label, cells in ROWS)
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} {high}" role="img" aria-label="{escape(spoken)}"><rect width="{wide}" height="{high}" rx="20" fill="{INK}"/>']
    for n in range(len(ROWS)):
        y = top + head + n * row
        out.append(f'<path d="M{left} {y}H{wide - left}" stroke="{WHITE}" stroke-opacity=".16"/>')
    out.append(f'<rect x="{first}" y="{top - 12}" width="{own}" height="{high - 2 * top + 24}" rx="16" fill="{ORANGE}"/>')

    def put(text, x, middle, room, size, weight, fill, clear=1.0):
        rows = lines(text, room, size, weight)
        for i, line in enumerate(rows):
            y = middle + size * 0.35 + (i - (len(rows) - 1) / 2) * size * 1.25
            out.append(f'<path fill="{fill}"' + (f' fill-opacity="{clear}"' if clear < 1 else "") + f' d="{outline(line, x, y, size, weight)}"/>')

    for i, name in enumerate(NAMES):
        put(name, at(i), top + head / 2 - 4, 400, 34 if i == 0 else 25, 600, INK if i == 0 else WHITE)
    for n, (label, cells) in enumerate(ROWS):
        middle = top + head + (n + 0.5) * row
        put(label, left, middle, first - left - 20, 21, 600, WHITE)
        for i, cell in enumerate(cells):
            put(cell, at(i), middle, own - 52 if i == 0 else col - 30, 22 if i == 0 else 21, 600 if i == 0 else 500, INK if i == 0 else WHITE, 1 if i == 0 else 0.82)
    out.append("</svg>\n")
    (MEDIA / "compare.svg").write_text("".join(out), encoding="utf-8")


logo("logo-light", INK)
logo("logo-dark", WHITE)
compare()
