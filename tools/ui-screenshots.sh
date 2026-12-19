#!/usr/bin/env bash
# Captures de référence de l'interface figée (écrans clés) et comparaison portable.
# Usage : tools/ui-screenshots.sh [--update] [--only <écran>] [--binary <chemin>] [binaire]
# Sans --update, compare chaque capture à ui-tests/reference/ui/<écran>.png par
# blocs de 24 px (moyenne RGB par bloc) : les petits écarts de lissage des polices
# et des icônes entre machines disparaissent, un déplacement ou une couleur
# changent les blocs concernés. Réglages : UI_SHOT_BLOCK, UI_SHOT_BLOCK_TOLERANCE,
# UI_SHOT_MAX_BLOCKS, UI_SHOT_MAX_MEAN_DELTA. UI_SHOT_ENGINE=pixel rétablit la
# comparaison pixel par pixel (UI_SHOT_MAX_DIFF, UI_SHOT_CHANNEL_TOLERANCE).
# Avec --update, remplace les références (à committer après contrôle visuel).
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${UI_SHOT_BINARY:-quark-tauri/target/debug/quark-tauri}"
update=0
only=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --update) update=1; shift ;;
    --only)
      if [[ $# -lt 2 || -z "$2" || "$2" == -* ]]; then
        echo "--only demande un nom d'écran." >&2
        exit 2
      fi
      only="$2"
      shift 2
      ;;
    --binary)
      if [[ $# -lt 2 || -z "$2" ]]; then
        echo "--binary demande un chemin." >&2
        exit 2
      fi
      binary="$2"
      shift 2
      ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    -*) echo "Option inconnue : $1" >&2; exit 2 ;;
    *) binary="$1"; shift ;;
  esac
done
if [[ ! -x "$binary" ]]; then
  echo "Binaire introuvable : $binary" >&2
  exit 2
fi
for tool in Xvfb xwd node; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Outil manquant : $tool" >&2
    exit 2
  fi
done

# La liste fait foi : ui-tests/frozen-ui.test.mjs exige une référence par écran.
screens_file="ui-tests/ui-screens.txt"
SCREENS=()
while IFS= read -r screen || [[ -n "$screen" ]]; do
  if [[ -z "$screen" || "$screen" == \#* ]]; then continue; fi
  SCREENS+=("$screen")
done < "$screens_file"
if [[ ${#SCREENS[@]} -eq 0 ]]; then
  echo "Liste d'écrans vide : $screens_file" >&2
  exit 2
fi

width="${UI_SHOT_WIDTH:-1360}"
height="${UI_SHOT_HEIGHT:-860}"
refs="${UI_SHOT_REFS:-ui-tests/reference/ui}"
out="${UI_SHOT_OUT:-artifacts/ui-shots}"
helper="tools/ui-shot-image.mjs"
engine="${UI_SHOT_ENGINE:-portable}"
if [[ "$engine" != "portable" && "$engine" != "pixel" ]]; then
  echo "Moteur de comparaison inconnu : $engine (portable ou pixel)." >&2
  exit 2
fi
max_diff="${UI_SHOT_MAX_DIFF:-0}"
tolerance="${UI_SHOT_CHANNEL_TOLERANCE:-32}"
block="${UI_SHOT_BLOCK:-24}"
block_tolerance="${UI_SHOT_BLOCK_TOLERANCE:-24}"
max_blocks="${UI_SHOT_MAX_BLOCKS:-0}"
max_mean_delta="${UI_SHOT_MAX_MEAN_DELTA:-1.5}"
mkdir -p "$out" "$refs"
refs="$(cd "$refs" && pwd)"
out="$(cd "$out" && pwd)"

if [[ -n "$only" ]]; then
  found=0
  for screen in "${SCREENS[@]}"; do
    if [[ "$screen" == "$only" ]]; then found=1; fi
  done
  if [[ $found -eq 0 ]]; then
    echo "Écran inconnu : $only (connus : ${SCREENS[*]})" >&2
    exit 2
  fi
fi

# Affichage X virtuel : une seule instance Xvfb sert tous les écrans.
mkdir -p /tmp/.X11-unix 2>/dev/null || true
display=""
for number in $(seq 90 140); do
  if [[ ! -e "/tmp/.X11-unix/X$number" ]]; then
    display=":$number"
    break
  fi
done
if [[ -z "$display" ]]; then
  echo "Aucun affichage X libre entre :90 et :140" >&2
  exit 2
fi
xvfb_log="$(mktemp)"
Xvfb "$display" -screen 0 "${width}x${height}x24" -nolisten tcp >"$xvfb_log" 2>&1 &
xvfb_pid=$!
app_pid=""
home_dir=""
stop_app() {
  if [[ -n "${app_pid:-}" ]]; then
    kill "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    app_pid=""
  fi
}
cleanup() {
  stop_app
  kill "$xvfb_pid" 2>/dev/null || true
  rm -f "$xvfb_log"
  if [[ -n "${home_dir:-}" ]]; then rm -rf "$home_dir"; fi
}
trap cleanup EXIT
# Attend le démarrage de Xvfb (socket présent) ou son échec immédiat.
for _ in $(seq 1 100); do
  if ! kill -0 "$xvfb_pid" 2>/dev/null; then
    echo "Xvfb n'a pas démarré :" >&2
    cat "$xvfb_log" >&2
    exit 2
  fi
  if [[ -S "/tmp/.X11-unix/X${display#:}" ]]; then break; fi
  sleep 0.1
done
sleep 0.2

# Mêmes réglages que le budget de performance (tools/perf-budget.sh).
export GDK_BACKEND=x11
export LIBGL_ALWAYS_SOFTWARE=1
export WEBKIT_DISABLE_COMPOSITING_MODE=1
export WEBKIT_DISABLE_DMABUF_RENDERER=1
export NO_AT_BRIDGE=1
export TZ=UTC
export LANG=C.UTF-8
export LC_ALL=C.UTF-8
unset QUARK_DEMO_ART QUARK_DEMO_ONBOARDING QUARK_DEMO_LANG || true
if [[ -n "${UI_SHOT_DEMO_LANG:-}" ]]; then
  export QUARK_DEMO_LANG="$UI_SHOT_DEMO_LANG"
fi

runner=()
if command -v dbus-run-session >/dev/null 2>&1; then
  runner=(dbus-run-session --)
fi

failures=0
for screen in "${SCREENS[@]}"; do
  if [[ -n "$only" && "$screen" != "$only" ]]; then continue; fi
  home_dir="$(mktemp -d)"
  mkdir -p "$home_dir/run"
  chmod 700 "$home_dir/run"
  log="$out/$screen.log"
  png="$out/$screen.png"
  raw="$out/$screen.xwd"
  rm -f "$png" "$raw" "$log"
  # Environnement isolé : aucune configuration réelle, aucun cache partagé.
  DISPLAY="$display" HOME="$home_dir" \
    XDG_CONFIG_HOME="$home_dir/config" XDG_DATA_HOME="$home_dir/data" \
    XDG_CACHE_HOME="$home_dir/cache" XDG_RUNTIME_DIR="$home_dir/run" \
    "${runner[@]}" "$binary" --ui-shot "$screen" >"$log" 2>&1 &
  app_pid=$!
  ready=0
  for _ in $(seq 1 600); do
    if grep -q "UI_SHOT_READY" "$log" 2>/dev/null; then ready=1; break; fi
    if grep -q "UI_SHOT_ERROR" "$log" 2>/dev/null; then break; fi
    if ! kill -0 "$app_pid" 2>/dev/null; then break; fi
    sleep 0.1
  done
  if [[ $ready -ne 1 ]]; then
    if grep -q "UI_SHOT_ERROR" "$log" 2>/dev/null; then
      echo "$screen : erreur du scénario ($(grep -m1 'UI_SHOT_ERROR' "$log"))" >&2
    else
      echo "$screen : l'application n'a pas signalé l'écran prêt" >&2
    fi
    tail -20 "$log" >&2 || true
    failures=$((failures + 1))
  else
    # Laisse la dernière image se peindre avant la prise.
    sleep 0.3
    if ! DISPLAY="$display" xwd -root -silent -out "$raw" 2>"$out/$screen.xwd.err"; then
      echo "$screen : capture XWD impossible" >&2
      cat "$out/$screen.xwd.err" >&2
      failures=$((failures + 1))
    else
      node "$helper" xwd2png "$raw" "$png"
      rm -f "$raw" "$out/$screen.xwd.err"
      if [[ $update -eq 1 ]]; then
        cp "$png" "$refs/$screen.png"
        echo "$screen : référence mise à jour"
      elif [[ ! -f "$refs/$screen.png" ]]; then
        echo "$screen : référence absente (lancer avec --update)" >&2
        failures=$((failures + 1))
      else
        diff="$out/$screen.diff.png"
        rm -f "$diff"
        if [[ "$engine" == "portable" ]]; then
          compare=(node "$helper" compare-portable "$refs/$screen.png" "$png" "$diff" "$block" "$block_tolerance" "$max_blocks" "$max_mean_delta")
        else
          compare=(node "$helper" compare "$refs/$screen.png" "$png" "$diff" "$max_diff" "$tolerance")
        fi
        if result="$("${compare[@]}" 2>&1)"; then
          echo "$screen : identique ($result)"
        else
          echo "$screen : écart — $result" >&2
          failures=$((failures + 1))
        fi
      fi
    fi
  fi
  stop_app
  rm -rf "$home_dir"
  home_dir=""
done

if [[ $failures -gt 0 ]]; then
  echo "Captures de l'interface : $failures échec(s)." >&2
  exit 1
fi
echo "Captures de l'interface : OK (${only:-${#SCREENS[@]}})."
