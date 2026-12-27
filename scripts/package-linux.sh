#!/bin/sh
# Packs the Linux executable as a .deb (Debian, Ubuntu, Mint) and an .rpm (Fedora,
# openSUSE), what a release publishes next to the tar.gz. Both install Tenon under /usr,
# declare the libraries it needs, and add Tenon's own package repository
# (https://handcut-sh.github.io/tenon/apt and /rpm, built by .github/workflows/pages.yml)
# so that updates come with the system's updates. A package-installed Tenon does not
# update itself (`update::package_managed`).
# Usage: scripts/package-linux.sh EXECUTABLE [--out DIR] [--no-rpm]
#   The .rpm needs rpmbuild (the rpm package). With TENON_RPM_SIGN=1 the .rpm is signed
#   with the "Tenon package signing" key from gpg's keyring.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
exe=$(realpath "$1"); shift
out="$root/target/linux" rpm=1
while [ $# -gt 0 ]; do
    case "$1" in
        --out) out=$2; shift 2 ;;
        --no-rpm) rpm=0; shift ;;
        *) echo "package-linux.sh: unknown argument $1" >&2; exit 2 ;;
    esac
done
mkdir -p "$out"; out=$(realpath "$out")

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
# 0.11.0-rc.1 sorts before 0.11.0 in both formats only as 0.11.0~rc.1.
pkgversion=$(printf '%s' "$version" | tr - '~')
site=https://handcut-sh.github.io/tenon
key_name="Tenon package signing"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

# The files both packages install. The menu entry is the one `tenon --install` writes
# (update/setup_linux.rs), pointing at /usr/bin.
tree() {
    install -D -m 755 "$exe" "$1/usr/bin/tenon"
    install -D -m 644 "$root/crates/tenon/assets/tenon.png" \
        "$1/usr/share/icons/hicolor/256x256/apps/tenon.png"
    install -D -m 644 "$root/LICENSE" "$1/usr/share/doc/tenon/LICENSE"
    install -D -m 644 "$root/THIRD_PARTY_LICENSES.md" "$1/usr/share/doc/tenon/THIRD_PARTY_LICENSES.md"
    mkdir -p "$1/usr/share/applications"
    cat >"$1/usr/share/applications/tenon.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Tenon
GenericName=Git Client
Comment=A git client that shows every change the moment it happens
Exec=/usr/bin/tenon
Icon=tenon
Terminal=false
Categories=Development;RevisionControl;
StartupWMClass=tenon
StartupNotify=true
DESKTOP
}

# ---- .deb
deb="$stage/deb"
tree "$deb"
install -D -m 644 /dev/null "$deb/usr/share/keyrings/tenon-archive-keyring.gpg"
gpg --batch --yes --dearmor -o "$deb/usr/share/keyrings/tenon-archive-keyring.gpg" \
    "$root/site/public/tenon.asc"
mkdir -p "$deb/etc/apt/sources.list.d" "$deb/DEBIAN"
cat >"$deb/etc/apt/sources.list.d/tenon.sources" <<SOURCES
Types: deb
URIs: $site/apt
Suites: stable
Components: main
Architectures: amd64
Signed-By: /usr/share/keyrings/tenon-archive-keyring.gpg
SOURCES
echo /etc/apt/sources.list.d/tenon.sources >"$deb/DEBIAN/conffiles"
size=$(du -sk "$deb" | cut -f 1)
cat >"$deb/DEBIAN/control" <<CONTROL
Package: tenon
Version: $pkgversion
Architecture: amd64
Maintainer: Handcut <denizguzel@users.noreply.github.com>
Installed-Size: $size
Depends: libc6 (>= 2.35), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libvulkan1, git (>= 1:2.34)
Recommends: mesa-vulkan-drivers
Section: vcs
Priority: optional
Homepage: https://github.com/handcut-sh/tenon
Description: Git client that shows every change the moment it is made
 Tenon refreshes repositories live, without pressing F5, on Linux, macOS,
 Windows and inside WSL.
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/tenon_${pkgversion}_amd64.deb" >/dev/null
echo "packed $out/tenon_${pkgversion}_amd64.deb"

[ "$rpm" = 1 ] || exit 0

# ---- .rpm
rpmtop="$stage/rpm"
mkdir -p "$rpmtop/SPECS" "$rpmtop/BUILD" "$rpmtop/RPMS"
tree "$rpmtop/files"
install -D -m 644 "$root/site/public/tenon.asc" "$rpmtop/files/etc/pki/rpm-gpg/RPM-GPG-KEY-tenon"
mkdir -p "$rpmtop/files/etc/yum.repos.d"
cat >"$rpmtop/files/etc/yum.repos.d/tenon.repo" <<REPO
[tenon]
name=Tenon
baseurl=$site/rpm
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-tenon
REPO
cat >"$rpmtop/SPECS/tenon.spec" <<SPEC
# The executable is a release build already: no debug package, no stripping.
%global debug_package %{nil}
%global __os_install_post %{nil}
Name: tenon
Version: $pkgversion
Release: 1
Summary: Git client that shows every change the moment it is made
License: Apache-2.0
URL: https://github.com/handcut-sh/tenon
# The libraries ldd lists are found by rpm itself; these two are opened at run time.
Requires: git-core >= 2.34
Requires: libxkbcommon-x11.so.0()(64bit)
Requires: libvulkan.so.1()(64bit)
Recommends: mesa-vulkan-drivers

%description
Tenon refreshes repositories live, without pressing F5, on Linux, macOS, Windows
and inside WSL.

%install
cp -a $rpmtop/files/. %{buildroot}/

%post
# openSUSE's zypper reads its own folder; dnf reads /etc/yum.repos.d.
if [ -d /etc/zypp/repos.d ]; then
    sed 's/^\[tenon\]$/[tenon]\ntype=rpm-md\nautorefresh=1/' /etc/yum.repos.d/tenon.repo >/etc/zypp/repos.d/tenon.repo
fi

%postun
if [ "\$1" = 0 ]; then rm -f /etc/zypp/repos.d/tenon.repo; fi

%files
/usr/bin/tenon
/usr/share/applications/tenon.desktop
/usr/share/icons/hicolor/256x256/apps/tenon.png
%doc /usr/share/doc/tenon/LICENSE
%doc /usr/share/doc/tenon/THIRD_PARTY_LICENSES.md
/etc/pki/rpm-gpg/RPM-GPG-KEY-tenon
%config(noreplace) /etc/yum.repos.d/tenon.repo
SPEC
rpmbuild --quiet --define "_topdir $rpmtop" --target x86_64 -bb "$rpmtop/SPECS/tenon.spec"
rpmfile=$(find "$rpmtop/RPMS" -name '*.rpm' | head -1)
if [ "${TENON_RPM_SIGN:-}" = 1 ]; then
    rpmsign --define "_gpg_name $key_name" \
        --define "_gpg_sign_cmd_extra_args --batch --pinentry-mode loopback --passphrase ''" \
        --addsign "$rpmfile" >/dev/null
fi
cp "$rpmfile" "$out/"
echo "packed $out/$(basename "$rpmfile")"
