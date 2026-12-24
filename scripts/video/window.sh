#!/bin/sh
# Starts the window the demo videos are recorded from: the driver build with the
# release look (scripts/dev/run-tenon.sh with TENON_DEV_RELEASE_LOOK), with settings of
# its own (%USERPROFILE%\.cache\tenon\video-config) that open the demo repositories of
# demo-repos.sh as tabs, and ai_server.py, which answers its AI requests. Then it gives the
# window the size the pictures are taken in, whatever the monitor.
# Usage: scripts/video/window.sh [REPOS_DIR] [THEME]
#   REPOS_DIR: where demo-repos.sh put them (default /tmp/tenon-video/repos).
#   THEME: dark (default) or light.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repos=${1:-/tmp/tenon-video/repos}
theme=${2:-dark}
distro=${WSL_DISTRO_NAME:?run from WSL}
profile=$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
config="$(wslpath "$profile")/.cache/tenon/video-config"
rm -rf "$config"
mkdir -p "$config"
python3 "$here/settings.py" "$config/settings.json" "$distro" "$repos" "$theme"
TENON_DEV_CONFIG=video-config TENON_DEV_RELEASE_LOOK=1 \
    "$here/../dev/run-tenon.sh" "${VIDEO_OUT:-/tmp/tenon-video}/window.png"
"$here/../dev/input.sh" --do "resize ${VIDEO_SIZE:-1536 828}" >/dev/null

# The AI server lives as long as a recording may take.
python3 "$here/ai_server.py" --alive 2>/dev/null ||
    setsid nohup timeout 2h python3 "$here/ai_server.py" >/dev/null 2>&1 </dev/null &
