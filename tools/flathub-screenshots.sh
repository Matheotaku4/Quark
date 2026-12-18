#!/usr/bin/env bash
# Captures anglaises de la fiche Flathub : écrans sans texte de démo français.
# Usage : tools/flathub-screenshots.sh [--only <écran>] [--binary <chemin>]
# Écrit assets/screenshots/en/<écran>.png (1000x680, coins arrondis, ombre).
# Requiert Pillow (python3-pil ou pip install pillow).
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${UI_SHOT_BINARY:-quark-tauri/target/debug/quark-tauri}"
only=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --binary)
      if [[ $# -lt 2 || -z "$2" ]]; then
        echo "--binary demande un chemin." >&2
        exit 2
      fi
      binary="$2"
      shift 2
      ;;
    --only)
      if [[ $# -lt 2 || -z "$2" || "$2" == -* ]]; then
        echo "--only demande un nom d'écran." >&2
        exit 2
      fi
      only="$2"
      shift 2
      ;;
    -h|--help)
      sed -n '2,5p' "$0"
      exit 0
      ;;
    *)
      echo "Option inconnue : $1" >&2
      exit 2
      ;;
  esac
done

if ! python3 -c 'import PIL' >/dev/null 2>&1; then
  echo "Pillow manquant : installer python3-pil ou lancer pip install pillow." >&2
  exit 2
fi

# La bibliothèque de démo garde ses descriptions en français : on ne capture que
# les écrans où l'interface anglaise est seule visible.
screens=(home bigpicture store settings-appearance settings-defaults)
raw="artifacts/store-shots/raw"
out="assets/screenshots/en"
mkdir -p "$raw" "$out"
selected=()
for screen in "${screens[@]}"; do
  if [[ -n "$only" && "$screen" != "$only" ]]; then continue; fi
  UI_SHOT_DEMO_LANG=English \
  UI_SHOT_REFS="$raw" \
  UI_SHOT_OUT="artifacts/store-shots" \
    ./tools/ui-screenshots.sh --update --only "$screen" --binary "$binary"
  selected+=("$screen")
done
if [[ ${#selected[@]} -eq 0 ]]; then
  echo "Écran inconnu : $only (connus : ${screens[*]})" >&2
  exit 2
fi

python3 tools/store-screenshots.py "$raw" "$out" "${selected[@]}"
