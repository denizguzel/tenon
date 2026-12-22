#!/usr/bin/env python3
"""Talks to gpui-kit's driver (`gpui_kit::driver`) in the running tenon-dev window.

The driver reads one command per line and answers each with one line of JSON
(https://gpui-kit.com/docs/driver.md). On macOS and Linux the window serves it on a Unix
socket itself (GPUI_KIT_DRIVER=socket:PATH). On Windows the driver only reads standard
input, so `serve` starts the window from WSL with its standard input and output on pipes
and offers them on a Unix socket in WSL: every client then talks to a socket, whatever
the platform.

    driver.py serve SOCKET LOG -- PROGRAM [ARGS...]
        Starts PROGRAM (GPUI_KIT_DRIVER=stdin must reach it) and relays SOCKET to it until
        it exits. PROGRAM's standard error and anything it prints that is not a reply go
        to LOG. For a Windows program, the file of `screenshot` and `record start` is
        translated to a Windows path, so clients always name WSL paths.
    driver.py alive SOCKET
        Whether something serves SOCKET (status 0) or not (status 1).
    driver.py send SOCKET [COMMAND...]
        Sends the commands (or standard input's lines), prints each reply and stops at
        the first failure, with status 1.
    driver.py input SOCKET [--click X,Y] ...
        What scripts/dev/input.sh does; see there.
"""

import argparse
import json
import os
import queue
import shlex
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import threading
import time


# --- serve -------------------------------------------------------------------------------


def serve(socket_path, log_path, program):
    if live(socket_path):
        sys.exit(f"driver.py: {socket_path} is in use by another relay")
    if os.path.lexists(socket_path):
        if not stat.S_ISSOCK(os.lstat(socket_path).st_mode):
            sys.exit(f"driver.py: {socket_path} exists and is not a socket")
        os.remove(socket_path)

    log = open(log_path, "ab", buffering=0)
    windows = program[0].lower().endswith(".exe")
    # Started from C:\ like a Windows shortcut would: a WSL working directory would reach
    # the window as a \\wsl.localhost path.
    cwd = "/mnt/c" if windows and os.path.isdir("/mnt/c") else None
    child = subprocess.Popen(
        program, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log, cwd=cwd
    )
    replies = queue.Queue()

    def read_replies():
        for raw in child.stdout:
            line = raw.decode("utf-8", "replace").rstrip("\r\n")
            if line.startswith("{"):
                replies.put(line)
            elif line:
                log.write(raw)
        replies.put(None)

    threading.Thread(target=read_replies, daemon=True).start()
    lock = threading.Lock()

    def relay(line):
        if windows:
            line = windows_paths(line)
        with lock:
            try:
                child.stdin.write((line + "\n").encode())
                child.stdin.flush()
            except OSError:
                return None
            return replies.get()

    def handle(connection):
        with connection, connection.makefile("rwb", buffering=0) as stream:
            for raw in stream:
                line = raw.decode("utf-8", "replace").strip()
                if not line or line.startswith("#"):
                    continue
                reply = relay(line)
                if reply is None:
                    stream.write(error_reply("the window has quit") + b"\n")
                    return
                stream.write(reply.encode() + b"\n")

    listener = bind_private(socket_path)

    def accept():
        while True:
            try:
                connection, _ = listener.accept()
            except OSError:
                return
            threading.Thread(target=handle, args=(connection,), daemon=True).start()

    threading.Thread(target=accept, daemon=True).start()
    try:
        code = child.wait()
    except KeyboardInterrupt:
        child.terminate()
        code = child.wait()
    finally:
        listener.close()
        try:
            os.remove(socket_path)
        except FileNotFoundError:
            pass
    sys.exit(code)


def bind_private(path):
    """Binds in a fresh 0700 directory, makes the socket 0600, then moves it into place."""
    private = tempfile.mkdtemp(prefix=".driver-", dir=os.path.dirname(path) or ".")
    staged = os.path.join(private, "socket")
    listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        listener.bind(staged)
        os.chmod(staged, 0o600)
        os.rename(staged, path)
    finally:
        shutil.rmtree(private, ignore_errors=True)
    listener.listen(8)
    return listener


def windows_paths(line):
    """`screenshot FILE` and `record start FILE` with FILE as Windows sees it."""
    try:
        tokens = shlex.split(line)
    except ValueError:
        return line
    if tokens[:1] == ["screenshot"] and len(tokens) == 2:
        at = 1
    elif tokens[:2] == ["record", "start"] and len(tokens) >= 3:
        at = 2
    else:
        return line
    path = os.path.abspath(tokens[at])
    os.makedirs(os.path.dirname(path), exist_ok=True)
    converted = subprocess.run(
        ["wslpath", "-w", path], capture_output=True, text=True, check=False
    ).stdout.strip()
    if converted:
        # Single quotes keep the backslashes as they are.
        tokens[at] = converted
    return " ".join(f"'{token}'" if " " in token or "\\" in token else token for token in tokens)


# --- client ------------------------------------------------------------------------------


def live(path):
    probe = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        probe.connect(path)
        return True
    except OSError:
        return False
    finally:
        probe.close()


def error_reply(message):
    return json.dumps({"ok": False, "error": message}).encode()


# How long the window has to stay the same to count as settled, in seconds.
STILL = 0.3


class Driver:
    def __init__(self, path, timeout=30.0):
        deadline = time.monotonic() + timeout
        while True:
            self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            try:
                self.socket.connect(path)
                break
            except OSError:
                self.socket.close()
                if time.monotonic() > deadline:
                    raise SystemExit(
                        f"driver.py: nothing serves {path}; start the window with "
                        "scripts/dev/run-tenon.sh (run-tenon-macos.sh, run-tenon-linux.sh)"
                    )
                time.sleep(0.1)
        self.path = path
        self.stream = self.socket.makefile("rwb", buffering=0)

    def run(self, command, echo=False):
        """Sends one command and returns its reply; a failure ends the program."""
        self.stream.write(command.encode() + b"\n")
        raw = self.stream.readline()
        if not raw:
            raise SystemExit(f"driver.py: {command}: the window closed the connection")
        reply = json.loads(raw)
        if echo:
            print(raw.decode().rstrip())
        if not reply.get("ok"):
            raise SystemExit(f"driver.py: {command}: {reply.get('error')}")
        if "scale" in reply:
            self.remember_scale(reply["scale"])
        return reply

    def settled_screenshot(self, out, limit):
        """Saves a screenshot once the window has looked the same for STILL seconds, or
        after `limit` seconds. Shorter pauses are ordinary: a repository that is being read
        leaves an empty pane unchanged for a moment."""
        started = time.monotonic()
        last, since = None, started
        while True:
            self.run(f"screenshot {out}")
            with open(out, "rb") as file:
                picture = file.read()
            now = time.monotonic()
            if picture != last:
                last, since = picture, now
            if now - since >= STILL or now - started >= limit:
                return
            self.run("wait 40")

    # The scale of the window's last screenshot: input.sh's coordinates are its pixels,
    # the driver's are logical ones.
    def scale_file(self):
        return self.path + ".scale"

    def remember_scale(self, scale):
        with open(self.scale_file(), "w") as file:
            file.write(str(scale))

    def scale(self):
        try:
            with open(self.scale_file()) as file:
                return float(file.read())
        except (OSError, ValueError):
            pass
        probe = os.path.join(tempfile.gettempdir(), f"tenon-driver-scale-{os.getpid()}.png")
        try:
            return float(self.run(f"screenshot {probe}")["scale"])
        except SystemExit:
            # No screenshots from this window (Linux): its pictures come from elsewhere
            # (shot-linux.sh) at the window's own pixels.
            self.remember_scale(1.0)
            return 1.0
        finally:
            try:
                os.remove(probe)
            except FileNotFoundError:
                pass


def send(path, commands):
    driver = Driver(path)
    lines = commands or (line.rstrip("\n") for line in sys.stdin)
    for line in lines:
        if line.strip() and not line.lstrip().startswith("#"):
            driver.run(line.strip(), echo=True)


# --- input.sh ----------------------------------------------------------------------------


def input_main(path, argv):
    parser = argparse.ArgumentParser(prog="input.sh", add_help=True)
    parser.add_argument("--click")
    parser.add_argument("--on", help="a selector instead of --click X,Y, e.g. 'label:Stage'")
    parser.add_argument("--drag")
    parser.add_argument("--double", action="store_true")
    parser.add_argument("--clicks", type=int, default=1)
    parser.add_argument("--right", action="store_true")
    parser.add_argument("--mods", default="")
    parser.add_argument("--keys", default="")
    parser.add_argument("--type")
    parser.add_argument("--hover")
    parser.add_argument("--scroll", type=int, default=0)
    parser.add_argument("--find", action="append", default=[])
    parser.add_argument("--do", action="append", default=[], dest="commands")
    parser.add_argument("--wait", type=int, default=300)
    parser.add_argument("--settled", type=int, default=0)
    parser.add_argument("--out")
    parser.add_argument("--shot-with", help=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    driver = Driver(path)
    scale = None

    def at(text):
        nonlocal scale
        if scale is None:
            scale = driver.scale()
        x, y = (float(value) for value in text.split(","))
        return f"{x / scale:g} {y / scale:g}"

    # `ctrl-shift` as in GPUI's keystrokes; the driver lists them: `ctrl,shift`.
    mods = ",".join(
        "secondary" if name == "primary" else name for name in args.mods.split("-") if name
    )
    mods = f" mods={mods}" if mods else ""
    acted = False
    target = at(args.click) if args.click else args.on
    if target:
        acted = True
        if args.drag:
            driver.run(f"drag {target} {at(args.drag)} steps=10{mods}")
        else:
            count = max(args.clicks, 2 if args.double else 1)
            button = " right" if args.right else ""
            driver.run(f"click {target}{button} count={count}{mods}")
    for key in args.keys.split():
        acted = True
        driver.run(f"key {key}")
    if args.type is not None:
        acted = True
        driver.run("type " + json.dumps(args.type))
    for command in args.commands:
        acted = True
        driver.run(command, echo=True)
    for selector in args.find:
        reply = driver.run(f"find {selector}")
        for element in reply.get("elements", []):
            bounds = element.get("bounds") or {}
            print(json.dumps({key: element.get(key) for key in ("role", "label", "value")}
                             | {"bounds": bounds, "visible": element.get("visible")},
                             ensure_ascii=False))
    if args.hover:
        driver.run(f"move {at(args.hover)}")
        if args.scroll:
            # Three lines per notch, as Windows scrolls by default; positive scrolls down.
            driver.run(f"scroll {at(args.hover)} 0 {-3 * args.scroll} line")
    elif acted:
        # The driver has no "pointer left the window": park it in the bottom right corner,
        # where the status bar has nothing to hover, so no hover state stays behind.
        window = next(
            (w for w in driver.run("windows")["windows"] if w.get("target")), None
        )
        if window:
            driver.run(f"move {window['width'] - 2:g} {window['height'] - 2:g}")
    if args.out:
        if args.settled and not args.shot_with:
            driver.settled_screenshot(os.path.abspath(args.out), args.settled / 1000)
            return
        if args.wait:
            driver.run(f"wait {args.wait}")
        if args.shot_with:
            subprocess.run([args.shot_with, os.path.abspath(args.out)], check=True)
        else:
            driver.run(f"screenshot {os.path.abspath(args.out)}")


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    command, path, rest = sys.argv[1], sys.argv[2], sys.argv[3:]
    if command == "serve":
        if len(rest) < 3 or rest[1] != "--":
            sys.exit("usage: driver.py serve SOCKET LOG -- PROGRAM [ARGS...]")
        serve(path, rest[0], rest[2:])
    elif command == "alive":
        sys.exit(0 if live(path) else 1)
    elif command == "send":
        send(path, rest)
    elif command == "input":
        input_main(path, rest)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
