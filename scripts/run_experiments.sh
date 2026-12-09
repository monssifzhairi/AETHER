#!/usr/bin/env bash
# AETHER experiment matrix (docs/EXPERIMENTS.md).
# Runs the headless core over config × seed combinations and writes reports.
#
#   ./scripts/run_experiments.sh [quick|full]
#
# quick (default): 6 runs × 25k ticks   (~3–5 min)
# full:            18 runs × 60k ticks  (~30–60 min)
set -euo pipefail
source "$(dirname "$0")/env.sh"

MODE="${1:-quick}"
OUT="$AETHER_ROOT/data/experiments"
REPORTS="$AETHER_ROOT/analytics/reports"
mkdir -p "$OUT" "$REPORTS"

cd "$AETHER_ROOT/core"
cargo build --release

run() { # name ticks seed [config-json]
  local name="$1" ticks="$2" seed="$3" cfg="${4:-}"
  local args=(--headless --ticks "$ticks" --seed "$seed" --db "$OUT/$name.db" --snapshot-every 25)
  local cfgfile=""
  if [[ -n "$cfg" ]]; then
    cfgfile="$(mktemp /tmp/aether_cfg_XXXX.json)"
    printf '%s' "$cfg" > "$cfgfile"
    args+=(--config "$cfgfile")
  fi
  echo "▸ run $name (seed $seed, $ticks ticks)"
  ./target/release/aether-core "${args[@]}" > "$OUT/$name.json"
  [[ -n "$cfgfile" ]] && rm -f "$cfgfile"
  python3 "$AETHER_ROOT/analytics/run_report.py" "$OUT/$name.db" \
    --out "$REPORTS/$name.md"
}

if [[ "$MODE" == "quick" ]]; then
  # E1 baseline × 3 seeds
  run baseline_s1  25000 1
  run baseline_s2  25000 2
  run baseline_s3  25000 3
  # E2 scarcity
  run scarcity_s1  25000 1 '{"food_regrowth":0.21,"water_regrowth":0.5}'
  # E6 mutation ×2
  run mut_low_s1   25000 1 '{"mutation_scale":0.1}'
  run mut_high_s1  25000 1 '{"mutation_scale":5}'
else
  # E1 baseline × 5 seeds
  for s in 1 2 3 4 5; do run "baseline_s$s" 60000 "$s"; done
  # E2 scarcity × 3 seeds
  for s in 1 2 3; do run "scarcity_s$s" 60000 "$s" '{"food_regrowth":0.21,"water_regrowth":0.5}'; done
  # E3 plasticity
  run plasticity_low_s1  60000 1 '{"gene_init":[["plasticity",0.1]]}'
  run plasticity_high_s1 60000 1 '{"gene_init":[["plasticity",0.9]]}'
  # E4 sociability
  run sociable_s1 60000 1 '{"gene_init":[["sociability",0.9]]}'
  # E5 memory
  run memory_off_s1 60000 1 '{"gene_init":[["memory_capacity",0.0]]}'
  run memory_on_s1  60000 1 '{"gene_init":[["memory_capacity",1.0]]}'
  # E6 mutation ×3
  run mut_low_s1  60000 1 '{"mutation_scale":0.1}'
  run mut_mid_s1  60000 1 '{"mutation_scale":1}'
  run mut_high_s1 60000 1 '{"mutation_scale":5}'
  # E1 extra seeds
  for s in 6 7 8; do run "baseline_s$s" 60000 "$s"; done
fi

echo
echo "▸ comparing runs…"
python3 "$AETHER_ROOT/analytics/compare_runs.py" "$OUT"/*.db \
  --csv "$REPORTS/comparison.csv"
echo "reports in analytics/reports/ , data in data/experiments/"
