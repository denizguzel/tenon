#!/bin/sh
# Writes Phosphor icons (regular weight) to crates/tenon-kit/assets/icons/<name>.svg from the
# pinned @iconify-json/ph package. crates/tenon-kit/build.rs turns every SVG there into a `Ph`
# variant, including the few that are not Phosphor's (fa-*.svg, vendored by hand).
# Usage: scripts/fetch-icons.sh [NAME...]   (no names: refresh the existing icons)
#   NAME is a Phosphor name such as git-branch or magnifying-glass.
set -eu
version=1.2.2
url="https://registry.npmjs.org/@iconify-json/ph/-/ph-$version.tgz"
root=$(cd "$(dirname "$0")/.." && pwd)
dest="$root/crates/tenon-kit/assets/icons"
mkdir -p "$dest"

if [ $# -eq 0 ]; then
    # fa-*.svg are not Phosphor's (the Linux logo is Font Awesome's) and stay as they are.
    set -- $(cd "$dest" && for f in *.svg; do
        case "$f" in fa-*) continue ;; esac
        [ -e "$f" ] && echo "${f%.svg}"
    done)
    [ $# -gt 0 ] || { echo "no icons in $dest; pass names" >&2; exit 1; }
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/pkg"
curl -fsSL "$url" -o "$tmp/ph.tgz"
tar -xzf "$tmp/ph.tgz" -C "$tmp/pkg"

python3 -I - "$tmp/pkg/package/icons.json" "$dest" "$@" <<'EOF'
import json
import sys

data = json.load(open(sys.argv[1], encoding="utf-8"))
dest = sys.argv[2]
icons, aliases = data["icons"], data.get("aliases", {})
size = (data.get("width", 256), data.get("height", 256))
missing = []
for name in sys.argv[3:]:
    key = name
    while key not in icons and key in aliases:
        key = aliases[key]["parent"]
    if key not in icons:
        missing.append(name)
        continue
    svg = (
        '<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="{1}" '
        'viewBox="0 0 {0} {1}">{2}</svg>\n'.format(*size, icons[key]["body"])
    )
    with open(f"{dest}/{name}.svg", "w", encoding="utf-8", newline="\n") as out:
        out.write(svg)
if missing:
    sys.exit("unknown Phosphor icons: " + " ".join(missing))
EOF

cat >"$dest/LICENSE" <<'EOF'
MIT License

Copyright (c) 2023 Phosphor Icons

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
EOF
echo "$# icons in $dest"
