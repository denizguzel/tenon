"""Puts back the committed screenshots that only differ in how long a search took.

    uv run --with pillow python keep_same.py

The history's result line says it in milliseconds ("4,403 commits · 68 ms"), which is never
the same twice. A picture in which nothing else changed is not worth a commit.
"""
import io
import subprocess

from PIL import Image, ImageChops

# Where the result line is, in pixels of the picture (left, top, right, bottom).
RESULT_LINE = {
    "history-dark": (300, 158, 700, 186),
    "history-light": (300, 158, 700, 186),
    "merge-dialog": (0, 158, 275, 186),
    "worktrees": (0, 158, 125, 186),
}


def same(old, new, box):
    """Whether the pictures are equal outside of BOX, but for a few pixels."""
    if old.size != new.size:
        return False
    for picture in (old, new):
        picture.paste((0, 0, 0), box)
    difference = ImageChops.difference(old, new).convert("L")
    return sum(difference.histogram()[1:]) < 200


for name, box in RESULT_LINE.items():
    path = f"docs/images/{name}.png"
    committed = subprocess.run(["git", "show", f"HEAD:{path}"], check=True, capture_output=True).stdout
    if same(Image.open(io.BytesIO(committed)).convert("RGB"), Image.open(path).convert("RGB"), box):
        subprocess.run(["git", "checkout", "-q", "--", path], check=True)
        print(f"kept {path}")
