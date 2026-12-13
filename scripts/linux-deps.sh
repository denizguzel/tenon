#!/bin/sh
# Installs the system libraries the Linux window needs to build (GPUI: Wayland, X11,
# xkbcommon, fontconfig), with apt. CI, the release workflow and scripts/setup-wsl.sh all
# run this, so the list lives in one place. Running the window also needs a Vulkan driver
# (mesa-vulkan-drivers gives a software one where there is no GPU, as in WSL).
set -eu
sudo apt-get update -q
sudo apt-get install -y -q build-essential pkg-config \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libfontconfig-dev
