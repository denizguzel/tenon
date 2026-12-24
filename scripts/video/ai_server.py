"""A stand-in for a local, OpenAI-compatible model server, for the videos and screenshots.

    python3 ai_server.py [--alive]

It answers every request with the message below, streamed a few words at a time, so recording is
repeatable, needs no model or key and sends nothing anywhere. The recording window's
settings (settings.py) point at it; --alive only tells whether one is running. A scene sets the pace: POST /hold makes the answers
wait, each POST /next then lets one more piece through, and POST /flow lets them run.
"""
import json
import socket
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 8177
MODEL = "local-model"
MESSAGE = (
    "Quit the pager when the output fits on one screen\n\n"
    "Start less with --quit-if-one-screen by default, so short files are printed "
    "straight to the terminal instead of opening a pager."
)


def chunks(size=3):
    """The message in pieces of SIZE words, as a server streams it."""
    words = MESSAGE.split(" ")
    pieces = [" ".join(words[i:i + size]) for i in range(0, len(words), size)]
    return [piece + " " for piece in pieces[:-1]] + pieces[-1:]


class Pace:
    """How many more pieces may go out; None for no limit."""

    def __init__(self):
        self.allowed = None
        self.changed = threading.Condition()

    def set(self, allowed):
        with self.changed:
            self.allowed = allowed
            self.changed.notify_all()

    def add(self):
        with self.changed:
            if self.allowed is not None:
                self.allowed += 1
            self.changed.notify_all()

    def take(self):
        with self.changed:
            self.changed.wait_for(lambda: self.allowed is None or self.allowed > 0, timeout=60)
            if self.allowed is None:
                return 0.02
            self.allowed -= 1
            return 0.0


PACE = Pace()


class Handler(BaseHTTPRequestHandler):
    def reply(self, body):
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.reply({"object": "list", "data": [{"id": MODEL, "object": "model"}]})

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        if self.path in ("/hold", "/next", "/flow"):
            {"/hold": lambda: PACE.set(0), "/next": PACE.add, "/flow": lambda: PACE.set(None)}[self.path]()
            return self.reply({"ok": True})
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        for chunk in chunks():
            time.sleep(PACE.take())
            self.event({"choices": [{"index": 0, "delta": {"content": chunk}, "finish_reason": None}]})
        self.event({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]})
        self.wfile.write(b"data: [DONE]\n\n")

    def event(self, body):
        self.wfile.write(b"data: " + json.dumps({"model": MODEL, **body}).encode() + b"\n\n")
        self.wfile.flush()

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    if "--alive" in sys.argv:
        with socket.socket() as probe:
            sys.exit(probe.connect_ex(("127.0.0.1", PORT)) != 0)
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
