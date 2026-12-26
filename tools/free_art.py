"""Builds core/assets/ using only art that can be published: letters with a free license, icons and keys drawn here, and
the 3D photos rendered for the mod. Nothing here comes out of the game.

Letters (SIL Open Font License 1.1, texts in licenses/): Outfit, Barlow Condensed, Figtree, Passion One, Manrope, Sofia
Sans Condensed and Noto Sans JP, KR, SC and TC, all from Google Fonts.

Run it again after changing a translation in Korean, Japanese or Chinese: only the characters in use are packed.
Needs fonttools, numpy and pillow. Usage: python tools/free_art.py <folder with the .ttf files> [--letters]
"""
import math
import struct
import sys
from pathlib import Path

import numpy as np
from fontTools.pens.basePen import decomposeQuadraticSegment
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.subset import Options, Subsetter
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
from formats import pack_figure, pack_pairs, tile_photo, trim  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
EM = 20480
# In the order of `Face`, in core/src/letter.rs: file, weight, cap height relative to the size and horizontal squeeze.
FACES = [
    ("Outfit", 400, 0.7, 1.0),
    ("Outfit", 650, 0.7, 0.98),
    ("BarlowCondensed-SemiBold", None, 0.7, 0.95),
    ("BarlowCondensed-ExtraBold", None, 0.7, 1.0),
    ("Figtree", 450, 0.7, 1.0),
    ("Figtree", 700, 0.7, 0.98),
    ("PassionOne-Bold", None, 0.792, 0.84),
    ("BarlowCondensed-SemiBold", None, 0.7, 0.95),
]
PRICE, FIXED = 6, 7
LETTERS = [*map(chr, range(32, 127)), *map(chr, range(0xA0, 0x100)), *"ĄąĆćĘęŁłŃńŚśŹźŻżŒœŸ–—•…↑↓→←×✓₿“”„‘’‚‹›"]
CYRILLIC = [chr(c) for c in range(0x400, 0x460)] + ["№"]
# What the faces above lack, in the order of `spare`, in core/src/letter.rs. Each Asian language has its own two weights.
SPARE = [
    ("Manrope", 400, None),
    ("Manrope", 700, None),
    ("SofiaSansCondensed", 600, None),
    ("SofiaSansCondensed", 800, None),
    *((font, weight, lang) for font, lang in (("NotoSansJP", "ja"), ("NotoSansKR", "ko"), ("NotoSansTC", "zh-Hant"), ("NotoSansSC", "zh-Hans"))
      for weight in (400, 700)),
]


def steps_of(font, glyph):
    """The outline in steps M, L and Q, with y going up."""
    pen = DecomposingRecordingPen(font.getGlyphSet())
    font.getGlyphSet()[glyph].draw(pen)
    out = []
    for name, pts in pen.value:
        if name == "moveTo":
            out.append(("M", *pts[0]))
        elif name == "lineTo":
            out.append(("L", *pts[0]))
        elif name == "qCurveTo":
            if pts[-1] is None:  # an outline made only of points off the curve
                middle = tuple((a + b) / 2 for a, b in zip(pts[-2], pts[0]))
                out.append(("M", *middle))
                pts = [*pts[:-1], middle]
            out += [("Q", *c, *p) for c, p in decomposeQuadraticSegment(pts)]
        elif name == "curveTo":
            raise SystemExit("the font has cubic curves")
    return out


def polygon(*loops):
    return [(("M" if i == 0 else "L"), *p) for v in loops for i, p in enumerate(v)]


def signs(cap, thick):
    """The ones the fonts lack: arrows, times and check, as tall as a capital. Returns letter: (advance, steps)."""
    g, a = thick / 2, cap
    m = a * 0.5
    up = [(m, a), (m + a * 0.34, a * 0.62), (m + a * 0.34 - g, a * 0.62 - g * 1.2), (m + g, a * 0.76), (m + g, 0), (m - g, 0), (m - g, a * 0.76),
          (m - a * 0.34 + g, a * 0.62 - g * 1.2), (m - a * 0.34, a * 0.62)]
    turn = lambda f: [f(x - m, y - m) for x, y in up]
    d = {"↑": up, "↓": turn(lambda x, y: (m - x, m - y)), "→": turn(lambda x, y: (m + y, m - x)), "←": turn(lambda x, y: (m - y, m + x))}
    k = g * math.sqrt(2)
    d["✓"] = [(a * 0.02, a * 0.42), (a * 0.02 + k, a * 0.42 + k), (a * 0.32, a * 0.12 + 2 * k), (a * 0.88 - k, a * 0.72 + k), (a * 0.88, a * 0.72), (a * 0.32, a * 0.12)]
    return {c: (a * 1.0, polygon(p)) for c, p in d.items()}


def open_font(folder, file, weight, wanted):
    """The font with only the characters that matter, which makes the large ones quick to open."""
    f = TTFont(folder / f"{file}.ttf")
    cut = Subsetter(Options(layout_features=[], glyph_names=False, notdef_outline=False))
    cut.populate(unicodes=[ord(c) for c in wanted])
    cut.subset(f)
    return instantiateVariableFont(f, {"wght": weight}) if weight else f


def pack_face(found):
    """One face: three numbers and its letters. `found` has (letter, advance, steps)."""
    out = bytearray(struct.pack("<HHH", 0, 0, len(found)))
    for c, advance, steps in found:
        out += struct.pack("<HhH", ord(c), advance, len(steps))
        for t, n in steps:
            out += struct.pack(f"<B{len(n)}h", "MLQ".index(t), *n)
    return out


def scaled(steps, ex, ey, shift=0):
    return [(p[0], [round((v + shift) * ex) if k % 2 == 0 else round(-v * ey) for k, v in enumerate(p[1:])]) for p in steps]


def letters(folder):
    out = bytearray(struct.pack("<H", len(FACES)))
    ready = {}
    for i, (file, weight, height, squeeze) in enumerate(FACES):
        f = open_font(folder, file, weight, LETTERS)
        glyphs, widths = f.getBestCmap(), f["hmtx"]
        h = steps_of(f, glyphs[ord("H")])
        cap = max(p[-1] for p in h)
        ey = height * EM / cap
        ex = ey * squeeze
        sides = sorted({p[1] for p in h})
        extras = signs(cap, sides[1] - sides[0])
        digit = max(widths[glyphs[ord(c)]][0] for c in "0123456789")
        # The bitcoin: the B with the two small strokes above and below.
        b = steps_of(f, glyphs[ord("B")])
        xs = [p[1] for p in b]
        t, wide = (sides[1] - sides[0]) * 0.62, widths[glyphs[ord("B")]][0]
        for x in (min(xs) + (max(xs) - min(xs)) * 0.36, min(xs) + (max(xs) - min(xs)) * 0.64):
            for y0, y1 in ((cap - 1, cap * 1.17), (-cap * 0.17, 1)):
                b += polygon([(x - t / 2, y0), (x - t / 2, y1), (x + t / 2, y1), (x + t / 2, y0)])
        extras["₿"] = (wide, b)
        found = []
        for c in LETTERS:
            if ord(c) in glyphs and c != "₿":
                advance, steps = widths[glyphs[ord(c)]][0], steps_of(f, glyphs[ord(c)])
            elif c in extras:
                advance, steps = extras[c]
            elif c == "\xad" or i == PRICE:  # the soft hyphen; the price face only writes prices
                continue
            else:
                raise SystemExit(f"{file} does not have {c!r}")
            shift = 0
            if i == FIXED and c.isdigit() and c.isascii():
                shift, advance = (digit - advance) / 2, digit
            found.append((c, round(advance * ex), scaled(steps, ex, ey, shift)))
        out += pack_face(found)
        ready[i] = {c: (a, p) for c, a, p in found}
        print(f"{file} {weight or ''}: {len(found)} letters")
    return bytes(out), ready


def used_in(lang):
    """The characters of a language that no Latin face has: the ones in its translations and in the names of places."""
    texts = [l.split(" = ", 1)[1] for l in (ROOT / f"core/lang/{lang}.txt").read_text("utf8").splitlines() if " = " in l and l[0] != "#"]
    places = [l.split(" = ", 1)[1] for l in (ROOT / "tools/place_letters.txt").read_text("utf8").splitlines() if l.startswith(f"{lang} = ")]
    return sorted(set("".join(texts + places)) - set(LETTERS) - set(CYRILLIC))


def spare(folder):
    out = bytearray(struct.pack("<H", len(SPARE)))
    for file, weight, lang in SPARE:
        wanted = used_in(lang) if lang else CYRILLIC
        f = open_font(folder, file, weight, ["H", *wanted])
        glyphs, widths = f.getBestCmap(), f["hmtx"]
        ey = 0.7 * EM / max(p[-1] for p in steps_of(f, glyphs[ord("H")]))
        missing = [c for c in wanted if ord(c) not in glyphs]
        if missing:
            raise SystemExit(f"{file} does not have {''.join(missing)}")
        out += pack_face([(c, round(widths[glyphs[ord(c)]][0] * ey), scaled(steps_of(f, glyphs[ord(c)]), ey, ey)) for c in wanted])
        print(f"{file} {weight}: {len(wanted)} letters")
    return bytes(out)


V = 8  # the icons are painted eight times larger and then reduced


class Sheet:
    def __init__(self, side, base=64):
        self.side, self.k = side, side * V / base
        self.im = Image.new("L", (side * V, side * V), 0)
        self.d = ImageDraw.Draw(self.im)

    def e(self, *v):
        return [x * self.k for x in v]

    def poly(self, pts, color=255):
        self.d.polygon([tuple(self.e(*p)) for p in pts], fill=color)

    def rect(self, x0, y0, x1, y1, r=0, color=255):
        self.d.rounded_rectangle(self.e(x0, y0, x1, y1), self.k * r, fill=color)

    def ball(self, x, y, r, color=255):
        self.d.ellipse(self.e(x - r, y - r, x + r, y + r), fill=color)

    def stroke(self, pts, g, color=255):
        self.d.line([tuple(self.e(*p)) for p in pts], fill=color, width=round(g * self.k), joint="curve")
        for p in (pts[0], pts[-1]):
            self.ball(*p, g / 2, color)

    def write(self, glyphs, text, cx, top, tall, color=255, wide=None):
        """Text centered at cx, with this cap height; squeezed if it goes past `wide`."""
        cap = max(-p[1][-1] for p in glyphs["H"][1])
        k = tall / cap
        w = sum(glyphs[c][0] for c in text) * k
        kx = k * min(1, (wide or w) / w)
        x, base = cx - w / k * kx / 2, top + tall
        total = np.zeros((self.im.height, self.im.width), np.int16)
        for c in text:
            advance, steps = glyphs[c]
            loops = []
            for t, n in steps:
                p = (x + n[-2] * kx, base + n[-1] * k)
                if t == "M":
                    loops.append([p])
                elif t == "L":
                    loops[-1].append(p)
                else:
                    a, q = loops[-1][-1], (x + n[0] * kx, base + n[1] * k)
                    loops[-1] += [tuple((1 - u) ** 2 * a[j] + 2 * u * (1 - u) * q[j] + u * u * p[j] for j in (0, 1)) for u in (0.25, 0.5, 0.75, 1)]
            for v in loops:
                m = Image.new("L", self.im.size, 0)
                ImageDraw.Draw(m).polygon([tuple(self.e(*p)) for p in v], fill=1)
                area = sum(v[i - 1][0] * v[i][1] - v[i][0] * v[i - 1][1] for i in range(len(v)))
                total += np.asarray(m).astype(np.int16) * (1 if area > 0 else -1)
            x += advance * kx
        self.im.paste(color, (0, 0), Image.fromarray(((total != 0) * 255).astype("uint8")))

    def finish(self, outline=0.0, dark=(17, 17, 17)):
        """White where it was painted; `outline` puts the dark edge around it, measured on the same base as the drawing."""
        a = np.asarray(self.im).astype(float) / 255
        full = a
        if outline:
            r = outline * self.k
            y, x = np.mgrid[-int(r):int(r) + 1, -int(r):int(r) + 1]
            full = a.copy()
            for i, j in [(i, j) for i, j in zip(y.ravel(), x.ravel()) if r - 1.6 < math.hypot(i, j) <= r]:
                full = np.maximum(full, np.roll(a, (i, j), (0, 1)))
        reduce = lambda m: m.reshape(self.side, V, self.side, V).mean((1, 3))
        alpha, light = reduce(full), reduce(a)
        part = np.where(alpha > 0, light / np.maximum(alpha, 1e-6), 1)[..., None]
        color = np.array(dark) * (1 - part) + 255 * part
        return Image.fromarray(np.dstack([color, alpha * 255]).round().astype("uint8"), "RGBA")


def icons(glyphs):
    """The fourteen drawings of the screens, at the size core/src/painting.rs uses them."""
    f = {}

    def new(name, side=64, outline=0.0, dark=(17, 17, 17)):
        def paint(drawing):
            t = Sheet(side)
            drawing(t)
            f[name] = t.finish(outline, dark)
        return paint

    def padlock(t, solid):
        t.stroke([(23, 32), (23, 22)], 4.6)
        t.stroke([(41, 32), (41, 22)], 4.6)
        t.d.arc(t.e(20.7, 10.7, 43.3, 33.3), 180, 360, fill=255, width=round(4.6 * t.k))
        t.rect(13, 29, 51, 56, 4)
        if not solid:
            t.rect(17, 33, 47, 52, 1.5, 0)
        t.ball(32, 40.5, 3.4, 0 if solid else 255)
        t.rect(30.4, 41, 33.6, 48.5, 1, 0 if solid else 255)

    def wallet(t):
        t.rect(6, 13, 58, 53, 7)
        t.rect(12, 19, 52, 22.5, 1.7, 0)
        t.rect(40, 28, 58, 43, 5, 0)
        t.rect(43, 30.5, 58, 40.5, 4)
        t.ball(48.5, 35.5, 2.3, 0)

    def phone(t):
        # The money in the phone: a handset with the dollar sign.
        t.rect(16, 4, 48, 60, 6)
        t.rect(20, 11, 44, 51, 1.5, 0)
        t.rect(27, 6.4, 37, 8.6, 1, 0)
        t.ball(32, 55.4, 2.2, 0)
        t.write(glyphs[3], "$", 32, 19.5, 23)

    new("back")(lambda t: t.stroke([(41, 11), (21, 32), (41, 53)], 8.5))
    new("padlock")(lambda t: padlock(t, False))
    new("goes_up", 32)(lambda t: (t.stroke([(32, 12), (32, 53)], 6), t.stroke([(18, 27), (32, 12), (46, 27)], 6)))
    new("goes_down", 32)(lambda t: (t.stroke([(32, 11), (32, 52)], 6), t.stroke([(18, 37), (32, 52), (46, 37)], 6)))
    new("price_buckme", 128, 2.6, (34, 34, 44))(phone)
    new("price_wallet", 128, 2.6, (34, 34, 44))(wallet)
    new("buckme")(phone)
    new("wallet")(wallet)
    new("owned", 64, 3.2)(lambda t: t.stroke([(14, 34), (26, 46), (50, 20)], 6.6))
    new("done", 64, 3.0)(lambda t: (t.ball(32, 32, 28), t.stroke([(18, 34), (28, 44), (47, 22)], 6.4, 0)))
    new("locked", 64, 3.2)(lambda t: padlock(t, True))
    new("no_money", 64, 3.2)(lambda t: t.write(glyphs[3], "$", 32, 14, 36))
    new("arrow", 64, 3.2)(lambda t: t.stroke([(25, 13), (43, 32), (25, 51)], 7.5))
    # The background of the app: a purple that is born at the top left and fades downwards.
    y, x = np.mgrid[0:512, 0:256].astype(float)
    glow = np.exp(-(((x - 45) / 190) ** 2 + ((y - 40) / 210) ** 2)) + 0.32 * np.exp(-(((x - 200) / 160) ** 2 + ((y - 190) / 190) ** 2))
    grain = np.random.default_rng(6).random((512, 256, 1)) - 0.5
    color = np.array([10, 5, 17]) + np.array([82, 20, 104]) * np.clip(glow, 0, 1)[..., None] + grain
    f["background"] = Image.fromarray(np.dstack([np.clip(color + 0.5, 0, 255), np.full((512, 256), 255)]).astype("uint8"), "RGBA")
    return f


# The Windows number of each key and what is written on it.
NAMES = {
    0x1B: "ESC", 0x09: "TAB", 0x14: "CAPS\nLOCK", 0xA0: "SHIFT", 0xA1: "SHIFT", 0xA2: "CTRL", 0xA3: "CTRL", 0xA4: "ALT", 0xA5: "ALT", 0x20: "SPACE",
    0x0D: "ENTER", 0x08: "BACK\nSPACE", 0x2D: "INS", 0x2E: "DEL", 0x24: "HOME", 0x23: "END", 0x21: "PAGE\nUP", 0x22: "PAGE\nDOWN", 0x13: "PAUSE",
    0xBC: ",", 0xBE: ".", 0xBF: "/", 0xBA: ";", 0xDE: "'", 0xBD: "-", 0xBB: "=", 0xDB: "[", 0xDD: "]", 0xDC: "\\", 0xC0: "~",
    0x6B: "NUM\n+", 0x6D: "NUM\n-", 0x6A: "NUM\n×", 0x6F: "NUM\n/", 0x6E: "NUM\n.",
    **{0x41 + i: chr(0x41 + i) for i in range(26)}, **{0x30 + i: str(i) for i in range(10)}, **{0x70 + i: f"F{i + 1}" for i in range(12)},
    **{0x60 + i: f"NUM\n{i}" for i in range(10)},
}
ARROWS = {0x26: 0, 0x27: 90, 0x28: 180, 0x25: 270}
MOUSE = {0x01: "left", 0x02: "right", 0x04: "middle", 0x05: "side1", 0x06: "side2"}


def key(number, glyphs):
    def body(t):
        if number not in MOUSE:
            return t.rect(3, 3, 61, 61, 8)
        t.rect(14, 4, 50, 60, 17)
        if MOUSE[number].startswith("side"):
            y = 29 if MOUSE[number] == "side2" else 41
            t.rect(3, y, 11, y + 10, 2.5)

    t = Sheet(64)
    body(t)
    if number in MOUSE:
        which = MOUSE[number]
        t.rect(30.6, 4, 33.4, 26, 0, 0)
        t.rect(14, 25, 50, 27.6, 0, 0)
        if which in ("left", "right"):
            m = Sheet(64)
            m.rect(17, 7, 47, 57, 14)
            m.d.rectangle(m.e(0, 23, 64, 64), fill=0)
            m.d.rectangle(m.e(*((28.6, 0, 64, 64) if which == "left" else (0, 0, 35.4, 64))), fill=0)
            t.im.paste(0, (0, 0), m.im)
        t.rect(28, 10, 36, 22, 4, 0)
        t.rect(29.8, 11.8, 34.2, 20.2, 2.2, 0 if which == "middle" else 255)
    elif number in ARROWS:
        g = math.radians(ARROWS[number])
        turn = lambda pts: [(32 + (x - 32) * math.cos(g) - (y - 32) * math.sin(g), 32 + (x - 32) * math.sin(g) + (y - 32) * math.cos(g)) for x, y in pts]
        t.poly(turn([(32, 16), (46, 32), (37, 32), (37, 48), (27, 48), (27, 32), (18, 32)]), 0)
    else:
        lines = NAMES[number].split("\n")
        tall = 26 if len(lines[0]) == 1 else 22 if len(lines[0]) == 2 else 18 if len(lines) == 1 else 15.5
        top = 32 - (tall * len(lines) + 5 * (len(lines) - 1)) / 2
        for i, l in enumerate(lines):
            t.write(glyphs[3] if len(l) > 1 or len(lines) > 1 else glyphs[1], l, 32, top + i * (tall + 5), tall, 0, 48)
    # Black ink on white: the transparency is that of the key, and the gray says where the writing is.
    shape = Sheet(64)
    body(shape)
    a, alpha = (np.asarray(s.im).astype(float).reshape(64, V, 64, V).mean((1, 3)) for s in (t, shape))
    gray = np.where(alpha > 0, 17 + (249 - 17) * a / np.maximum(alpha, 1e-6), 249)
    return np.clip(gray, 0, 255).round().astype("uint8"), alpha.round().astype("uint8")


def main():
    folder, assets = Path(sys.argv[1]), ROOT / "core/assets"
    b, glyphs = letters(folder)
    (assets / "letters.bin").write_bytes(b)
    s = spare(folder)
    (assets / "spare.bin").write_bytes(s)
    print(f"letters {len(b) // 1024} KB, spare {len(s) // 1024} KB")
    if "--letters" in sys.argv:
        return
    pieces = [*(f"card{i}" for i in range(4)), "rig"]
    figures = {n: trim(Image.open(ROOT / f"art/{n}.png").convert("RGBA")) for n in pieces}
    figures |= {f"{n}_tile": tile_photo(Image.open(ROOT / f"art/{n}_tile.png")) for n in pieces}
    figures |= icons(glyphs)
    out = bytearray(struct.pack("<H", len(figures)))
    for name, im in figures.items():
        q = pack_figure(im)
        out += bytes([len(name)]) + name.encode() + struct.pack("<HHI", *im.size, len(q)) + q
    (assets / "figures.bin").write_bytes(out)
    numbers = [*NAMES, *ARROWS, *MOUSE]
    k = bytearray(struct.pack("<H", len(numbers)))
    for n in numbers:
        gray, alpha = key(n, glyphs)
        z = pack_pairs(gray.tobytes() + alpha.tobytes())
        k += struct.pack("<BH", n, len(z)) + z
    (assets / "keys.bin").write_bytes(k)
    print(f"figures {len(out) // 1024} KB, {len(numbers)} keys in {len(k) // 1024} KB")


if __name__ == "__main__":
    main()
