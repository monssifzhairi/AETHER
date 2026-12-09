# AETHER — Intelligence & Behavior Audit

**Date:** 2026-12-09 · **Branch:** `arena/2ae86fed-aether` · **Core:** `f4df83d` + `ba7e626` (unchanged during audit)

**Scope constraint:** no simulation code was added, modified, or re-tuned during
this audit. All experiments ran through *existing* interfaces (CLI `--config`
/ `--seed` / `--db` / `--ticks`, WebSocket `set_config` / `inspect` / `events`,
SQLite persistence, unit-test suite). New files are limited to audit tooling
(`scripts/audit_*`) and this document. Verified with `git status`: only
untracked additions, zero modified tracked files.

**Honesty rule applied throughout:** every claim below is backed by a number
in `data/audit/csv/` or a named test. Null results are reported as null
results. No claim of intelligence, language, or civilization is made.

---

## 1. Methodology

### 1.1 Experiment matrix

All headless arms are 25,000 ticks, one config delta each, applied to the
*exact* `config_json` of the paired control runs (extracted from
`data/experiments/baseline_s{1,2,3}.db`), so each arm differs from its control
in exactly one factor. Config files: `data/audit/cfg/*.json`.

| Arm | Delta vs control | Seeds | Purpose |
|---|---|---|---|
| `ctrl` | none (defaults; reused baseline runs) | 1, 2, 3 | control, Q1/Q6 |
| `lr0` | `learning_rate = 0.0` (weights frozen; exploration unchanged) | 1, 2, 3 | **Q3** learning on/off |
| `mem_min` | `gene_init: [["memory_capacity", 0.0]]` → 8 episodes | 1, 2, 3 | **Q2** memory capacity low |
| `mem_max` | `gene_init: [["memory_capacity", 1.0]]` → 48 episodes | 1, 2, 3 | **Q2** memory capacity high |
| `food_poor` | `food_nodes 26→10`, `food_regrowth 0.7→0.35` | 1, 2 | **Q4** resource distribution |
| `water_poor` | `water_nodes 12→5`, `water_regrowth 1.2→0.5` | 1, 2 | **Q4** resource distribution |
| `scarcity` | 8 food / 5 water, low regrowth (pre-existing run) | 1 | **Q4** extreme static |
| `perturb` | WS `set_config` stress at t≈12,050, restore at t=18,102 | 1 | **Q4** dynamic change |
| `gold` | default config, server mode, **speed 2** (loss-free event sync), 6,000 ticks | 1 | **Q1** ground-truth timing |
| `seed_extra` | defaults, 30,000 ticks (pre-existing runs) | 7, 1234, 99999 | **Q1/Q7** seed divergence |

Dynamic perturbation schedule (existing WS `set_config` only):
`t≈12,050` → `hunger_rate 0.042→0.075`, `food_regrowth 0.7→0.35`,
`water_regrowth 1.2→0.6`; `t=18,102` → all restored. Phases:
**A** [0,12,000) control · **B** [12,000,18,000) stress · **C** (18,000,25,000] recovery.

Memory probe: seed 1, default config, server mode at speed 8, 20,000 ticks;
client recorded every discovery event and 335,656 `inspect` samples of
discoverers (position, goal, last action, spatial-memory freshness).

### 1.2 Metrics and data sources (important)

| Source | Completeness | Used for |
|---|---|---|
| `snapshots` table (every 10–25 ticks) | **complete** — verified | population, births, deaths, needs, reward, diversity, generations, phase analysis |
| `organisms` table | final survivors only (by design) | cohort genomes, reward/update rates |
| `events` table, headless runs | **biased — 76–83% loss (bug B1)** | only lower bounds / cause proportions; never primary metrics |
| `events` table, `gold` run (speed 2) | **0% loss** (verified vs counters) | true discovery timing |
| WS probe log | ~97% complete | memory behavior |

**Bug B1 handling:** every event-derived number is labeled as a persisted
lower bound; all control-vs-arm conclusions use snapshot counters
(`stats.total_births/deaths`, complete). Quantified per-run loss is in
`data/audit/csv/runs_summary.csv` (`event_loss_*` columns).

### 1.3 Statistical approach

Paired seeds (same seed, same config except one delta), n = 3 per arm
(n = 2 for static resource arms). Reported: per-seed deltas, mean ± sd,
sign consistency. **No p-values** — n is too small; effect sizes and sign
replication are the evidence. Phase analysis uses within-run windows against
the same-seed control.

### 1.4 Reproducibility

```bash
source scripts/env.sh
./scripts/audit_run.sh                 # 13 headless arms → data/audit/*.db
# servers for perturb/probe/gold (see §6 for exact invocations)
node scripts/audit_perturb.mjs         # dynamic environment run
node scripts/audit_memory_probe.mjs    # memory usage probe
python3 scripts/audit_analyze.py       # all CSVs → data/audit/csv/
cd core && cargo test --release        # 79 tests (Q5 mechanism evidence)
```

---

## 2. Results

### Q1 — Can organisms independently discover food and water?

**Yes. Verified with a loss-free run.**

| Fact | Value | Source |
|---|---|---|
| First water discovery | **tick 6** (organism 34, "Shamir") | `gold` events |
| First food discovery | **tick 88** (organism 30, "Kagael racor") | `gold` events |
| Discoveries in first 6,004 ticks | 1,100 food + 459 water, 91 distinct discoverers | `gold` |
| Resource coverage | **33 of 38** nodes touched in 6k ticks (`gold`); 29–37 of 38 across all 25k runs | `discovery.csv` |
| Multi-seed (7 / 1234 / 99999) | first persisted discoveries ≈ 401/407/401 (food), 399/405/408 (water); 208–288 discoverers; pops 64–81 sustained | `runs_summary.csv` |

Discovery coordinates are drawn from per-seed random resource layouts
(26 food + 12 water nodes placed from the run seed) — there are no fixed
paths to discover; organisms converge on whatever the seed placed. Under
`food_poor`/`water_poor` the number of touched resource bins drops to 18–23
of 38, tracking the reduced node count, and discovery still occurs
(persisted first ≈ 411/427 ticks).

⚠ **Methodological finding:** the intuitively reported "first discovery ≈
tick 400" from headless runs is an *artifact of bug B1* (first event sync at
tick 500 can only persist the trailing ~600 events). The true values are
tick 6 / tick 88. All prior headless first-discovery numbers in this audit
were corrected against the `gold` run.

### Q2 — Do organisms remember locations and use previous experiences?

**Locations are remembered and persist; behavioral *use* is implemented but
not yet isolated by this audit's probes. Episodic capacity shows no
measurable effect.**

Mechanism (code, unchanged, verified by unit tests
`spatial_cache_updated`, `decay_prunes`, `capacity_evicts_weakest`):
discovery writes an (x, y, tick) spatial cache; freshness decays with
900-tick half-life; the Eat/Drink goal target falls back to the remembered
coordinate when no resource is visible (`decision.rs`); social tags and
episodic salience feed policy features.

Live probe (seed 1, 400 independent discovery windows, 335,656 samples):

| Metric | Value |
|---|---|
| Freshness at first post-discovery sample | **0.977** (memory written) |
| Mean freshness over the 3,000-tick window | **0.881** (memory persists) |
| Left the remembered point (>80 px) | 77.7% of discoveries |
| Left → later returned (≤45 px) within 3,000 ticks | **29.5% overall = 37.9% of leavers** |
| P(move closer \| away, relevant memory fresh) vs irrelevant-memory control | 0.094 vs 0.089 → **no enrichment** |
| Approach-action rate while memory fresh | 9.1% ≈ global base rate 9.6% → no enrichment |

Capacity contrast (8 vs 48 episodes, paired seeds 1–3): **null result** —
all deltas mixed-sign (final_pop Δ −5.7±? and −2.0; births +4.7 / +12.3;
late reward −0.18 / −0.26 with per-seed signs split). This is consistent
with the wiring: the *spatial* cache (where location memory lives) is
independent of episodic capacity, and episodic memory only contributes one
feature (`salience_mean`).

**Verdict:** memory *storage* is demonstrated (freshness persists, 38% of
leavers return). Memory *causally guiding movement* is implemented in the
goal-target path but the direction test could not distinguish it from the
control — a decisive answer requires a spatial-memory ablation, which is
**blocked by the no-code-change constraint** (see bug B7 and §5).

### Q3 — Does learning improve decisions vs disabled learning?

**Yes, on the pre-existing sensitive metric (reward). Not on survival.**

`learning_rate = 0` freezes policy weights (exploration, genome, needs
unchanged), paired seeds 1–3, 25,000 ticks:

| Metric (snapshot-complete) | ctrl (lr 0.004) | lr0 (lr 0) | Δ (arm − ctrl) | per-seed Δ |
|---|---|---|---|---|
| **Late-phase mean reward** | **+0.249** | **−0.269** | **−0.518 ± 0.076** | **−0.578, −0.565, −0.411 (3/3 negative)** |
| Final population | 67.7 | 66.0 | −1.7 ± 19.1 | mixed signs |
| Births | 312 | 328 | +16 ± 43 | mixed signs |
| Deaths | 294 | 312 | +18 ± 26 | mixed signs |
| Late mean energy | 39.5 | 38.5 | −0.9 ± 1.8 | mixed signs |
| Genetic diversity (final) | 0.274 | 0.299 | +0.025 ± 0.022 | mixed |

**Claim supported:** organisms with frozen weights accumulate measurably
worse population-level reward (Δ ≈ −0.52, consistent across all three
paired seeds, effect ≈ 2× the control's own mean). **Claim not supported:**
learning does not produce a detectable survival or reproduction advantage
at this horizon (n = 3, mixed signs). Diversity being *higher* under lr0
is reported without interpretation (mixed seeds).

### Q4 — Do organisms adapt when the environment changes?

**(a) Static redistribution: no — populations collapse to the new carrying
capacity.** Single-seed pairs vs ctrl (seed 1, snapshot counters):

| Arm | peak → final pop | births (ctrl 323) | late hunger (ctrl 32.5) | resource bins touched |
|---|---|---|---|---|
| `food_poor` s1 | 50 → **4** (ctrl 78 → 75) | 40 | 39.6 | 18/38 |
| `water_poor` s1 | 51 → **1** | 45 | 14.1† | 20/38 |
| `scarcity` s1 | 52 → **17** | 64 | 23.0 | 34/38 |

† the lone/few survivors sit permanently at resources; means over a
near-empty population are not comparable. Discovery still happens in every
arm (Q1) — the failure is demographic, not sensory: at these severities the
resource flux cannot support 50 organisms, and behavior does not prevent
the drawdown within 25k ticks.

**(b) Transient shock: yes — full demographic recovery.** `perturb_s1`
(stress applied t≈12,050, removed t=18,102), phase windows vs same-seed
control (snapshot counters):

| Phase | perturb pop | ctrl pop | perturb births / deaths | ctrl births / deaths | perturb hunger | ctrl hunger |
|---|---|---|---|---|---|---|
| A control | 50→55 | 50→55 | 139 / 134 | 139 / 134 | 31.4 | 31.4 |
| B stress | 55→**14** | 55→58 | **33** / 74 | 76 / 73 | **48.3** | 34.2 |
| C recovery | 14→**73** | 58→75 | **106** / 47 | 108 / 91 | **23.9** | 32.3 |

- Phase A rows are *identical* between the WS-run and the headless control
  (reward −0.5509 vs −0.5515) → **cross-mode determinism confirmed** (speed
  does not alter trajectories).
- Stress response: reproduction collapses (births −57% vs control) and
  mean hunger rises 31→48; population falls 75%.
- Recovery: after removal, births rebound to control level (106 vs 108),
  population recovers 14 → 73 within ~7,000 ticks, and needs/health
  re-equilibrate *better* than control (hunger 23.9 vs 32.3, health 86 vs
  83 — fewer mouths per resource).

**Verdict:** measurable resilience to a transient environment change;
no resilience demonstrated against a sustained 2.5× resource cut.

### Q5 — Do offspring inherit genes correctly while keeping weights separate?

**Yes — verified empirically and by test.**

| Check | Result |
|---|---|
| Generation rule `child = max(parents)+1` (code `reproduction.rs:97`) | mate-paired reconstruction: **0 violations / 288 pairs** (ctrl 15+14+6, gold 66, perturb 187) |
| Child strictly above parent_a generation | 0 violations / 135 checked births (deltas 1–13, consistent with the max rule) |
| Genome content | `genome_json = {genes[24], noise[16]}` only — **no brain weights anywhere in the genome**; all values ∈ [0,1] across all survivors (23 runs) |
| Weights start at birth | `updates/tick = 0.0621–0.0622` vs designed 1/16 = 0.0625 for every survivor — no inherited head start |
| Fresh learner at birth | test `forced_courtship_produces_child`: `child.generation == 1`, `child.parents` recorded, **`child.learner.steps == 0`** |
| Weight origin | `organism.rs:156-158`: brain RNG = `world_rng.fork_tagged(id ^ const)` — per-organism, never from parents; test `crossover_inherits` for genome-side midpoint |
| Suite | `cargo test --release`: **79/79 pass** |

Learned weights, memory, and social tags are structurally unable to enter
the child: only `Genome` crosses the reproduction boundary.

### Q6 — Measurable behavioral differences between generations?

**Genetic/demographic differences: yes. Behavioral differences: not
established at this horizon.**

- **Complete generational turnover:** 0 of 150 founders survive to tick
  25,000 in any control run; final populations are 43–64/56–75 g8+
  (mean generation at end ≈ 10–15, max 15–21; seeds 7/1234/99999: max gen
  21/16/18). Genetic diversity stays 0.25–0.31 throughout.
- **Selection signal (g8+ survivors vs uniform init mean 0.5):**
  metabolism **+0.170** (positive in *all three* seeds: 0.789 / 0.622 /
  0.599), plasticity +0.108, exploration +0.053; aggression −0.092;
  curiosity −0.009; memory_capacity −0.003. Only metabolism replicates
  cleanly across seeds.
- **Behavioral metrics by cohort are inconclusive:** reward-rate and
  discovery-per-born differences across cohorts are confounded by
  right-censoring (late cohorts are younger at run end), age exposure, and
  B1 event loss; lifespan medians (observed-death sample) show no
  consistent trend (founders 1,952–3,989; g8+ 1,995–3,465).

**Verdict:** generations measurably differ in genetic composition
(metabolism selection, full turnover) — behavioral differentiation
requires better instrumentation (§5).

### Q7 — Can organisms survive without hardcoded paths or scripted behavior?

**Yes, and the audit found no scripted-behavior channel.**

- Architecture: actions are produced by utility goal selection + a
  26→16→10 MLP over needs/personality/memory/light cues; world-side
  `forward/approach/flee` are reflexes parameterized by the *goal target*
  (visible resource → remembered location → social target). There are no
  path tables, no scripted routes, no resource-location constants (nodes
  are seeded randomly per run — Q1's 33–37 distinct touched locations per
  seed differ across seeds).
- Empirical: populations sustain for 25–30k ticks on 4 seeds using only
  discovered resources; discovery times vary (tick 6–129 true first);
  freezing the policy (Q3) measurably degrades reward → the learned policy
  is causally involved in outcomes, not decorative.
- Caveat found: ~**5.1 true signals/tick** (gold run) — one signal action
  per organism per ~11 ticks. The signal channel appears over-driven
  (utility tuning issue, B8); behavior is emergent but one channel may be
  degenerate.

---

## 3. Limitations

1. **n = 3 paired seeds** for main arms (2 for static resource arms): effect
   sizes and sign consistency only, no significance testing.
2. **25k-tick horizon** (~14 min simulated): selection and learning effects
   may strengthen or reverse at 100k+.
3. **Bug B1 biases all headless event data** (76–83% loss): discovery
   counts/timings, cause mixes, and cohort birth counts from headless runs
   are lower bounds; primary metrics were re-derived from snapshots.
4. **No memory-off switch exists** without code changes (B7): Q2's decisive
   ablation could not be run under the audit constraints.
5. **`organisms` table stores final survivors only** (finalize overwrites):
   no longitudinal per-organism trajectories; dead organisms' genomes and
   lineages beyond one generation are unavailable.
6. **Probe null results are not proofs of absence**: the direction test had
   no shuffled-trajectory baseline; returns (38% of leavers) lack a
   random-walk control.
7. **Static-arm comparisons mix behavior with carrying capacity**: collapse
   to pop 1–4 primarily reflects resource flux, not decision quality.
8. **Single perturbation schedule/seed** for Q4b; recovery may be
   schedule-specific.
9. Audit harness iterations (2 fixed harness bugs: a client deadlock and a
   cwd error) did not touch simulation code; both are in audit tooling only.

## 4. Bugs discovered

| ID | Severity | Bug | Evidence |
|---|---|---|---|
| **B1** | **critical (data)** | Event persistence loses 76–83% of events in headless mode: `EventLog` ring cap = 600 (`event_history`) but headless syncs only every 500 ticks (`main.rs`), while the true event rate is ~5.5/tick (signal-dominated). Persisted count is pinned at ≈600×n_sync — identical totals across different arms with the same seed (30,059 / 30,055 / 30,053). Server mode loses 0% at speed ≤2 (gold run), 3–17% at speed 8–16 (500 ms sync). | `runs_summary.csv` loss columns; identical cross-arm counts; gold 0% |
| **B2** | medium (tooling) | `scripts/run_experiments.sh` E6 writes `gene_init` as objects `{"gene":…}` but the parser requires `["name", value]` pairs → E6 aborts with `error: gene_init entries must be [name, value]` (reproduced). | captured stderr, `config.rs:151-167` |
| **B3** | low | `EventKind::Maturity` is defined and serialized but **never pushed** anywhere — maturity is invisible in telemetry. | `grep EventKind::Maturity` → only `events.rs` |
| **B4** | medium (analysis) | Deaths from dehydration/exhaustion are labeled `"starvation"`: `metabolize` returns `Starvation` when `hunger≥85 || thirst≥85 || energy≤0`. Cause telemetry cannot distinguish thirst from hunger deaths. | `organism.rs:265-269` |
| **B5** | medium (data) | `Persist::finalize` runs `DELETE FROM organisms` **without a `run_id` filter** → finalizing any run erases all other runs' organism rows in a shared DB (e.g. a server DB after `reset`). Audit DBs are single-run, so unaffected. | `persist.rs` finalize |
| **B6** | low | `Goal::Approach` is wired into utilities and the world action map but was observed **0 times in 335,656 samples** — the goal appears unreachable in practice (approach happens only as an action under eat/drink goals). | probe goal histogram: eat 210,831 / drink 121,156 / rest 3,506 / explore 163 / approach 0 |
| **B7** | design gap | No configuration-level memory ablation: `memory_capacity` is a gene (clamped ≥8 episodes) and the spatial cache is always on — the requested "memory disabled" arm is impossible without a code change. | `genes.rs:98`, `memory.rs` |
| **B8** | tuning | Signal action fires ~5.1×/tick population-wide (≈ per organism per 11 ticks), flooding the event log (root cause of B1's pressure) and possibly indicating an over-weighted signal utility. | gold run: 30,885 signals / 6,004 ticks |

Not bugs: seed-2 runs showing "first food at tick 1" are genuine
spawn-adjacent resources (random placement), not scripting.

## 5. Recommended next experiments

1. **Spatial-memory ablation (decisive Q2):** add a config flag gating
   spatial-cache use in goal targeting + features; run the same paired-seed
   design (memory-on vs off) measuring discovery→return latency, survival,
   reward. This is the single most missing experiment.
2. **Fix B1 first** (sync events every ≤100 ticks, or persist directly from
   the ring, or raise `event_history` above rate×sync-interval), then
   re-run event-heavy analyses; add *sampled action logging* (goal + action
   per organism every N ticks) so behavioral diversity becomes measurable.
3. **Learning dose-response:** lr ∈ {0, 0.001, 0.004, 0.016} × ≥10 seeds ×
   100k ticks; per-organism reward curves instead of population means.
4. **Selection response:** persist newborn genomes (birth-time rows) and
   track gene means per generation to confirm the metabolism +0.17 signal
   and detect response curves beyond survivor-only sampling.
5. **Perturbation battery:** multiple severities/durations, resource
   *relocation* (node reseeding), and predictable-vs-random schedules to
   separate acclimation from plasticity.
6. **Fix B4 (separate dehydration cause) and B3 (emit maturity events)**
   before any further mortality/life-stage analysis.
7. **Signal-utility audit (B8)** and **Goal::Approach wiring review (B6).**
8. **Carrying-capacity curve:** equilibrium population vs
   `food_regrowth × food_nodes` grid — separates ecological limits from
   behavioral ones.

## 6. Appendix — artifacts

**Tooling (new files, no simulation changes):**
`scripts/audit_run.sh` (13 headless arms) · `scripts/audit_perturb.mjs`
(dynamic env run, WS) · `scripts/audit_memory_probe.mjs` (memory probe, WS)
· `scripts/audit_analyze.py` (all analysis, stdlib only).

**Data (SQLite):** `data/audit/{lr0,mem_min,mem_max,food_poor,water_poor}_s{1..3}.db`,
`perturb_s1.db`, `probe_s1.db`, `gold_s1.db`, `perturb_log.json`,
`memory_probe.json` (67 MB raw probe), `run_log.txt`, `cfg/*.json`.
Controls reused: `data/experiments/baseline_s{1,2,3}.db`,
`scarcity_s1.db`, `data/seed_{7,1234,99999}.db`.

**CSVs:** `data/audit/csv/` —
`runs_summary.csv` (23 runs × demographics + loss + signal rate) ·
`paired_comparisons.csv` (114 arm-vs-control contrasts with per-seed deltas) ·
`discovery.csv` · `generations.csv` (cohorts incl. survivor gene means) ·
`inheritance_checks.csv` · `phases_perturb.csv` ·
`memory_probe_subjects.csv` (400 windows) · `memory_probe_summary.csv`.

**Exact server invocations used:**
```bash
core/target/release/aether-core --port 9102 --db data/audit/perturb_s1.db --seed 1 --snapshot-every 10  # + audit_perturb.mjs
core/target/release/aether-core --port 9103 --db data/audit/probe_s1.db   --seed 1 --snapshot-every 10  # + audit_memory_probe.mjs
core/target/release/aether-core --port 9104 --db data/audit/gold_s1.db    --seed 1 --snapshot-every 10  # speed 2, 6k ticks
```
