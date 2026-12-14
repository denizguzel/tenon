#!/bin/sh
# Builds Tenon's apt and dnf/zypper repositories from the packages of a release, signed
# with the "Tenon package signing" key in gpg's keyring. The website workflow (pages.yml)
# runs it, so the repositories live at https://denizguzel.github.io/tenon/apt and /rpm.
# Only the given packages are listed: a repository with the latest release is all the
# system updaters need.
# Usage: scripts/ci/linux-repo.sh PACKAGE_DIR OUT_DIR
#   Needs apt-ftparchive (apt-utils), createrepo_c and gpg.
set -eu

packages=$(realpath "$1")
out=$2
key="Tenon package signing"
mkdir -p "$out"; out=$(realpath "$out")

has() { ls "$packages"/*."$1" >/dev/null 2>&1; }

# ---- apt: pool/ with the .deb, dists/stable with the signed index.
if has deb; then
apt="$out/apt"
mkdir -p "$apt/pool/main" "$apt/dists/stable/main/binary-amd64"
cp "$packages"/*.deb "$apt/pool/main/"
(
    cd "$apt"
    apt-ftparchive packages pool >dists/stable/main/binary-amd64/Packages
    gzip -9 -k -f dists/stable/main/binary-amd64/Packages
    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin=Tenon \
        -o APT::FTPArchive::Release::Label=Tenon \
        -o APT::FTPArchive::Release::Suite=stable \
        -o APT::FTPArchive::Release::Codename=stable \
        -o APT::FTPArchive::Release::Components=main \
        -o APT::FTPArchive::Release::Architectures=amd64 \
        release dists/stable >"$apt/Release.tmp"
    mv "$apt/Release.tmp" dists/stable/Release
    gpg --batch --yes --local-user "$key" --clearsign -o dists/stable/InRelease dists/stable/Release
    gpg --batch --yes --local-user "$key" --armor --detach-sign -o dists/stable/Release.gpg dists/stable/Release
)
fi

# ---- rpm: the signed .rpm and repodata/ with a signed repomd.xml.
if has rpm; then
rpm="$out/rpm"
mkdir -p "$rpm"
cp "$packages"/*.rpm "$rpm/"
createrepo_c --quiet "$rpm"
gpg --batch --yes --local-user "$key" --armor --detach-sign -o "$rpm/repodata/repomd.xml.asc" "$rpm/repodata/repomd.xml"
fi

echo "apt and rpm repositories in $out"
