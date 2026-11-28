#!/usr/bin/env bash
# Vérifie que Cargo.toml, quark-tauri/Cargo.toml et tauri.conf.json sont alignés.
set -euo pipefail
cd "$(dirname "$0")/.."
core="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
tauri="$(sed -n 's/^version = "\(.*\)"/\1/p' quark-tauri/Cargo.toml | head -1)"
conf="$(sed -n 's/^[[:space:]]*"version": "\([^"]*\)".*/\1/p' quark-tauri/tauri.conf.json | head -1)"
if [[ -z "$core" || "$core" != "$tauri" || "$core" != "$conf" ]]; then
  echo "Versions divergentes : Cargo=$core tauri=$tauri conf=$conf" >&2
  exit 1
fi
echo "Version alignée : $core"
