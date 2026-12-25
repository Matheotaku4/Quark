#!/usr/bin/env bash
# Télécharge les visuels Steam réels utilisés par les captures de démonstration.
# Usage : tools/fetch-demo-art.sh [dossier-de-sortie]  (défaut : artifacts/steam)
#
# Écrit pour chaque jeu de la bibliothèque de démo :
#   <appid>-cover.jpg   jaquette 300x450  (library_600x900.jpg)
#   <appid>-hero.jpg    bannière 1920x620 (library_hero.jpg)
#   <appid>-logo.png    logo transparent  (logo.png)
# et pour chaque jeu de la boutique de démo :
#   <appid>-header.jpg  affiche 460x215   (header.jpg)
#
# Le mode démo lit ce dossier via QUARK_DEMO_ART : aucune requête réseau n'est
# faite par l'application. Les fichiers déjà présents ne sont pas retéléchargés.
set -euo pipefail
cd "$(dirname "$0")/.."

out="${1:-artifacts/steam}"
base="https://cdn.cloudflare.steamstatic.com/steam/apps"

# Jeux de la bibliothèque de démo (quark-native/src/fixtures.rs, DEMO).
library_apps=(
  367520  # Hollow Knight
  504230  # Celeste
  1145360 # Hades
  632470  # Disco Elysium
  753640  # Outer Wilds
  427520  # Factorio
  413150  # Stardew Valley
  1245620 # Elden Ring
  1086940 # Baldur's Gate 3
  261570  # Ori and the Blind Forest
  646570  # Slay the Spire
  1091500 # Cyberpunk 2077
  1055540 # A Short Hike
  1262350 # Signalis
)

# Jeux de la boutique de démo (quark-native/src/fixtures.rs, demo_store).
store_apps=(
  1086940 # Baldur's Gate 3
  367520  # Hollow Knight
  504230  # Celeste
  1145360 # Hades
  413150  # Stardew Valley
  588650  # Dead Cells
  1245620 # Elden Ring
  1091500 # Cyberpunk 2077
  427520  # Factorio
  646570  # Slay the Spire
  632360  # Risk of Rain 2
  322330  # Don't Starve Together
  1966720 # Lethal Company
  2358720 # Black Myth: Wukong
  526870  # Satisfactory
  2379780 # Balatro
  2246340 # Monster Hunter Wilds
  1903340 # Clair Obscur: Expedition 33
  1145350 # Hades II
  1030300 # Hollow Knight: Silksong
)

mkdir -p "$out"
failed=0
fetched=0

fetch() {
  local url="$1" dest="$2"
  if [[ -s "$dest" ]]; then
    return 0
  fi
  if curl -fsSL --retry 2 --retry-delay 1 --max-time 30 -o "$dest.part" "$url"; then
    mv "$dest.part" "$dest"
    fetched=$((fetched + 1))
  else
    rm -f "$dest.part"
    echo "échec : $url" >&2
    failed=$((failed + 1))
  fi
}

for app in "${library_apps[@]}"; do
  fetch "$base/$app/library_600x900.jpg" "$out/$app-cover.jpg"
  fetch "$base/$app/library_hero.jpg" "$out/$app-hero.jpg"
  fetch "$base/$app/logo.png" "$out/$app-logo.png"
done

for app in "${store_apps[@]}"; do
  fetch "$base/$app/header.jpg" "$out/$app-header.jpg"
done

echo "Visuels Steam dans $out ($fetched téléchargés, $failed échecs)"
if [[ $failed -gt 0 ]]; then
  exit 1
fi
