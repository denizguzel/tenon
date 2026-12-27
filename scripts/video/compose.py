"""Turns a recorded scene (timeline.json and the window's screenshots, from scenes.py)
into video frames: the window on a dark gradient stage, a virtual camera with eased
zooms, a drawn cursor with click ripples, highlight rings, a terminal card, captions and
an optional end card. The last half second fades into the first frame, so a looping
video has no seam.

    python3 compose.py SCENE_DIR FRAMES_DIR [--only N,N,...] [--fps 30]

Needs Pillow (uv run --with pillow python compose.py ...) and the Segoe UI and Consolas
fonts, from /mnt/c/Windows/Fonts or TENON_VIDEO_FONTS.
"""
import json
import math
import os
import sys
from functools import lru_cache
from multiprocessing import Pool

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = os.environ.get("TENON_VIDEO_FONTS", "/mnt/c/Windows/Fonts")
LOGO = os.path.join(HERE, "..", "..", "crates", "tenon", "assets", "tenon.png")
W, H = 1920, 1080
SW, SH = 1920, 1026                      # the window's screenshot (load_timeline)
WW = 1680                                # the window's width on the stage
K = WW / SW                              # screenshot px -> stage px
WX, WY = 120, 70                         # the window's place on the stage
RADIUS = 14
TEAL = (60, 194, 176)
LOOP = 0.5

SCENE = None   # the scene directory
TL = None      # its timeline


def load_timeline(scene):
    global SCENE, TL, SW, SH, K
    SCENE = scene
    with open(os.path.join(scene, "timeline.json")) as f:
        TL = json.load(f)
    with Image.open(os.path.join(scene, TL["states"][0][1] + ".png")) as first:
        SW, SH = first.size
    K = WW / SW


# ---------------------------------------------------------------- helpers

def ease(x):
    x = min(max(x, 0.0), 1.0)
    return 4 * x ** 3 if x < 0.5 else 1 - (-2 * x + 2) ** 3 / 2


def ease_out(x):
    x = min(max(x, 0.0), 1.0)
    return 1 - (1 - x) ** 3


def stage(u, v):
    return WX + u * K, WY + v * K


def cam_point(target):
    """A camera target from the timeline (screenshot px and zoom, or None for the whole
    stage) as stage coordinates and zoom."""
    if target is None:
        return W / 2, H / 2, 1.0
    x, y = stage(target[0], target[1])
    return x, y, target[2]


def camera(t):
    keys = [(t0, cam_point(c)) for t0, c in TL["camera"]]
    if t >= keys[-1][0]:
        return clamp_camera(*keys[-1][1])
    for (t0, a), (t1, b) in zip(keys, keys[1:]):
        if t0 <= t <= t1:
            k = ease((t - t0) / (t1 - t0)) if t1 > t0 else 1
            z = math.exp(math.log(a[2]) + (math.log(b[2]) - math.log(a[2])) * k)
            return clamp_camera(a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, z)
    return clamp_camera(*keys[0][1])


def clamp_camera(x, y, z):
    hw, hh = W / 2 / z, H / 2 / z
    return min(max(x, hw), W - hw), min(max(y, hh), H - hh), z


def to_out(sx, sy, cam_):
    cx, cy, z = cam_
    return (sx - cx) * z + W / 2, (sy - cy) * z + H / 2


def src_to_out(u, v, cam_):
    return to_out(*stage(u, v), cam_)


@lru_cache(maxsize=8)
def font(name, size):
    return ImageFont.truetype(os.path.join(FONTS, name), size)


@lru_cache(maxsize=48)
def load(name):
    return Image.open(os.path.join(SCENE, name + ".png")).convert("RGB")


@lru_cache(maxsize=1)
def window_mask():
    m = Image.new("L", (SW, SH), 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, SW - 1, SH - 1), round(RADIUS / K), fill=255)
    return m


@lru_cache(maxsize=1)
def background():
    """The stage at 2x: gradient, glow and the window's shadow."""
    s = 2
    grad = Image.linear_gradient("L").resize((W * s, H * s))
    top, bottom = Image.new("RGB", grad.size, (14, 22, 24)), Image.new("RGB", grad.size, (9, 10, 13))
    bg = Image.composite(bottom, top, grad)
    glow = Image.new("L", bg.size, 0)
    d = ImageDraw.Draw(glow)
    d.ellipse((-300 * s, -250 * s, 1300 * s, 700 * s), fill=60)
    d.ellipse((1300 * s, 600 * s, 2500 * s, 1500 * s), fill=40)
    glow = glow.filter(ImageFilter.GaussianBlur(220))
    bg = Image.composite(Image.new("RGB", bg.size, (20, 120, 110)), bg, glow)
    shadow = Image.new("L", bg.size, 0)
    x0, y0 = WX * s, WY * s
    x1, y1 = (WX + SW * K) * s, (WY + SH * K) * s
    ImageDraw.Draw(shadow).rounded_rectangle((x0, y0 + 30 * s, x1, y1 + 30 * s), RADIUS * s, fill=200)
    shadow = shadow.filter(ImageFilter.GaussianBlur(40 * s))
    return Image.composite(Image.new("RGB", bg.size, (0, 0, 0)), bg, shadow)


def state_at(t):
    states = TL["states"]
    i = 0
    for j, (ts, _, _) in enumerate(states):
        if ts <= t:
            i = j
    ts, name, cross = states[i]
    img = load(name)
    if i and cross and t - ts < cross:
        img = Image.blend(load(states[i - 1][1]), img, ease((t - ts) / cross))
    return img


def cursor_at(t):
    span = next((s for s in TL["cursor_spans"] if s[0] <= t <= s[1] + 0.3), None)
    if span is None:
        return None
    pts = [p for p in TL["cursor"]]
    if t <= pts[0][0]:
        u, v = pts[0][1:]
    elif t >= pts[-1][0]:
        u, v = pts[-1][1:]
    else:
        for (t0, u0, v0), (t1, u1, v1) in zip(pts, pts[1:]):
            if t0 <= t <= t1:
                k = ease((t - t0) / (t1 - t0)) if t1 > t0 else 1
                u, v = u0 + (u1 - u0) * k, v0 + (v1 - v0) * k
                break
    alpha = min(1, (t - span[0]) / 0.25, (span[1] + 0.3 - t) / 0.3)
    return u, v, max(0, alpha)


def draw_cursor(layer, x, y, scale, alpha):
    pts = [(0, 0), (0, 17), (4.2, 13.2), (7, 19.6), (9.6, 18.5), (6.9, 12.3), (12.2, 12.3)]
    s = 1.35 * scale
    poly = [(x + px * s, y + py * s) for px, py in pts]
    sh = Image.new("RGBA", layer.size, (0, 0, 0, 0))
    ImageDraw.Draw(sh).polygon([(px + 2, py + 3) for px, py in poly], fill=(0, 0, 0, int(110 * alpha)))
    layer.alpha_composite(sh.filter(ImageFilter.GaussianBlur(3)))
    ImageDraw.Draw(layer).polygon(poly, fill=(255, 255, 255, int(255 * alpha)),
                                  outline=(20, 20, 24, int(255 * alpha)),
                                  width=max(1, round(1.4 * scale)))


def fade(t, t0, t1, fade_in=0.3, fade_out=0.3):
    return max(0.0, min(1.0, (t - t0) / fade_in, (t1 - t) / fade_out))


# ---------------------------------------------------------------- overlays

def draw_rings(layer, t, cam_):
    d = ImageDraw.Draw(layer)
    for s0, s1, (u0, v0, u1, v1) in TL["rings"]:
        if not s0 <= t <= s1:
            continue
        a = fade(t, s0, s1, 0.25, 0.3)
        pulse = 1 + 0.5 * math.sin((t - s0) * 6) ** 2
        bx0, by0 = src_to_out(u0, v0, cam_)
        bx1, by1 = src_to_out(u1, v1, cam_)
        box = (bx0 - 6, by0 - 6, bx1 + 6, by1 + 6)
        glow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        ImageDraw.Draw(glow).rounded_rectangle(box, 10, outline=TEAL + (int(150 * a),), width=round(6 * pulse))
        layer.alpha_composite(glow.filter(ImageFilter.GaussianBlur(6)))
        d.rounded_rectangle(box, 10, outline=TEAL + (int(255 * a),), width=3)


def draw_clicks(layer, t, cam_):
    d = ImageDraw.Draw(layer)
    for tc, u, v in TL["clicks"]:
        if tc <= t <= tc + 0.45:
            k = ease_out((t - tc) / 0.45)
            x, y = src_to_out(u, v, cam_)
            r = 8 + 26 * k
            d.ellipse((x - r, y - r, x + r, y + r), outline=TEAL + (int(230 * (1 - k)),), width=3)
            d.ellipse((x - 9, y - 9, x + 9, y + 9), fill=TEAL + (int(120 * (1 - k)),))


def draw_terminal(layer, t, term):
    if not term["t0"] <= t <= term["t1"]:
        return
    a = fade(t, term["t0"], term["t1"], 0.35, 0.35)
    lift = (1 - ease_out(a)) * 40
    tw, th = 960, 150
    tx, ty = 70, H - 160 - th + lift
    card = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    cd = ImageDraw.Draw(card)
    sh = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    ImageDraw.Draw(sh).rounded_rectangle((tx, ty + 14, tx + tw, ty + th + 14), 14, fill=(0, 0, 0, int(160 * a)))
    card.alpha_composite(sh.filter(ImageFilter.GaussianBlur(18)))
    cd.rounded_rectangle((tx, ty, tx + tw, ty + th), 14, fill=(12, 13, 17, int(255 * a)),
                         outline=(255, 255, 255, int(30 * a)))
    cd.rounded_rectangle((tx, ty, tx + tw, ty + 40), 14, fill=(24, 26, 32, int(255 * a)))
    cd.rectangle((tx, ty + 26, tx + tw, ty + 40), fill=(24, 26, 32, int(255 * a)))
    ui = font("segoeui.ttf", 18)
    cd.text((tx + 20, ty + 20), "Terminal", font=ui, fill=(150, 156, 170, int(255 * a)), anchor="lm")
    cd.text((tx + tw - 20, ty + 20), "outside Tenon", font=ui, fill=(150, 156, 170, int(200 * a)), anchor="rm")
    mono = font("consola.ttf", 22)
    cwd = "~/" + term["repo"]
    prompt_w = mono.getlength(cwd + " $ ")

    def prompt(y):
        cd.text((tx + 22, y), cwd, font=mono, fill=(110, 160, 250, int(255 * a)))
        cd.text((tx + 22 + mono.getlength(cwd + " "), y), "$", font=mono, fill=(86, 200, 150, int(255 * a)))

    prompt(ty + 68)
    cmd = term["command"]
    k = (t - term["type0"]) / (term["type1"] - term["type0"])
    shown = cmd[: max(0, min(len(cmd), int(len(cmd) * k)))]
    x = tx + 22 + prompt_w
    cd.text((x, ty + 68), shown, font=mono, fill=(225, 228, 235, int(255 * a)))
    entered = t >= term["enter"]
    if not entered or int(t * 3) % 2 == 0:
        cx = tx + 22 + prompt_w if entered else x + mono.getlength(shown) + 2
        cy = ty + 68 + (34 if entered else 0)
        cd.rectangle((cx, cy + 2, cx + 11, cy + 24), fill=(225, 228, 235, int(200 * a)))
    if entered:
        prompt(ty + 102)
    layer.alpha_composite(card)


def draw_caption(layer, t):
    captions = TL["captions"]
    for i, (s0, s1, text, accent) in enumerate(captions):
        # One at a time: a caption is gone when the next one starts.
        if i + 1 < len(captions):
            s1 = min(s1, captions[i + 1][0])
        if not s0 <= t <= s1:
            continue
        a = fade(t, s0, s1)
        f = font("seguisb.ttf", 34)
        w = f.getlength(text) + f.getlength(accent)
        pw, ph = w + 64, 70
        px0 = (W - pw) / 2
        py0 = H - 40 - ph + (1 - ease_out(a)) * 16
        cap = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        sh = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        ImageDraw.Draw(sh).rounded_rectangle((px0, py0 + 8, px0 + pw, py0 + ph + 8), ph / 2,
                                             fill=(0, 0, 0, int(150 * a)))
        cap.alpha_composite(sh.filter(ImageFilter.GaussianBlur(14)))
        cdr = ImageDraw.Draw(cap)
        cdr.rounded_rectangle((px0, py0, px0 + pw, py0 + ph), ph / 2, fill=(18, 20, 25, int(235 * a)),
                              outline=(255, 255, 255, int(34 * a)))
        tx = px0 + 32
        cdr.text((tx, py0 + ph / 2), text, font=f, fill=(240, 242, 246, int(255 * a)), anchor="lm")
        if accent:
            cdr.text((tx + f.getlength(text), py0 + ph / 2), accent, font=f,
                     fill=TEAL + (int(255 * a),), anchor="lm")
        layer.alpha_composite(cap)


def draw_end_card(out, t):
    card = TL["end_card"]
    if not card or t < card["t0"]:
        return out
    a = ease((t - card["t0"]) / 0.7)
    stage_only = background().resize((W, H), Image.LANCZOS).convert("RGBA")
    out = Image.blend(out, stage_only, a)
    layer = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    k = ease((t - card["t0"] - 0.3) / 0.7)
    if k > 0:
        rise = (1 - k) * 24
        logo = Image.open(LOGO).convert("RGBA").resize((176, 176), Image.LANCZOS)
        logo.putalpha(logo.getchannel("A").point(lambda p: int(p * k)))
        layer.alpha_composite(logo, (int(W / 2 - 88), int(330 + rise)))
        d = ImageDraw.Draw(layer)
        d.text((W / 2, 580 + rise), card["title"], font=font("seguisb.ttf", 84),
               fill=(240, 242, 246, int(255 * k)), anchor="mm")
        d.text((W / 2, 668 + rise), card["line"], font=font("segoeui.ttf", 38),
               fill=TEAL + (int(255 * k),), anchor="mm")
    out.alpha_composite(layer)
    return out


# ---------------------------------------------------------------- one frame

def render(n, fps):
    t = n / fps
    cx, cy, z = cam_ = camera(t)
    out = background().resize((W, H), Image.LANCZOS, box=(
        (cx - W / 2 / z) * 2, (cy - H / 2 / z) * 2, (cx + W / 2 / z) * 2, (cy + H / 2 / z) * 2))
    win = state_at(t)
    x0, y0 = to_out(WX, WY, cam_)
    x1, y1 = to_out(WX + SW * K, WY + SH * K, cam_)
    ox0, oy0 = max(0, math.floor(x0)), max(0, math.floor(y0))
    ox1, oy1 = min(W, math.ceil(x1)), min(H, math.ceil(y1))
    out = out.convert("RGBA")
    if ox1 > ox0 and oy1 > oy0:
        sc = (x1 - x0) / SW
        box = ((ox0 - x0) / sc, (oy0 - y0) / sc, (ox1 - x0) / sc, (oy1 - y0) / sc)
        box = (max(0, box[0]), max(0, box[1]), min(SW, box[2]), min(SH, box[3]))
        size = (ox1 - ox0, oy1 - oy0)
        out.paste(win.resize(size, Image.LANCZOS, box=box), (ox0, oy0),
                  window_mask().resize(size, Image.BILINEAR, box=box))
        border = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        ImageDraw.Draw(border).rounded_rectangle((x0, y0, x1, y1), RADIUS * z,
                                                 outline=(255, 255, 255, 28), width=1)
        out.alpha_composite(border)
    layer = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    draw_rings(layer, t, cam_)
    draw_clicks(layer, t, cam_)
    for term in TL["terminals"]:
        draw_terminal(layer, t, term)
    c = cursor_at(t)
    if c and c[2] > 0:
        x, y = src_to_out(c[0], c[1], cam_)
        draw_cursor(layer, x, y, 0.85 + 0.25 * z, c[2])
    draw_caption(layer, t)
    out.alpha_composite(layer)
    out = draw_end_card(out, t)
    return out.convert("RGB")


def job(args):
    n, scene, out_dir, fps = args
    if TL is None:
        load_timeline(scene)
    frame = render(n, fps)
    t, duration = n / fps, TL["duration"]
    if t > duration - LOOP:
        frame = Image.blend(frame, render(0, fps), ease((t - (duration - LOOP)) / LOOP))
    frame.save(os.path.join(out_dir, f"f{n:04d}.png"), compress_level=1)
    return n


if __name__ == "__main__":
    scene, out_dir = sys.argv[1], sys.argv[2]
    fps = int(sys.argv[sys.argv.index("--fps") + 1]) if "--fps" in sys.argv else 30
    load_timeline(scene)
    os.makedirs(out_dir, exist_ok=True)
    frames = list(range(int(TL["duration"] * fps)))
    if "--only" in sys.argv:
        frames = [int(x) for x in sys.argv[sys.argv.index("--only") + 1].split(",")]
    with Pool(min(12, os.cpu_count() or 4)) as pool:
        for _ in pool.imap_unordered(job, [(n, scene, out_dir, fps) for n in frames], chunksize=4):
            pass
    print(f"{len(frames)} frames in {out_dir}")
