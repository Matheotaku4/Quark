#!/usr/bin/env bash
# Régénère la galerie du README (docs/screenshots) à partir du mode démo.
# Usage : tools/readme-screenshots.sh [binaire]
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${1:-quark-native/target/release/quark-native}"
tmp="artifacts/readme-shots"
out="docs/screenshots"
tools/visual-captures.sh "$binary" "$tmp" >/dev/null
mkdir -p "$out"

# Vue rendue (artifacts/readme-shots) -> fichier du README (docs/screenshots).
pairs=(
  "home:home"
  "library:library"
  "library-grid:library-grid"
  "detail:game"
  "detail-ach:achievements"
  "detail-mods:mods"
  "store:store"
  "settings:settings"
  "settings-stores:stores"
  "provider-login:provider-login"
  "palette:palette"
  "settings-extensions:extensions"
)
ffmpeg_bin=""
if command -v ffmpeg >/dev/null 2>&1; then
  ffmpeg_bin="ffmpeg"
fi
for pair in "${pairs[@]}"; do
  src="${pair%%:*}"
  dst="${pair##*:}"
  if [[ -n "$ffmpeg_bin" ]]; then
    # Ré-encodage PNG sans perte en RGB : environ deux fois plus léger.
    "$ffmpeg_bin" -loglevel error -y -i "$tmp/$src.png" \
      -vf format=rgb24 -compression_level 100 -pred mixed "$out/$dst.png"
  else
    cp "$tmp/$src.png" "$out/$dst.png"
  fi
done

echo "Captures du README écrites dans $out"
