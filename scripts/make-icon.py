#!/usr/bin/env python3
"""Draws Tenon's app icon (crates/tenon/assets/tenon.ico; with `--iconset DIR`, the PNGs of
the macOS icon, crates/tenon/assets/tenon.icns; with `--dev`, crates/tenon/assets/
tenon-dev.ico, the icon of development builds) without third-party packages.

Two rounded cards in the accent teal, a bright one at the top left and a deep one at the
bottom right, overlap diagonally: the two worlds Tenon joins. Where they overlap, a white
square is set into a dark seat: the tenon seen head-on, pinning both cards together, and
at the same time a square commit node like the ones in the history graph. There is no
background tile; the pair of cards is the silhouette. Edges sit on the 16 and 32 pixel
grids so the small sizes stay crisp. Shapes are drawn at a high resolution and
box-filtered down to each icon size.

The development icon has an amber tag with "DEV" along its bottom, in the color of the
line on top of a development window. The smallest sizes get it from pixel letters.
"""
import struct
import sys
import zlib

BRIGHT = ((0x56, 0xDB, 0xC8), (0x27, 0xA4, 0x93))  # top left card, top to bottom
DEEP = ((0x16, 0x8C, 0x7F), (0x0A, 0x5B, 0x52))  # bottom right card, top to bottom
SEAT = (0x0A, 0x40, 0x3A)  # the overlap around the node
NODE = (0xFF, 0xFF, 0xFF)
SIZES = [256, 64, 48, 32, 24, 16]
SUPER = 1024

CARD = 0.6875  # side of a card; the overlap is 2 * CARD - 1
RADIUS = 0.18
NODE_BOX = (0.40625, 0.59375)
NODE_RADIUS = 0.04

# The development build's tag: the dark theme's warning color and the text on it.
TAG = (0xD9, 0xB1, 0x5C)
TAG_TEXT = (0x16, 0x17, 0x1A)
TAG_TOP = 0.655
TAG_GAP = 0.035  # cleared around the tag, so it stands apart from the cards
TAG_RADIUS = 0.09
LETTER_TOP, LETTER_BOTTOM = 0.72, 0.935
LETTER_WIDTH, LETTER_GAP, STROKE = 0.20, 0.07, 0.06
# The sizes Windows asks for between 100% and 250% scaling.
DEV_SIZES = [256, 64, 48, 40, 36, 32, 30, 24, 20, 16]
# Below 30 pixels: size to (tag height, letters).
PIXEL_LETTERS = {
    24: (9, ("11110 11111 10001", "10001 10000 10001", "10001 10000 10001", "10001 11110 10001",
             "10001 10000 01010", "10001 10000 01010", "11110 11111 00100")),
    20: (7, ("110 111 101", "101 100 101", "101 110 101", "101 100 101", "110 111 010")),
    16: (7, ("110 111 101", "101 100 101", "101 110 101", "101 100 101", "110 111 010")),
}


def rounded_rect(x, y, x0, y0, x1, y1, r):
    if not (x0 <= x <= x1 and y0 <= y <= y1):
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def mix(pair, t):
    t = min(max(t, 0.0), 1.0)
    return tuple(round(a + (b - a) * t) for a, b in zip(*pair)) + (255,)


def pixel(u, v):
    """RGBA of the master drawing at unit coordinates (u, v)."""
    lo, hi = NODE_BOX
    if rounded_rect(u, v, lo, lo, hi, hi, NODE_RADIUS):
        return NODE + (255,)
    first = rounded_rect(u, v, 0.0, 0.0, CARD, CARD, RADIUS)
    second = rounded_rect(u, v, 1.0 - CARD, 1.0 - CARD, 1.0, 1.0, RADIUS)
    if first and second:
        return SEAT + (255,)
    if first:
        return mix(BRIGHT, v / CARD)
    if second:
        return mix(DEEP, (v - (1.0 - CARD)) / CARD)
    return (0, 0, 0, 0)


def letter(index, x, y):
    """Whether (x, y), from the top left of the letter, is on the D, E or V."""
    w, h, s = LETTER_WIDTH, LETTER_BOTTOM - LETTER_TOP, STROKE
    if not (0 <= x <= w and 0 <= y <= h):
        return False
    if index == 0:
        # Square on the left, round on the right.
        outer = x <= w / 2 or rounded_rect(x, y, 0, 0, w, h, w / 2)
        inner = s <= x <= w - s and s <= y <= h - s
        inner = inner and (x <= w / 2 or rounded_rect(x, y, 0, s, w - s, h - s, w / 2 - s))
        return outer and not inner
    if index == 1:
        return x <= s or y <= s or y >= h - s or abs(y - h / 2) <= s / 2
    # The arms meet at the bottom center; a slanted stroke is wider across.
    slanted = s * 1.1
    edge = (w - slanted) / 2 * y / h
    return edge <= x <= edge + slanted or edge <= w - x <= edge + slanted


def dev_pixel(u, v):
    """`pixel` with the development tag."""
    if v < TAG_TOP - TAG_GAP:
        return pixel(u, v)
    if not rounded_rect(u, v, 0.0, TAG_TOP, 1.0, 1.0, TAG_RADIUS):
        return (0, 0, 0, 0)
    left = (1.0 - 3 * LETTER_WIDTH - 2 * LETTER_GAP) / 2
    for index in range(3):
        if letter(index, u - left - index * (LETTER_WIDTH + LETTER_GAP), v - LETTER_TOP):
            return TAG_TEXT + (255,)
    return TAG + (255,)


def pixel_tag(rows, height, letters):
    """Draws the tag over the finished pixels of a small icon."""
    size = len(rows)
    top = size - height
    rows[top - 1] = [(0, 0, 0, 0)] * size
    for y in range(top, size):
        rows[y] = [TAG + (255,)] * size
        if y in (top, size - 1):
            rows[y][0] = rows[y][-1] = (0, 0, 0, 0)
    left = (size - len(letters[0])) // 2
    for y, line in enumerate(letters):
        for x, mark in enumerate(line):
            if mark == "1":
                rows[top + 1 + y][left + x] = TAG_TEXT + (255,)
    return rows


def dev_icon():
    plain, tagged = master(), master(draw=dev_pixel)
    images = []
    for size in DEV_SIZES:
        if size in PIXEL_LETTERS:
            rows = pixel_tag(downsample(plain, size), *PIXEL_LETTERS[size])
        else:
            rows = downsample(tagged, size)
        images.append((size, png(rows)))
    return images


def master(pad=0.0, draw=pixel):
    """The drawing at SUPER pixels, inset by `pad` (a fraction of the side) on each edge."""
    rows = []
    scale = 1.0 - 2 * pad
    for j in range(SUPER):
        v = ((j + 0.5) / SUPER - pad) / scale
        rows.append([draw(((i + 0.5) / SUPER - pad) / scale, v) for i in range(SUPER)])
    return rows


def downsample(rows, size):
    step = SUPER // size if SUPER % size == 0 else None
    out = []
    for j in range(size):
        y0, y1 = j * SUPER // size, (j + 1) * SUPER // size
        line = []
        for i in range(size):
            x0, x1 = i * SUPER // size, (i + 1) * SUPER // size
            acc = [0, 0, 0, 0]
            n = 0
            for y in range(y0, y1):
                row = rows[y]
                for x in range(x0, x1):
                    r, g, b, a = row[x]
                    # Premultiply so transparent corners do not darken the edge.
                    acc[0] += r * a
                    acc[1] += g * a
                    acc[2] += b * a
                    acc[3] += a
                    n += 1
            alpha = acc[3] / n
            if acc[3]:
                line.append(tuple(round(c / acc[3]) for c in acc[:3]) + (round(alpha),))
            else:
                line.append((0, 0, 0, 0))
        out.append(line)
    del step
    return out


def png(pixels):
    size = len(pixels)
    raw = b"".join(b"\0" + bytes(c for px in row for c in px) for row in pixels)

    def chunk(kind, data):
        return (
            struct.pack(">I", len(data))
            + kind
            + data
            + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
        )

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def ico(images):
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = b""
    for size, data in images:
        dim = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    return header + entries + b"".join(data for _, data in images)


# macOS: the drawing fills Apple's 824 of 1024 pixel icon grid, so it sits as large as
# other apps' icons in the Dock and Finder.
MAC_PAD = 100 / 1024
MAC_SIZES = [16, 32, 64, 128, 256, 512, 1024]


def iconset(out_dir):
    """Writes an `.iconset` folder for `iconutil -c icns` (scripts/build-macos.sh)."""
    import os

    os.makedirs(out_dir, exist_ok=True)
    rows = master(MAC_PAD)
    images = {size: png(downsample(rows, size)) for size in MAC_SIZES}
    for size in MAC_SIZES[:-1]:
        with open(os.path.join(out_dir, f"icon_{size}x{size}.png"), "wb") as f:
            f.write(images[size])
        with open(os.path.join(out_dir, f"icon_{size}x{size}@2x.png"), "wb") as f:
            f.write(images[size * 2])


def main():
    if len(sys.argv) > 2 and sys.argv[1] == "--iconset":
        iconset(sys.argv[2])
        return
    if sys.argv[1:2] == ["--dev"]:
        out = sys.argv[2] if len(sys.argv) > 2 else "crates/tenon/assets/tenon-dev.ico"
        with open(out, "wb") as f:
            f.write(ico(dev_icon()))
        return
    out = sys.argv[1] if len(sys.argv) > 1 else "crates/tenon/assets/tenon.ico"
    rows = master()
    images = [(size, png(downsample(rows, size))) for size in SIZES]
    with open(out, "wb") as f:
        f.write(ico(images))
    with open(out.replace(".ico", ".png"), "wb") as f:
        f.write(images[0][1])


if __name__ == "__main__":
    main()
