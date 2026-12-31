#!/usr/bin/env bash
# Après la publication d'une release GitHub : met à jour pkgver, pkgrel, les
# URL et les sha256sums du paquet AUR (archive + LICENSE) depuis les fichiers publiés.
# Usage : tools/update-aur-checksums.sh [version]
set -euo pipefail
cd "$(dirname "$0")/.."
dir="packaging/aur/quark-bin"
version="${1:-$(sed -n 's/^pkgver=//p' "$dir/PKGBUILD")}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "version invalide : $version" >&2
  exit 2
}
url="https://github.com/Matheotaku4/Quark"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 "$url/releases/download/v$version/quark-$version-linux-x86_64.tar.gz" -o "$tmp/quark.tar.gz"
curl -fsSL --retry 3 "https://raw.githubusercontent.com/Matheotaku4/Quark/v$version/LICENSE" -o "$tmp/LICENSE"
tar_sha="$(sha256sum "$tmp/quark.tar.gz" | cut -d' ' -f1)"
lic_sha="$(sha256sum "$tmp/LICENSE" | cut -d' ' -f1)"
VERSION="$version" TAR_SHA="$tar_sha" LIC_SHA="$lic_sha" perl -0pi -e '
  s/^pkgver=.*$/pkgver=$ENV{VERSION}/m;
  s/^pkgrel=.*$/pkgrel=1/m;
  s/(sha256sums=\(\n  \x27)[^\x27]*(\x27\n  \x27)[^\x27]*(\x27\n\))/${1}$ENV{TAR_SHA}${2}$ENV{LIC_SHA}${3}/;
' "$dir/PKGBUILD"
VERSION="$version" TAR_SHA="$tar_sha" LIC_SHA="$lic_sha" perl -0pi -e '
  s/^(\s*)pkgver = .*$/${1}pkgver = $ENV{VERSION}/m;
  s/^(\s*)pkgrel = .*$/${1}pkgrel = 1/m;
  s/quark-[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?-linux-x86_64\.tar\.gz/quark-$ENV{VERSION}-linux-x86_64.tar.gz/g;
  s/\/v[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?\//\/v$ENV{VERSION}\//g;
  s/^(\s*sha256sums = )[^\n]+(\n\tsha256sums = )[^\n]+/${1}$ENV{TAR_SHA}${2}$ENV{LIC_SHA}/m;
' "$dir/.SRCINFO"
if ! grep -q "$tar_sha" "$dir/PKGBUILD" || ! grep -q "$tar_sha" "$dir/.SRCINFO"; then
  echo "Mise à jour des sommes impossible (format inattendu)." >&2
  exit 1
fi
echo "AUR : quark-bin $version (archive $tar_sha)"
