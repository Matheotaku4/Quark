#!/usr/bin/env bash
# Test de fumée Wayland sous un compositeur sans écran (weston headless).
#
# Vérifie que Quark crée sa fenêtre native Wayland, présente des images et
# reçoit une offre de presse-papiers (`wl-copy`) sans paniquer. C'est le
# scénario exact du plantage `wl_data_device` corrigé en 4.0.1.
#
# Usage : tools/wayland-smoke.sh [binaire]
# Requiert : weston, wl-copy (wl-clipboard) et libxkbcommon.so.0.
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${1:-quark/target/debug/quark}"
if [[ ! -x "$binary" ]]; then
  echo "Binaire introuvable : $binary (lancer cargo build --locked --manifest-path quark/Cargo.toml)" >&2
  exit 2
fi
for tool in weston wl-copy; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Outil manquant : $tool (paquets weston et wl-clipboard)" >&2
    exit 2
  fi
done

tmp="$(mktemp -d)"
weston_pid=""
quark_pid=""
cleanup() {
  set +e
  [[ -n "$quark_pid" ]] && kill "$quark_pid" 2>/dev/null
  [[ -n "$weston_pid" ]] && kill "$weston_pid" 2>/dev/null
  wait 2>/dev/null
  rm -rf "$tmp"
}
trap cleanup EXIT

export XDG_RUNTIME_DIR="$tmp/run"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
socket="quark-smoke-$$"

# Compositeur sans écran : pas de GPU, pas de siège physique, rendu logiciel.
weston --backend=headless --socket="$socket" --width=1280 --height=720 \
  --use-pixman --idle-time=0 >"$tmp/weston.log" 2>&1 &
weston_pid=$!

for _ in $(seq 1 100); do
  [[ -S "$XDG_RUNTIME_DIR/$socket" ]] && break
  if ! kill -0 "$weston_pid" 2>/dev/null; then
    echo "weston s'est arrêté avant de créer le socket :" >&2
    cat "$tmp/weston.log" >&2 || true
    exit 1
  fi
  sleep 0.1
done
if [[ ! -S "$XDG_RUNTIME_DIR/$socket" ]]; then
  echo "Socket Wayland absent après 10 s :" >&2
  cat "$tmp/weston.log" >&2 || true
  exit 1
fi

export WAYLAND_DISPLAY="$socket"
export QUARK_BACKEND=wayland
export QUARK_SMOKE_MS="${QUARK_SMOKE_MS:-3000}"
unset DISPLAY

# L'application démarre en mode démo (aucune écriture de configuration).
"$binary" --demo >"$tmp/quark.log" 2>&1 &
quark_pid=$!

# Une fois la fenêtre affichée, un client pose une sélection : le compositeur
# envoie `data_offer` puis `selection`, le chemin qui paniquait en 4.0.0.
sleep 1
clipboard_text="presse-papiers de test Wayland"
printf '%s' "$clipboard_text" | wl-copy
sleep 0.3

status=0
wait "$quark_pid" || status=$?
quark_pid=""

echo "--- sortie de quark ---"
cat "$tmp/quark.log"
if [[ "$status" -ne 0 ]]; then
  echo "ÉCHEC : quark a quitté avec le code $status" >&2
  if grep -q "panicked at" "$tmp/quark.log"; then
    echo "Une panique a été détectée." >&2
  fi
  cat "$tmp/weston.log" >&2 || true
  exit 1
fi

report="$(grep -m1 '^\[quark\] smoke: ' "$tmp/quark.log" || true)"
if [[ -z "$report" ]]; then
  echo "ÉCHEC : résumé du test de fumée absent" >&2
  exit 1
fi
if grep -q "panicked at" "$tmp/quark.log"; then
  echo "ÉCHEC : panique détectée dans le journal" >&2
  exit 1
fi
if ! printf '%s\n' "$report" | grep -q 'backend=wayland'; then
  echo "ÉCHEC : le backend Wayland n'a pas été utilisé" >&2
  exit 1
fi
frames="$(printf '%s\n' "$report" | sed -n 's/.*frames=\([0-9]*\).*/\1/p')"
if [[ -z "$frames" || "$frames" -lt 1 ]]; then
  echo "ÉCHEC : aucune image présentée" >&2
  exit 1
fi
if ! printf '%s\n' "$report" | grep -q 'clipboard=offer'; then
  echo "ÉCHEC : aucune offre de presse-papiers reçue du compositeur" >&2
  exit 1
fi
echo "Test de fumée Wayland réussi : $report"
