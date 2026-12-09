#!/usr/bin/env python3
"""Phase 3 — memory ablation analysis.

Consumes raw paired runs (data/memory_ablation/raw/{full,ablated}_s*.db/.out),
computes per-run metrics, paired differences, and paired statistics
(paired t with exact Wilcoxon cross-check, bootstrap CIs, Holm correction).
Stdlib only. Writes CSVs to data/memory_ablation/csv/ and prints markdown.

Metric definitions (pre-registered; see docs/MEMORY_ABLATION_REPORT.md):
  rediscovery  — interval (ticks) between consecutive "finds": a consume of
                 kind K at a location with no earlier same-kind consume by
                 that organism within 140 px (the sim's own far threshold).
  return       — a consume at a location where the organism fed before
                 (same kind, <=140 px) AND since its most recent consume
                 anywhere within 140 px of that location it consumed at a
                 different location (>140 px): it left and came back.
  stay         — feeding again at the same location with no intervening
                 feed elsewhere (still working the same source).
  efficiency   — late mean reward / (food intake per 1000 organism-ticks).
  survival     — lifespan of organisms that died (birth events exist for
                 founders too, so lifespan = death_tick - birth_tick);
                 survivors are right-censored and reported via final pop.
  goal quality — need_share = (eat+drink+rest)/all goal ticks; explore_share.
"""
import csv
import json
import math
import os
import random
import re
import sqlite3
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASE = os.path.join(ROOT, "data", "memory_ablation")
RAW = os.path.join(BASE, "raw")
CSV = os.path.join(BASE, "csv")
SEEDS = list(range(1, 11))
ARMS = ("full", "ablated")
FAR_PX = 140.0          # matches the sim's own discovery radius
LATE_FRAC = 0.75
GOAL_NAMES = ["eat", "drink", "rest", "explore", "approach", "flee", "court", "idle"]

TAKE_RE = re.compile(r"\(take=([0-9.]+)\)")


# ----------------------------------------------------------------- load
def load_run(arm, seed):
    tag = f"{arm}_s{seed}"
    db_path = os.path.join(RAW, f"{tag}.db")
    out_path = os.path.join(RAW, f"{tag}.out")
    if not (os.path.exists(db_path) and os.path.exists(out_path)):
        sys.exit(f"missing run {tag}")
    summary = json.load(open(out_path))
    db = sqlite3.connect(db_path)
    db.row_factory = sqlite3.Row
    rid = db.execute("select id from runs").fetchone()[0]
    consumes = [
        (r["tick"], r["subject"], r["x"], r["y"], r["text"])
        for r in db.execute(
            "select tick,subject,x,y,text from events where run_id=? and kind='consume' order by tick",
            (rid,),
        )
    ]
    deaths = [
        (r["tick"], r["subject"], r["text"])
        for r in db.execute(
            "select tick,subject,text from events where run_id=? and kind='death' order by tick",
            (rid,),
        )
    ]
    births = {
        r["subject"]: r["tick"]
        for r in db.execute(
            "select tick,subject from events where run_id=? and kind='birth'", (rid,)
        )
    }
    snaps = [
        dict(r)
        for r in db.execute(
            "select tick,population,mean_energy,mean_hunger,mean_thirst,mean_fatigue,"
            "mean_health,mean_reward,diversity from snapshots where run_id=? order by tick",
            (rid,),
        )
    ]
    kinds = dict(
        db.execute(
            "select kind,count(*) from events where run_id=? group by kind", (rid,)
        ).fetchall()
    )
    db.close()
    # B1 invariant: persisted rows must equal the independent counter.
    total_rows = sum(kinds.values())
    if total_rows != summary["events_total"]:
        sys.exit(
            f"{arm}_s{seed}: event loss! db rows={total_rows} "
            f"events_total={summary['events_total']}"
        )
    return summary, consumes, deaths, births, snaps, kinds


# ------------------------------------------------------------- metrics
def classify_consumes(consumes):
    """Label every consume of every organism find/return/stay over the
    GLOBAL consume stream (both kinds jointly, so an intervening feed at
    another location of the other kind still proves displacement).

    find   — first feed of this kind ever within 140 px of this location.
    return — fed here before (same kind, <=140 px) and, since the most
             recent consume within 140 px of here (any kind), consumed
             somewhere >140 px away: left and came back.
    stay   — fed here before and no intervening feed elsewhere.
    Also returns find-to-find intervals per (org, kind) and intake sums.
    """
    by_org = {}
    for tick, subj, x, y, text in consumes:
        kind = "food" if "ate food" in text else "water"
        take = float(TAKE_RE.search(text).group(1)) if TAKE_RE.search(text) else 0.0
        by_org.setdefault(subj, []).append((tick, x, y, kind, take))

    find_intervals = []
    n_find = n_return = n_stay = 0
    intake = {"food": 0.0, "water": 0.0}
    for subj, seq in by_org.items():
        history = []  # (tick, x, y, kind) of all consumes so far
        last_find = {}  # kind -> tick of most recent find
        for tick, x, y, kind, take in seq:
            intake[kind] += take
            d2 = lambda hx, hy: (hx - x) ** 2 + (hy - y) ** 2
            same_kind_within = any(
                hk == kind and d2(hx, hy) <= FAR_PX ** 2
                for (ht, hx, hy, hk) in history
            )
            if not same_kind_within:
                n_find += 1
                if kind in last_find:
                    find_intervals.append(tick - last_find[kind])
                last_find[kind] = tick
            else:
                # most recent consume within 140 px of here (any kind)
                at_loc = [h for h in history if d2(h[1], h[2]) <= FAR_PX ** 2]
                last_at = at_loc[-1][0]
                displaced = any(
                    ht > last_at and d2(hx, hy) > FAR_PX ** 2
                    for (ht, hx, hy, _hk) in history
                )
                if displaced:
                    n_return += 1
                else:
                    n_stay += 1
            history.append((tick, x, y, kind))
    return {
        "find_intervals": find_intervals,
        "n_find": n_find,
        "n_return": n_return,
        "n_stay": n_stay,
        "intake_food": intake["food"],
        "intake_water": intake["water"],
    }


def median(vals):
    if not vals:
        return float("nan")
    v = sorted(vals)
    n = len(v)
    return v[n // 2] if n % 2 else 0.5 * (v[n // 2 - 1] + v[n // 2])


def mean(vals):
    return sum(vals) / len(vals) if vals else float("nan")


def run_metrics(arm, seed):
    summary, consumes, deaths, births, snaps, kinds = load_run(arm, seed)
    cls = classify_consumes(consumes)
    n_con = cls["n_find"] + cls["n_return"] + cls["n_stay"]

    # lifespans (dead only; survivors censored at end of run)
    lifespans = []
    for tick, subj, _text in deaths:
        if subj in births:
            lifespans.append(tick - births[subj])

    # late-phase snapshot metrics
    end_tick = snaps[-1]["tick"]
    late = [s for s in snaps if s["tick"] >= LATE_FRAC * end_tick]
    # person-ticks (organism-time exposure) via left Riemann sum
    person_ticks = 0.0
    for a, b in zip(snaps, snaps[1:]):
        person_ticks += a["population"] * (b["tick"] - a["tick"])
    person_ticks += snaps[-1]["population"] * 10.0

    food_rate = cls["intake_food"] / person_ticks * 1000.0 if person_ticks else float("nan")
    water_rate = cls["intake_water"] / person_ticks * 1000.0 if person_ticks else float("nan")
    late_reward = mean([s["mean_reward"] for s in late])
    late_energy = mean([s["mean_energy"] for s in late])
    efficiency = late_reward / food_rate if food_rate > 0 else float("nan")

    gc = summary["goal_counts"]
    gc_total = sum(gc) or 1
    need_share = (gc[0] + gc[1] + gc[2]) / gc_total
    explore_share = gc[3] / gc_total
    idle_share = gc[7] / gc_total

    return {
        "arm": arm,
        "seed": seed,
        # rediscovery
        "rediscovery_median": median(cls["find_intervals"]),
        "rediscovery_mean": mean(cls["find_intervals"]),
        "n_find": cls["n_find"],
        # return
        "n_return": cls["n_return"],
        "n_stay": cls["n_stay"],
        "n_consume": n_con,
        "return_rate": cls["n_return"] / n_con if n_con else float("nan"),
        "return_share": (
            cls["n_return"] / (cls["n_find"] + cls["n_return"])
            if (cls["n_find"] + cls["n_return"]) else float("nan")
        ),
        # intake / energy
        "intake_food": cls["intake_food"],
        "intake_water": cls["intake_water"],
        "food_rate_per_1k_org_ticks": food_rate,
        "water_rate_per_1k_org_ticks": water_rate,
        "late_mean_reward": late_reward,
        "late_mean_energy": late_energy,
        "energy_efficiency": efficiency,
        # survival
        "mean_lifespan_dead": mean(lifespans),
        "median_lifespan_dead": median(lifespans),
        "n_lifespan_obs": len(lifespans),
        "final_pop": summary["population"],
        "births": summary["total_births"],
        "deaths": summary["total_deaths"],
        # goal quality
        "need_share": need_share,
        "explore_share": explore_share,
        "idle_share": idle_share,
        # events / manipulation
        "events_total": summary["events_total"],
        "n_discovery": kinds.get("discovery", 0),
        "n_maturity": kinds.get("maturity", 0),
    }


# ------------------------------------------------------------- statistics
def _betacf(a, b, x):
    MAXIT, EPS, FPMIN = 300, 3.0e-12, 1.0e-300
    qab, qap, qam = a + b, a + 1.0, a - 1.0
    c = 1.0
    d = 1.0 - qab * x / qap
    if abs(d) < FPMIN:
        d = FPMIN
    d = 1.0 / d
    h = d
    for m in range(1, MAXIT + 1):
        m2 = 2 * m
        aa = m * (b - m) * x / ((qam + m2) * (a + m2))
        d = 1.0 + aa * d
        if abs(d) < FPMIN:
            d = FPMIN
        c = 1.0 + aa / c
        if abs(c) < FPMIN:
            c = FPMIN
        d = 1.0 / d
        h *= d * c
        aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2))
        d = 1.0 + aa * d
        if abs(d) < FPMIN:
            d = FPMIN
        c = 1.0 + aa / c
        if abs(c) < FPMIN:
            c = FPMIN
        d = 1.0 / d
        delta = d * c
        h *= delta
        if abs(delta - 1.0) < EPS:
            break
    return h


def _reg_incomplete_beta(a, b, x):
    if x <= 0.0:
        return 0.0
    if x >= 1.0:
        return 1.0
    ln_bt = (
        math.lgamma(a + b) - math.lgamma(a) - math.lgamma(b)
        + a * math.log(x) + b * math.log(1.0 - x)
    )
    bt = math.exp(ln_bt)
    if x < (a + 1.0) / (a + b + 2.0):
        return bt * _betacf(a, b, x) / a
    return 1.0 - bt * _betacf(b, a, 1.0 - x) / b


def paired_t_pvalue(diff):
    n = len(diff)
    if n < 2:
        return float("nan")
    m = mean(diff)
    sd = math.sqrt(sum((d - m) ** 2 for d in diff) / (n - 1))
    if sd == 0:
        return 0.0 if m != 0 else 1.0
    t = m / (sd / math.sqrt(n))
    df = n - 1
    # Two-sided p = I_{df/(df+t^2)}(df/2, 1/2) — the regularized
    # incomplete beta IS the two-sided tail (equals 1.0 at t=0).
    x = df / (df + t * t)
    return min(1.0, _reg_incomplete_beta(df / 2.0, 0.5, x))


def wilcoxon_exact_p(diff):
    d = [x for x in diff if x != 0]
    n = len(d)
    if n == 0:
        return 1.0
    if n > 16:
        # normal approximation fallback (not expected at n=10)
        ranked = sorted(range(n), key=lambda i: abs(d[i]))
        w = sum(
            (i + 1) * (1 if d[ranked[i]] > 0 else -1) for i in range(n)
        )
        mu = 0.0
        sd = math.sqrt(n * (n + 1) * (2 * n + 1) / 24.0)
        z = (w - mu) / sd if sd else 0.0
        return min(1.0, 2.0 * (1.0 - 0.5 * (1.0 + math.erf(abs(z) / math.sqrt(2)))))
    absd = [abs(x) for x in d]
    total = sum(absd)
    obs = sum(absd[i] for i in range(n) if d[i] > 0)
    # exact two-sided permutation over all sign patterns
    count = 0
    extreme = 0
    for mask in range(1 << n):
        s = sum(absd[i] for i in range(n) if mask & (1 << i))
        count += 1
        if abs(s - total / 2.0) >= abs(obs - total / 2.0) - 1e-12:
            extreme += 1
    return extreme / count


def bootstrap_ci(diff, n_boot=10000, seed=42):
    rng = random.Random(seed)
    n = len(diff)
    means = []
    for _ in range(n_boot):
        s = sum(diff[rng.randrange(n)] for _ in range(n)) / n
        means.append(s)
    means.sort()
    lo = means[int(0.025 * n_boot)]
    hi = means[min(n_boot - 1, int(0.975 * n_boot))]
    return lo, hi


def holm_adjust(pvals):
    m = len(pvals)
    order = sorted(range(m), key=lambda i: pvals[i])
    adj = [0.0] * m
    running = 0.0
    for rank, i in enumerate(order):
        val = (m - rank) * pvals[i]
        running = max(running, val)
        adj[i] = min(1.0, running)
    return adj


PRIMARY = [
    "rediscovery_median",
    "return_share",
    "energy_efficiency",
    "late_mean_reward",
    "late_mean_energy",
    "mean_lifespan_dead",
    "final_pop",
    "need_share",
    "explore_share",
]


def main():
    os.makedirs(CSV, exist_ok=True)
    rows = []
    for arm in ARMS:
        for seed in SEEDS:
            rows.append(run_metrics(arm, seed))
            print(f"  analyzed {arm}_s{seed}", file=sys.stderr)

    keys = [k for k in rows[0] if k not in ("arm", "seed")]
    # per-run CSV
    with open(os.path.join(CSV, "per_run_metrics.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["arm", "seed"] + keys)
        w.writeheader()
        for r in rows:
            w.writerow(r)

    by = {(r["arm"], r["seed"]): r for r in rows}

    # paired differences (full - ablated)
    diff_rows = []
    for seed in SEEDS:
        d = {"seed": seed}
        for k in keys:
            d[k] = by[("full", seed)][k] - by[("ablated", seed)][k]
        diff_rows.append(d)
    with open(os.path.join(CSV, "paired_differences.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["seed"] + keys)
        w.writeheader()
        for r in diff_rows:
            w.writerow(r)

    # paired statistics over primary metrics (+ a few descriptives)
    stats_keys = PRIMARY + ["rediscovery_mean", "return_rate", "return_share",
                            "n_return", "n_find",
                            "food_rate_per_1k_org_ticks", "intake_food",
                            "births", "deaths", "idle_share", "median_lifespan_dead"]
    seen = []
    for k in stats_keys:
        if k not in seen:
            seen.append(k)
    stats_rows = []
    p_raw = []
    for k in seen:
        full = [by[("full", s)][k] for s in SEEDS]
        abl = [by[("ablated", s)][k] for s in SEEDS]
        diff = [a - b for a, b in zip(full, abl)]
        if any(math.isnan(x) for x in diff):
            continue
        m_f, m_a, m_d = mean(full), mean(abl), mean(diff)
        sd_d = math.sqrt(sum((x - m_d) ** 2 for x in diff) / (len(diff) - 1)) if len(diff) > 1 else 0.0
        t = m_d / (sd_d / math.sqrt(len(diff))) if sd_d > 0 else float("inf")
        p_t = paired_t_pvalue(diff)
        p_w = wilcoxon_exact_p(diff)
        lo, hi = bootstrap_ci(diff)
        dz = m_d / sd_d if sd_d > 0 else float("inf")
        wins = sum(1 for x in diff if x > 0)
        stats_rows.append({
            "metric": k,
            "mean_full": m_f,
            "mean_ablated": m_a,
            "mean_diff_full_minus_ablated": m_d,
            "sd_diff": sd_d,
            "ci95_lo": lo,
            "ci95_hi": hi,
            "t": t,
            "p_paired_t": p_t,
            "p_wilcoxon_exact": p_w,
            "cohens_dz": dz,
            "wins_full": wins,
            "_p_for_holm": p_t,
        })
        p_raw.append(p_t)

    # Holm over the primary subset only (first len(PRIMARY) rows that survived)
    primary_rows = [r for r in stats_rows if r["metric"] in PRIMARY]
    adj = holm_adjust([r["_p_for_holm"] for r in primary_rows])
    for r, a in zip(primary_rows, adj):
        r["p_holm_primary"] = a
    for r in stats_rows:
        r.setdefault("p_holm_primary", "")

    out_fields = [k for k in stats_rows[0] if k != "_p_for_holm"]
    with open(os.path.join(CSV, "paired_stats.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=out_fields)
        w.writeheader()
        for r in stats_rows:
            w.writerow({k: r[k] for k in out_fields})

    # manipulation checks CSV
    with open(os.path.join(CSV, "manipulation_checks.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["arm", "seed", "n_consume", "n_discovery",
                                          "discovery_per_consume", "events_total"])
        w.writeheader()
        for r in rows:
            w.writerow({
                "arm": r["arm"], "seed": r["seed"], "n_consume": r["n_consume"],
                "n_discovery": r["n_discovery"],
                "discovery_per_consume": round(r["n_discovery"] / r["n_consume"], 4)
                if r["n_consume"] else "",
                "events_total": r["events_total"],
            })

    # markdown summary
    print("| metric | full (mean±sd) | ablated (mean±sd) | diff (95% CI) | p_t | p_wilcoxon | Holm | dz | wins |")
    print("|---|---|---|---|---|---|---|---|---|")
    for r in stats_rows:
        if r["metric"] not in PRIMARY:
            continue
        full = [by[("full", s)][r["metric"]] for s in SEEDS]
        abl = [by[("ablated", s)][r["metric"]] for s in SEEDS]
        sd_f = math.sqrt(sum((x - mean(full)) ** 2 for x in full) / 9)
        sd_a = math.sqrt(sum((x - mean(abl)) ** 2 for x in abl) / 9)
        print(
            f"| {r['metric']} | {r['mean_full']:.4g}±{sd_f:.3g} | "
            f"{r['mean_ablated']:.4g}±{sd_a:.3g} | "
            f"{r['mean_diff_full_minus_ablated']:.4g} "
            f"[{r['ci95_lo']:.4g},{r['ci95_hi']:.4g}] | "
            f"{r['p_paired_t']:.4g} | {r['p_wilcoxon_exact']:.4g} | "
            f"{r['p_holm_primary']} | {r['cohens_dz']:.3g} | {r['wins_full']}/10 |"
        )
    print(f"\nCSVs written to {CSV}", file=sys.stderr)


if __name__ == "__main__":
    main()
