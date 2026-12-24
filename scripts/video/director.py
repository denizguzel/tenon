"""Plays a scene in the recording window and writes down when what happens in the video.

A scene is a script of steps (click here, type this, run that in the terminal). The
director carries each step out in the real window through gpui-kit's driver
(scripts/dev/driver.py), saves a screenshot after it, and records on the video's own clock: which screenshot shows from
when, where the drawn cursor moves, where it clicks, the camera, captions, highlight rings
and the terminal card. The app's real timing does not matter; the video's clock only
advances by the durations the scene asks for. compose.py turns the result
(timeline.json plus the screenshots) into frames.

Places are elements by their accessible label or role ('label:Commit', 'role:tab
label:bat nth=0'; `scripts/dev/input.sh --find role:button` lists them), so most steps
survive a change of the layout, or pixels of the window's screenshot, (x, y), where the
driver knows no element, such as a line of a diff.
"""
import json
import os
import subprocess
import sys
import time
import urllib.request

import ai_server

HERE = os.path.dirname(os.path.abspath(__file__))
DEV = os.path.join(HERE, "..", "dev")
sys.path.insert(0, DEV)
from driver import Driver  # noqa: E402  (scripts/dev/driver.py)

FULL = None  # the camera showing the whole stage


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
        socket = subprocess.run([os.path.join(DEV, "driver-socket.sh")], check=True,
                                capture_output=True, text=True).stdout.strip()
        self.driver = Driver(socket)
        self.scale = self.driver.scale()
        window = next(w for w in self.driver.run("windows")["windows"] if w.get("target"))
        self.window = window["width"], window["height"]

    # ------------------------------------------------------------ the real window

    def element(self, selector):
        """The first visible element SELECTOR matches, waiting for it to appear."""
        for _ in range(50):
            found = [e for e in self.driver.run(f"find {selector}").get("elements", [])
                     if e.get("visible")]
            if found:
                return found[0]
            self.driver.run("wait 100")
        raise SystemExit(f"director.py: nothing visible matches {selector}")

    def box(self, selector):
        """The element's box in screenshot pixels: (x0, y0, x1, y1)."""
        b = self.element(selector)["bounds"]
        return tuple(round(v * self.scale) for v in
                     (b["x"], b["y"], b["x"] + b["width"], b["y"] + b["height"]))

    def at(self, place):
        """A place as screenshot pixels: a selector's center, (selector, dx) for DX pixels
        from its left edge, or (x, y) as it is."""
        dx = None
        if not isinstance(place, str):
            if not isinstance(place[0], str):
                return place
            place, dx = place
        x0, y0, x1, y1 = self.box(place)
        return (x0 + x1) // 2 if dx is None else x0 + dx, (y0 + y1) // 2

    def point(self, place):
        u, v = self.at(place)
        return f"{u / self.scale:g} {v / self.scale:g}"

    def press(self, place, right=False, mods=""):
        """Clicks in the window, then rests the pointer in the bottom right corner, so no
        hover state or tooltip shows in the screenshot."""
        self.driver.run(f"click {self.point(place)}{' right' if right else ''} count=1"
                        + (f" mods={mods}" if mods else ""))
        self.park()

    def park(self):
        self.driver.run(f"move {self.window[0] - 2:g} {self.window[1] - 2:g}")

    def keys(self, keys):
        for key in keys.split():
            self.driver.run(f"key {key}")

    def picture(self, wait=400):
        """Saves a screenshot after WAIT ms and returns its name."""
        self.shots += 1
        name = f"s{self.shots:03d}"
        if wait:
            self.driver.run(f"wait {wait}")
        self.driver.run(f"screenshot {os.path.join(self.out, name + '.png')}")
        return name

    def settle(self, name, limit=5):
        """Saves NAME.png once the window has stopped changing."""
        self.driver.settled_screenshot(os.path.join(self.out, name + ".png"), limit)

    def open(self, name):
        """A saved screenshot as a Pillow image (shots.py)."""
        from PIL import Image
        return Image.open(os.path.join(self.out, name + ".png")).convert("RGB")

    def shell(self, repo, command):
        """Runs COMMAND in demo repository REPO, outside the window."""
        subprocess.run(["sh", "-c", command], cwd=os.path.join(self.repos, repo), check=True)

    def setup(self, place, wait=400, **how):
        """A click that is done before the video starts or between shots: not filmed."""
        self.press(place, **how)
        self.driver.run(f"wait {wait}")

    # ------------------------------------------------------------ the video's clock

    def wait(self, seconds):
        self.t += seconds

    def show(self, image, fade=0.12, at=None):
        self.states.append((self.t if at is None else at, image, fade))

    def snap(self, wait=400, fade=0.12):
        """Saves a screenshot of the window as it is now and shows it from now on."""
        name = self.picture(wait)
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

    def click(self, place, move=0.45, hold=0.5, wait=500, fade=0.12, right=False, mods=""):
        """Moves the drawn cursor to PLACE, clicks there in the window and shows the
        result."""
        u, v = self.at(place)
        self.move(u, v, move)
        self.clicks.append((self.t, u, v))
        self.press((u, v), right, mods)
        name = self.picture(wait)
        self.show(name, fade, at=self.t + 0.06)
        self.t += hold
        return name

    def hover(self, place, move=0.35, hold=0.3, wait=400, fade=0.1):
        u, v = self.at(place)
        self.move(u, v, move)
        self.driver.run(f"move {self.point((u, v))}")
        name = self.picture(wait)
        self.show(name, fade, at=self.t)
        self.t += hold
        return name

    def type(self, text, step=0.055, hold=0.3):
        """Types TEXT into the focused field, one screenshot per character."""
        for ch in text:
            self.driver.run("type " + json.dumps(ch))
            self.show(self.picture(60), 0)
            self.t += step
        self.t += hold

    def stream(self, button, step=0.17, move=0.5, hold=0.6):
        """Clicks BUTTON, which asks ai_server.py for a commit message, and shows the
        message as it streams in, one screenshot per piece."""
        self.ai("hold")
        self.click(button, move=move, hold=0.35, wait=250)
        for _ in ai_server.chunks():
            self.ai("next")
            self.show(self.picture(60), 0)
            self.t += step
        self.ai("flow")
        self.show(self.picture(700))
        self.t += hold

    def ai(self, pace):
        """Tells ai_server.py how to go on: hold, next or flow."""
        url = f"http://127.0.0.1:{ai_server.PORT}/{pace}"
        urllib.request.urlopen(urllib.request.Request(url, method="POST", data=b"")).close()

    def drag(self, v, xs, step=0.05, wait=60):
        """Drags something along y = V through the x positions XS (the first is where it
        is grabbed), one screenshot per position."""
        x0 = xs[0]
        self.move(x0, v)
        self.clicks.append((self.t, x0, v))
        for x in xs[1:]:
            self.driver.run(f"drag {self.point((x0, v))} {self.point((x, v))} steps=10")
            self.park()
            name = self.picture(wait)
            self.t += step
            self.cursor.append((self.t, x, v))
            self.show(name, 0)
            x0 = x
        self.cursor_pos = (x0, v)

    def caption(self, text, accent="", seconds=2.5, delay=0.0):
        t0 = self.t + delay
        self.captions.append((t0, t0 + seconds, text, accent))

    def ring(self, box, seconds=1.6, delay=0.0):
        if isinstance(box, str):
            box = self.box(box)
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
        name = self.picture(100)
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
        }
        with open(os.path.join(self.out, "timeline.json"), "w") as f:
            json.dump(timeline, f, indent=1)
