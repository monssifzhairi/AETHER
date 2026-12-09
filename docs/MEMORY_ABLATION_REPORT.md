# AETHER Phase 3 — Controlled Memory Ablation Experiment

**Date:** 2026-12-09 · **Branch:** `arena/2ae86fed-aether` · **Commit:** `09f2cad` (binary sha256 in manifest)
**Prerequisites:** `docs/INTELLIGENCE_AUDIT.md` (Q2/B7), `docs/BUGFIX_REPORT.md` (B1/B3/B4/B5/B6/B8)
**Artifacts:** `data/memory_ablation/` — `manifest.txt`, `cfg/` (both arm configs), `raw/` (20 × .db/.out/.err), `csv/` (4 CSVs), pilot files `pilot_*`.

---

## 1. Design

**Question (audit Q2, made decisive):** do spatial and episodic memory *causally* improve organism behavior?

| | Arm A — full memory | Arm B — memory ablated |
|---|---|---|
| Config | `{"memory_ablated": false}` | `{"memory_ablated": true}` |
| Seeds | 1–10 | 1–10 (paired) |
| Duration | 25,000 ticks | 25,000 ticks |
| Initial genomes/states, environment, resource positions | identical (same seed; flag consumes no RNG) | identical |
| Everything else (rates, vision, learning, social tags) | default | default |

**Ablation mechanism (surgical, single chokepoint).** Every spatial-cache write and every
episodic write in the codebase funnels through `Memory::remember()` (`memory.rs` is the only
file that assigns `spatial.food/water` or pushes `episodes` — verified by grep audit; both
spawn sites — founders and newborns — set `memory.ablated` from the config). When ablated,
`remember()` returns immediately, so the cache and episodic ring stay at their initial empty
state forever; every downstream read (freshness gates, goal utilities, MLP features 21–24,
`goal_target`'s remembered-location fallback) therefore returns its empty-state default *by
construction*. **Social tags are not ablated** — they are a separate mechanism, held constant
across arms (documented boundary, tested).

**Default behavior preserved (requirement 6):** `memory_ablated` defaults to `false`; all 104
tests pass; the pilot control run's `goal_counts` are **bit-identical to the pre-Phase-3
baseline** (`baseline_s1`), confirming zero behavior change when the flag is off.

### Manipulation checks (requirement 5)

| Check | Evidence |
|---|---|
| No secret write path | grep: `spatial.food/water =` and `episodes.push` exist **only** inside `memory.rs::remember()`; gated |
| Flag actually blocks end-to-end | `discovery events per consume` = **1.0000 (min=max=1.0)** in ablated runs (every feed is "far from memory") vs **0.066 ± 0.03** in full runs |
| Unit tests | `ablated_remember_accumulates_nothing`, `ablated_world_memory_stays_empty_control_populates` (300 ticks, all orgs empty vs control populated), `ablated_social_tags_remain_active`, `ablation_preserves_initial_state_exactly` (identical genomes/positions/vitals/resources/**RNG stream**/event stream at t=0) |
| Event integrity (B1) | `COUNT(events) == events_total` **exact in all 20 runs** (analysis aborts on mismatch) |

## 2. Metrics (pre-registered definitions)

Computed from the new arm-independent `consume` event stream (position + amount per feed;
emitted unconditionally — telemetry only), snapshots, and `goal_counts`:

- **Rediscovery time** — per organism+kind, ticks between consecutive *finds* (first feed ever
  within 140 px of a location; 140 px = the sim's own discovery radius).
- **Return** — fed at a location before (same kind, ≤140 px) **and** since the most recent
  consume within 140 px of that location (either kind) the organism consumed at a
  location >140 px away: it left and came back. `return_share` = returns / (finds + returns) — the share of
  *arrivals at feeding locations* that are revisits. `stay` = feeding again with no
  intervening feed elsewhere.
- **Energy efficiency** — late-phase (≥75% of run) mean reward ÷ food intake per 1,000
  organism-ticks; reported alongside late mean energy and late mean reward.
- **Survival duration** — lifespan (death tick − birth tick; founders have birth events) of
  organisms that died; survivors are right-censored (final population reported separately).
- **Goal selection quality** — `need_share` = (eat+drink+rest) goal ticks / all goal ticks;
  `explore_share`; late mean reward as the global outcome.

**Statistics:** paired by seed (n = 10). Paired t (exact p via regularized incomplete beta —
validated against table critical values t₉ = 2.262/3.250/4.781 → p = 0.05/0.01/0.001),
exact two-sided Wilcoxon signed-rank (2¹⁰ sign enumeration), bootstrap 95% CI (10,000
resamples, seeded), Cohen's dz, wins out of 10, **Holm correction across the 9 primary
metrics**. Both t and Wilcoxon agree in direction on every metric.

## 3. Results (10 paired seeds, 25k ticks)

| metric | full (mean±sd) | ablated (mean±sd) | diff full−ablated (95% CI) | p_t | p_wilcoxon | Holm | dz | wins |
|---|---|---|---|---|---|---|---|---|
| **need_share** | 0.9989±0.0003 | 0.9748±0.0070 | +0.0241 [0.0202, 0.0284] | 1.7e-6 | 0.00195 | **1.5e-5** | 3.47 | 10/10 |
| **explore_share** | 0.00092±0.00023 | 0.0229±0.0072 | −0.0219 [−0.0264, −0.0179] | 5.0e-6 | 0.00195 | **4.0e-5** | −3.04 | 0/10 |
| **mean_lifespan_dead** | 3904±164 | 3590±229 | +314 [162, 480] | 0.0052 | 0.0039 | **0.037** | 1.16 | 9/10 |
| rediscovery_median (ticks) | 1483±72 | 1384±92 | +99.6 [35, 156] | 0.0137 | 0.0195 | 0.082 | 0.966 | 9/10 |
| final_pop | 68.4±8.3 | 63.7±10.5 | +4.7 [0.0, 8.9] | 0.085 | 0.088 | 0.42 | 0.612 | 7/10 |
| return_share | 0.0627±0.0212 | 0.0525±0.0127 | +0.0103 [−0.0015, 0.0221] | 0.139 | 0.139 | 0.56 | 0.513 | 8/10 |
| energy_efficiency | 0.00243±0.00489 | −0.00095±0.00684 | +0.0034 [−0.0010, 0.0077] | 0.183 | 0.180 | 0.56 | 0.457 | 7/10 |
| late_mean_reward | 0.168±0.333 | −0.059±0.502 | +0.227 [−0.092, 0.539] | 0.214 | 0.227 | 0.56 | 0.423 | 7/10 |
| late_mean_energy | 40.3±2.6 | 40.9±2.7 | −0.68 [−1.95, 0.62] | 0.354 | 0.344 | 0.56 | −0.309 | 4/10 |

Supporting descriptives: total feeds 80.3k vs 63.3k · food intake 99.2k vs 93.3k ·
births 325 vs 318 (ns) · deaths 306 vs 304 (ns) · discovery events 5.3k vs 63.3k
(manipulation) · idle share ≈0 in both arms.

Per-seed: need_share full ≥ 99.86% in every seed (ablated 96.2–98.2%); explore full
0.05–0.12% (ablated 1.5–3.6%, i.e. **15–65× more searching**); lifespan full wins 9/10
(seed 1 is the single loss: 3955 vs 4022).

## 4. Conclusions — what the data support

**Supported (Holm-significant, consistent across both tests):**

1. **Survival:** full-memory organisms live **+314 ticks longer (+8.7%)** among deaths
   (Holm p = 0.037, dz = 1.16, 9/10 seeds). Final population points the same direction
   (+4.7, p = 0.085, censored).
2. **Goal-selection quality:** full-memory organisms spend **99.9% of goal ticks on
   need-directed goals** vs 97.5% (Holm p = 1.5e-5, dz = 3.47, 10/10). The ablated arm
   burns **15–65× more ticks exploring** (2.29% vs 0.09%, Holm p = 4.0e-5) — without a
   spatial cache the population is forced back into search behavior.
3. **Strategy shift (exploratory interpretation):** ablated organisms re-find sources
   slightly *faster* on this metric (median find interval 1384 vs 1483, raw p = 0.014,
   Holm p = 0.082) while full-memory organisms feed more overall (80k vs 63k feeds) with
   more stays at known sources. This is consistent with **exploit-known vs search**
   strategies — memory does *not* make new-source discovery faster; it reduces the need
   for it. We report this as a strategy difference, not a performance win either way.

**Not supported at n = 10 (do not claim):**

- **Energy efficiency and reward** trend in memory's favor (efficiency +0.0034,
  reward +0.227) but CIs cross zero (p ≈ 0.18–0.21). Absence of significance ≠ absence of
  effect; the CIs bound the plausible effect.
- **Return share** direction favors memory (8/10) but is not significant (p = 0.14).

**Verdict vs the audit's Q2:** the audit found capacity manipulations null and could not run
a memory-off arm (B7). This controlled ablation shows spatial+episodic memory **does causally
affect behavior and survival** — decisively on goal-selection quality and lifespan — while
energy/reward effects remain uncertain at this sample size. This is evidence for a
*functional contribution to survival and behavior*, not a claim of "improved intelligence":
the ablated arm still learns (RL intact), social tags remain, and no claim is made about
generalization beyond this configuration.

## 5. Statistical uncertainty & limitations

1. **Power:** n = 10 pairs detects only large effects (≈dz ≥ 1) after Holm. Reward/
   efficiency CIs are wide; moderate true effects could be missed. More seeds (30+) would
   narrow them.
2. **Multiple comparisons:** 9 primary metrics; Holm-adjusted p reported alongside raw
   Wilcoxon. The three significant results survive correction; rediscovery does not.
3. **Scope of ablation:** spatial cache + episodic ring only. Social tags, RL weights, and
   the `n_signals_received`-style counters (blocked as memory-derived) — tags deliberately
   kept, so the ablated arm retains *social* memory; total memory contribution may be
   larger than measured here.
4. **Metric definitions:** consume-stream based — "previously visited" means "previously
   fed at" (a sighting without feeding does not count as a visit). Return requires proven
   displacement (>140 px feed elsewhere in between) — conservative; looser thresholds
   would count more returns in both arms.
5. **Censoring:** lifespan stats cover dead organisms only (~half of all organisms born);
   survivors right-censored at 25k ticks. Final population is reported separately and
   agrees in direction.
6. **External validity:** one world size, default resource density, no scarcity/night
   perturbation arms (audit Q4 regimes). Effects may differ under stress.
7. **Total vs direct effect:** ablation runs from birth for 25k ticks — genetic
   compensation in the ablated population is part of the measured total effect; the
   direct (acute) effect of memory could be larger.
8. **Interaction with learning:** memory and RL interact; this design measures memory's
   total contribution *given* learning, not memory in isolation from learning.
9. **Dependence on B1 fix:** complete event capture was required for these metrics and is
   verified exact per run.

## 6. Reproduction

```bash
# rebuild (tests: 104 pass)
cd core && cargo build --release && cargo test --release
# 20 runs (~15–20 min, -P3)
bash scripts/phase3_memory_ablation.sh
# analysis -> 4 CSVs + markdown table
python3 scripts/phase3_analyze.py
```

Outputs: `data/memory_ablation/csv/per_run_metrics.csv` (20 rows),
`paired_differences.csv` (10 rows), `paired_stats.csv`, `manipulation_checks.csv`;
raw DBs/summaries/configs/manifest alongside. Existing audit and baseline data untouched.
