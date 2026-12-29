#!/usr/bin/env bash
# Vérifie que les manifestes, les lockfiles et les paquets sont alignés sur
# la même version.
set -euo pipefail
cd "$(dirname "$0")/.."
core="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
app="$(sed -n 's/^version = "\(.*\)"/\1/p' quark/Cargo.toml | head -1)"
dep="$(sed -n 's/^quark = { package = "quark-core", path = "\.\.", version = "\([^"]*\)" }.*$/\1/p' quark/Cargo.toml | head -1)"
lock_core="$(grep -A2 '^name = "quark-core"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_app_core="$(grep -A2 '^name = "quark-core"$' quark/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_app="$(grep -A2 '^name = "quark"$' quark/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
if [[ -z "$core" || "$core" != "$app" || "$core" != "$dep" || "$core" != "$lock_core" || "$core" != "$lock_app_core" || "$core" != "$lock_app" ]]; then
  echo "Versions divergentes : cœur=$core app=$app dép=$dep lock=$lock_core lock-app-cœur=$lock_app_core lock-app=$lock_app" >&2
  exit 1
fi
for file in README.md quark/README.md site/index.html; do
  [[ -f "$file" ]] || continue
  stale="$(grep -oE 'quark-[0-9]+\.[0-9]+\.[0-9]+-linux' "$file" | sed 's/^quark-//; s/-linux$//' | grep -vx "$core" || true)"
  if [[ -n "$stale" ]]; then
    echo "Version périmée dans $file : $(echo "$stale" | tr '\n' ' ')" >&2
    exit 1
  fi
done
for file in packaging/aur/quark-bin/PKGBUILD packaging/aur/quark-bin/.SRCINFO; do
  [[ -f "$file" ]] || continue
  pkg="$(sed -n 's/^[[:space:]]*pkgver[[:space:]]*=[[:space:]]*\([^[:space:]]*\).*$/\1/p' "$file" | head -1)"
  if [[ "$pkg" != "$core" ]]; then
    echo "Version AUR périmée dans $file : $pkg (attendu $core)" >&2
    exit 1
  fi
done
if [[ -f flatpak/io.github.matheotaku4.quark.metainfo.xml ]]; then
  appstream="$(grep -oE '<release version="[^"]+"' flatpak/io.github.matheotaku4.quark.metainfo.xml | head -1 | sed 's/.*"\(.*\)"/\1/')"
  if [[ "$appstream" != "$core" ]]; then
    echo "Version du metainfo Flatpak périmée : $appstream (attendu $core)" >&2
    exit 1
  fi
fi
if [[ -f quark/Cargo.lock ]] && ! grep -q 'name = "quark-native"' quark/Cargo.lock && ! grep -q 'name = "quark-native"' quark/Cargo.toml; then
  :
else
  echo "Le nom quark-native traîne encore dans quark/Cargo.toml ou quark/Cargo.lock" >&2
  exit 1
fi
echo "Version alignée : $core"
