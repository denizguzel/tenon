#!/bin/sh
# Builds the Windows binaries from inside WSL, with a static Linux agent embedded in
# tenon.exe. Extra arguments go to the Windows cargo (e.g. `-p tenon`).
#
# The sources stay in WSL; only they cross 9P. Dependencies and the target directory live
# on the Windows disk.
set -eu
cd "$(dirname "$0")/.."

profile=$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
cargo_exe=${CARGO_EXE:-$(wslpath "$profile")/.cargo/bin/cargo.exe}
target_dir=${TENON_WINDOWS_TARGET:-$profile\\.cache\\tenon\\target}

[ $# -gt 0 ] || set -- -p tenon -p tenon-probe

# mimalloc (the agent's allocator) is C; compile it with musl, without needing root.
command -v musl-gcc >/dev/null 2>&1 ||
    export CC_x86_64_unknown_linux_musl="$PWD/scripts/musl-gcc.sh"
cargo build --release -p tenon-agent --target x86_64-unknown-linux-musl
agent=$(wslpath -w "$PWD/target/x86_64-unknown-linux-musl/release/tenon-agent")

# TENON_BUILD (set by scripts/release.sh) numbers the build for updates; empty otherwise.
WSLENV="${WSLENV:+$WSLENV:}TENON_AGENT_LINUX:TENON_BUILD" TENON_AGENT_LINUX="$agent" \
    TENON_BUILD="${TENON_BUILD:-}" \
    "$cargo_exe" build --release --target-dir "$target_dir" "$@"

echo "Windows binaries: $(wslpath "$target_dir")/release"
