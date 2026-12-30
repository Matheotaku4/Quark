#!/usr/bin/env bash
# Régénère la galerie du README (docs/screenshots) à partir du mode démo.
# Usage : tools/readme-screenshots.sh [binaire]
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${1:-quark/target/release/quark}"
tmp="artifacts/readme-shots"
out="docs/screenshots"
# Visuels Steam réels comme dans la version Tauri : télécharge le dossier ignoré
# artifacts/steam s'il manque, puis le passe au rendu de démo. Sans visuels, on
# s'arrête avant d'écraser la galerie par des illustrations procédurales.
if [[ -z "${QUARK_DEMO_ART:-}" ]]; then
  if ! tools/fetch-demo-art.sh artifacts/steam; then
    echo "Visuels Steam introuvables : galerie $out inchangée." >&2
    exit 1
  fi
  export QUARK_DEMO_ART="$PWD/artifacts/steam"
fi
tools/visual-captures.sh "$binary" "$tmp" >/dev/null
# La carte Stockage fusionnée tient sur une capture plus haute que les autres.
"$binary" --width 1440 --height 1500 --render settings-disk "$tmp/settings-disk.png" >/dev/null
mkdir -p "$out"

# Vue rendue (artifacts/readme-shots) -> fichier du README (docs/screenshots).
pairs=(
  "home:home"
  "library:library"
  "library-grid:library-grid"
  "mygames:my-games"
  "detail-ach:achievements"
  "detail-mods:mods"
  "store:store"
  "settings:settings"
  "settings-themes:themes"
  "theme-editor:theme-editor"
  "settings-disk:storage"
  "settings-crash:crash-doctor"
  "settings-stores:stores"
  "provider-login:provider-login"
  "palette:palette"
  "settings-extensions:extensions"
  "detail-media:detail-media"
  "store-recomp:store-recomp"
  "detail-saves:detail-saves"
)
ffmpeg_bin=""
if command -v ffmpeg >/dev/null 2>&1; then
  ffmpeg_bin="ffmpeg"
fi
palette_dir="$tmp/palettes"
mkdir -p "$palette_dir"
for pair in "${pairs[@]}"; do
  src="${pair%%:*}"
  dst="${pair##*:}"
  if [[ -n "$ffmpeg_bin" ]]; then
    # PNG indexé 256 couleurs comme les captures de la version Tauri : environ
    # quatre fois plus léger qu'un PNG RGB pour une image de jeu réelle.
    palette="$palette_dir/$src-palette.png"
    "$ffmpeg_bin" -loglevel error -y -i "$tmp/$src.png" \
      -vf "palettegen=max_colors=256:stats_mode=diff:reserve_transparent=0" "$palette"
    "$ffmpeg_bin" -loglevel error -y -i "$tmp/$src.png" -i "$palette" \
      -lavfi "paletteuse=dither=sierra2_4a:diff_mode=rectangle" "$out/$dst.png"
  else
    cp "$tmp/$src.png" "$out/$dst.png"
  fi
done

echo "Captures du README écrites dans $out"
