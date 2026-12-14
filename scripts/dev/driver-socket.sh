#!/bin/sh
# Prints the Unix socket the dev window's driver is reached on (see scripts/dev/driver.py):
# - the Windows window (run-tenon.sh): the relay in WSL, ~/.cache/tenon/dev-windows.sock;
# - the macOS or Linux window (run-tenon-macos.sh, run-tenon-linux.sh): the window's own,
#   ~/.cache/tenon/dev-config/driver.sock. In WSL TENON_DEV_LINUX=1 picks this one.
set -eu
if [ "$(uname -s)" = Darwin ] || [ -n "${TENON_DEV_LINUX:-}" ] || [ ! -e /proc/sys/fs/binfmt_misc/WSLInterop ]; then
    echo "$HOME/.cache/tenon/dev-config/driver.sock"
else
    echo "$HOME/.cache/tenon/dev-windows.sock"
fi
