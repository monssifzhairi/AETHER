# AETHER — Data Integrity & Critical Bug Fix Report

**Date:** 2026-12-09 · **Branch:** `arena/2ae86fed-aether` · **Audit:** `docs/INTELLIGENCE_AUDIT.md` (B1–B8)
**Test suite:** 96 tests passing (90 unit + 6 integration), 17 of them new regression tests for this phase.
**Backup:** `data/_backups/prebugfix_20261209.tar.gz` (67 MB, full `data/` snapshot taken before any change).

All audit databases, CSVs, and baseline experiment runs are preserved byte-for-byte (md5 verified before/after this phase; audit dir: 21 files, 8 CSVs). New runs live in `data/bugfix_runs/`.

---

## Summary table

| Bug | Verdict | Root cause | Fix | New regression tests |
|---|---|---|---|---|
| **B1** event loss | **FIXED** | Ring-buffer `push` silently overwrote oldest events during sync gaps (ring ≤600, signals ≈5/tick); `EventLog.total` counted everything → 70–77% of events never persisted | Ring `push` now hands evicted entries to a `pending` queue with a `last_event_seq` cursor; `sync_events` drains pending→ring, advances cursor only after successful batch, and confirms delivery via watermark. Hard cap 200k (`overflow_drops` counter, loud not silent) | `b1_overflow_tests` (3: pending conservation, seq-gap-free confirmation, hard cap), integration `no_event_loss_under_overflow` |
| **B2** E6 config | out of scope | tooling bug in `run_experiments.sh` object-form `gene_init` (documented in audit) | — | — |
| **B3** maturity events | **FIXED** | `EventKind::Maturity` variant existed but no emission site anywhere (`grep`-verified pre-fix) | Once-per-organism `maturity_announced` flag in `step()`; event text `"<name> (gen <g>) reaches maturity"` | `b3_b8_tests::maturity_event_fires_once_per_organism` (no re-emission, no duplicates) |
| **B4** dehydration | **FIXED** | `metabolize()` had only `Starvation`/`Trauma`; thirst was never a death cause | New `DeathCause::Dehydration` + as_str `"dehydration"`; rule: dies when thirst ≥85 and thirst is the highest lethal need → dehydration, otherwise starvation, otherwise trauma | `b4_death_cause_tests` (5 tests: dehydration, starvation, dual-lethal priority, exhaustion→starvation, trauma) |
| **B5** finalize scope | **FIXED** | `finalize()` ran `DELETE FROM organisms` with **no `run_id` filter** — finalizing any run deleted every organism row in the DB (live in `main.rs:97` and `server.rs:246`) | Prepared `DELETE FROM organisms WHERE run_id = ?` bound to `self.run_id`; `finalize`/`sync_events` now take `&mut` logs (no behavior change) | `b5_scope_tests::finalize_only_touches_own_run` (two runs in one DB; 50 rows untouched, 7 deleted) |
| **B6** Approach | **investigated — NOT a bug** | `Goal::Approach` was never observed in the probe's 335,656 samples, but population-wide `goal_counts` in the *same* pre-fix runs show **84 / 6 / 238** approach selections per 25k-tick run. The probe only samples recent *discoverers* (foragers in eat/drink goals) — a sampling artifact; Approach is genuinely rare (need utilities dominate by design) | **No dynamics change** (constraint: no redesign). Characterization tests pin the reachable regime (sociability=1, calm needs, friendly company) and prove Approach never wins under crisis needs | `b6_approach_characterization` (5 tests) |
| **B7** memory knob | out of scope | design question flagged in audit | — | — |
| **B8** signal spam | **FIXED** (telemetry only) | `Action::Signal` logged an event **every execution** regardless of audience; ≈5 events/tick drowned everything (86k of ~90k rows in audit runs) | Event requires (a) a perceptible listener and (b) ≥60 ticks since this org's last signal event. **Listener memory effects and the action's energy cost are NOT gated** (proven by test) | `b3_b8_tests::signal_event_needs_audience_and_respects_cooldown` |

---

## B1 — Event loss (P1)

**Root cause.** `EventLog.ring` is a bounded `VecDeque` (cap = `event_history`, default 600).
`push()` overwrote the oldest entry whenever capacity was exceeded. Persistence drained the ring
only every N ticks (`main.rs` every 100, `server.rs` every 500). With signal events arriving at
≈5/tick, up to ~125k events over a 25k-tick run were destroyed before a server sync could see
them, while `EventLog.total` kept counting — hence "event-loss only on server runs" (headless
runs sync often enough to stay below the cap most ticks, but still lost bursts).

**Fix.** `events.rs`: ring `push` now hands the evicted entry to `pending: VecDeque<Event>`;
`pending_events_since(last_event_seq)` returns the never-confirmed tail; `confirm_persisted(upto)`
advances the cursor so confirmed events are dropped exactly once. `persist.rs::sync_events`
drains `pending → ring → batch INSERT → (on success) last_event_seq = batch last → confirm`.
A `PENDING_HARD_CAP` (200k) guards memory with a **loud** `overflow_drops` counter — never silent.

**Before/after (25k-tick headless runs, seeds 1–3; baseline vs fixed, `data/experiments/` vs `data/bugfix_runs/`):**

| Metric | seed1 | seed2 | seed3 |
|---|---|---|---|
| Death events before (= actual deaths lost) | 68 / 298 (**−77%**) | 62 / 289 (−79%) | 62 / 296 (−79%) |
| Death events after | **298 / 298 exact** | **289 / 289 exact** | **296 / 296 exact** |
| Birth events before vs after | 118 → **373** (= 323 + 50 founders) | 116 → **361** | 105 → **352** |
| `COUNT(events)` vs independent `events_total` | **match (29409)** | **match (27794)** | **match (23917)** |
| Maturity events before → after | 0 → **348** | 0 → 339 | 0 → 337 |

Independent verification on every run: `SELECT COUNT(*) FROM events` equals the `EventLog.total`
value emitted in the run summary — exact match on all 4 runs (incl. a determinism repeat).

## B5 — Unscoped finalize (P1)

**Root cause.** `DELETE FROM organisms` without `WHERE run_id = ?`. In a multi-run DB (any server
with restarts, or the audit harness) finalizing run N erased **all** organisms — snapshot rows
survived (they carry run_id) so the damage looked like "organisms table mysteriously empty".

**Fix + test.** `finalize` uses a prepared statement bound to `self.run_id`.
`b5_scope_tests::finalize_only_touches_own_run`: opens two `Persist` handles on one DB file,
writes 50 organisms to run 1 and 7 to run 2, finalizes run 2 → run 1 keeps exactly 50 rows.

## B3 — Missing maturity events (P3)

**Root cause.** `EventKind::Maturity` was declared and serialized, but no code path ever pushed it
(`grep EventKind::Maturity` found only the definition pre-fix) — a variant without an emission site.

**Fix + test.** `world.rs::step()` checks `!org.maturity_announced` against the existing
`maturity_age_frac` × `maturity_age_ticks` threshold, emits once, sets the flag.
Test asserts: exactly one event per founder, none duplicated, no re-emission after further stepping.

## B4 — Dehydration misclassified (P3)

**Root cause.** `metabolize()` classified every death as `Starvation` (if hunger ≥85 or energy ≤0)
or `Trauma`. Thirst ≥85 with lower hunger fell through to Trauma — physiological dehydration was
recorded as injury. Pre-fix cause mix: starvation 171, trauma 21, dehydration 0.

**Fix + test.** Death order: dies while **thirst ≥ 85 and thirst ≥ hunger** → `Dehydration`;
else hunger ≥ 85 or energy ≤ 0 → `Starvation`; else `Trauma`.
After: dehydration 131/142/146 per seed — **~45% of former "starvation" deaths were dehydration**.

| Death causes | seed1 pre → post | seed2 pre → post | seed3 pre → post |
|---|---|---|---|
| dehydration | 0 → **131** | 0 → **142** | 0 → **146** |
| starvation | 59 → 132 | 54 → 119 | 58 → 119 |
| trauma | 9 → 33 | 8 → 28 | 4 → 27 |
| observed deaths total | 68 → 298 (= snapshot deaths) | 62 → 289 | 62 → 296 |

## B6 — `Goal::Approach` "unreachable" (P4) — investigated, not a bug

**Investigation result.** The audit's claim rested on the memory-probe histogram (0 / 335,656
samples). Two independent facts contradict *unreachable*:

1. **Population-wide `goal_counts` in the pre-fix baselines show Approach selected 84 / 6 / 238
   times** (seeds 1–3) out of ~1.4M decisions — structurally reachable, genuinely rare.
2. The probe samples **only recent discoverers** (foragers with fresh food/water memories —
   eat/drink-dominated) plus 12 rotating ids. A ~0.006% goal is invisible in that biased sample
   without implying unreachability.

`select_goal` is a plain argmax over `goal_utilities`; index 4 (`Approach`) participates with a
positive utility. The rarity is by design: need utilities (eat/drink with fresh-memory bonuses,
explore with curiosity) legitimately dominate except in a narrow calm-window regime.

**Action taken.** No dynamics change (per the "no redesign" constraint — an intermediate utility
rework was evaluated empirically: approach counts 284 → 222 across seeds, i.e. *no* improvement,
and it perturbed trajectories; it was reverted, intermediate runs kept in
`data/bugfix_runs/intermediate_u4_variant/` as evidence). Instead, `b6_approach_characterization`
tests pin the reachable regime and the crisis-override invariant. Post-fix `goal_counts` are
**bit-identical to pre-fix** (see reproducibility).

**Recommended follow-up** (not executed): if Approach should be *more* common as a social behavior,
that is a design/tuning decision (e.g. raising its utility scale relative to fresh-memory eat
bonuses) and needs its own experiment, not a bug fix.

## B8 — Signal spam (P4)

**Root cause.** `Action::Signal` executed by ~40% of organisms each tick with no audience check —
an event logged every time regardless of whether anyone could perceive it. Signal rows were 86k/3
seeds ≈ 96% of all persisted events.

**Fix (telemetry only).** Event requires ≥1 perceptible listener **and** ≥60 ticks since this
org's last signal event. Costs and `memory.observe(neighbor, …)` are untouched.
Test proves: solo signal → no event; with listener → event + `n_signals_received` increments;
duplicate same-tick signal → telemetry suppressed but listener count still increments (effects
independent of telemetry); after cooldown → event again.

**Effect:** signal events 28.4k → 20.8k per seed (≈0.83/tick, bounded by pop/60 — the cooldown
ceiling), while total events *rose* everywhere else as the loss bugs were fixed. Combined with B1,
the signal stream is now a complete, bounded record instead of either truncated or unbounded.

---

## Reproducibility experiments (post-fix)

Runs: `data/bugfix_runs/after_s{1,2,3}.db` + `after_s1_rep` (25k ticks, seeds 1–3),
vs pre-fix `data/experiments/baseline_s{1,2,3}.db`.

1. **Determinism:** `after_s1` vs `after_s1_rep` → 2,500 snapshots, **0 differing rows**.
2. **Dynamics unchanged by the fixes:** on all 500 common snapshot ticks per seed
   (aligned cadence) → **bit-identical** to baseline; final rows equal; `goal_counts` arrays
   **identical** pre/post for every seed. All six fixes are persistence/telemetry-scoped.
3. **B1 completeness:** `COUNT(events) == events_total` on all 4 runs (exact);
   death events == snapshot deaths; birth events == snapshot births + 50 founders (exact).
4. **Sustenance after fixes:** final populations 70/81/73 (baseline 75/72/56) — no extinctions;
   diversity 0.285/0.295/0.289 (baseline 0.278/0.259/0.285); max gen 18/17/18.
5. **WS e2e:** `scripts/ws_e2e_test.mjs` → **13/13 PASS** on the final binary.
6. **Signal/maturity/dehydration telemetry** as tabulated above.

Caveat for future comparisons: event-table *totals* are not comparable across the fix boundary by
design (B1 stopped the truncation, B3 added maturity rows, B8 removed audience-less signal rows).
Snapshot/`goal_counts` metrics are the comparable surface — and they are bit-identical.

## Files changed (simulation code)

- `core/src/events.rs` — pending queue, seq cursor, hard cap, 3 tests
- `core/src/persist.rs` — scoped DELETE, `&mut` event/finalize plumbing, 1 test
- `core/src/world.rs` — maturity emission, signal telemetry gate, 2 tests
- `core/src/organism.rs` — `DeathCause::Dehydration`, classification rule, 5 tests
- `core/src/decision.rs` — characterization tests only (no dynamics change)
- `core/src/main.rs`, `core/src/server.rs` — call-site plumbing (`&mut`), `events_total` in summary
- `core/tests/integration.rs` — call sites + `no_event_loss_under_overflow`
- `scripts/audit_memory_probe.mjs` — `--out` flag (audit outputs are never overwritten)

## Data preservation

- `data/audit/` — 21 files + 8 CSVs: md5 of `gold_s1.db`, `runs_summary.csv` verified identical
  before/after the phase; probe now defaults to its original path but accepts `--out`.
- `data/experiments/` — untouched baselines (used as "before").
- `data/_backups/prebugfix_20261209.tar.gz` — full pre-fix `data/` backup.
- `data/bugfix_runs/` — all new runs; `intermediate_u4_variant/` keeps the evaluated-but-reverted
  B6 utility experiment for transparency.
