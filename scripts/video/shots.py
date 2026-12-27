"""Takes the README's and the website's screenshots (docs/images/) in the recording window.

    uv run --with pillow python shots.py OUT_DIR [REPOS_DIR]

make.sh shots runs it against the window at its smaller size, with fresh demo
repositories. Each picture is a function; the pictures build on each other's state, so
they run in order.
"""
import os
import sys

from PIL import Image, ImageDraw, ImageFont

from director import DEV, Director
from scenes import CHANGES, HISTORY, PAGER_COMMENT, PAGER_EDIT, tab

LOGO = os.path.join(DEV, "..", "..", "crates", "tenon", "assets", "tenon.png")
FONTS = os.environ.get("TENON_VIDEO_FONTS", "/mnt/c/Windows/Fonts")


def theme(d, name):
    d.setup("role:button label:Theme", wait=500)
    d.setup(f"role:menuitem label:{name}", wait=900)


def around_dialog(d, name, box):
    """Crops the picture to BOX, the open dialog and some of the window around it: in the
    whole window a dialog is small and the rest is dimmed."""
    d.open(name).crop(box).save(os.path.join(d.out, name + ".png"))


def history(d):
    """bat's history in both themes, with a commit's code change open."""
    d.setup("role:treeitem label:Submodules", wait=500)
    d.setup(HISTORY, wait=1500)
    d.setup('role:listitem label:"fix(controller): do not count failed inputs as printed"', wait=1200)
    d.settle("history-dark")
    theme(d, "Light")
    d.settle("history-light")
    theme(d, "Dark")


def changes(d):
    """Local Changes with two lines of a diff picked to be staged."""
    d.shell("bat", PAGER_COMMENT)
    d.shell("bat", PAGER_EDIT)
    d.shell("bat", "printf '\\nPagers: less, more, most.\\n' >> README.md && git add README.md")
    d.shell("bat", "echo 'Short output skips the pager.' > doc/pager.md")
    d.setup(CHANGES, wait=1500)
    d.setup('role:listitem label:"src/pager.rs"', wait=1200)
    d.setup('label:"Select Original line 108"', wait=300)
    d.setup('label:"Select Modified line 108"', wait=500, mods="shift")
    d.settle("local-changes")


def commit_message(d):
    """A message written by AI under the staged diff it describes."""
    d.shell("bat", "git restore --staged --worktree README.md && rm doc/pager.md && git add src/pager.rs")
    d.driver.run("wait 1000")
    d.setup('role:listitem label:"src/pager.rs"', wait=1200)
    d.ai("flow")
    d.setup("role:button label:Write", wait=2500)
    d.settle("ai-commit")


def previews(d):
    """A lockfile and an image, side by side in one picture."""
    d.setup(tab("lighthouse"), wait=1500)
    d.setup(('role:listitem label:"Cargo.lock"', 90), wait=1000)
    d.setup("role:tab label:Packages", wait=800)
    d.settle("lockfile")
    height = 384
    x0, y0 = d.box("role:tab label:Changes")[:2]
    lock = d.open("lockfile").crop((x0 - 14, y0 - 40, x0 + 500, y0 - 40 + height))
    d.setup(('role:listitem label:"assets/banner.png"', 90), wait=1500)
    d.settle("image")
    box = d.box('role:tab label:"Side by side"')
    image = d.open("image")
    image = image.crop((box[0] - 14, box[1] - 8, image.width, box[1] - 8 + height))
    gap = 20
    sheet = Image.new("RGBA", (lock.width + gap + image.width, height), (0, 0, 0, 0))
    for picture, x in ((lock, 0), (image, lock.width + gap)):
        mask = Image.new("L", picture.size, 0)
        ImageDraw.Draw(mask).rounded_rectangle((0, 0, picture.width - 1, height - 1), 12, fill=255)
        sheet.paste(picture, (x, 0), mask)
        ImageDraw.Draw(sheet).rounded_rectangle((x, 0, x + picture.width - 1, height - 1), 12,
                                                outline=(80, 82, 92, 255), width=2)
    sheet.save(os.path.join(d.out, "previews.png"))


def pixel_previews(d):
    """A sprite sheet wrapped into a Grid and a multi-layer .aseprite preview side by side."""
    d.setup(('role:listitem label:"assets/hero_run.png"', 90), wait=1400)
    d.settle("sprite-grid")
    box = d.box('role:tab label:"Side by side"')
    sprite = d.open("sprite-grid")
    height = 500
    x0, y0 = box[0] - 14, box[1] - 8
    sprite = sprite.crop((x0, y0, sprite.width, min(sprite.height, y0 + height)))

    d.setup(('role:listitem label:"assets/beacon.aseprite"', 90), wait=1400)
    # Pause on a bright beam frame and turn on Pixel grid for a crisp pixel-art showcase.
    d.setup('role:button label:"Pause animation"', wait=300)
    d.setup('role:button label:"Pixel grid (400%+)"', wait=400)
    d.settle("aseprite-view")
    box2 = d.box('role:tab label:"Side by side"')
    ase = d.open("aseprite-view")
    x1, y1 = box2[0] - 14, box2[1] - 8
    ase = ase.crop((x1, y1, ase.width, min(ase.height, y1 + height)))
    # Restore Pixel grid off so later shots stay clean.
    d.setup('role:button label:"Pixel grid (400%+)"', wait=200)

    gap = 20
    w = sprite.width + gap + ase.width
    h = max(sprite.height, ase.height)
    sheet = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    for picture, x in ((sprite, 0), (ase, sprite.width + gap)):
        mask = Image.new("L", picture.size, 0)
        ImageDraw.Draw(mask).rounded_rectangle(
            (0, 0, picture.width - 1, picture.height - 1), 12, fill=255
        )
        sheet.paste(picture, (x, 0), mask)
        ImageDraw.Draw(sheet).rounded_rectangle(
            (x, 0, x + picture.width - 1, picture.height - 1),
            12,
            outline=(80, 82, 92, 255),
            width=2,
        )
    sheet.save(os.path.join(d.out, "pixel-previews.png"))


def merge(d):
    """The Merge dialog over lighthouse's history, saying what the merge would do."""
    d.setup(HISTORY, wait=1200)
    d.setup(("role:treeitem label:feature nth=0", 60), wait=500)
    d.setup(("role:treeitem label:streaming nth=0", 80), wait=600, right=True)
    d.setup("""role:menuitem label:"Merge 'feature/streaming' into 'main'…\"""", wait=1500)
    d.setup('label:"Merge commit"', wait=600)
    d.settle("merge-dialog")
    around_dialog(d, "merge-dialog", (300, 0, 1500, 860))
    d.setup("role:button label:Cancel")


def worktrees(d):
    d.setup('role:button label:"Worktrees overview"', wait=1500)
    d.settle("worktrees")
    around_dialog(d, "worktrees", (300, 0, 1500, 620))
    d.keys("escape")


def conflict(d):
    d.setup(tab("conflict"), wait=1500)
    d.setup('role:button label:"Hide sidebar"', wait=800)
    d.settle("conflict-editor")


def social_preview(d):
    """The picture links to the site show: name, line, platforms and the window's corner."""
    card = Image.new("RGB", (1280, 640), (18, 19, 24))
    draw = ImageDraw.Draw(card)
    logo = Image.open(LOGO).convert("RGBA").resize((104, 104), Image.LANCZOS)
    card.paste(logo, (68, 66), logo)

    def text(xy, words, face, size, fill):
        draw.text(xy, words, font=ImageFont.truetype(os.path.join(FONTS, face), size), fill=fill)

    text((192, 60), "Tenon", "seguisb.ttf", 82, (240, 242, 246))
    text((72, 190), "The git client that keeps up.", "segoeui.ttf", 34, (220, 223, 230))
    text((72, 238), "Windows · WSL · macOS · Linux", "segoeui.ttf", 34, (86, 214, 180))
    window = d.open("history-dark")
    window = window.resize((1140, round(window.height * 1140 / window.width)), Image.LANCZOS)
    mask = Image.new("L", window.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, window.width + 20, window.height), 14, fill=255)
    card.paste(window, (420, 318), mask)
    draw.rounded_rectangle((419, 317, 1300, 900), 15, outline=(72, 74, 86), width=2)
    card.save(os.path.join(d.out, "social-preview.png"))


if __name__ == "__main__":
    out = sys.argv[1]
    d = Director(out, sys.argv[2] if len(sys.argv) > 2 else "/tmp/tenon-video/repos")
    for picture in (
        history,
        changes,
        commit_message,
        previews,
        pixel_previews,
        merge,
        worktrees,
        conflict,
        social_preview,
    ):
        picture(d)
