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
meta_ver="$(sed -n 's/.*<release version="\([^"]*\)".*/\1/p' flatpak/io.github.matheotaku4.quark.metainfo.xml | head -1)"
if [[ -z "$core" || "$core" != "$tauri" || "$core" != "$conf" || "$core" != "$lock" || "$core" != "$lock_tauri_core" || "$core" != "$lock_tauri" || "$core" != "$meta_ver" ]]; then
  echo "Versions divergentes : Cargo=$core tauri=$tauri conf=$conf lock=$lock lock-tauri-core=$lock_tauri_core lock-tauri=$lock_tauri metainfo=$meta_ver" >&2
  exit 1
fi
pkgver="$(sed -n 's/^pkgver=//p' packaging/aur/quark-bin/PKGBUILD)"
srcinfo_ver="$(sed -n 's/^[[:space:]]*pkgver = //p' packaging/aur/quark-bin/.SRCINFO)"
if [[ "$core" != "$pkgver" || "$core" != "$srcinfo_ver" ]] || ! grep -q "quark-${core}-linux-x86_64.tar.gz::" packaging/aur/quark-bin/.SRCINFO; then
  echo "Version AUR divergente : paquet=$core pkgver=$pkgver srcinfo=$srcinfo_ver" >&2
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
