"""Draws the lighthouse banner of the `lighthouse` demo repository: version 1 at night,
version 2 at dusk with the light on, so the image preview has a visible change.

    python banner.py OUT.png 1|2
"""
import random
import sys

from PIL import Image, ImageDraw, ImageFilter

out, version = sys.argv[1], int(sys.argv[2])
W, H = 1200, 630
top, bottom = ((14, 22, 48), (36, 60, 110)) if version == 1 else ((24, 16, 52), (214, 104, 72))
im = Image.new("RGB", (W, H))
px = im.load()
for y in range(H):
    t = (y / H) ** 1.4
    color = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
    for x in range(W):
        px[x, y] = color
d = ImageDraw.Draw(im, "RGBA")
random.seed(7)
for _ in range(90):
    x, y = random.randrange(W), random.randrange(int(H * 0.55))
    d.ellipse((x, y, x + 2, y + 2), fill=(255, 255, 255, random.randrange(60, 200)))
# The sea.
d.rectangle((0, 500, W, H), fill=(8, 14, 30, 255))
for i in range(6):
    d.line((0, 515 + i * 20, W, 515 + i * 20), fill=(255, 255, 255, 14), width=2)
# The rock and the tower.
cx = 380 if version == 1 else 420
d.polygon([(cx - 170, 505), (cx - 90, 440), (cx + 110, 432), (cx + 190, 505)], fill=(10, 12, 22, 255))
d.polygon([(cx - 34, 440), (cx - 22, 220), (cx + 22, 220), (cx + 34, 440)], fill=(236, 236, 240, 255))
for y0 in (270, 350):
    d.polygon([(cx - 25, y0), (cx + 25, y0), (cx + 28, y0 + 40), (cx - 28, y0 + 40)], fill=(200, 60, 60, 255))
d.rectangle((cx - 30, 196, cx + 30, 222), fill=(30, 30, 40, 255))
d.polygon([(cx - 26, 196), (cx, 160), (cx + 26, 196)], fill=(200, 60, 60, 255))
if version == 2:
    beam = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    b = ImageDraw.Draw(beam)
    b.polygon([(cx + 10, 209), (W, 60), (W, 330)], fill=(255, 226, 150, 120))
    b.polygon([(cx - 10, 209), (0, 120), (0, 300)], fill=(255, 226, 150, 60))
    beam = beam.filter(ImageFilter.GaussianBlur(10))
    im.paste(beam, (0, 0), beam)
    d = ImageDraw.Draw(im, "RGBA")
d.ellipse((cx - 14, 198, cx + 14, 222), fill=(255, 236, 170, 255))
im.save(out, optimize=True)
