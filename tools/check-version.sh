#!/usr/bin/env bash
# Vérifie que manifestes, config Tauri et lockfiles sont alignés.
set -euo pipefail
cd "$(dirname "$0")/.."
core="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
tauri="$(sed -n 's/^version = "\(.*\)"/\1/p' quark-tauri/Cargo.toml | head -1)"
conf="$(sed -n 's/^[[:space:]]*"version": "\([^"]*\)".*/\1/p' quark-tauri/tauri.conf.json | head -1)"
lock="$(grep -A2 '^name = "quark"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_tauri_core="$(grep -A2 '^name = "quark"$' quark-tauri/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_tauri="$(grep -A2 '^name = "quark-tauri"$' quark-tauri/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
if [[ -z "$core" || "$core" != "$tauri" || "$core" != "$conf" || "$core" != "$lock" || "$core" != "$lock_tauri_core" || "$core" != "$lock_tauri" ]]; then
  echo "Versions divergentes : Cargo=$core tauri=$tauri conf=$conf lock=$lock lock-tauri-core=$lock_tauri_core lock-tauri=$lock_tauri" >&2
  exit 1
fi
echo "Version alignée : $core"
