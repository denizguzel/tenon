"""Draws a crisp pixel-art horizontal sprite sheet (16 frames of 32x32 -> 512x32) for the
`lighthouse` demo repository: a tiny pixel lighthouse keeper running with a lantern.

Version 1 has a cool slate-blue cloak; version 2 updates frames 4, 5, 10 and 11 with a
bright amber lantern flare and scarlet scarf accents so Grid, Animate and Difference modes
have clear, unmistakable pixel edits.

    python spritesheet.py OUT.png 1|2
"""
import sys

from PIL import Image

out, version = sys.argv[1], int(sys.argv[2])
FW, FH, FRAMES = 32, 32, 16
im = Image.new("RGBA", (FW * FRAMES, FH), (0, 0, 0, 0))
px = im.load()

OUTLINE = (18, 22, 34, 255)
SKIN = (242, 198, 160, 255)
SKIN_SHADE = (206, 152, 118, 255)
HAT = (232, 184, 62, 255)
HAT_SHADE = (184, 132, 34, 255)
CLOAK = (56, 118, 178, 255) if version == 1 else (48, 156, 128, 255)
CLOAK_DARK = (34, 74, 124, 255) if version == 1 else (28, 108, 88, 255)
SCARF = (120, 170, 214, 255) if version == 1 else (228, 76, 72, 255)
BOOT = (62, 46, 44, 255)
LANTERN_FRAME = (72, 82, 98, 255)
GLOW_CORE = (255, 246, 184, 255)
GLOW_MID = (255, 194, 72, 220)
GLOW_SOFT = (255, 156, 52, 110)
DUST = (180, 196, 216, 150)

FLARE_FRAMES = {4, 5, 10, 11}


def rect(ox, x0, y0, w, h, color):
    for y in range(y0, y0 + h):
        for x in range(x0, x0 + w):
            if 0 <= x < FW and 0 <= y < FH:
                px[ox + x, y] = color


def dot(ox, x, y, color):
    if 0 <= x < FW and 0 <= y < FH:
        px[ox + x, y] = color


for f in range(FRAMES):
    ox = f * FW
    phase = f % 8
    bob = 0 if phase in (0, 1, 4, 5) else -1
    stride = [(-3, 3), (-2, 2), (0, 0), (2, -2), (3, -3), (2, -2), (0, 0), (-2, 2)][phase]
    arm_swing = [1, 1, 0, -1, -1, -1, 0, 1][phase]
    cape_wave = [0, 1, 2, 1, 0, -1, 0, 1][phase]

    # Ground shadow.
    rect(ox, 10, 28, 12, 2, (12, 16, 26, 90))

    # Dust puff behind feet on stride peaks.
    if phase in (1, 5):
        dot(ox, 7, 27, DUST)
        dot(ox, 8, 26, DUST)
        dot(ox, 6, 26, (180, 196, 216, 80))

    # Back leg & boot.
    lx = 13 + stride[0]
    rect(ox, lx, 22 + bob, 3, 5, OUTLINE)
    rect(ox, lx + 1, 23 + bob, 2, 4, BOOT)

    # Flowing cloak tail behind character.
    rect(ox, 8 - cape_wave // 2, 15 + bob, 6, 8, OUTLINE)
    rect(ox, 9 - cape_wave // 2, 16 + bob, 4, 6, CLOAK_DARK)

    # Torso / raincoat.
    rect(ox, 11, 14 + bob, 10, 10, OUTLINE)
    rect(ox, 12, 15 + bob, 8, 8, CLOAK)
    rect(ox, 12, 20 + bob, 8, 3, CLOAK_DARK)

    # Front leg & boot.
    rx = 16 + stride[1]
    rect(ox, rx, 22 + bob, 3, 5, OUTLINE)
    rect(ox, rx, 23 + bob, 2, 4, BOOT)

    # Scarf (highlighted in version 2).
    rect(ox, 11, 14 + bob, 9, 2, SCARF)
    rect(ox, 7 - cape_wave // 2, 15 + bob, 4, 2, SCARF)

    # Head.
    rect(ox, 12, 7 + bob, 8, 7, OUTLINE)
    rect(ox, 13, 8 + bob, 6, 5, SKIN)
    rect(ox, 13, 12 + bob, 6, 1, SKIN_SHADE)
    # Eye looking right.
    dot(ox, 17, 10 + bob, OUTLINE)

    # Rain hat.
    rect(ox, 10, 6 + bob, 12, 2, OUTLINE)
    rect(ox, 11, 4 + bob, 9, 3, OUTLINE)
    rect(ox, 12, 5 + bob, 7, 2, HAT)
    rect(ox, 11, 7 + bob, 10, 1, HAT_SHADE)

    # Front arm holding lantern.
    ax = 20 + arm_swing
    ay = 16 + bob
    rect(ox, 18, ay, 4 + max(0, arm_swing), 3, OUTLINE)
    rect(ox, 19, ay + 1, 2 + max(0, arm_swing), 1, CLOAK)

    # Lantern.
    lx0 = ax + 2
    ly0 = ay + 1
    rect(ox, lx0, ly0, 4, 6, OUTLINE)
    rect(ox, lx0 + 1, ly0, 2, 1, LANTERN_FRAME)
    rect(ox, lx0 + 1, ly0 + 5, 2, 1, LANTERN_FRAME)
    rect(ox, lx0 + 1, ly0 + 1, 2, 4, GLOW_MID)
    dot(ox, lx0 + 1, ly0 + 2, GLOW_CORE)
    dot(ox, lx0 + 2, ly0 + 3, GLOW_CORE)

    # Warm glow halo; version 2 boosts flare on key frames for crisp diff visibility.
    flare = version == 2 and f in FLARE_FRAMES
    radius = 4 if flare else 2
    cx, cy = lx0 + 1, ly0 + 2
    for dy in range(-radius, radius + 1):
        for dx in range(-radius, radius + 1):
            dist = abs(dx) + abs(dy)
            if 2 <= dist <= radius:
                tx, ty = cx + dx, cy + dy
                if 0 <= tx < FW and 0 <= ty < FH and px[ox + tx, ty][3] == 0:
                    px[ox + tx, ty] = GLOW_MID if (flare and dist == 2) else GLOW_SOFT
    if flare:
        dot(ox, lx0 + 4, ly0 - 1, GLOW_CORE)
        dot(ox, lx0 + 5, ly0 + 2, GLOW_MID)
        dot(ox, lx0 + 2, ly0 - 2, GLOW_CORE)

im.save(out, optimize=True)
