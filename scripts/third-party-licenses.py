#!/usr/bin/env python3
"""Writes THIRD_PARTY_LICENSES.md: the licenses of everything shipped in Tenon.

Covers the Rust crates linked into `tenon.exe` (Windows) and the WSL agent (Linux,
musl), found with `cargo tree` by following normal dependencies from the two binaries,
with each crate's license files read from its source in the Cargo registry,
plus the parts that are not crates (`OTHERS` below). Identical license texts are
printed once, with every crate that uses them.

    scripts/third-party-licenses.py          # rewrite the file
    scripts/third-party-licenses.py --check  # fail when it is out of date (CI)
"""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD_PARTY_LICENSES.md"

# (binary package, target) pairs whose dependencies ship.
SHIPPED = [
    ("tenon", "x86_64-pc-windows-msvc"),
    ("tenon", "x86_64-unknown-linux-gnu"),
    ("tenon-agent", "x86_64-unknown-linux-musl"),
]

LICENSE_FILE = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE)", re.IGNORECASE)

# Not crates: shipped files, the C library the agent links, and pictures downloaded at
# run time. (name, what it is, license, text or None when the license is named only)
OTHERS = [
    (
        "Phosphor Icons",
        "the icons, vendored under crates/tenon-kit/assets/icons",
        "MIT",
        (ROOT / "crates/tenon-kit/assets/icons/LICENSE").read_text(encoding="utf-8"),
    ),
    (
        "Font Awesome Free",
        "the Linux logo, vendored as crates/tenon-kit/assets/icons/fa-linux.svg "
        "(https://fontawesome.com)",
        "CC-BY-4.0",
        None,
    ),
    (
        "musl libc",
        "the C library linked into the static WSL agent (https://musl.libc.org)",
        "MIT",
        None,
    ),
    (
        "DiceBear",
        "generated default avatars, downloaded at run time from api.dicebear.com "
        "(https://www.dicebear.com/licenses/). Glass, Shapes, Rings, Identicon and "
        "Thumbs by DiceBear, Lorelei Neutral by Lisa Wischofsky and Notionists Neutral "
        "by Zoish are CC0 1.0; Fun Emoji by Davis Uche is CC BY 4.0 "
        "(https://creativecommons.org/licenses/by/4.0/); Bottts Neutral by Pablo "
        "Stanley is free for personal and commercial use (https://bottts.com)",
        "CC0-1.0, CC-BY-4.0, Bottts license",
        None,
    ),
    (
        "Gravatar",
        "author pictures, downloaded at run time from gravatar.com when enabled; "
        "each picture belongs to its owner",
        "Gravatar terms of service",
        None,
    ),
]


def metadata(target):
    out = subprocess.run(
        [
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            target,
        ],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)


def shipped_crates(binary, target):
    """The (name, version) of every crate linked into `binary`. From `cargo tree`, which
    leaves out what only tests turn on: `cargo metadata` counts the features of
    dev-dependencies (gpui-kit's `test-support`) and lists the crates they pull in."""
    out = subprocess.run(
        [
            "cargo",
            "tree",
            "--locked",
            "--package",
            binary,
            "--target",
            target,
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--no-dedupe",
            "--format",
            "{p}",
        ],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    # "name v1.2.3", then "(proc-macro)" or a workspace crate's path.
    crates = (line.split() for line in set(out.splitlines()) if line.strip())
    return {(name, version.removeprefix("v")) for name, version, *_ in crates}


def shipped_packages():
    packages = {}
    for binary, target in SHIPPED:
        meta = metadata(target)
        workspace = set(meta["workspace_members"])
        crates = shipped_crates(binary, target)
        for package in meta["packages"]:
            key = (package["name"], package["version"])
            if key in crates and package["id"] not in workspace:
                packages[key] = package
    return packages


def license_texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(
        f for f in folder.iterdir() if f.is_file() and LICENSE_FILE.match(f.name)
    )
    texts = []
    for f in files:
        text = f.read_text(encoding="utf-8", errors="replace").strip()
        if text:
            texts.append(text)
    if not texts and package.get("license_file"):
        path = folder / package["license_file"]
        if path.is_file():
            texts.append(path.read_text(encoding="utf-8", errors="replace").strip())
    return texts


# How a license text names itself, checked in order: (needle, name).
KINDS = [
    ("dual-licensed under the Unlicense and MIT", "Unlicense or MIT License"),
    ("GNU GENERAL PUBLIC LICENSE", "GNU GPL 2.0, one choice of a dual license"),
    ("MIT OR Apache-2.0", "MIT or Apache License 2.0"),
    ("Apache License", "Apache License 2.0"),
    ("Boost Software License", "Boost Software License 1.0"),
    ("Mozilla Public License", "Mozilla Public License 2.0"),
    ("UNICODE LICENSE", "Unicode License"),
    ("Unicode, Inc.", "Unicode License"),
    ("This is free and unencumbered software", "Unlicense"),
    ("CC0", "CC0 1.0"),
    ("Permission is hereby granted, free of charge", "MIT License"),
    ("Permission to use, copy, modify, and/or distribute", "ISC License"),
    ("Permission to use, copy, modify, and distribute", "ISC License"),
    ("Redistribution and use in source and binary forms", "BSD License"),
    ("This software is provided 'as-is'", "zlib License"),
    ("bzip2", "bzip2 License"),
]


def kind(text):
    for needle, name in KINDS:
        if needle.lower() in text.lower():
            return name
    return "Other license"


def fenced(text):
    """`text` in a code block whose fence is longer than any backtick run inside it."""
    longest = max((len(run) for run in re.findall(r"`+", text)), default=0)
    fence = "`" * max(3, longest + 1)
    return [fence, text.strip(), fence]


def render():
    packages = shipped_packages()
    groups = {}  # license text -> crate labels
    unlisted = []  # crates without a license file in their source
    for (name, version), package in sorted(packages.items()):
        label = f"{name} {version}"
        expression = package.get("license") or "see its repository"
        texts = license_texts(package)
        if not texts:
            unlisted.append(f"- {label} ({expression})")
            continue
        for text in texts:
            groups.setdefault(text, []).append(label)

    lines = [
        "# Third-party licenses",
        "",
        "Tenon is licensed under the MIT License (see `LICENSE`). It ships the",
        "software listed here, each under its own license. Generated by",
        "`scripts/third-party-licenses.py`; do not edit by hand.",
        "",
        "## Other components",
        "",
    ]
    for name, what, license, _ in OTHERS:
        lines.append(f"- **{name}**: {what}. License: {license}.")
    lines.append("")
    for name, _, _, text in OTHERS:
        if text:
            lines += [f"### {name}", ""] + fenced(text) + [""]
    lines += [
        f"## Rust crates ({len(packages)})",
        "",
        "Each license text below is followed by the crates it applies to.",
        "",
    ]
    for text, crates in sorted(groups.items(), key=lambda item: item[1][0]):
        lines += ["---", "", "Used by: " + ", ".join(crates), "", "License: " + kind(text), ""]
        lines += fenced(text) + [""]
    if unlisted:
        lines += [
            "## Crates without a license file in their source",
            "",
            "Their license is the one named in their package metadata:",
            "",
        ] + unlisted + [""]
    return "\n".join(lines)


def main():
    text = render()
    if "--check" in sys.argv[1:]:
        current = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if current != text:
            sys.exit(
                "THIRD_PARTY_LICENSES.md is out of date: run "
                "scripts/third-party-licenses.py"
            )
        return
    OUT.write_text(text, encoding="utf-8")
    print(f"wrote {OUT.relative_to(ROOT)} ({len(text) // 1024} KiB)")


if __name__ == "__main__":
    main()
