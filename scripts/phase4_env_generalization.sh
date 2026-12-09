#!/usr/bin/env bash
# Phase 4 — environmental generalization experiments.
# 5 conditions x 2 memory arms x 10 paired seeds, 15k ticks each.
# Usage: scripts/phase4_env_generalization.sh   (env: SEEDS, TICKS, JOBS)
set -euo pipefail
cd "$(dirname "$0")/.."

BIN=core/target/release/aether-core
OUT=data/env_gen
SEEDS=${SEEDS:-"1 2 3 4 5 6 7 8 9 10"}
TICKS=${TICKS:-15000}
JOBS=${JOBS:-4}
CONDS=${CONDS:-"e0 e1 e2 e3 e5 e4"}

mkdir -p "$OUT/raw" "$OUT/csv" "$OUT/cfg"

# Condition configs (identical within pair except memory_ablated).
python3 - <<'PYEOF'
import json, os
conds = {
    "e0": {},
    "e1": {"relocate_at": 6000},
    # E2: complete blackout (fraction 1.0) — pilot showed extinction <2000
    # ticks; kept as the unsurvivable-extreme arm.
    "e2": {"deplete_at": 6000, "deplete_fraction": 1.0},
    "e3": {"resource_layout": "clustered"},
    # E5: partial (15%) depletion, no restore — prolonged scarcity.
    # fraction pilot sweep: 1.0 & 0.75 -> extinction <3500 ticks;
    # 0.25 -> pop ~16 (extinction risk); 0.15 -> pop 31-51 robust.
    "e5": {"deplete_at": 6000, "deplete_fraction": 0.15},
    # E4: same partial depletion then full restore at 11000 — recovery.
    "e4": {"deplete_at": 6000, "deplete_fraction": 0.15, "restore_at": 11000},
}
for c, extra in conds.items():
    for arm, abl in (("full", False), ("ablated", True)):
        cfg = dict(extra)
        cfg["memory_ablated"] = abl
        cfg["goal_mark_interval"] = 500
        with open(f"data/env_gen/cfg/{c}_{arm}.json", "w") as f:
            f.write(json.dumps(cfg, indent=2) + "\n")
print("configs ok")
PYEOF

{
  echo "date_utc: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "commit: $(git rev-parse --short HEAD)"
  echo "binary_sha256: $(sha256sum "$BIN" | cut -d' ' -f1)"
  echo "ticks: $TICKS"
  echo "seeds: $SEEDS"
  echo "snapshot_every: 10"
  echo "goal_mark_interval: 500"
  echo "conditions:"
  for f in "$OUT"/cfg/*.json; do
    echo "  $(basename "$f" .json): $(tr -d '\n ' < "$f")"
  done
} > "$OUT/manifest.txt"

run_one() {
  local tag=$1 seed=$2
  "$BIN" --headless --ticks "$TICKS" --seed "$seed" \
    --config "$OUT/cfg/${tag}.json" \
    --db "$OUT/raw/${tag}_s${seed}.db" --snapshot-every 10 \
    > "$OUT/raw/${tag}_s${seed}.out" 2> "$OUT/raw/${tag}_s${seed}.err"
  echo "done ${tag}_s${seed}"
}
export -f run_one
export BIN OUT TICKS

echo "== Phase 4: 5 conditions x 2 arms x seeds=[$SEEDS] ticks=$TICKS jobs=$JOBS =="
for cond in $CONDS; do
  for arm in full ablated; do
    for seed in $SEEDS; do echo "${cond}_${arm} ${seed}"; done
  done
done | xargs -P "$JOBS" -n 2 bash -c 'run_one "$0" "$1"'

echo "== all runs complete =="
ls "$OUT/raw"/*.out | wc -l
