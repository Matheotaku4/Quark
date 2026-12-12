#!/usr/bin/env bash
# Mesure le budget de performance dans un affichage X virtuel.
# Échoue si la première image, l'ouverture d'une fiche, la mémoire au repos ou
# la virtualisation dépassent les seuils de `perf_report` (main.rs).
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${1:-quark-tauri/target/release/quark-tauri}"
if [[ ! -x "$binary" ]]; then
  echo "Binaire introuvable : $binary" >&2
  exit 2
fi

export GDK_BACKEND=x11
export LIBGL_ALWAYS_SOFTWARE=1
export WEBKIT_DISABLE_COMPOSITING_MODE=1
export WEBKIT_DISABLE_DMABUF_RENDERER=1
export NO_AT_BRIDGE=1
if [[ -z "${XDG_RUNTIME_DIR:-}" ]]; then
  XDG_RUNTIME_DIR="$(mktemp -d)"
  export XDG_RUNTIME_DIR
  chmod 700 "$XDG_RUNTIME_DIR"
fi

runner=()
if command -v dbus-run-session >/dev/null 2>&1; then
  runner=(dbus-run-session --)
fi

"${runner[@]}" xvfb-run -a -s "-screen 0 1440x900x24" timeout 120 "$binary" --perf-probe
