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
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' Cargo.toml
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' quark-native/Cargo.toml
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/' Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/' quark-native/Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark-native"\nversion = ")[^"]+"/${1}'"$version"'"/' quark-native/Cargo.lock
OLD="$old" NEW="$version" perl -0pi -e 's/\*\*Version \Q$ENV{OLD}\E\*\*/**Version $ENV{NEW}**/g; s/quark-\Q$ENV{OLD}\E-linux-x86_64/quark-$ENV{NEW}-linux-x86_64/g' README.md
if [[ -f site/index.html ]]; then
  OLD="$old" NEW="$version" perl -0pi -e 's/\Q$ENV{OLD}\E/$ENV{NEW}/g' site/index.html
fi
echo "Quark $version"
