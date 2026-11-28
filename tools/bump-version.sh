#!/usr/bin/env bash
# Change la version dans les manifestes, la config Tauri et les lockfiles.
set -euo pipefail
version="${1:?usage: tools/bump-version.sh <version>}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$ ]] || {
  echo "version invalide : $version" >&2
  exit 2
}
cd "$(dirname "$0")/.."
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' Cargo.toml
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' quark-tauri/Cargo.toml
perl -0pi -e 's/"version": "[^"]+"/"version": "'"$version"'"/' quark-tauri/tauri.conf.json
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/' Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/' quark-tauri/Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark-tauri"\nversion = ")[^"]+"/${1}'"$version"'"/' quark-tauri/Cargo.lock
echo "Quark $version"
