#!/usr/bin/env python3
"""Screenshots of every tenon-kit gallery story, one PNG per story and theme.

Run through kit-shots.sh, which starts the gallery (run-kit.sh) when it is not running and
writes the contact sheet afterwards. For each story the script selects it in the running
gallery through gpui-kit's driver (the list row `story-<id>`), hides the list (`focus`), asks
for the height of the story's whole content (`story-content`), resizes the window to that
height (stories can be taller than the screen: the window renders the picture itself) and
lets the window save the screenshot.

    kit-shots.py --socket SOCKET --stories FILE --out DIR [--theme light|dark|both]
                 [--only PREFIX] [--width W]
FILE is `tenon-kit-gallery --list`'s output.
"""

import argparse
import importlib.util
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, file))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


driver = load("driver", "driver.py")
kit_png = load("kit_png", "kit_png.py")

# The story content's bounds include its padding and are in the window's coordinates (the
# top bar is above them); a window cannot be taller than the screen, so a taller story is
# scrolled and its tiles joined.
MIN_HEIGHT = 120


def find_one(d, selector):
    elements = d.run(f"find {selector}").get("elements", [])
    return elements[0] if elements else None


def bottom_of(d, selector):
    element = find_one(d, selector)
    if element is None:
        return None
    bounds = element["bounds"]
    return bounds["y"] + bounds["height"]


def window_height(d):
    windows = d.run("windows")["windows"]
    window = next((w for w in windows if w.get("target")), windows[0])
    return window["height"]


def capture(d, path, width):
    """Saves the whole story (the content, not just what the window shows) to `path`."""
    d.run(f"resize {width} 4000")  # as tall as the screen allows
    d.run("wait 200")
    content = find_one(d, "id:story-content")
    if content is None:
        raise SystemExit("no story-content in the window")
    top, content_height = content["bounds"]["y"], content["bounds"]["height"]
    wanted = max(MIN_HEIGHT, math.ceil(top + content_height))
    limit = window_height(d)
    if wanted <= limit:
        d.run(f"resize {width} {wanted}")
        d.run("wait 250")
        d.run(f"screenshot {path}")
        return
    # Taller than the screen: scroll the story and join the tiles.
    scrollbar_x = width / 2
    d.run(f"scroll {scrollbar_x} {limit / 2} 0 100000 pixel")
    d.run("wait 250")
    scale = 1.0
    covered = 0  # rows of the story (in pixels) already in the picture
    out_rows, wide, bpp = [], 0, 4
    pane_top = 0
    total = 0
    n = 0
    while True:
        tile_path = f"{path}.tile{n}.png"
        reply = d.run(f"screenshot {tile_path}")
        scale = reply.get("scale", scale)
        element = find_one(d, "id:story-content")["bounds"]
        wide, tile_height, bpp, rows = kit_png.read(tile_path)
        os.remove(tile_path)
        offset = round(element["y"] * scale)  # where the story's top row is in this tile
        if n == 0:
            pane_top = offset
            total = round(element["height"] * scale)
            out_rows = rows[: pane_top + total]
            covered = len(out_rows) - pane_top
        else:
            # Document row r is at tile row offset + r.
            start = max(pane_top, offset + covered)
            end = min(tile_height, offset + total)
            fresh = rows[start:end]
            out_rows.extend(fresh)
            covered += len(fresh)
        if covered >= total or (n > 0 and not fresh):
            break
        n += 1
        if n > 60:
            raise SystemExit("story too long to join")
        d.run(f"scroll {scrollbar_x} {limit / 2} 0 -{int((limit - pane_top / scale) * 0.8)} pixel")
        d.run("wait 250")
    kit_png.write(path, wide, bpp, out_rows)
    d.run(f"scroll {scrollbar_x} {limit / 2} 0 100000 pixel")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--socket", required=True)
    parser.add_argument("--stories", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--theme", default="both", choices=["light", "dark", "both"])
    parser.add_argument("--only", default="")
    parser.add_argument("--width", type=int, default=1100)
    args = parser.parse_args()

    everything = []
    with open(args.stories) as file:
        for line in file:
            parts = line.rstrip("\n").split("\t")
            if len(parts) == 3:
                everything.append(parts)
    stories = [(i, *parts) for i, parts in enumerate(everything) if parts[0].startswith(args.only)]
    if not stories:
        sys.exit(f"kit-shots.py: no story starts with {args.only!r}")
    themes = ["light", "dark"] if args.theme == "both" else [args.theme]
    os.makedirs(args.out, exist_ok=True)

    d = driver.Driver(args.socket)
    # The list is only for the first step: stories are selected with the up and down keys,
    # which work with the list hidden and need no row to be in view in a short window.
    d.run("resize 1280 820")
    if find_one(d, "id:story-filter") is None:
        d.run("click id:focus")
    for _ in everything:
        d.run("key up")
    current = 0
    d.run("click id:focus")  # hide the list: the window shows the story alone
    failures = []
    for theme in themes:
        d.run(f"click id:theme-{theme}")
        for index, story_id, _section, title in stories:
            path = os.path.join(args.out, f"{story_id}-{theme}.png")
            try:
                for _ in range(abs(index - current)):
                    d.run("key down" if index > current else "key up")
                current = index
                capture(d, path, args.width)
                print(f"{theme:5} {story_id}", flush=True)
            except SystemExit as error:
                failures.append((story_id, theme, str(error)))
                print(f"FAILED {theme} {story_id}: {error}", file=sys.stderr, flush=True)
    d.run("click id:focus")  # the list is back
    d.run("resize 1280 820")
    if failures:
        sys.exit(f"kit-shots.py: {len(failures)} shot(s) failed")


if __name__ == "__main__":
    main()
