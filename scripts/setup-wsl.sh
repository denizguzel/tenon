#!/bin/sh
# Sets up the WSL (Ubuntu) side of a Tenon development machine. Run once; safe to run again.
# The Windows side: scripts\setup-windows.cmd in cmd.
#
# Uses sudo only for apt; everything else goes into your home directory.
set -eu

echo "== apt: build tools, git, git-lfs (LFS tests), gh, musl-tools (agent allocator)"
sudo apt-get update -q
sudo apt-get install -y -q build-essential pkg-config git git-lfs gh musl-tools
echo "== apt: the libraries the Linux window builds against"
"$(dirname "$0")/linux-deps.sh"

if ! command -v rustup >/dev/null 2>&1; then
    echo "== rustup"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
fi
echo "== Rust: stable, clippy, rustfmt, the static (musl) target for the agent"
rustup default stable
rustup component add clippy rustfmt
rustup target add x86_64-unknown-linux-musl

echo "== Checks"
cd "$(dirname "$0")/.."
cargo build -q --release -p tenon-agent --target x86_64-unknown-linux-musl
cmd.exe /c 'echo %USERPROFILE%' >/dev/null 2>&1 &&
    echo "Windows interop works." ||
    echo "Windows interop is off: scripts/build-windows.sh will not work."
echo "Done. Next: cargo test --workspace, then scripts/build-windows.sh."
