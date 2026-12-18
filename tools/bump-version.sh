#!/usr/bin/env bash
# Change la version dans les manifestes, la config Tauri et les lockfiles.
set -euo pipefail
version="${1:?usage: tools/bump-version.sh <version>}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$ ]] || {
  echo "version invalide : $version" >&2
  exit 2
}
cd "$(dirname "$0")/.."
old="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[[ -n "$old" ]] || {
  echo "version actuelle introuvable dans Cargo.toml" >&2
  exit 1
}
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' Cargo.toml
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' quark-tauri/Cargo.toml
perl -0pi -e 's/"version": "[^"]+"/"version": "'"$version"'"/' quark-tauri/tauri.conf.json
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/' Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/' quark-tauri/Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark-tauri"\nversion = ")[^"]+"/${1}'"$version"'"/' quark-tauri/Cargo.lock
OLD="$old" NEW="$version" perl -0pi -e 's/\*\*Version \Q$ENV{OLD}\E\*\*/**Version $ENV{NEW}**/g; s/quark-\Q$ENV{OLD}\E-linux-x86_64/quark-$ENV{NEW}-linux-x86_64/g' README.md
OLD="$old" NEW="$version" perl -0pi -e 's/\Q$ENV{OLD}\E/$ENV{NEW}/g' site/index.html
perl -0pi -e 's/^pkgver=.*$/pkgver='"$version"'/m; s/^pkgrel=.*$/pkgrel=1/m' packaging/aur/quark-bin/PKGBUILD
OLD="$old" NEW="$version" perl -0pi -e 's/^(\s*)pkgver = .*$/${1}pkgver = $ENV{NEW}/m; s/^(\s*)pkgrel = .*$/${1}pkgrel = 1/m; s/quark-\Q$ENV{OLD}\E-linux-x86_64\.tar\.gz/quark-$ENV{NEW}-linux-x86_64.tar.gz/g; s/\/v\Q$ENV{OLD}\E\//\/v$ENV{NEW}\//g' packaging/aur/quark-bin/.SRCINFO
today="$(date -u +%F)"
NEW="$version" TODAY="$today" perl -0pi -e 's/(<release version=")[^"]+("[^>]*date=")[^"]+(")/${1}$ENV{NEW}${2}$ENV{TODAY}${3}/' flatpak/io.github.matheotaku4.quark.metainfo.xml
echo "Quark $version"
