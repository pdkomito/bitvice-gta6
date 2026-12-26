"""The formats the mod keeps its figures in: QOI without the header, and the keys in pairs."""
import numpy as np
from PIL import Image


def pack_figure(im):
    """The QOI format, without the header."""
    d = np.asarray(im.convert("RGBA")).reshape(-1, 4).tolist()
    out, seen, before, run = bytearray(), [[0] * 4] * 64, [0, 0, 0, 255], 0
    for i, c in enumerate(d):
        if c[3] == 0:
            c = [0, 0, 0, 0]
        if c == before:
            run += 1
            if run == 62 or i == len(d) - 1:
                out.append(0xC0 | run - 1)
                run = 0
            continue
        if run:
            out.append(0xC0 | run - 1)
            run = 0
        h = (c[0] * 3 + c[1] * 5 + c[2] * 7 + c[3] * 11) % 64
        if seen[h] == c:
            out.append(h)
        else:
            seen[h] = c
            r, g, b = ((c[k] - before[k] + 128) % 256 - 128 for k in range(3))
            if c[3] != before[3]:
                out += bytes([0xFF, *c])
            elif all(-2 <= v <= 1 for v in (r, g, b)):
                out.append(0x40 | r + 2 << 4 | g + 2 << 2 | b + 2)
            elif -32 <= g <= 31 and -8 <= r - g <= 7 and -8 <= b - g <= 7:
                out += bytes([0x80 | g + 32, r - g + 8 << 4 | b - g + 8])
            else:
                out += bytes([0xFE, *c[:3]])
        before = c
    return bytes(out)


def tile_photo(im):
    """The photos of the shop tiles keep the color already multiplied by the transparency; the painter wants it whole."""
    d = np.asarray(im.convert("RGBA")).astype(float)
    a = d[..., 3:] / 255
    d[..., :3] = np.where(a > 0, np.clip(d[..., :3] / np.maximum(a, 1 / 255), 0, 255), 0)
    return Image.fromarray((d + 0.5).astype("uint8"))


def trim(im):
    """Only the piece itself, with two spare pixels around it."""
    x0, y0, x1, y1 = im.getchannel("A").getbbox()
    return im.crop((max(x0 - 2, 0), max(y0 - 2, 0), min(x1 + 2, im.width), min(y1 + 2, im.height)))


def pack_pairs(data):
    """Pairs of (how many times, value)."""
    out, i = bytearray(), 0
    while i < len(data):
        n = 1
        while n < 255 and i + n < len(data) and data[i + n] == data[i]:
            n += 1
        out += bytes((n, data[i]))
        i += n
    return out
