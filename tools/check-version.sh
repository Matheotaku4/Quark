#!/usr/bin/env bash
# Vérifie que les manifestes et lockfiles du cœur et de l'app native sont alignés.
set -euo pipefail
cd "$(dirname "$0")/.."
core="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
native="$(sed -n 's/^version = "\(.*\)"/\1/p' quark-native/Cargo.toml | head -1)"
lock="$(grep -A2 '^name = "quark"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_native_core="$(grep -A2 '^name = "quark"$' quark-native/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_native="$(grep -A2 '^name = "quark-native"$' quark-native/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
if [[ -z "$core" || "$core" != "$native" || "$core" != "$lock" || "$core" != "$lock_native_core" || "$core" != "$lock_native" ]]; then
  echo "Versions divergentes : Cargo=$core natif=$native lock=$lock lock-natif-cœur=$lock_native_core lock-natif=$lock_native" >&2
  exit 1
fi
for file in README.md site/index.html; do
  stale="$(grep -oE 'quark-[0-9]+\.[0-9]+\.[0-9]+-linux' "$file" | sed 's/^quark-//; s/-linux$//' | grep -vx "$core" || true)"
  if [[ -n "$stale" ]]; then
    echo "Version périmée dans $file : $(echo "$stale" | tr '\n' ' ')" >&2
    exit 1
  fi
done
echo "Version alignée : $core"
