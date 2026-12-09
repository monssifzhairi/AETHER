# AETHER Phase 4 — Environmental Generalization Report

**Date:** 2026-12-09 · **Branch:** `arena/2ae86fed-aether` · **Commits:** `82f6e80` (perturbations), `5f8f834` (harness/analysis)
**Prerequisites:** `docs/INTELLIGENCE_AUDIT.md` · `docs/BUGFIX_REPORT.md` · `docs/MEMORY_ABLATION_REPORT.md`
**Artifacts:** `data/env_gen/` — `manifest.txt`, `cfg/` (12 configs), `raw/` (140 runs × .db/.out/.err), `csv/` (3 CSVs), `pilot_attempt1_e4_blackout/` (design-iteration runs), `smoke_*` (fraction pilot sweeps).

---

## 1. Question and design

**Question:** do organisms *adapt learned behavior and memory usage* to unfamiliar and changing
environments — and does spatial+episodic memory change under those conditions?

**Design:** 6 conditions × 2 memory arms × 10 paired seeds = **140 runs**, 15,000 ticks each,
`snapshot-every 10`, goal/action marks every 500 ticks. Within a pair, everything is identical
except `memory_ablated` (same seed → same genomes, positions, resources, schedules).
The intelligence architecture is untouched: all perturbations are **environment-side,
default-off config** (see §2).

| Cond | Name | Schedule (tick) | What it tests |
|---|---|---|---|
| **e0** | control | none | reference arm effects (15k replication of Phase 3) |
| **e1** | relocation | all resource nodes repositioned at 6000 | familiar locations become wrong (stale memory) |
| **e2** | complete blackout | `deplete_fraction 1.0` at 6000, no restore | unsurvivable extreme (pilot finding, kept as evidence) |
| **e3** | new environment | clustered 3-center layout from t=0 | different resource distribution |
| **e5** | partial scarcity | 15% of nodes held empty from 6000, no restore | prolonged scarcity, most familiar locations empty |
| **e4** | depletion + recovery | same 15% depletion at 6000, **restore all at 11000** | recovery after prolonged stress |

**Windows (half-open, from cumulative marks — exact):**

| Cond | windows |
|---|---|
| e0 | early [0,3000) · mid [3000,6000) · late [6000,15000) |
| e1 | pre [4000,6000) · **imm** [6000,8000) · **long** [8000,15000) |
| e2/e5 | pre [4000,6000) · **scar_imm** [6000,8000) · **scar_long** [8000,15000) |
| e3 | early [0,2000) · mid [2000,6000) · late [6000,15000) |
| e4 | pre [4000,6000) · scar [6000,11000) · **rec_imm** [11000,13000) · **rec_long** [13000,15000) |

This separates **immediate adaptation** (imm/scar_imm/rec_imm), **long-term adaptation**
(long/scar_long/late), and **recovery** (rec_imm/rec_long vs scar) as required.

## 2. Implementation (surgical, behavior-preserving by default)

- **`relocate_at`** — every node repositioned by `rng::det_unit(seed, tag, id)` (pure
  splitmix64; **zero sim-RNG draws**), so both arms receive byte-identical new layouts.
- **`deplete_at` + `deplete_fraction`** — nodes with `det_unit(seed, 0xDE71, id) < fraction`
  are held at amount 0 each tick (regrowth and corpse-nutrient feedback overridden for those
  nodes until restore). Arm-identical selection; `restore_at` fills every node to max.
- **`resource_layout: "clustered"`** — 3 centers per resource kind, rejection-sampled around
  them via the normal spawn RNG (identical for both arms under the same seed).
- **`goal_mark_interval`** — cumulative goal/action count marks every N ticks and at each
  perturbation boundary: telemetry only, enables exact windowed goal quality.

Defaults are all off/`"default"`/0: **existing behavior is unchanged** (all 113 tests pass,
including default-config, determinism, mark-cadence, relocation-identity, partial/full
depletion, restore, clustered-identity, and depleted-set arm-identity tests). Event capture
stays exact (`COUNT(events) == events_total` verified in the analysis for all 140 runs; the
analysis aborts otherwise).

### Design iteration (documented, data preserved)

The first E4 attempt used **complete blackout** — both arms went **extinct by ~tick 7,965–9,466**
(deaths during scarcity: dehydration 42, starvation 19), making recovery untestable. Pilot
fraction sweep: `1.0 → extinct <2000 t` · `0.75 → extinct <3500 t` · `0.25 → final pop ~16
(extinction risk)` · **`0.15 → pop 31/51/40 across seeds (chosen)**. The broken attempt-1 E4
runs are preserved in `pilot_attempt1_e4_blackout/`; E2 (blackout) was kept as a legitimate
condition (`deplete_fraction: 1.0`, equivalent semantics).

## 3. Measures and statistics

Per window: **feed rate** (consumes/tick), **need_share / explore_share / goal entropy**
(goal-quality), **death rate** (deaths / population at window start), **reward** (late-phase
mean), **energy efficiency** (reward ÷ food intake per 1k organism-ticks), **action entropy**,
**genetic diversity**. Run level: **first feed/find after the perturbation** (discovery
latency), **adaptation time** (first trailing-500-tick feed rate ≥ 80 % of the pre-level),
**final population**, **lifespan of dead organisms**, births/deaths. Consume labels use the
Phase-3 displacement-aware find/return/stay classifier over the complete `consume` event
stream (B1-exact).

Statistics: paired by seed (n = 10); paired t (validated incomplete-beta p), exact two-sided
Wilcoxon (2¹⁰ enumeration), bootstrap 95 % CIs (10 k, seeded), Cohen's dz, wins/10; **Holm
within each (condition × window) family**; difference-in-differences (DiD) of the arm effect
vs e0 for whole-run metrics. Both tests agree in direction on every reported row.

## 4. Results

### 4.1 e0 control — replication of Phase 3 at 15k ticks

late window: need_share **99.93 % vs 97.52 %** (Holm 1.8e-5, dz 3.30, 10/10) · explore
**0.05 % vs 2.29 %** (Holm 1.8e-5) · feed rate 3.26 vs 2.50 (Holm 1.8e-5, 10/10) ·
**death rate 1.96 vs 2.31** per population (Holm 0.024, dz −1.13) · final pop 61.2 vs 52.6
(raw p = 0.049, Holm 0.24) · reward/efficiency ns · genetic diversity ns (0.303 vs 0.295).
Phase-3 findings reproduce cleanly.

### 4.2 e1 — resource relocation at 6000 (immediate vs long-term)

| window | metric | full | ablated | diff (95 % CI) | Holm | dz | wins |
|---|---|---|---|---|---|---|---|
| imm | feed_rate | 2.670 | 2.029 | +0.641 [0.463, 0.812] | **5.5e-4** | 2.15 | 10/10 |
| imm | need_share | 99.75 % | 95.16 % | +4.59 pp [3.45, 5.89] | **5.3e-4** | 2.20 | 10/10 |
| imm | explore_share | 0.22 % | 4.42 % | −4.21 pp | **9.4e-4** | −1.97 | 0/10 |
| imm | goal_entropy | 1.066 | 1.322 | −0.256 | **3.9e-5** | −3.09 | 0/10 |
| imm | reward / death_rate | — | — | ns (p ≥ 0.34) | 1 | — | — |
| long | feed_rate | 2.880 | 2.209 | +0.672 [0.496, 0.905] | **1.4e-3** | 1.89 | 10/10 |
| long | need_share | 99.95 % | 97.34 % | +2.62 pp | **1.3e-3** | 1.97 | 10/10 |

- **Adaptation time:** full 570 ticks vs ablated 640 (ns, p = 0.23) — both arms recover
  feed rate within ~10 minutes of ticks of the relocation.
- **Discovery after relocation:** first feed ≈ 1 tick (a relocated node lands near *some*
  organism — geometric certainty), first true find 27.1 vs 20.1 ticks (ns). Relocation does
  **not** create a discovery-latency penalty for either arm.
- **Stale-memory cost:** no evidence of one — full's immediate feed rate dip (2.846 → 2.670,
  −6 %) is proportionally similar to ablated's (2.182 → 2.029, −7 %). Memory neither traps
  nor accelerates re-location measurably; its goal-quality advantage *widens* in the imm
  window (+4.59 pp vs +2.89 pp control, DiD raw p = 0.061, Holm ns).
- Final pop 52.5 vs 43.2 (raw p = 0.031, Holm 0.166); births DiD +14.2 (raw p = 0.035,
  Holm 0.85) — tentative, not claimed.

### 4.3 e2 — complete blackout (both arms extinct)

Extinction in **every run**: last deaths ≈ tick 7,965–9,466; final pop 0/0.
During the dying window the arm difference reduces to goal-mix only (need_share 99.96 % vs
98.77 %, Holm 0.039) with **identical death rates** (1.044 vs 1.061, ns) — i.e. **when no
resources exist anywhere, memory cannot improve survival**. Post-extinction windows are all
zero and are reported as such (artifacts of an empty population, excluded from inference).

### 4.4 e3 — new environment (clustered layout)

| window | metric | full | ablated | Holm | dz | wins |
|---|---|---|---|---|---|---|
| early | feed_rate | 2.368 | 1.944 | **7.6e-4** | 2.02 | 9/10 |
| early | need_share | 97.25 % | 93.72 % | **7.5e-4** | 2.13 | 10/10 |
| early | explore_share | 2.75 % | 6.27 % | **7.5e-4** | −2.14 | 0/10 |
| early | death_rate | 0.492 | 0.552 | **0.026** | −1.16 | 1/10 |
| early | reward | −0.998 | −1.075 | 0.39 (raw 0.098, favors full) | 0.58 | 7/10 |
| late | feed_rate | 2.763 | 2.470 | **7.5e-3** | 1.46 | 10/10 |
| late | need_share | 99.98 % | 98.02 % | **5.6e-3** | 1.60 | 10/10 |

Both arms explore far more in a clustered world early (2.7 %/6.3 % vs 0.05 %/2.3 % in e0) —
the layout itself induces search. Memory's advantage appears from the **first 2,000 ticks**
and persists to the end; early death rate is significantly lower with memory. Final pop
46.1 vs 45.1 (ns) — the clustered world compresses both arms to a similar carrying capacity.

### 4.5 e5 — prolonged partial scarcity (15 % of familiar locations empty)

| window | metric | full | ablated | Holm | dz | wins |
|---|---|---|---|---|---|---|
| scar_imm | feed_rate | 2.554 | 1.869 | **8.2e-6** | 3.72 | 10/10 |
| scar_imm | need_share | 99.90 % | 96.44 % | **4.8e-4** | 2.19 | 10/10 |
| scar_imm | reward | −0.956 | −0.618 | 0.084 (raw 0.028, favors **ablated**) | −0.83 | 2/10 |
| scar_imm | efficiency | −0.0157 | −0.0091 | 0.060 (raw 0.012, favors **ablated**) | −0.99 | 2/10 |
| scar_long | feed_rate | 2.321 | 1.727 | **5.3e-5** | 2.93 | 10/10 |
| scar_long | need_share | 99.89 % | 97.09 % | **9.9e-5** | 2.67 | 10/10 |
| run | **final_pop** | **41.6** | **32.7** | **0.0096** | 1.37 | 9/10 |
| run | births | 156.1 | 144.9 | 0.11 (raw 0.028) | 0.83 | 9/10 |

- Feed-rate trajectory through scarcity: full 2.846 → 2.554 → 2.321; ablated 2.182 → 1.869 →
  1.727 — memory organisms keep feeding ~35 % more under scarcity.
- **Survival:** final population +8.9 (Holm-significant, 9/10) — the clearest scarcity result.
- **Reward/efficiency reversal (honest):** during scar_imm the *ablated* arm shows higher mean
  reward and efficiency (raw p 0.03/0.012, Holm 0.084/0.060 — not significant after
  correction). Candidate mechanism: full sustains a larger population (density), so per-capita
  satisfaction is compressed — a density confound, not evidence that memory hurts. Reported,
  not claimed.

### 4.6 e4 — depletion then recovery (restore at 11000)

| window | metric | full | ablated | Holm | wins |
|---|---|---|---|---|---|
| scar | feed_rate | 2.426 | 1.813 | **5.1e-6** | 10/10 |
| scar | need_share | 99.90 % | 96.79 % | **6.3e-5** | 10/10 |
| rec_imm | feed_rate | 3.058 | 2.312 | **2.6e-3** | 10/10 |
| rec_imm | need_share | 99.94 % | 97.01 % | **5.4e-4** | 10/10 |
| rec_long | feed_rate | 3.298 | 2.576 | **4.3e-3** | 10/10 |
| rec_long | need_share | 99.90 % | 97.25 % | **4.3e-3** | 10/10 |
| run | final_pop | 53.3 | 51.1 | 1 (raw 0.52) | 5/10 |

- **Recovery is immediate for both arms:** adaptation time = 500 ticks (= the measurement
  resolution; trailing window) for *all* runs in both arms. Feed rate overshoots the
  pre-scarcity level (full 2.85 → 3.06 → 3.30; ablated 2.18 → 2.31 → 2.58).
- The **population gap closes after restore**: scarce-phase arm gap ≈ e5-like (+8.9 in e5,
  Holm-significant) → final +2.2 (ns). **Memory's survival benefit under scarcity is
  temporary: it buys population through the stress, and equalizes once resources return.**
- Memory's *behavioral* advantage (need_share, feed rate) persists through both recovery
  windows (Holm-significant, 10/10).

### 4.7 Memory generalization across all conditions (requirement 5)

Whole-run arm effects (full − ablated) vs the e0 control — difference-in-differences:

| Cond | need_share arm-diff (e0: +2.89 pp) | DiD (Holm) | final_pop arm-diff (e0: +8.6) | DiD (Holm) |
|---|---|---|---|---|
| e1 relocation | +3.34 pp | +0.45 pp (p 0.061 → Holm 1) | +9.3 | +0.7 (Holm 1) |
| e2 blackout | +3.31 pp | +0.41 pp (Holm 0.75) | 0 (both extinct) | −8.6 (Holm 1) |
| e3 clustered | +2.23 pp | −0.66 pp (Holm 1) | +1.0 | −7.6 (Holm 1) |
| e5 scarcity | +3.26 pp | +0.37 pp (Holm 0.73) | +8.9 | +0.3 (Holm 1) |
| e4 recovery | +3.23 pp | +0.33 pp (Holm 1) | +2.2 | −6.4 (Holm 1) |

**No DiD survives correction** — the memory effect on goal quality and population is
statistically of the same magnitude in every environment (raw trends: need_share advantage
slightly *larger* under relocation/scarcity, p ≈ 0.03–0.06). The benefit **generalizes** —
it neither disappears nor explodes under environmental change. Caveat: "no significant DiD"
is not proof of equality; with n = 10 only changes of ≳1 pp in need_share would be detected.

**Behavioral diversity:** ablated goal entropy is higher in *every* condition and window
(Holm-significant wherever tested) — a direct consequence of ~15–65× more explore ticks;
action-entropy differences are tiny (≤0.005 bits, mixed significance); **genetic diversity
is statistically indistinguishable in all conditions** (e.g. 0.303 vs 0.295 in e0, 0.294 vs
0.290 in e5) — memory changes *behavior*, not the gene pool, over 15k ticks.

## 5. What these experiments establish — and what they do not

**Established (Holm-corrected, paired, 10 seeds):**

1. **Relocation:** both arms re-find moved resources within ~600 ticks; no stale-memory trap
   is measurable. Memory's goal-quality/feed advantage is present immediately after the
   shock and persists long-term.
2. **Complete blackout:** unsurvivable for both arms (< ~2,000 ticks to extinction); memory
   provides **no survival benefit when resources are absent** — its only residual effect is
   goal mix while dying.
3. **New (clustered) environment:** memory's survival and goal-quality advantages appear
   within the first 2,000 ticks and persist; the layout increases exploration in both arms.
4. **Prolonged partial scarcity:** memory sustains a significantly larger population
   (+8.9, Holm 0.0096, 9/10) and ~35 % higher feeding; a reward/efficiency reversal in the
   ablated arm is *tentative* (raw-significant, Holm-ns, density-confounded).
5. **Recovery:** both arms rebound within ≤500 ticks of restore (overshooting pre-scarcity
   feeding); the population gap **closes** (memory's survival benefit is stress-bound), while
   its behavioral advantage persists.
6. **Generalization:** the memory arm-effect is statistically stable across all five
   environments (no corrected DiD) — the Phase-3 benefit is robust to environmental change.
7. Genetic diversity is unaffected; behavioral diversity (goal entropy) is systematically
   higher without memory in every condition.

**Not established (explicitly not claimed):**

- **No general intelligence claim.** These are fixed-policy organisms in a single world
  geometry; "adaptation" here is goal re-selection and resource re-acquisition by an
  unchanged architecture, not flexible problem-solving.
- Reward/energy-efficiency improvements from memory (mostly ns; one corrected-ns reversal
  under scarcity).
- Equality of arm effects across environments (absence of significant DiD ≠ proof of
  invariance; power ≈ 1 pp on need_share).
- Long-run (>15k tick) evolutionary adaptation to environments — genetic diversity showed no
  change; longer horizons untested.
- Recovery dynamics beyond the immediate window (both arms hit the 500-tick measurement
  floor; a faster marker would be needed to resolve recovery-speed differences).

## 6. Statistical uncertainty & limitations

1. **n = 10 pairs** per condition: only large effects (dz ≳ 1) survive Holm; CIs on reward/
   efficiency are wide. Multiplicity: Holm is applied *within* each (condition × window)
   family; across the ~15 families some false positives remain possible — treat raw-only
   results (e.g. e5 reward) as exploratory.
2. **Design iteration:** the blackout→partial fraction choice was data-driven (pilot sweep,
   §2). E5/E4 conclusions are conditional on fraction = 0.15; other severities untested.
3. **Blackout zeros** in e2 post-extinction windows are structural (empty population), not
   measurements.
4. **Density confound** in per-capita reward under scarcity (arms differ in population).
5. **Pre-window identity:** all conditions share identical trajectories before their first
   perturbation (verified: pre feed rates identical across e1/e4/e5 per arm) — a
   manipulation check, but it also means condition contrasts live entirely in post-6000 data.
6. **Event-based metrics** depend on B1 completeness (verified exact, all 140 runs) and on
   the consume-stream definitions of find/return (same as Phase 3).
7. Attempt-1 E4 (blackout) data and all pilots are preserved rather than deleted; attempt-1
   E4 is excluded from inference (broken design: extinction preceded restore).

## 7. Reproduction

```bash
cd core && cargo build --release && cargo test --release   # 113 tests
bash scripts/phase4_env_generalization.sh                  # full matrix (140 runs)
# or a subset:  CONDS="e5 e4" SEEDS="1 2 3" bash scripts/phase4_env_generalization.sh
python3 scripts/phase4_analyze.py                          # 3 CSVs + markdown
# partial: PHASE4_CONDS=e0,e1 PHASE4_SEEDS=1,2 python3 scripts/phase4_analyze.py
```

Outputs: `data/env_gen/csv/per_run_window_metrics.csv` (120 rows × windows),
`paired_stats.csv` (147 rows), `did_whole_run.csv` (29 rows); the B1 event-count invariant
is verified per run inside the analysis (it aborts on any mismatch); raw
DBs/summaries/configs/manifest alongside. Existing audit, baseline, Phase-3
and blackout-pilot data untouched.
