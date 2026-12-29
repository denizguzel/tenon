#!/usr/bin/env python3
"""Draws Tenon's Delta app icon without third-party packages:
  - default: crates/tenon/assets/tenon.ico and crates/tenon/assets/tenon.png
  - --dev [OUT]: crates/tenon/assets/tenon-dev.ico (development builds, with amber DEV tag)
  - --icns [OUT]: crates/tenon/assets/tenon.icns (macOS app icon bundle on teal squircle tile)
  - --iconset DIR: macOS .iconset PNG folder for `iconutil -c icns`

The mark is Tenon's canonical Handcut Delta silhouette (viewBox 0 0 64 64): an equilateral
triangle split by a 4-unit 60-degree kerf into a primary piece and an accent piece.
Shapes are rasterized at SUPER resolution and premultiplied box-filtered down to each
target size so edges stay crisp at every DPI.
"""
import math
import os
import struct
import sys
import zlib

# Canonical Handcut Delta palette (matches handcut-sh/brand products/tenon).
PRIMARY = (0x1C, 0xA3, 0x94)       # #1ca394 teal (transparent mark)
ACCENT = (0x7F, 0xDC, 0xCF)        # #7fdccf mint
TILE_TOP = (0x13, 0x8B, 0x7F)      # #138b7f macOS tile top
TILE_BOTTOM = (0x0B, 0x5E, 0x55)   # #0b5e55 macOS tile bottom
TILE_PRIMARY = (0xF3, 0xF3, 0xEF)  # #f3f3ef primary Delta piece on teal tile
SIZES = [256, 64, 48, 40, 32, 24, 20, 16]
SUPER = 1024

SQRT3 = math.sqrt(3.0)
COS30 = SQRT3 / 2.0
# Analytical Delta bounds in the canonical 64x64 coordinate space.
TRI_TOP = 9.0
TRI_BOTTOM = 53.0
TRI_CENTER_X = 32.0
TRI_HEIGHT = TRI_BOTTOM - TRI_TOP
TRI_WIDTH = 2.0 * TRI_HEIGHT / SQRT3
TRI_MID_Y = (TRI_TOP + TRI_BOTTOM) / 2.0
# Windows/Linux unboxed app icons fill 98% of the canvas width (~85% height) so the
# bare triangle matches neighboring taskbar icons in optical weight.
APP_MARK_WIDTH = 0.98
KERF_MAIN_MAX = 46.215
KERF_ACCENT_MIN = 50.222

# Development build badge: the dark theme's warning color and the text on it.
TAG = (0xD9, 0xB1, 0x5C)
TAG_TEXT = (0x16, 0x17, 0x1A)
TAG_TOP = 0.655
TAG_RADIUS = 0.09
# Vertical span reserved for the unclipped Delta mark above the DEV tag.
DEV_MARK_TOP = 0.03
DEV_MARK_BOTTOM = 0.59
LETTER_TOP, LETTER_BOTTOM = 0.72, 0.935
LETTER_WIDTH, LETTER_GAP, STROKE = 0.20, 0.07, 0.06
# Sizes Windows requests between 100% and 250% scaling.
DEV_SIZES = [256, 64, 48, 40, 36, 32, 30, 24, 20, 16]
# Below 30 pixels: size to (tag height, pixel letters).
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


def mix(a, b, t):
    t = min(max(t, 0.0), 1.0)
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def delta_piece(u, v):
    """Returns 1 for the primary Delta piece, 2 for the accent piece, or 0 outside."""
    ux = u * 64.0
    uy = v * 64.0
    if not (TRI_TOP <= uy <= TRI_BOTTOM):
        return 0
    if abs(ux - TRI_CENTER_X) > (uy - TRI_TOP) / SQRT3:
        return 0
    s = COS30 * ux + 0.5 * uy
    if s <= KERF_MAIN_MAX:
        return 1
    if s >= KERF_ACCENT_MIN:
        return 2
    return 0


def pixel(u, v):
    """RGBA of the canonical transparent Delta mark at unit coordinates (u, v)."""
    piece = delta_piece(u, v)
    if piece == 1:
        return PRIMARY + (255,)
    if piece == 2:
        return ACCENT + (255,)
    return (0, 0, 0, 0)


def app_pixel(u, v):
    """RGBA of the framed transparent Delta app icon at unit coordinates (u, v)."""
    scale = (TRI_WIDTH / 64.0) / APP_MARK_WIDTH
    mu = (u - 0.5) * scale + 0.5
    mv = (v - 0.5) * scale + (TRI_MID_Y / 64.0)
    return pixel(mu, mv)


# macOS: rounded-square teal tile matching Apple's 824/1024 icon grid (100/1024 inset,
# 185/1024 corner radius) and handcut-sh/brand tenon-tile-512.png, with a 78%-scaled Delta.
MAC_PAD = 100 / 1024
MAC_RADIUS = 185 / 1024
MAC_MARK_SCALE = 0.78


def mac_pixel(u, v):
    """RGBA of the macOS squircle tile icon at unit coordinates (u, v)."""
    lo, hi = MAC_PAD, 1.0 - MAC_PAD
    if not rounded_rect(u, v, lo, lo, hi, hi, MAC_RADIUS):
        return (0, 0, 0, 0)
    tile_size = hi - lo
    span = tile_size * MAC_MARK_SCALE
    mu = (u - 0.5) / span + 0.5
    mv = (v - 0.5) / span + 0.5
    piece = delta_piece(mu, mv)
    if piece == 1:
        return TILE_PRIMARY + (255,)
    if piece == 2:
        return ACCENT + (255,)
    return mix(TILE_TOP, TILE_BOTTOM, (v - lo) / tile_size) + (255,)


def letter(index, x, y):
    """Whether (x, y), from the top left of the letter, is on D, E or V."""
    w, h, s = LETTER_WIDTH, LETTER_BOTTOM - LETTER_TOP, STROKE
    if not (0 <= x <= w and 0 <= y <= h):
        return False
    if index == 0:
        outer = x <= w / 2 or rounded_rect(x, y, 0, 0, w, h, w / 2)
        inner = s <= x <= w - s and s <= y <= h - s
        inner = inner and (x <= w / 2 or rounded_rect(x, y, 0, s, w - s, h - s, w / 2 - s))
        return outer and not inner
    if index == 1:
        return x <= s or y <= s or y >= h - s or abs(y - h / 2) <= s / 2
    slanted = s * 1.1
    edge = (w - slanted) / 2 * y / h
    return edge <= x <= edge + slanted or edge <= w - x <= edge + slanted


def dev_mark_pixel(u, v):
    """The full Delta mark scaled to sit cleanly above the DEV badge without clipping."""
    tri_h = (TRI_BOTTOM - TRI_TOP) / 64.0
    scale = (DEV_MARK_BOTTOM - DEV_MARK_TOP) / tri_h
    mu = (u - 0.5) / scale + 0.5
    mv = (v - DEV_MARK_TOP) / scale + (TRI_TOP / 64.0)
    return pixel(mu, mv)


def dev_pixel(u, v):
    """Unclipped Delta mark above the amber DEV badge."""
    if v < TAG_TOP:
        return dev_mark_pixel(u, v)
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
    mark_only, tagged = master(draw=dev_mark_pixel), master(draw=dev_pixel)
    images = []
    for size in DEV_SIZES:
        if size in PIXEL_LETTERS:
            rows = pixel_tag(downsample(mark_only, size), *PIXEL_LETTERS[size])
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
                    # Premultiply so transparent corners do not darken edges.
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


MAC_SIZES = [16, 32, 64, 128, 256, 512, 1024]
# Modern PNG-encoded ICNS chunk types supported by macOS 10.7+ (Tenon targets macOS 11+).
ICNS_CHUNKS = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"icp6", 64),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic09", 512),
    (b"ic10", 1024),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic13", 256),
    (b"ic14", 512),
]


def icns(images):
    body = b"".join(
        tag + struct.pack(">I", 8 + len(images[size])) + images[size]
        for tag, size in ICNS_CHUNKS
    )
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def mac_images():
    rows = master(draw=mac_pixel)
    return {size: png(downsample(rows, size)) for size in MAC_SIZES}


def iconset(out_dir):
    """Writes an `.iconset` folder for `iconutil -c icns` (scripts/build-macos.sh)."""
    os.makedirs(out_dir, exist_ok=True)
    images = mac_images()
    for size in MAC_SIZES[:-1]:
        with open(os.path.join(out_dir, f"icon_{size}x{size}.png"), "wb") as f:
            f.write(images[size])
        with open(os.path.join(out_dir, f"icon_{size}x{size}@2x.png"), "wb") as f:
            f.write(images[size * 2])


def main():
    if len(sys.argv) > 2 and sys.argv[1] == "--iconset":
        iconset(sys.argv[2])
        return
    if sys.argv[1:2] == ["--icns"]:
        out = sys.argv[2] if len(sys.argv) > 2 else "crates/tenon/assets/tenon.icns"
        with open(out, "wb") as f:
            f.write(icns(mac_images()))
        return
    if sys.argv[1:2] == ["--dev"]:
        out = sys.argv[2] if len(sys.argv) > 2 else "crates/tenon/assets/tenon-dev.ico"
        with open(out, "wb") as f:
            f.write(ico(dev_icon()))
        return
    out = sys.argv[1] if len(sys.argv) > 1 else "crates/tenon/assets/tenon.ico"
    rows = master(draw=app_pixel)
    images = [(size, png(downsample(rows, size))) for size in SIZES]
    with open(out, "wb") as f:
        f.write(ico(images))
    with open(out.replace(".ico", ".png"), "wb") as f:
        f.write(images[0][1])


if __name__ == "__main__":
    main()
