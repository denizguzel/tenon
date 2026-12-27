"""Writes a real multi-layer, multi-frame, tagged `.aseprite` pixel-art file (32x32,
8 frames, 3 layers: Tower, Beam, Sparks; 2 tags: Idle [0..3], Pulse [4..7]) for the
`lighthouse` demo repository.

Version 1 uses a cool teal beacon pulse; version 2 changes the beacon to warm amber-gold
with brighter sparkle bursts and a red-striped tower roof.

    python aseprite.py OUT.aseprite 1|2
"""
import struct
import sys
import zlib

out, version = sys.argv[1], int(sys.argv[2])
W, H = 32, 32
FRAMES = 8


def make_chunk(kind, payload):
    return struct.pack("<IH", 6 + len(payload), kind) + payload


def ase_str(text):
    raw = text.encode("utf-8")
    return struct.pack("<H", len(raw)) + raw


def layer_chunk(name, visible=True, opacity=255):
    flags = 1 if visible else 0
    payload = struct.pack("<HHHHHHB3x", flags, 0, 0, 0, 0, 0, opacity) + ase_str(name)
    return make_chunk(0x2004, payload)


def cel_chunk(layer_idx, rgba_bytes, x=0, y=0, w=W, h=H, opacity=255):
    compressed = zlib.compress(rgba_bytes)
    payload = struct.pack("<HhhBHh5xHH", layer_idx, x, y, opacity, 2, 0, w, h) + compressed
    return make_chunk(0x2005, payload)


def linked_cel_chunk(layer_idx, target_frame):
    payload = struct.pack("<HhhBHh5xH", layer_idx, 0, 0, 255, 1, 0, target_frame)
    return make_chunk(0x2005, payload)


def tags_chunk(tags):
    payload = struct.pack("<H8x", len(tags))
    for name, f0, f1 in tags:
        payload += struct.pack("<HHBH6x3Bx", f0, f1, 0, 0, 0, 0, 0) + ase_str(name)
    return make_chunk(0x2018, payload)


def blank():
    return bytearray(W * H * 4)


def put(buf, x, y, color):
    if 0 <= x < W and 0 <= y < H:
        i = (y * W + x) * 4
        buf[i : i + 4] = bytes(color)


def rect(buf, x0, y0, w, h, color):
    for y in range(y0, y0 + h):
        for x in range(x0, x0 + w):
            put(buf, x, y, color)


# Layer 0: Pixel lighthouse tower (linked across all frames).
tower = blank()
OUT = (18, 22, 36, 255)
ROCK = (46, 54, 72, 255)
ROCK_HI = (70, 82, 106, 255)
WALL = (232, 236, 242, 255)
WALL_SH = (182, 190, 206, 255)
STRIPE = (64, 134, 198, 255) if version == 1 else (214, 68, 66, 255)
ROOF = (44, 96, 152, 255) if version == 1 else (196, 52, 54, 255)
WATER = (26, 62, 108, 255)

# Water + rock base.
rect(tower, 2, 27, 28, 3, WATER)
rect(tower, 7, 24, 18, 4, OUT)
rect(tower, 8, 25, 16, 2, ROCK)
rect(tower, 10, 24, 12, 1, ROCK_HI)
# Tower body.
rect(tower, 12, 12, 8, 13, OUT)
rect(tower, 13, 13, 6, 11, WALL)
rect(tower, 17, 13, 2, 11, WALL_SH)
# Stripes.
rect(tower, 13, 16, 6, 2, STRIPE)
rect(tower, 13, 20, 6, 2, STRIPE)
# Lantern room.
rect(tower, 11, 8, 10, 5, OUT)
rect(tower, 12, 9, 8, 3, (40, 48, 66, 255))
# Roof.
rect(tower, 11, 7, 10, 2, OUT)
rect(tower, 12, 6, 8, 2, ROOF)
rect(tower, 14, 4, 4, 2, ROOF)
put(tower, 15, 3, OUT)
put(tower, 16, 3, OUT)

# Layer 1 & 2: Animated rotating beam + twinkling sparks.
CORE = (146, 248, 236, 255) if version == 1 else (255, 246, 178, 255)
MID = (72, 214, 198, 180) if version == 1 else (255, 194, 76, 200)
SOFT = (54, 176, 178, 95) if version == 1 else (246, 134, 52, 110)

frames_data = []
for f in range(FRAMES):
    beam = blank()
    sparks = blank()
    pulse = f >= 4
    # Lamp core inside lantern room.
    rect(beam, 14, 9, 4, 3, CORE if pulse else MID)
    if pulse:
        rect(beam, 13, 9, 6, 3, MID)
        rect(beam, 14, 9, 4, 3, CORE)

    # Sweeping light cones left/right.
    spread = [2, 4, 7, 4, 8, 11, 11, 7][f]
    for dx in range(1, spread + 1):
        half_h = 1 + dx // 3
        color = MID if dx <= spread // 2 else SOFT
        for dy in range(-half_h, half_h + 1):
            put(beam, 19 + dx, 10 + dy, color)
            put(beam, 12 - dx, 10 + dy, color)

    # Twinkling stars / beacon sparks.
    star_coords = [
        (4 + (f % 3), 4),
        (26 - (f % 2), 5),
        (6, 14 + (f % 2)),
        (25, 15 - (f % 2)),
    ]
    for idx, (sx, sy) in enumerate(star_coords):
        if (f + idx) % 2 == 0:
            put(sparks, sx, sy, CORE if version == 2 else MID)
            if version == 2 and pulse:
                put(sparks, sx + 1, sy, SOFT)
                put(sparks, sx - 1, sy, SOFT)
                put(sparks, sx, sy + 1, SOFT)
                put(sparks, sx, sy - 1, SOFT)

    chunks = []
    if f == 0:
        chunks.append(layer_chunk("Tower"))
        chunks.append(layer_chunk("Beam"))
        chunks.append(layer_chunk("Sparks"))
        chunks.append(tags_chunk([("Idle", 0, 3), ("Pulse", 4, 7)]))
        chunks.append(cel_chunk(0, bytes(tower)))
    else:
        chunks.append(linked_cel_chunk(0, 0))
    chunks.append(cel_chunk(1, bytes(beam)))
    chunks.append(cel_chunk(2, bytes(sparks)))

    duration = 140 if f < 4 else 90
    raw = b"".join(chunks)
    frame_hdr = struct.pack("<IHHH2xI", 16 + len(raw), 0xF1FA, len(chunks), duration, len(chunks))
    frames_data.append(frame_hdr + raw)

body = b"".join(frames_data)
header = bytearray(128)
struct.pack_into("<IHHHHHIH", header, 0, 128 + len(body), 0xA5E0, FRAMES, W, H, 32, 1, 110)
with open(out, "wb") as fp:
    fp.write(header)
    fp.write(body)
