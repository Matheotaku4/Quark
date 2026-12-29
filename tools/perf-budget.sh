#!/usr/bin/env bash
# Budget de performance natif, sans serveur d'affichage : dessin des vues
# principales et mémoire du profil `realistic`. Échoue si un seuil est dépassé.
# Usage : tools/perf-budget.sh [binaire]
set -euo pipefail
cd "$(dirname "$0")/.."

binary="${1:-quark/target/release/quark}"
if [[ ! -x "$binary" ]]; then
  echo "Binaire introuvable : $binary (lancer cargo build --release --locked --manifest-path quark/Cargo.toml)" >&2
  exit 2
fi
if [[ -z "${QUARK_DEMO_ART:-}" && -d artifacts/steam ]]; then
  export QUARK_DEMO_ART="$PWD/artifacts/steam"
fi

fail=0

# check_bench <scénario> <avg_draw_ms_max> <peak_rss_mb_max>
check_bench() {
  local scenario="$1" max_draw="$2" max_peak="$3" output line
  output="$(QUARK_DEMO_ART="${QUARK_DEMO_ART:-}" "$binary" --bench "$scenario" 2>/dev/null)"
  line="$(printf '%s\n' "$output" | grep -E "^BENCH scenario=$scenario " | head -1 || true)"
  if [[ -z "$line" ]]; then
    echo "ERREUR: sortie de bench absente pour $scenario" >&2
    fail=1
    return
  fi
  local avg peak
  avg="$(printf '%s\n' "$line" | sed -n 's/.*avg_draw_ms=\([0-9.]*\).*/\1/p')"
  peak="$(printf '%s\n' "$line" | sed -n 's/.*peak_rss_mb=\([0-9.]*\).*/\1/p')"
  if [[ -z "$avg" || -z "$peak" ]]; then
    echo "ERREUR: métriques illisibles pour $scenario : $line" >&2
    fail=1
    return
  fi
  local verdict="ok"
  if awk -v v="$avg" -v max="$max_draw" 'BEGIN { exit !(v > max) }'; then
    verdict="dépassé"
    fail=1
  fi
  if awk -v v="$peak" -v max="$max_peak" 'BEGIN { exit !(v > max) }'; then
    verdict="dépassé"
    fail=1
  fi
  printf '%-10s dessin moyen %s ms (max %s) · pic RSS %s Mo (max %s) : %s\n' \
    "$scenario" "$avg" "$max_draw" "$peak" "$max_peak" "$verdict"
}

check_bench realistic 6.0 120.0
check_bench mygames 5.0 80.0
check_bench home 4.0 90.0
check_bench library 4.0 70.0
check_bench detail 5.0 90.0
check_bench customize 12.0 100.0

if [[ "$fail" -ne 0 ]]; then
  echo "Budget de performance dépassé." >&2
  exit 1
fi
echo "Budget de performance respecté."
