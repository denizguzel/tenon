#!/bin/sh
# The Linux edit-and-look loop: builds the window for this checkout, starts it as
# tenon-dev (settings in ~/.cache/tenon/dev-config) and saves a screenshot the window
# renders itself. The same script as on macOS; see run-tenon-macos.sh.
# In WSL the window opens through WSLg; drive it with TENON_DEV_LINUX=1 scripts/dev/input.sh
# (without it input.sh talks to the Windows dev window).
# Usage: scripts/dev/run-tenon-linux.sh OUT.png [REPO_PATH] [SETTLE_MS]
exec "$(dirname "$0")/run-tenon-macos.sh" "$@"
