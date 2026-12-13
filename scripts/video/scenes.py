"""The demo videos as scenes: what happens in the window, and when in the video.

    python3 scenes.py hero|tour OUT_DIR [REPOS_DIR]

Run it against the recording window (window.sh) with fresh demo repositories
(demo-repos.sh); make.sh does all three. It writes OUT_DIR/s*.png and
OUT_DIR/timeline.json for compose.py.

Coordinates are pixels of the window's 2560x1380 screenshot with the layout of
window.sh's settings (four tabs, default pane sizes). If the window's layout changes,
check them against a screenshot of each step (make.sh --check stops after this step).
"""
import sys

from director import FULL, Director

# Where things are in the window.
TAB = {"bat": (50, 60), "lighthouse": (211, 60), "conflict": (350, 60), "rebase": (490, 60)}
ALL_COMMITS = (1361, 100)
SUBMODULES = (70, 676)          # the sidebar section header in bat
FIRST_FILE = (360, 168)
STAGE_LINES = (2228, 141)       # the diff toolbar's "+": Stage selected lines
SUBJECT = (1280, 1206)
COMMIT = (2511, 1329)
PUSH = (90, 100)                # the toolbar's first button once a commit is ahead
PUSH_OK = (1536, 561)

PAGER_COMMENT = ("sed -i 's|most Linux distros[.]|most Linux distros; quit when it fits.|' "
                 "src/pager.rs")
PAGER_EDIT = """sed -i '108s/"less"/"less --quit-if-one-screen"/' src/pager.rs"""
SUBJECT_TEXT = "Quit the pager when the output fits"


def prepare(d):
    """bat with one change already in pager.rs, its diff open; not filmed."""
    d.shell("bat", PAGER_COMMENT)
    d.setup("--click", "{},{}".format(*SUBMODULES), wait=600)
    d.setup("--click", "{},{}".format(*FIRST_FILE), wait=1500)


def live_refresh_and_lines(d):
    """A change made in the terminal shows up live; then two of its lines are staged."""
    d.snap(wait=300, fade=0)
    d.caption("Change a file outside Tenon, in your terminal", seconds=2.4, delay=0.3)
    d.wait(1.0)
    d.cam((1300, 430, 1.7), seconds=1.1)
    d.terminal("bat", PAGER_EDIT)
    d.ring((742, 413, 2560, 558), seconds=1.8, delay=0.15)
    d.caption("The change shows up in 17 ms. ", "No F5.", seconds=2.0, delay=0.1)
    d.wait(1.5)
    d.cursor_on()
    d.caption("Stage a hunk, or single lines", seconds=3.4, delay=0.4)
    d.click(785, 518, move=0.5, hold=0.3)
    d.click(840, 544, move=0.35, hold=0.35, extra=("--mods", "shift"))
    d.cam((1850, 330, 1.45), seconds=0.7)
    d.click(*STAGE_LINES, move=0.7, hold=0.35, wait=900)
    d.cam(FULL, seconds=0.7)
    d.ring((302, 748, 740, 798), seconds=1.3, delay=0.45)
    d.wait(1.3)


def commit(d, caption=True):
    d.cam((1650, 1230, 1.45), seconds=0.7)
    d.click(*SUBJECT, move=0.6, hold=0.2)
    if caption:
        d.caption("Commits run your own git: ", "config, hooks, keys", seconds=3.0)
    d.type(SUBJECT_TEXT)
    d.click(*COMMIT, move=0.4, hold=0.35, wait=1500)


def history(d, caption="History with a real branch graph"):
    d.cam(FULL, seconds=0.6)
    d.click(*ALL_COMMITS, move=0.45, hold=0.1, wait=1500, fade=0.15)
    d.ring((300, 192, 2560, 224), seconds=1.5, delay=0.2)
    d.caption(caption, seconds=2.4, delay=0.1)
    d.cam((1430, 300, 1.28), seconds=0.7)
    d.wait(1.8)


def previews(d, caption=True, notebook=False):
    d.cam(FULL, seconds=0.5)
    d.click(*TAB["lighthouse"], move=0.5, hold=0.3, wait=1500, fade=0.15)
    d.click(868, 183, move=0.4, hold=0.1)                 # Cargo.lock: Packages
    if caption:
        d.caption("Previews that read the file: ", "lockfiles, images", seconds=4.6)
    else:
        d.caption("A lockfile as the packages it changes", seconds=2.0)
    d.cam((1050, 330, 1.75), seconds=0.6)
    d.ring((750, 240, 1400, 500), seconds=1.4, delay=0.3)
    d.wait(1.6)
    if notebook:
        d.cam(FULL, seconds=0.5)
        d.click(380, 196, move=0.5, hold=0.1, wait=1200)  # the notebook
        d.caption("Notebooks cell by cell, outputs included", seconds=2.4, delay=0.1)
        d.cam((1100, 420, 1.6), seconds=0.6)
        d.wait(2.0)
    d.cam(FULL, seconds=0.5)
    d.click(380, 224, move=0.5, hold=0.15, wait=1200)     # banner.png
    if not caption:
        d.caption("Images side by side, swiped or as an onion skin", seconds=3.6, delay=0.2)
    d.click(881, 183, move=0.4, hold=0.1, wait=600)       # Swipe
    d.cam((1690, 690, 1.3), seconds=0.6)
    xs = (list(range(1649, 1099, -55)) + list(range(1160, 2301, 60))
          + list(range(2240, 1699, -60)))
    d.drag(678, xs)
    d.wait(0.4)


def hero(d):
    prepare(d)
    live_refresh_and_lines(d)
    commit(d)
    history(d)
    previews(d)
    d.cursor_off()
    d.cam(FULL, seconds=0.5)
    d.wait(0.7)


def tour(d):
    prepare(d)
    live_refresh_and_lines(d)
    commit(d, caption=False)
    d.caption("Commit and push with your own git, keys and hooks", seconds=3.6, delay=-1.2)
    d.cam(FULL, seconds=0.6)
    d.click(*PUSH, move=0.6, hold=0.5, wait=700, fade=0.15)
    d.click(*PUSH_OK, move=0.5, hold=1.3, wait=1200, fade=0.15)
    history(d)

    # A merge with a conflict, resolved in the three-way editor.
    d.cam(FULL, seconds=0.5)
    d.click(*TAB["conflict"], move=0.6, hold=0.3, wait=1500, fade=0.15)
    d.caption("Resolve conflicts in a three-way editor", seconds=3.6, delay=0.1)
    d.cam((1750, 300, 1.4), seconds=0.6)
    d.click(1949, 278, move=0.6, hold=0.5)                # take theirs
    d.click(2500, 138, move=0.5, hold=0.4, wait=1200)     # Mark resolved
    d.cam(FULL, seconds=0.6)
    d.click(52, 301, move=0.7, hold=0.3, wait=1500)       # Continue the merge
    d.click(*ALL_COMMITS, move=0.6, hold=0.2, wait=1500, fade=0.15)
    d.caption("The merge, done", seconds=1.6, delay=0.1)
    d.ring((300, 160, 1100, 270), seconds=1.4, delay=0.2)
    d.wait(1.6)

    # Tidying a branch with interactive rebase.
    d.click(*TAB["rebase"], move=0.6, hold=0.2, wait=1500, fade=0.15)
    d.click(*ALL_COMMITS, move=0.5, hold=0.3, wait=1500, fade=0.15)
    d.caption("Interactive rebase: ", "reorder, fixup, drop", seconds=6.2, delay=0.1)
    d.click(503, 339, move=0.5, hold=0.3, extra=("--right",))
    d.hover(600, 462, move=0.35, hold=0.15)
    d.hover(820, 462, move=0.3, hold=0.1)
    d.click(880, 462, move=0.2, hold=0.4, wait=900, fade=0.15)
    d.cam((1280, 380, 1.55), seconds=0.6)
    d.click(1690, 364, move=0.6, hold=0.35)               # move the fixup up
    d.click(881, 320, move=0.6, hold=0.25)                # its action
    d.click(877, 485, move=0.4, hold=0.35)                # Fixup
    d.click(881, 364, move=0.4, hold=0.25)                # WIP's action
    d.click(877, 561, move=0.45, hold=0.4)                # Drop
    d.click(1686, 532, move=0.6, hold=0.2, wait=1500, fade=0.15)  # Rebase
    d.cam(FULL, seconds=0.6)
    d.ring((300, 160, 1100, 270), seconds=1.4, delay=0.3)
    d.wait(1.7)

    previews(d, caption=False, notebook=True)

    # Light theme.
    d.cam(FULL, seconds=0.5)
    d.click(2382, 20, move=0.6, hold=0.3, wait=500)
    d.click(2418, 60, move=0.35, hold=0.1, wait=900, fade=0.4)
    d.caption("Light, dark, or the system's", seconds=2.6, delay=0.3)
    d.click(*TAB["bat"], move=0.7, hold=0.2, wait=1500, fade=0.2)
    d.cursor_off()
    d.wait(2.2)
    d.end(4.0, "Tenon", "A git client for Windows, macOS and Linux")


if __name__ == "__main__":
    name, out = sys.argv[1], sys.argv[2]
    repos = sys.argv[3] if len(sys.argv) > 3 else "/tmp/tenon-video/repos"
    d = Director(out, repos)
    {"hero": hero, "tour": tour}[name](d)
    d.save()
    print(f"{name}: {d.shots} screenshots, {d.t:.1f} s")
