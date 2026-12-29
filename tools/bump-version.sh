#!/usr/bin/env bash
# Change la version dans les manifestes, les lockfiles et la documentation.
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
# Manifestes : cœur (quark-core) et application (quark, dépendance comprise).
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' Cargo.toml
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' quark/Cargo.toml
perl -0pi -e 's/(quark = \{ package = "quark-core", path = "\.\.", version = ")[^"]+"/${1}'"$version"'"/' quark/Cargo.toml
# Lockfiles : le cœur et l'application portent le même numéro.
perl -0pi -e 's/(\[\[package\]\]\nname = "quark-core"\nversion = ")[^"]+"/${1}'"$version"'"/g' Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark-core"\nversion = ")[^"]+"/${1}'"$version"'"/g' quark/Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/g' quark/Cargo.lock
# Documentation, site et recettes de paquets.
OLD="$old" NEW="$version" perl -0pi -e 's/\*\*Version \Q$ENV{OLD}\E\*\*/**Version $ENV{NEW}**/g; s/quark-\Q$ENV{OLD}\E-linux-x86_64/quark-$ENV{NEW}-linux-x86_64/g' README.md quark/README.md 2>/dev/null || true
if [[ -f site/index.html ]]; then
  OLD="$old" NEW="$version" perl -0pi -e 's/\Q$ENV{OLD}\E/$ENV{NEW}/g' site/index.html
fi
if [[ -f packaging/aur/quark-bin/PKGBUILD ]]; then
  perl -0pi -e 's/^pkgver=.*$/pkgver='"$version"'/m; s/^pkgrel=.*$/pkgrel=1/m' packaging/aur/quark-bin/PKGBUILD
  perl -0pi -e 's/^(\s*)pkgver = .*$/${1}pkgver = '"$version"'/m; s/^(\s*)pkgrel = .*$/${1}pkgrel = 1/m' packaging/aur/quark-bin/.SRCINFO
fi
if [[ -f flatpak/io.github.matheotaku4.quark.metainfo.xml ]]; then
  python3 - "$version" <<'PY'
import re, sys
version = sys.argv[1]
path = "flatpak/io.github.matheotaku4.quark.metainfo.xml"
text = open(path).read()
text = re.sub(r'<release version="[^"]+" date="[^"]+">\s*<url type="details">[^<]+</url>',
              f'<release version="{version}" date="2026-12-29">\n      <url type="details">https://github.com/Matheotaku4/Quark/releases/tag/v{version}</url>',
              text, count=1)
open(path, "w").write(text)
PY
fi
echo "Quark $version"
