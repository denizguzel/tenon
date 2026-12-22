#!/usr/bin/env python3
"""Mirrors the sources a Windows build needs to the Windows disk, writing only what changed.

Usage: scripts/dev/mirror.py CHECKOUT MIRROR

Every file operation on the Windows disk goes over 9P and costs about a millisecond, so
this never looks at the mirror to find out what changed: it compares the checkout (on ext4)
with a manifest of what it wrote last time, kept in ~/.cache/tenon/mirrors. Without a
manifest, or when the mirror is gone, it compares the contents once.

Only what cargo reads is mirrored (`SOURCES`), and of it what git knows or would add, so
ignored files (node_modules, build output) never cross. A new file outside `crates/` that a
crate includes has to be added to `SOURCES`; the build says so by not finding it.

A copied file gets the current time, not the checkout's: a file edited while the last build
ran would otherwise look older than that build's output, and cargo would skip it.
"""

import json
import os
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SOURCES = [
    ".cargo",
    "Cargo.lock",
    "Cargo.toml",
    "LICENSE",
    "THIRD_PARTY_LICENSES.md",
    "clippy.toml",
    "crates",
    "rust-toolchain.toml",
]


def sources(checkout: Path) -> dict[str, list[int]]:
    """The files to mirror, with what tells that one changed."""
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", *SOURCES],
        cwd=checkout,
        check=True,
        capture_output=True,
    ).stdout.decode()
    files = {}
    for name in filter(None, listed.split("\0")):
        try:
            stat = os.stat(checkout / name)
        except FileNotFoundError:
            continue  # Deleted, but still in the index.
        files[name] = [stat.st_mtime_ns, stat.st_size, stat.st_ino]
    return files


def differs(source: Path, target: Path) -> bool:
    try:
        return source.read_bytes() != target.read_bytes()
    except FileNotFoundError:
        return True


def copy(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)


def main() -> None:
    checkout, mirror = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
    state = Path.home() / ".cache/tenon/mirrors" / (str(mirror).strip("/").replace("/", "-") + ".json")
    files = sources(checkout)
    try:
        known = json.loads(state.read_text())
    except (FileNotFoundError, ValueError):
        known = None
    if known and (known["checkout"] != str(checkout) or not (mirror / "Cargo.toml").exists()):
        known = None

    with ThreadPoolExecutor(16) as pool:
        if known:
            before = known["files"]
            changed = [name for name, stat in files.items() if before.get(name) != stat]
            gone = [name for name in before if name not in files]
        else:
            different = pool.map(lambda name: differs(checkout / name, mirror / name), files)
            changed = [name for name, differ in zip(files, different) if differ]
            there = (p for p in (mirror / "crates").rglob("*") if p.is_file())
            gone = [name for p in there if (name := p.relative_to(mirror).as_posix()) not in files]
        # An interrupted run compares the contents again.
        if changed or gone:
            state.unlink(missing_ok=True)
        for name in gone:
            (mirror / name).unlink(missing_ok=True)
        list(pool.map(lambda name: copy(checkout / name, mirror / name), changed))

    if changed or gone or not known:
        state.parent.mkdir(parents=True, exist_ok=True)
        partial = state.with_suffix(".tmp")
        partial.write_text(json.dumps({"checkout": str(checkout), "files": files}))
        partial.replace(state)


if __name__ == "__main__":
    main()
