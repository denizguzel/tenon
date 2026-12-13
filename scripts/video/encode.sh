#!/bin/sh
# Encodes the frames compose.py wrote into the files the site plays: NAME.webm (VP9),
# NAME.mp4 (H.264, for browsers without VP9) and NAME-poster.jpg (frame POSTER).
# Usage: scripts/video/encode.sh FRAMES_DIR OUT_DIR NAME [POSTER_FRAME]
set -eu
frames=$1 out=$2 name=$3 poster=${4:-105}
mkdir -p "$out"
ffmpeg -loglevel error -y -framerate 30 -i "$frames/f%04d.png" \
    -c:v libvpx-vp9 -b:v 0 -crf 34 -row-mt 1 -deadline good -pix_fmt yuv420p "$out/$name.webm"
ffmpeg -loglevel error -y -framerate 30 -i "$frames/f%04d.png" \
    -c:v libx264 -preset slow -crf 23 -pix_fmt yuv420p -movflags +faststart "$out/$name.mp4"
ffmpeg -loglevel error -y -i "$frames/$(printf 'f%04d.png' "$poster")" -q:v 3 "$out/$name-poster.jpg"
ls -l "$out/$name.webm" "$out/$name.mp4" "$out/$name-poster.jpg"
