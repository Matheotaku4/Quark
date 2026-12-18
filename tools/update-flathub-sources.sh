#!/usr/bin/env bash
# Régénère flatpak/cargo-sources.json depuis quark-tauri/Cargo.lock.
# Le générateur flatpak-cargo-generator.py est épinglé à un commit du dépôt
# flatpak/flatpak-builder-tools. Dépendances Python : aiohttp, PyYAML, tomlkit.
set -euo pipefail
cd "$(dirname "$0")/.."

cache_dir="${XDG_CACHE_HOME:-$HOME/.cache}/quark-flathub"
generator="${FLATPAK_CARGO_GENERATOR:-$cache_dir/flatpak-cargo-generator.py}"
generator_url="https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/9d86d336a39b9af38b86f114b6ce5820fe260f91/cargo/flatpak-cargo-generator.py"
generator_sha256="0a2db6be87d75910facef28ab46d4d6460802e8419ab850d0caa6a364d26b380"

if [[ ! -f "$generator" ]]; then
  mkdir -p "$(dirname "$generator")"
  curl -fsSL "$generator_url" -o "$generator"
fi
if [[ -z "${FLATPAK_CARGO_GENERATOR:-}" ]]; then
  actual_sha256="$(python3 -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$generator")"
  if [[ "$actual_sha256" != "$generator_sha256" ]]; then
    echo "Empreinte inattendue pour $generator : $actual_sha256" >&2
    exit 1
  fi
fi

if ! python3 -c 'import aiohttp, yaml, tomlkit' >/dev/null 2>&1; then
  echo "Dépendances Python manquantes : aiohttp, PyYAML et tomlkit." >&2
  echo "Exemple : python3 -m venv /tmp/flatpak-venv && /tmp/flatpak-venv/bin/pip install 'aiohttp<4' 'PyYAML<7' 'tomlkit>=0.13.3,<1.0'" >&2
  exit 2
fi

python3 "$generator" -t quark-tauri/Cargo.lock -o flatpak/cargo-sources.json
echo "flatpak/cargo-sources.json régénéré. Mettre à jour le commit source du manifeste puis lancer ./tools/check-flatpak.sh"
