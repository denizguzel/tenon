#!/bin/sh
# Records one of the site's demo videos from scratch: fresh demo repositories, the
# recording window, the scene played in it, the frames, and the encoded files in
# site/public/media/.
# Usage: scripts/video/make.sh hero|tour [--check]
#   --check stops after recording, so the screenshots in $VIDEO_OUT/NAME can be looked at.
# Needs WSL with Windows interop, a second monitor of 2560x1440 for the window (see
# README.md), uv and ffmpeg.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
name=$1
work=${VIDEO_OUT:-/tmp/tenon-video}
repos="$work/repos"
scene="$work/$name"
frames="$work/$name-frames"
case "$name" in
    hero) media=tenon-demo poster=105 ;;
    tour) media=tenon-tour poster=575 ;;
    *) echo "make.sh: hero or tour" >&2; exit 2 ;;
esac

"$here/demo-repos.sh" "$repos"
VIDEO_OUT="$work" "$here/window.sh" "$repos"
sleep 2
rm -rf "$scene" "$frames"
python3 "$here/scenes.py" "$name" "$scene" "$repos"
[ "${2:-}" = --check ] && exit 0
uv run -q --with pillow python "$here/compose.py" "$scene" "$frames"
"$here/encode.sh" "$frames" "$here/../../site/public/media" "$media" "$poster"
