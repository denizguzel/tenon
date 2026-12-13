"""Plays a scene in the recording window and writes down when what happens in the video.

A scene is a script of steps (click here, type this, run that in the terminal). The
director carries each step out in the real window through scripts/dev/input.sh, saves a
screenshot after it, and records on the video's own clock: which screenshot shows from
when, where the drawn cursor moves, where it clicks, the camera, captions, highlight rings
and the terminal card. The app's real timing does not matter; the video's clock only
advances by the durations the scene asks for. compose.py turns the result
(timeline.json plus the screenshots) into frames.

Coordinates are pixels of the window's screenshot (2560x1380 on the recording monitor).
"""
import json
import os
import subprocess
import time

HERE = os.path.dirname(os.path.abspath(__file__))
INPUT = os.path.join(HERE, "..", "dev", "input.sh")

FULL = None  # the camera showing the whole stage
PARK = "1280,1372"  # an empty spot on the status bar


class Director:
    def __init__(self, out_dir, repos):
        self.out = out_dir
        self.repos = repos
        os.makedirs(out_dir, exist_ok=True)
        self.t = 0.0
        self.shots = 0
        self.states = []         # (t, image, crossfade)
        self.camera = [(0.0, FULL)]
        self.cursor = []         # (t, u, v)
        self.cursor_spans = []   # [t0, t1]
        self.cursor_pos = (1500, 760)
        self.clicks = []         # (t, u, v)
        self.rings = []          # (t0, t1, box)
        self.captions = []       # (t0, t1, text, accent)
        self.terminals = []
        self.end_card = None

    # ------------------------------------------------------------ the real window

    def input(self, *args, shot=True, wait=400):
        """Runs input.sh with ARGS; with SHOT, saves a screenshot and returns its name."""
        cmd = [INPUT, *map(str, args), "--wait", str(wait)]
        name = None
        if shot:
            self.shots += 1
            name = f"s{self.shots:03d}"
            cmd += ["--out", os.path.join(self.out, name + ".png")]
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
        return name

    def shell(self, repo, command):
        """Runs COMMAND in demo repository REPO, outside the window."""
        subprocess.run(["sh", "-c", command], cwd=os.path.join(self.repos, repo), check=True)

    def setup(self, *args, wait=400):
        """A step that is done before the video starts or between shots: not filmed."""
        self.input(*args, shot=False, wait=wait)

    # ------------------------------------------------------------ the video's clock

    def wait(self, seconds):
        self.t += seconds

    def show(self, image, fade=0.12, at=None):
        self.states.append((self.t if at is None else at, image, fade))

    def snap(self, wait=400, fade=0.12):
        """Saves a screenshot of the window as it is now and shows it from now on."""
        name = self.input(shot=True, wait=wait)
        self.show(name, fade)
        return name

    def cam(self, target, seconds=0.7):
        """Moves the camera to TARGET ((u, v, zoom) or FULL) over SECONDS, from now on,
        or from when the move before it ends. Does not advance the clock."""
        t0, last = self.camera[-1]
        if t0 < self.t:
            self.camera.append((self.t, last))
        start = max(t0, self.t)
        self.camera.append((start + seconds, target))

    def cursor_on(self):
        self.cursor_spans.append([self.t, None])
        self.cursor.append((self.t, *self.cursor_pos))

    def cursor_off(self):
        self.cursor_spans[-1][1] = self.t

    def move(self, u, v, seconds=0.45):
        self.cursor.append((self.t, *self.cursor_pos))
        self.t += seconds
        self.cursor_pos = (u, v)
        self.cursor.append((self.t, u, v))

    def click(self, u, v, move=0.45, hold=0.5, wait=500, fade=0.12, extra=()):
        """Moves the drawn cursor to (U, V), clicks there in the window and shows the
        result. EXTRA are further input.sh arguments (--right, --mods shift, ...)."""
        self.move(u, v, move)
        self.clicks.append((self.t, u, v))
        # The pointer then rests on the status bar, so no tooltip shows in the screenshot.
        name = self.input("--click", f"{u},{v}", *extra, "--hover", PARK, wait=wait)
        self.show(name, fade, at=self.t + 0.06)
        self.t += hold
        return name

    def hover(self, u, v, move=0.35, hold=0.3, wait=400, fade=0.1):
        self.move(u, v, move)
        name = self.input("--hover", f"{u},{v}", wait=wait)
        self.show(name, fade, at=self.t)
        self.t += hold
        return name

    def type(self, text, step=0.055, hold=0.3):
        """Types TEXT into the focused field, one screenshot per character."""
        for ch in text:
            # input.sh's text command trims the line, so a space goes as a key.
            key = ("--keys", "space") if ch == " " else ("--type", ch)
            name = self.input(*key, wait=60)
            self.show(name, 0)
            self.t += step
        self.t += hold

    def drag(self, v, xs, step=0.05, wait=60):
        """Drags something along y = V through the x positions XS (the first is where it
        is grabbed), one screenshot per position."""
        x0 = xs[0]
        self.move(x0, v)
        self.clicks.append((self.t, x0, v))
        for x in xs[1:]:
            name = self.input("--click", f"{x0},{v}", "--drag", f"{x},{v}", wait=wait)
            self.t += step
            self.cursor.append((self.t, x, v))
            self.show(name, 0)
            x0 = x
        self.cursor_pos = (x0, v)

    def caption(self, text, accent="", seconds=2.5, delay=0.0):
        t0 = self.t + delay
        self.captions.append((t0, t0 + seconds, text, accent))

    def ring(self, box, seconds=1.6, delay=0.0):
        t0 = self.t + delay
        self.rings.append((t0, t0 + seconds, box))

    def terminal(self, repo, command, typing=1.4, after=1.9, settle=0.6):
        """Shows a terminal card that types COMMAND and runs it in REPO for real; the
        window's screenshot after it shows the change. Advances the clock to the Enter."""
        t0 = self.t
        self.t += 0.35
        type0 = self.t
        self.t += typing
        enter = self.t + 0.1
        self.terminals.append({"t0": t0, "t1": enter + after, "type0": type0,
                               "type1": self.t, "enter": enter, "repo": repo,
                               "command": command})
        self.shell(repo, command)
        time.sleep(settle)
        self.t = enter
        name = self.input(shot=True, wait=100)
        # Tenon shows the change ~17 ms after it is saved: one or two frames later.
        self.show(name, 0.12, at=enter + 0.05)
        return name

    def end(self, card_seconds=0.0, title="", line=""):
        if card_seconds:
            self.end_card = {"t0": self.t, "title": title, "line": line}
            self.t += card_seconds

    def save(self, duration=None):
        if self.cursor_spans and self.cursor_spans[-1][1] is None:
            self.cursor_spans[-1][1] = self.t
        timeline = {
            "duration": duration or self.t,
            "states": self.states,
            "camera": self.camera,
            "cursor": self.cursor,
            "cursor_spans": self.cursor_spans,
            "clicks": self.clicks,
            "rings": self.rings,
            "captions": self.captions,
            "terminals": self.terminals,
            "end_card": self.end_card,
            "distro": os.environ.get("WSL_DISTRO_NAME", "Linux"),
        }
        with open(os.path.join(self.out, "timeline.json"), "w") as f:
            json.dump(timeline, f, indent=1)
