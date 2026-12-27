#!/bin/sh
# Records one of the site's demo videos from scratch: fresh demo repositories, the
# recording window, the scene played in it, the frames, and the encoded files in
# site/public/media/. Or takes the screenshots of docs/images/ the same way.
# Usage: scripts/video/make.sh hero|tour [--check]
#        scripts/video/make.sh shots|gif
#   --check stops after recording, so the screenshots in $VIDEO_OUT/NAME can be looked at.
# Needs WSL with Windows interop, uv and ffmpeg (see README.md).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
name=$1
work=${VIDEO_OUT:-/tmp/tenon-video}
repos="$work/repos"
scene="$work/$name"
frames="$work/$name-frames"
images="$here/../../docs/images"
size="1536 828"
case "$name" in
    hero) media=tenon-demo poster=105 ;;
    tour) media=tenon-tour poster=825 ;;
    sprites) media=tenon-sprites poster=60 ;;
    shots) size="1440 860" ;;
    gif) size="880 520" ;;
    *) echo "make.sh: hero, tour, sprites, shots or gif" >&2; exit 2 ;;
esac

"$here/demo-repos.sh" "$repos"
VIDEO_OUT="$work" VIDEO_SIZE="$size" "$here/window.sh" "$repos"
sleep 2
rm -rf "$scene" "$frames"
case "$name" in
    shots)
        uv run -q --with pillow python "$here/shots.py" "$scene" "$repos"
        for image in history-dark history-light local-changes ai-commit merge-dialog \
            conflict-editor worktrees previews pixel-previews social-preview; do
            cp "$scene/$image.png" "$images/$image.png"
        done
        exit 0 ;;
    gif)
        uv run -q --with pillow python "$here/live_gif.py" "$scene" "$images/live-refresh.gif" "$repos"
        exit 0 ;;
esac
python3 "$here/scenes.py" "$name" "$scene" "$repos"
[ "${2:-}" = --check ] && exit 0
uv run -q --with pillow python "$here/compose.py" "$scene" "$frames"
"$here/encode.sh" "$frames" "$here/../../site/public/media" "$media" "$poster"
