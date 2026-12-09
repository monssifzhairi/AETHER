#!/usr/bin/env bash
# AETHER intelligence-audit experiment batch (no simulation code changes).
# Runs controlled headless arms against data/audit/*.db using ONLY existing
# CLI capabilities: --config (full config JSON), --seed, --db, --ticks.
# Config deltas are applied to the exact config_json of the control runs
# (data/experiments/baseline_s{1,2,3}.db), so each arm differs from its
# paired control in exactly one factor.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
source "$ROOT/scripts/env.sh"
BIN="$ROOT/core/target/release/aether-core"
OUT="$ROOT/data/audit"
mkdir -p "$OUT/cfg" "$OUT/csv"
LOG="$OUT/run_log.txt"
: > "$LOG"

# ---- 1. build arm configs from the verified control config -------------
python3 - <<'PY'
import sqlite3, json, os
os.makedirs('data/audit/cfg', exist_ok=True)
base = json.loads(sqlite3.connect('data/experiments/baseline_s1.db')
                  .execute('select config_json from runs').fetchone()[0])
def write(name, **delta):
    c = dict(base); c.update(delta)
    with open(f'data/audit/cfg/{name}.json', 'w') as f:
        json.dump(c, f, indent=1)
write('lr0',       learning_rate=0.0)                          # Q3: learning OFF
write('mem_min',   gene_init=[["memory_capacity", 0.0]])       # Q2: 8 episodes
write('mem_max',   gene_init=[["memory_capacity", 1.0]])       # Q2: 48 episodes
write('food_poor', food_nodes=10, food_regrowth=0.35)          # Q4: food-scarce
write('water_poor', water_nodes=5, water_regrowth=0.5)         # Q4: water-scarce
print('configs written:', sorted(os.listdir('data/audit/cfg')))
PY

# ---- 2. run arms (paired seeds; controls reused from experiments/) -----
run_one() { # name seed cfg ticks
  local name="$1" seed="$2" cfg="$3" ticks="$4"
  local t0=$(date +%s)
  if "$BIN" --headless --ticks "$ticks" --seed "$seed" \
       --config "$cfg" --db "$OUT/$name.db" >>"$LOG" 2>&1; then
    echo "ok   $name seed=$seed ($(( $(date +%s) - t0 ))s)" | tee -a "$LOG"
  else
    echo "FAIL $name seed=$seed" | tee -a "$LOG"
  fi
}

TICKS=25000
# launch in waves of 3
wave() { # list of "name:seed:cfg"
  local batch=""
  for spec in "$@"; do
    IFS=: read -r n s c <<<"$spec"
    run_one "$n" "$s" "$ROOT/data/audit/cfg/$c.json" "$TICKS" &
    batch="$batch $!"
    if [ "$(jobs -rp | wc -l)" -ge 3 ]; then
      wait $batch 2>/dev/null || true
      batch=""
    fi
  done
  wait $batch 2>/dev/null || true
}

wave \
  lr0_s1:1:lr0  lr0_s2:2:lr0  lr0_s3:3:lr0 \
  mem_min_s1:1:mem_min  mem_min_s2:2:mem_min  mem_min_s3:3:mem_min \
  mem_max_s1:1:mem_max  mem_max_s2:2:mem_max  mem_max_s3:3:mem_max \
  food_poor_s1:1:food_poor  food_poor_s2:2:food_poor \
  water_poor_s1:1:water_poor  water_poor_s2:2:water_poor

echo "--- arm runs complete ---" | tee -a "$LOG"
ls -la "$OUT"/*.db 2>/dev/null | wc -l | tee -a "$LOG"
