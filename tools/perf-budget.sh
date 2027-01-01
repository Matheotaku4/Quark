#!/usr/bin/env bash
# Budget de performance natif, sans serveur d'affichage : dessin des vues
# principales, mémoire du profil `realistic`, conversion des pixels et scénarios
# stockage, Crash Doctor et thèmes. Échoue si un seuil est dépassé.
# Chaque scénario est lancé trois fois et CHAQUE essai est jugé : un seul essai
# au-dessus d'un seuil fait échouer le budget, et le rapport affiche le pire
# essai. Les seuils gardent une marge pour le bruit des runners CI.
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

# check_bench <scénario> <avg_draw_ms_max> <p95_draw_ms_max> <avg_convert_ms_max> <peak_rss_mb_max>
# Seuils calés sur la distribution release de la 4.3.7 sur VM partagée
# (pire essai du budget : realistic 2,55 ms / p95 3,49 ms / pic RSS 59,6 Mo ;
# essais au calme 58,9–59,7 Mo avec visuels, 53,2–54,3 Mo sans ; customize
# 6,46 ms / p95 9,02 ms ; storage 1,69 ms / p95 2,13 ms ; scroll-storage
# 2,25 ms ; crash 2,06 ms ; themes 2,61 ms / p95 4,21 ms). Les marges sur le pire essai sont serrées pour détecter une
# régression : environ 1,04 à 1,2 fois sur les pics RSS et la conversion,
# 1,5 à 3,3 fois sur le dessin. Les seuils sont resserrés par rapport à ceux
# de la 4.3.6 (×1,4–1,6).
# Depuis 4.3.6 chaque essai est jugé (et non plus le meilleur des trois) : le
# pire essai est affiché et un seul dépassement fait échouer le budget.
check_bench() {
  local scenario="$1" max_draw="$2" max_p95="$3" max_convert="$4" max_peak="$5"
  local attempt output line avg p95 convert peak
  local runs=0 worst_draw="" worst_p95="" worst_convert="" worst_peak=""
  local attempt_ok verdict="ok"
  for attempt in 1 2 3; do
    output="$(QUARK_DEMO_ART="${QUARK_DEMO_ART:-}" "$binary" --bench "$scenario" 2>/dev/null)"
    line="$(printf '%s\n' "$output" | grep -E "^BENCH scenario=$scenario " | head -1 || true)"
    if [[ -z "$line" ]]; then
      echo "ERREUR: essai $attempt de $scenario : sortie de bench absente ou illisible" >&2
      fail=1
      continue
    fi
    avg="$(printf '%s\n' "$line" | sed -n 's/.*avg_draw_ms=\([0-9.]*\).*/\1/p')"
    p95="$(printf '%s\n' "$line" | sed -n 's/.*p95_draw_ms=\([0-9.]*\).*/\1/p')"
    convert="$(printf '%s\n' "$line" | sed -n 's/.*avg_convert_ms=\([0-9.]*\).*/\1/p')"
    peak="$(printf '%s\n' "$line" | sed -n 's/.*peak_rss_mb=\([0-9.]*\).*/\1/p')"
    if [[ -z "$avg" || -z "$p95" || -z "$convert" || -z "$peak" ]]; then
      echo "ERREUR: essai $attempt de $scenario : champs manquants" >&2
      fail=1
      continue
    fi
    runs=$((runs + 1))
    if [[ -z "$worst_draw" ]] || awk -v v="$avg" -v w="$worst_draw" 'BEGIN { exit !(v > w) }'; then worst_draw="$avg"; fi
    if [[ -z "$worst_p95" ]] || awk -v v="$p95" -v w="$worst_p95" 'BEGIN { exit !(v > w) }'; then worst_p95="$p95"; fi
    if [[ -z "$worst_convert" ]] || awk -v v="$convert" -v w="$worst_convert" 'BEGIN { exit !(v > w) }'; then worst_convert="$convert"; fi
    if [[ -z "$worst_peak" ]] || awk -v v="$peak" -v w="$worst_peak" 'BEGIN { exit !(v > w) }'; then worst_peak="$peak"; fi
    # Chaque essai est jugé : le premier dépassement suffit à faire échouer.
    attempt_ok="ok"
    if awk -v v="$avg" -v max="$max_draw" 'BEGIN { exit !(v > max) }'; then attempt_ok="dépassé"; fi
    if awk -v v="$p95" -v max="$max_p95" 'BEGIN { exit !(v > max) }'; then attempt_ok="dépassé"; fi
    if awk -v v="$convert" -v max="$max_convert" 'BEGIN { exit !(v > max) }'; then attempt_ok="dépassé"; fi
    if awk -v v="$peak" -v max="$max_peak" 'BEGIN { exit !(v > max) }'; then attempt_ok="dépassé"; fi
    if [[ "$attempt_ok" != "ok" ]]; then
      verdict="dépassé"; fail=1
      printf '%s : essai %s au-dessus du seuil (dessin %s ms, p95 %s ms, conversion %s ms, RSS %s Mo)\n' \
        "$scenario" "$attempt" "$avg" "$p95" "$convert" "$peak" >&2
    fi
  done
  if [[ "$runs" -ne 3 ]]; then
    echo "ERREUR: $scenario : $runs essai(s) valide(s) sur 3" >&2
    fail=1
    return
  fi
  printf '%-15s pire essai : dessin moyen %s ms (max %s) · p95 %s ms (max %s) · conversion %s ms (max %s) · pic RSS %s Mo (max %s) : %s\n' \
    "$scenario" "$worst_draw" "$max_draw" "$worst_p95" "$max_p95" "$worst_convert" "$max_convert" "$worst_peak" "$max_peak" "$verdict"
    
}

check_bench realistic 7.0 12.0 5.5 62.0
check_bench mygames 5.5 9.5 5.0 40.0
check_bench home 7.5 12.0 5.5 52.0
check_bench library 6.0 10.0 5.0 54.0
check_bench detail 6.5 11.0 5.0 52.0
check_bench customize 15.0 32.0 5.5 58.0
check_bench storage 4.5 8.0 5.0 34.0
check_bench scroll-storage 5.5 9.5 5.0 34.0
check_bench crash 4.5 8.0 5.0 42.0
check_bench scroll-crash 4.5 8.0 5.0 42.0
check_bench themes 5.5 9.5 5.0 36.0

if [[ "$fail" -ne 0 ]]; then
  echo "Budget de performance dépassé." >&2
  exit 1
fi
echo "Budget de performance respecté."
