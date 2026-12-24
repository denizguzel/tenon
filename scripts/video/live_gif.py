"""Records the README's live refresh GIF: five commands typed in a terminal, and the window
above it following each one by itself.

    uv run --with pillow python live_gif.py WORK_DIR OUT.gif [REPOS_DIR]

make.sh gif runs it against the window at a small size, so the text stays readable. The
commands run for real; each result is a screenshot of the real window.
"""
import os
import subprocess
import sys
import time

from PIL import Image, ImageDraw, ImageFont

from director import Director

FONTS = os.environ.get("TENON_VIDEO_FONTS", "/mnt/c/Windows/Fonts")
COMMANDS = [
    """sed -i 's/"less"/"moar"/' src/pager.rs""",
    'echo "Try moar as the default pager" > NOTES.md',
    "git add src/pager.rs",
    'git commit -qm "Use moar by default"',
    "rm NOTES.md",
]
BAR, LINE, SHOWN = 44, 34, 3     # the terminal's title bar, line height and visible lines


def terminal(window, done, typed):
    """The window with the terminal under it: the commands DONE and the one being TYPED."""
    mono = ImageFont.truetype(os.path.join(FONTS, "consola.ttf"), 22)
    ui = ImageFont.truetype(os.path.join(FONTS, "segoeui.ttf"), 19)
    height = BAR + 18 + SHOWN * LINE + 14
    frame = Image.new("RGB", (window.width, window.height + height), (12, 13, 17))
    frame.paste(window, (0, 0))
    draw = ImageDraw.Draw(frame)
    top = window.height
    draw.rectangle((0, top, frame.width, top + BAR), fill=(24, 26, 32))
    for i, color in enumerate(((236, 106, 94), (244, 191, 79), (97, 197, 84))):
        draw.ellipse((22 + i * 24, top + 15, 36 + i * 24, top + 29), fill=color)
    draw.text((106, top + BAR / 2), "Terminal · WSL: Ubuntu", font=ui, fill=(150, 156, 170), anchor="lm")
    draw.text((frame.width - 22, top + BAR / 2), "Nobody pressed refresh", font=ui,
              fill=(230, 180, 100), anchor="rm")
    lines = [*done, typed][-SHOWN:]
    for i, line in enumerate(lines):
        y = top + BAR + 14 + i * LINE
        current = i == len(lines) - 1
        draw.text((22, y), "~/bat", font=mono, fill=(110, 160, 250))
        draw.text((22 + mono.getlength("~/bat "), y), "$", font=mono, fill=(86, 200, 150))
        x = 22 + mono.getlength("~/bat $ ")
        draw.text((x, y), line, font=mono, fill=(225, 228, 235) if current else (120, 125, 138))
        if current:
            x += mono.getlength(line) + 2
            draw.rectangle((x, y, x + 11, y + 24), fill=(225, 228, 235))
    return frame


def main(work, out, repos):
    d = Director(work, repos)
    d.setup('role:button label:"Hide sidebar"', wait=800)
    frames = []                   # (picture, seconds)

    def window():
        return d.open(d.picture(100))

    now = window()
    done = []
    frames.append((terminal(now, done, ""), 0.9))
    for command in COMMANDS:
        for end in range(3, len(command) + 3, 3):
            frames.append((terminal(now, done, command[:end]), 0.08))
        frames.append((terminal(now, done, command), 0.35))
        d.shell("bat", command)
        time.sleep(1.0)
        now = window()
        done.append(command)
        frames.append((terminal(now, done, ""), 1.7))
    frames[-1] = (frames[-1][0], 2.6)

    listing = os.path.join(work, "frames.txt")
    with open(listing, "w") as f:
        for i, (picture, seconds) in enumerate(frames):
            name = os.path.join(work, f"g{i:03d}.png")
            picture.save(name)
            f.write(f"file '{name}'\nduration {seconds}\n")
        f.write(f"file '{name}'\n")
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i", listing,
                    "-fps_mode", "vfr", "-filter_complex",
                    "split[a][b];[a]palettegen=max_colors=160:stats_mode=full[p];"
                    "[b][p]paletteuse=dither=none:diff_mode=rectangle", out], check=True)
    print(f"{out}: {len(frames)} frames, {os.path.getsize(out) // 1024} KB")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else "/tmp/tenon-video/repos")
