#!/bin/sh
# A `musl-gcc` that needs no root, for C code in the static agent (mimalloc). Uses the
# system `musl-gcc` when `musl-tools` is installed; otherwise downloads Debian/Ubuntu's
# musl packages once with `apt-get download` (no sudo) into ~/.cache/tenon/musl.
#
# Used as `CC_x86_64_unknown_linux_musl` by scripts/build-windows.sh.
set -eu

if [ -x /usr/bin/musl-gcc ]; then
    exec /usr/bin/musl-gcc "$@"
fi

root=${TENON_MUSL_ROOT:-${XDG_CACHE_HOME:-$HOME/.cache}/tenon/musl}
specs=$root/musl-gcc.specs
if [ ! -f "$specs" ]; then
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    (cd "$tmp" && apt-get download musl musl-dev >&2)
    mkdir -p "$root"
    for deb in "$tmp"/*.deb; do
        dpkg-deb -x "$deb" "$root"
    done
    # The packaged specs point at /usr; point them at the extracted copy instead.
    sed -e "s|/usr/include/x86_64-linux-musl|$root/usr/include/x86_64-linux-musl|g" \
        -e "s|/usr/lib/x86_64-linux-musl|$root/usr/lib/x86_64-linux-musl|g" \
        "$root/usr/lib/x86_64-linux-musl/musl-gcc.specs" >"$specs.tmp"
    mv "$specs.tmp" "$specs"
fi

exec "${REALGCC:-gcc}" "$@" -specs "$specs"
