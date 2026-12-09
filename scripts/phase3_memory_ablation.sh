#!/usr/bin/env bash
# Phase 3 — controlled memory ablation experiment.
# Two arms × 10 paired seeds, identical everything except memory_ablated.
# Usage: scripts/phase3_memory_ablation.sh   (env: SEEDS, TICKS, JOBS)
set -euo pipefail
cd "$(dirname "$0")/.."

BIN=core/target/release/aether-core
OUT=data/memory_ablation
SEEDS=${SEEDS:-"1 2 3 4 5 6 7 8 9 10"}
TICKS=${TICKS:-25000}
JOBS=${JOBS:-3}

mkdir -p "$OUT/raw" "$OUT/csv" "$OUT/cfg"

# The two configs differ in exactly one key; everything else is default.
printf '{\n  "memory_ablated": false\n}\n' > "$OUT/cfg/arm_full.json"
printf '{\n  "memory_ablated": true\n}\n'  > "$OUT/cfg/arm_ablated.json"

# Manifest for reproducibility.
{
  echo "date_utc: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "commit: $(git rev-parse --short HEAD)"
  echo "binary_sha256: $(sha256sum "$BIN" | cut -d' ' -f1)"
  echo "ticks: $TICKS"
  echo "seeds: $SEEDS"
  echo "snapshot_every: 10"
  echo "arm_full_cfg: $(tr -d '\n ' < "$OUT/cfg/arm_full.json")"
  echo "arm_ablated_cfg: $(tr -d '\n ' < "$OUT/cfg/arm_ablated.json")"
} > "$OUT/manifest.txt"

run_one() {
  local arm=$1 seed=$2
  local tag="${arm}_s${seed}"
  "$BIN" --headless --ticks "$TICKS" --seed "$seed" \
    --config "$OUT/cfg/arm_${arm}.json" \
    --db "$OUT/raw/${tag}.db" --snapshot-every 10 \
    > "$OUT/raw/${tag}.out" 2> "$OUT/raw/${tag}.err"
  echo "done $tag"
}
export -f run_one
export BIN OUT TICKS

echo "== Phase 3 memory ablation: arms=full,ablated seeds=[$SEEDS] ticks=$TICKS jobs=$JOBS =="
for arm in full ablated; do
  for seed in $SEEDS; do echo "$arm $seed"; done
done | xargs -P "$JOBS" -n 2 bash -c 'run_one "$0" "$1"'

echo "== all runs complete =="
ls -la "$OUT/raw" | tail -5
