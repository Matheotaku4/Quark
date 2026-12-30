#!/usr/bin/env bash
# Rend les écrans clés hors écran dans artifacts/ui-shots (aucun serveur X requis).
# Usage : tools/visual-captures.sh [binaire] [dossier-de-sortie]
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${1:-quark/target/release/quark}"
out="${2:-artifacts/ui-shots}"
if [[ ! -x "$binary" ]]; then
  echo "Binaire introuvable : $binary (lancer cargo build --release --locked dans quark)" >&2
  exit 2
fi
mkdir -p "$out"

# Visuels Steam réels pour la démo s'ils sont présents (tools/fetch-demo-art.sh).
if [[ -z "${QUARK_DEMO_ART:-}" && -d artifacts/steam ]]; then
  export QUARK_DEMO_ART="$PWD/artifacts/steam"
fi

views=(
  home library library-grid mygames mygames-grid store detail detail-activity
  detail-launch detail-notes detail-log detail-news detail-saves detail-ach
  detail-shots detail-mods detail-media downloads wrapped palette add edit picker
  provider-login settings settings-themes theme-editor settings-defaults settings-ingame
  settings-artwork settings-saves settings-stores settings-extensions settings-stats
  settings-disk settings-crash settings-about store-recomp
)
for view in "${views[@]}"; do
  "$binary" --render "$view" "$out/$view.png" >/dev/null
done

QUARK_DEMO_LANG=en "$binary" --render home "$out/home-en.png" >/dev/null
QUARK_DEMO_LANG=en "$binary" --render library "$out/library-en.png" >/dev/null
QUARK_DEMO_LANG=de "$binary" --render home "$out/home-de.png" >/dev/null
QUARK_DEMO_THEME=dracula "$binary" --render library "$out/library-dracula.png" >/dev/null

echo "Captures écrites dans $out"
