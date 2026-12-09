#!/usr/bin/env python3
"""Draws Tenon's app icon (crates/tenon/assets/tenon.ico) without third-party packages.

A rounded square in the accent color with two white pieces joined by a mortise and tenon.
Shapes are drawn at a high resolution and box-filtered down to each icon size.
"""
import struct
import sys
import zlib

ACCENT = (0x2F, 0x6B, 0xDE)
SIZES = [256, 64, 48, 32, 24, 16]
SUPER = 1024


def rounded_rect(x, y, x0, y0, x1, y1, r):
    if not (x0 <= x <= x1 and y0 <= y <= y1):
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def inside(x, y, x0, y0, x1, y1):
    return x0 <= x < x1 and y0 <= y < y1


def pixel(u, v):
    """RGBA of the master drawing at unit coordinates (u, v)."""
    if not rounded_rect(u, v, 0.0, 0.0, 1.0, 1.0, 0.22):
        return (0, 0, 0, 0)
    # Mortise piece: a block with a slot cut into its right side.
    mortise = inside(u, v, 0.17, 0.27, 0.49, 0.73) and not inside(u, v, 0.37, 0.41, 0.49, 0.59)
    # Tenon piece: a block with a tongue reaching into the slot.
    tenon = inside(u, v, 0.53, 0.27, 0.83, 0.73) or inside(u, v, 0.41, 0.45, 0.53, 0.55)
    if mortise or tenon:
        return (255, 255, 255, 255)
    return ACCENT + (255,)


def master():
    rows = []
    for j in range(SUPER):
        v = (j + 0.5) / SUPER
        rows.append([pixel((i + 0.5) / SUPER, v) for i in range(SUPER)])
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


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "crates/tenon/assets/tenon.ico"
    rows = master()
    images = [(size, png(downsample(rows, size))) for size in SIZES]
    with open(out, "wb") as f:
        f.write(ico(images))
    with open(out.replace(".ico", ".png"), "wb") as f:
        f.write(images[0][1])


if __name__ == "__main__":
    main()
