"""The demo videos as scenes: what happens in the window, and when in the video.

    python3 scenes.py hero|tour OUT_DIR [REPOS_DIR]

Run it against the recording window (window.sh) with fresh demo repositories
(demo-repos.sh); make.sh does all three. It writes OUT_DIR/s*.png and
OUT_DIR/timeline.json for compose.py.

Most places are elements by their label (see director.py). The few that are pixels, and
the camera's targets, are pixels of the window's screenshot at window.sh's size
(1920x1026); check them against a screenshot of each step when the layout changes
(make.sh --check stops after this step).
"""
import sys

from director import FULL, Director


def tab(name):
    return f"role:tab label:{name} nth=0"


CHANGES = 'role:tab label:"Local Changes"'
HISTORY = 'role:tab label:History'

PAGER_COMMENT = ("sed -i 's|most Linux distros[.]|most Linux distros; quit when it fits.|' "
                 "src/pager.rs")
PAGER_EDIT = """sed -i '108s/"less"/"less --quit-if-one-screen"/' src/pager.rs"""
COMMITTED = 'role:listitem label:"Quit the pager when the output fits on one screen"'


def prepare(d):
    """bat with one change already in pager.rs, its diff open; not filmed."""
    d.shell("bat", PAGER_COMMENT)
    d.setup("role:treeitem label:Submodules", wait=600)
    d.setup('role:listitem label:"src/pager.rs"', wait=1500)


def live_refresh_and_lines(d):
    """A change made in the terminal shows up live; then two of its lines are staged."""
    d.snap(wait=300, fade=0)
    d.caption("Change a file outside Tenon, in your terminal", seconds=2.4, delay=0.3)
    d.wait(1.0)
    d.cam((1350, 400, 1.3), seconds=1.1)
    d.terminal("bat", PAGER_EDIT)
    old = d.box('label:"Select Original line 108"')
    new = d.box('label:"Select Modified line 108"')
    d.ring((746, old[1], 1914, new[3]), seconds=1.8, delay=0.15)
    d.caption("The change shows up in 17 ms. ", "No F5.", seconds=2.0, delay=0.1)
    d.wait(1.5)
    d.cursor_on()
    d.caption("Stage a file, a hunk, or single lines", seconds=3.4, delay=0.4)
    d.click('label:"Select Original line 108"', move=0.5, hold=0.3)
    d.click('label:"Select Modified line 108"', move=0.35, hold=0.35, mods="shift")
    d.click('role:button label:"Stage 2 lines"', move=0.7, hold=0.35, wait=900)
    d.cam(FULL, seconds=0.7)
    d.ring('role:listitem label:"src/pager.rs" nth=1', seconds=1.3, delay=0.45)
    d.wait(1.3)


def commit(d):
    """The message is written by AI (ai_server.py answers), then committed."""
    d.cam((1500, 860, 1.4), seconds=0.7)
    d.caption("Write the message yourself, ", "or let AI draft it", seconds=3.8, delay=0.1)
    d.stream("role:button label:Write")
    d.click('role:button label:"Commit 1 file"', move=0.5, hold=0.35, wait=1500)


def history(d):
    d.cam(FULL, seconds=0.6)
    d.click(HISTORY, move=0.45, hold=0.1, wait=1500, fade=0.15)
    d.ring(COMMITTED, seconds=1.5, delay=0.2)
    d.caption("4,400 commits, ", "listed in milliseconds", seconds=2.4, delay=0.1)
    d.cam((1200, 260, 1.2), seconds=0.7)
    d.wait(2.0)


def previews(d, caption=True, notebook=False):
    """lighthouse's uncommitted changes, from its Local Changes."""
    d.click(('role:listitem label:"Cargo.lock"', 90), move=0.4, hold=0.1, wait=600)
    d.click("role:tab label:Packages", move=0.4, hold=0.1)
    if caption:
        d.caption("Previews that read the file: ", "lockfiles, images", seconds=4.6)
    else:
        d.caption("A lockfile as the packages it changes", seconds=2.0)
    d.cam((1100, 360, 1.4), seconds=0.6)
    d.ring((750, 228, 1120, 496), seconds=1.4, delay=0.3)
    d.wait(1.6)
    if notebook:
        d.cam(FULL, seconds=0.5)
        d.click(('role:listitem label:"analysis/startup.ipynb"', 90), move=0.5, hold=0.1, wait=1200)
        d.caption("Notebooks cell by cell, outputs included", seconds=2.4, delay=0.1)
        d.cam((1150, 400, 1.35), seconds=0.6)
        d.wait(2.0)
    d.cam(FULL, seconds=0.5)
    d.click(('role:listitem label:"assets/banner.png"', 90), move=0.5, hold=0.15, wait=1200)
    if not caption:
        d.caption("Images side by side, swiped or as an onion skin", seconds=3.6, delay=0.2)
    d.click("role:tab label:Swipe", move=0.4, hold=0.1, wait=600)
    d.cam((1330, 520, 1.15), seconds=0.6)
    xs = (list(range(1330, 859, -47)) + list(range(900, 1801, 50))
          + list(range(1760, 1339, -47)))
    d.drag(510, xs)
    d.wait(0.4)


def hero(d):
    prepare(d)
    live_refresh_and_lines(d)
    commit(d)
    history(d)
    d.cam(FULL, seconds=0.5)
    d.click(tab("lighthouse"), move=0.5, hold=0.3, wait=1500, fade=0.15)
    previews(d)
    d.cursor_off()
    d.cam(FULL, seconds=0.5)
    d.wait(0.7)


def tour(d):
    prepare(d)
    live_refresh_and_lines(d)
    commit(d)
    d.cam(FULL, seconds=0.6)
    d.caption("Push with your own git, ", "keys and hooks", seconds=2.2)
    d.click("role:button label:Push", move=0.6, hold=1.0, wait=2000, fade=0.15)
    history(d)

    # The Merge dialog: what a merge would do, before it runs.
    d.cam(FULL, seconds=0.5)
    d.click(tab("lighthouse"), move=0.6, hold=0.2, wait=1500, fade=0.15)
    d.click(HISTORY, move=0.4, hold=0.1, wait=1200, fade=0.15)
    d.click(("role:treeitem label:feature nth=0", 60), move=0.4, hold=0.2)
    d.click(("role:treeitem label:streaming nth=0", 80), move=0.35, hold=0.35, right=True)
    d.caption("See what a merge would do, ", "before you run it", seconds=3.7, delay=0.4)
    d.click("""role:menuitem label:"Merge 'feature/streaming' into 'main'…\"""", move=0.45,
            hold=0.3, wait=1500, fade=0.15)
    d.cam((960, 470, 1.3), seconds=0.6)
    d.ring((652, 262, 1268, 362), seconds=1.5, delay=0.5)
    d.wait(1.8)
    d.click('label:"Merge commit"', move=0.5, hold=0.2, wait=600)
    d.ring((652, 664, 1268, 730), seconds=1.6)
    d.caption("And the git command it runs", seconds=2.0, delay=0.2)
    d.wait(1.8)
    d.click("role:button label:Cancel", move=0.5, hold=0.2)
    d.cam(FULL, seconds=0.5)

    # A merge with a conflict, resolved in the three-way editor.
    d.click(tab("conflict"), move=0.6, hold=0.3, wait=1500, fade=0.15)
    d.caption("Resolve conflicts in three columns", seconds=3.4, delay=0.1)
    d.cam((1330, 420, 1.3), seconds=0.6)
    d.click('role:button label:"Take this change into the result" nth=1', move=0.8, hold=1.0)
    d.click('role:button label:"Mark resolved"', move=0.6, hold=0.8, wait=1200)
    d.cam(FULL, seconds=0.6)
    d.click("role:button label:Continue", move=0.7, hold=0.3, wait=1500)
    d.click(HISTORY, move=0.5, hold=0.2, wait=1500, fade=0.15)
    d.ring("role:listitem nth=0", seconds=1.2, delay=0.1)
    d.wait(1.2)

    # Tidying a pushed branch with interactive rebase, then the force push it needs.
    d.click(tab("rebase"), move=0.6, hold=0.2, wait=1500, fade=0.15)
    d.click(HISTORY, move=0.5, hold=0.2, wait=1500, fade=0.15)
    d.caption("Interactive rebase: ", "reorder, fixup, drop", seconds=6.0, delay=0.1)
    d.click(('role:listitem label:"Add the network module"', 220), move=0.5, hold=0.3, right=True)
    d.hover(('role:menuitem label:"Interactive rebase"', 60), move=0.35, hold=0.15, wait=700)
    d.click('role:menuitem label:"Interactive rebase…"', move=0.4, hold=0.4, wait=900, fade=0.15)
    d.cam((960, 420, 1.3), seconds=0.6)
    d.click('role:button label:"Move up" nth=2', move=0.6, hold=0.35)     # the fixup
    d.click("role:button label:Pick nth=1", move=0.6, hold=0.2)           # its action
    d.click("role:menuitem label:Fixup", move=0.4, hold=0.3)
    d.click("role:button label:Pick nth=1", move=0.4, hold=0.2)           # WIP's action
    d.click("role:menuitem label:Drop", move=0.4, hold=0.4)
    d.click("role:button label:Rebase", move=0.6, hold=0.3, wait=1800, fade=0.15)
    d.cam((700, 250, 1.25), seconds=0.6)
    d.caption("Then force push in one click, ", "with a lease", seconds=3.0, delay=0.1)
    d.ring('role:button label:"Force push"', seconds=1.2, delay=0.4)
    d.click('role:button label:"Force push"', move=1.2, hold=1.2, wait=2000)

    # Worktrees at a glance.
    d.cam(FULL, seconds=0.5)
    d.click(tab("lighthouse"), move=0.5, hold=0.2, wait=1200, fade=0.15)
    d.click('role:button label:"Worktrees overview"', move=0.7, hold=0.2, wait=1200, fade=0.15)
    d.caption("Every worktree at a glance, ", "live", seconds=2.8, delay=0.1)
    d.cam((960, 330, 1.35), seconds=0.6)
    d.wait(2.4)
    d.click("role:button label:Close nth=1", move=0.5, hold=0.1)
    d.cam(FULL, seconds=0.5)

    d.click(CHANGES, move=0.45, hold=0.2, wait=1200, fade=0.15)
    previews(d, caption=False, notebook=True)

    # Light theme.
    d.cam(FULL, seconds=0.5)
    d.click("role:button label:Theme", move=0.6, hold=0.3, wait=500)
    d.click("role:menuitem label:Light", move=0.35, hold=0.1, wait=900, fade=0.4)
    d.caption("Light, dark, or the system's", seconds=2.6, delay=0.3)
    d.click(tab("bat"), move=0.7, hold=0.2, wait=1500, fade=0.2)
    d.cursor_off()
    d.wait(2.2)
    d.end(4.0, "Tenon", "A git client for Windows, macOS and Linux")


def sprites(d):
    """Focused demo of pixel art, sprite sheet Grid/Animate and native .aseprite diffing."""
    d.setup(tab("lighthouse"), wait=1500)
    d.setup(('role:listitem label:"assets/hero_run.png"', 90), wait=1200)
    d.snap(wait=300, fade=0)
    d.caption("Sprite sheets wrap into a crisp grid, ", "automatically", seconds=2.8, delay=0.2)
    d.cam((1300, 480, 1.25), seconds=0.8)
    d.wait(1.6)

    d.cursor_on()
    d.caption("Step through or animate frames ", "side by side", seconds=3.4, delay=0.2)
    d.click("role:tab label:Animate", move=0.45, hold=0.2, wait=900)
    d.cam((1300, 480, 1.3), seconds=0.6)
    d.wait(1.4)

    d.caption("Crisp pixels, pixel grid, ", "and instant backdrop switching", seconds=3.2, delay=0.1)
    d.click('role:button label:"Pause animation"', move=0.4, hold=0.15, wait=300)
    d.click('role:button label:"Pixel grid (400%+)"', move=0.4, hold=0.2, wait=500)
    d.click('role:button label:"Backdrop: Checkerboard"', move=0.35, hold=0.2, wait=700)
    d.wait(1.2)

    d.caption("Inspect changed pixels frame by frame", seconds=2.4, delay=0.1)
    d.click("role:tab label:Difference", move=0.4, hold=0.2, wait=800)
    d.wait(1.4)

    # Restore clean side-by-side + dark checker, then showcase native .aseprite diffing.
    d.click("role:tab label:\"Side by side\"", move=0.35, hold=0.1, wait=400)
    d.click('role:button label:"Pixel grid (400%+)"', move=0.3, hold=0.1, wait=200)
    for label in (
        "Backdrop: Light checkerboard",
        "Backdrop: Dark",
        "Backdrop: Light",
        "Backdrop: Neutral gray",
    ):
        d.setup(f'role:button label:"{label}"', wait=150)

    d.cam(FULL, seconds=0.5)
    d.caption("Native .aseprite previews, ", "with layers, frames and tags", seconds=3.6, delay=0.15)
    d.click(('role:listitem label:"assets/beacon.aseprite"', 90), move=0.5, hold=0.2, wait=1000)
    d.cam((1300, 480, 1.3), seconds=0.6)
    d.wait(1.2)
    d.click('role:button label:"All frames"', move=0.45, hold=0.2, wait=700)
    d.click('role:button label:"Idle"', move=0.3, hold=0.2, wait=900)
    d.click("role:tab label:Grid", move=0.4, hold=0.2, wait=900)
    d.cursor_off()
    d.cam(FULL, seconds=0.5)
    d.wait(1.2)


if __name__ == "__main__":
    name, out = sys.argv[1], sys.argv[2]
    repos = sys.argv[3] if len(sys.argv) > 3 else "/tmp/tenon-video/repos"
    d = Director(out, repos)
    {"hero": hero, "tour": tour, "sprites": sprites}[name](d)
    d.save()
    print(f"{name}: {d.shots} screenshots, {d.t:.1f} s")
