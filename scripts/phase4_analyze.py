#!/usr/bin/env python3
"""Phase 4 — environmental generalization analysis.

Loads data/env_gen/raw/{e0,e1,e2,e3,e4}_{full,ablated}_s*.db/.out,
computes windowed + run-level metrics, paired statistics per condition
(paired t, exact Wilcoxon, bootstrap CI, Holm within each family), and
difference-in-differences vs the e0 control for whole-run metrics.
Stdlib only; reuses the validated statistics core of phase3_analyze.py.

Windows (half-open [start, end), tick ranges):
  e0 control:  early [0,3000)  mid [3000,6000)  late [6000,15000)
  e1 relocate: pre [4000,6000) imm [6000,8000)  long [8000,15000)
  e2 deplete:  pre [4000,6000) scar_imm [6000,8000) scar_long [8000,15000)
  e3 cluster:  early [0,2000)  mid [2000,6000)  late [6000,15000)
  e4 recover:  pre [4000,6000) scar [6000,11000) rec_imm [11000,13000)
               rec_long [13000,15000)

Goal/action window counts come from cumulative `goal_marks` pushed every
500 ticks and at each perturbation boundary: counts([s,e)) = at(e)-at(s),
where at(t) = cumulative through tick t-1 (exact for marks), and the run
final counts are used for e = run end.
"""
import csv
import importlib.util
import json
import math
import os
import re
import sqlite3
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASE = os.path.join(ROOT, "data", "env_gen")
RAW = os.path.join(BASE, "raw")
CSV = os.path.join(BASE, "csv")
SEEDS = [int(x) for x in os.environ.get(
    "PHASE4_SEEDS", "1 2 3 4 5 6 7 8 9 10").split()]
ARMS = ("full", "ablated")
CONDS = tuple(os.environ.get(
    "PHASE4_CONDS", "e0,e1,e2,e3,e5,e4").split(","))
RUN_TICKS = 15000
FAR_PX = 140.0
TAKE_RE = re.compile(r"\(take=([0-9.]+)\)")

WINDOWS = {
    "e0": [("early", 0, 3000), ("mid", 3000, 6000), ("late", 6000, 15000)],
    "e1": [("pre", 4000, 6000), ("imm", 6000, 8000), ("long", 8000, 15000)],
    "e2": [("pre", 4000, 6000), ("scar_imm", 6000, 8000),
           ("scar_long", 8000, 15000)],
    "e5": [("pre", 4000, 6000), ("scar_imm", 6000, 8000),
           ("scar_long", 8000, 15000)],
    "e3": [("early", 0, 2000), ("mid", 2000, 6000), ("late", 6000, 15000)],
    "e4": [("pre", 4000, 6000), ("scar", 6000, 11000),
           ("rec_imm", 11000, 13000), ("rec_long", 13000, 15000)],
}
# Windows on which primary paired tests are reported.
KEY_WINDOWS = {
    "e0": ["late"],
    "e1": ["imm", "long"],
    "e2": ["scar_imm", "scar_long"],
    "e5": ["scar_imm", "scar_long"],
    "e3": ["early", "late"],
    "e4": ["scar", "rec_imm", "rec_long"],
}
PERT_TICK = {"e1": 6000, "e2": 6000, "e5": 6000, "e4": 11000}  # e4: recovery
WINDOW_METRICS = [
    "feed_rate", "need_share", "explore_share", "death_rate", "reward",
    "efficiency", "goal_entropy", "action_entropy", "gen_diversity",
]
RUN_METRICS = [
    "first_feed_after", "first_find_after", "adapt_time", "final_pop",
    "mean_lifespan_dead", "need_share_run", "explore_share_run",
    "births", "deaths_total",
]

# ------------------------------------------------------------- stats core
_spec = importlib.util.spec_from_file_location(
    "pa3", os.path.join(ROOT, "scripts", "phase3_analyze.py"))
pa3 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(pa3)


def mean(v):
    return sum(v) / len(v) if v else float("nan")


def median(v):
    if not v:
        return float("nan")
    s = sorted(v)
    n = len(s)
    return s[n // 2] if n % 2 else 0.5 * (s[n // 2 - 1] + s[n // 2])


# ------------------------------------------------------------- load
def load_run(cond, arm, seed):
    tag = f"{cond}_{arm}_s{seed}"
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
            "select tick,subject,x,y,text from events where run_id=? "
            "and kind='consume' order by tick", (rid,))]
    deaths = [(r["tick"], r["subject"]) for r in db.execute(
        "select tick,subject from events where run_id=? and kind='death' "
        "order by tick", (rid,))]
    births = {r["subject"]: r["tick"] for r in db.execute(
        "select tick,subject from events where run_id=? and kind='birth'",
        (rid,))}
    snaps = [dict(r) for r in db.execute(
        "select tick,population,mean_reward,mean_energy,diversity "
        "from snapshots where run_id=? order by tick", (rid,))]
    kinds = dict(db.execute(
        "select kind,count(*) from events where run_id=? group by kind",
        (rid,)).fetchall())
    db.close()
    if sum(kinds.values()) != summary["events_total"]:
        sys.exit(f"{tag}: B1 violation rows={sum(kinds.values())} "
                 f"total={summary['events_total']}")
    marks = {}
    for m in summary.get("goal_marks", []):
        marks.setdefault(int(m["tick"]), (m["g"], m["a"]))
    return {
        "summary": summary, "consumes": consumes, "deaths": deaths,
        "births": births, "snaps": snaps, "kinds": kinds, "marks": marks,
        "tag": tag,
    }


def classify_consumes(consumes):
    """Phase-3 displacement-aware labels over the global stream."""
    by_org = {}
    for tick, subj, x, y, text in consumes:
        kind = "food" if "ate food" in text else "water"
        take = float(TAKE_RE.search(text).group(1)) if TAKE_RE.search(text) else 0.0
        by_org.setdefault(subj, []).append((tick, x, y, kind, take))
    find_intervals, labels = [], []  # labels: (tick, kind, 'find'|'return'|'stay', take)
    for subj, seq in by_org.items():
        history, last_find = [], {}
        for tick, x, y, kind, take in seq:
            d2 = lambda hx, hy: (hx - x) ** 2 + (hy - y) ** 2
            same_within = any(hk == kind and d2(hx, hy) <= FAR_PX ** 2
                              for (ht, hx, hy, hk) in history)
            if not same_within:
                labels.append((tick, kind, "find", take))
                if kind in last_find:
                    find_intervals.append(tick - last_find[kind])
                last_find[kind] = tick
            else:
                at_loc = [h for h in history if d2(h[1], h[2]) <= FAR_PX ** 2]
                last_at = at_loc[-1][0]
                displaced = any(ht > last_at and d2(hx, hy) > FAR_PX ** 2
                                for (ht, hx, hy, _k) in history)
                labels.append((tick, kind, "return" if displaced else "stay", take))
            history.append((tick, x, y, kind))
    return labels, find_intervals


def alive_at(births, deaths, t):
    """Organisms alive through tick t-1 (events-based, exact post-B1)."""
    dmap = dict(deaths)
    n = 0
    for oid, bt in births.items():
        if bt <= t - 1 and (oid not in dmap or dmap[oid] > t - 1):
            n += 1
    return n


def shannon(counts):
    tot = sum(counts)
    if tot == 0:
        return 0.0
    h = 0.0
    for c in counts:
        if c:
            p = c / tot
            h -= p * math.log2(p)
    return h


def counts_at(run, t, final_g, final_a):
    """Cumulative (goals, actions) through tick t-1."""
    if t <= 0:
        return ([0] * 8, [0] * 10)
    if t >= RUN_TICKS:
        return (final_g, final_a)
    if t in run["marks"]:
        return run["marks"][t]
    # marks exist at every multiple of 500; boundaries are aligned
    sys.exit(f"{run['tag']}: missing goal mark at tick {t}")


# ------------------------------------------------------------- metrics
def window_metrics(run, labels, wname, s, e):
    summary = run["summary"]
    final_g = summary["goal_counts"]
    final_a = summary["action_counts"]
    g0, a0 = counts_at(run, s, final_g, final_a)
    g1, a1 = counts_at(run, e, final_g, final_a)
    g = [b - a for a, b in zip(g0, g1)]
    a_ = [b - a for a, b in zip(a0, a1)]
    gtot = sum(g) or 1
    atot = sum(a_) or 1

    cons = [c for c in labels if s <= c[0] < e]
    n_con = len(cons)
    food_take = sum(t for (_t, k, _l, t_) in cons if k == "food"
                    for t in [t_])
    feed_rate = n_con / (e - s)

    # snapshots in window
    sn = [x for x in run["snaps"] if s <= x["tick"] < e]
    reward = mean([x["mean_reward"] for x in sn])
    gen_div = mean([x["diversity"] for x in sn])
    # person-ticks (left sum inside window)
    pts = 0.0
    prev = None
    for x in run["snaps"]:
        if x["tick"] < s:
            prev = x
            continue
        if x["tick"] >= e:
            break
        if prev is not None:
            pts += prev["population"] * (x["tick"] - prev["tick"])
        prev = x
    if prev is not None and prev["tick"] < e:
        pts += prev["population"] * (e - max(prev["tick"], s))
    food_rate = food_take / pts * 1000.0 if pts > 0 else float("nan")
    efficiency = reward / food_rate if food_rate and food_rate > 0 else float("nan")

    pop_start = next((x["population"] for x in run["snaps"] if x["tick"] >= s),
                     run["snaps"][-1]["population"])
    deaths_w = sum(1 for (t, _o) in run["deaths"] if s <= t < e)
    births_w = sum(1 for (t, _o) in
                   ((t, o) for o, t in run["births"].items()) if s <= t < e)
    death_rate = deaths_w / pop_start if pop_start else float("nan")

    return {
        "window": wname, "start": s, "end": e,
        "feed_rate": feed_rate,
        "need_share": (g[0] + g[1] + g[2]) / gtot,
        "explore_share": g[3] / gtot,
        "death_rate": death_rate,
        "deaths_w": deaths_w, "births_w": births_w, "pop_start": pop_start,
        "reward": reward,
        "efficiency": efficiency,
        "goal_entropy": shannon(g),
        "action_entropy": shannon(a_),
        "gen_diversity": gen_div,
        "n_consume": n_con,
        "survival_rate": (alive_at(run["births"], run["deaths"], e)
                          / alive_at(run["births"], run["deaths"], s))
        if alive_at(run["births"], run["deaths"], s) else float("nan"),
    }


def run_level_metrics(run, labels, cond):
    summary = run["summary"]
    anchor = PERT_TICK.get(cond, 0)
    feeds_after = [t for (t, _k, _l, _x) in labels if t >= anchor]
    finds_after = [t for (t, _k, l, _x) in labels
                   if t >= anchor and l == "find"]
    first_feed = (min(feeds_after) - anchor) if feeds_after else float("nan")
    first_find = (min(finds_after) - anchor) if finds_after else float("nan")

    # adaptation time (feed-rate recovery, trailing 500-tick >= 80% of pre)
    adapt = float("nan")
    if cond in ("e1", "e4"):
        pre_s = anchor - 2000
        pre = [t for (t, _k, _l, _x) in labels if pre_s <= t < anchor]
        pre_rate = len(pre) / 2000.0
        if pre_rate > 0:
            adapt = float("nan")  # censored default
            for t in range(anchor + 500, RUN_TICKS + 1, 100):
                win = sum(1 for (ct, _k, _l, _x) in labels if t - 500 <= ct < t)
                if win / 500.0 >= 0.8 * pre_rate:
                    adapt = float(t - anchor)
                    break

    lifespans = [run["deaths_map"][o] - bt
                 for o, bt in run["births"].items() if o in run["deaths_map"]]
    gc = summary["goal_counts"]
    gtot = sum(gc) or 1
    return {
        "first_feed_after": first_feed,
        "first_find_after": first_find,
        "adapt_time": adapt,
        "final_pop": summary["population"],
        "mean_lifespan_dead": mean(lifespans),
        "need_share_run": (gc[0] + gc[1] + gc[2]) / gtot,
        "explore_share_run": gc[3] / gtot,
        "births": summary["total_births"],
        "deaths_total": summary["total_deaths"],
    }


def analyze_run(cond, arm, seed):
    run = load_run(cond, arm, seed)
    run["deaths_map"] = dict(run["deaths"])
    labels, _fi = classify_consumes(run["consumes"])
    row = {"condition": cond, "arm": arm, "seed": seed, "tag": run["tag"]}
    for wname, s, e in WINDOWS[cond]:
        wm = window_metrics(run, labels, wname, s, e)
        for k, v in wm.items():
            if k in ("window", "start", "end"):
                continue
            row[f"{wname}.{k}"] = v
    for k, v in run_level_metrics(run, labels, cond).items():
        row[k] = v
    return row


# ------------------------------------------------------------- statistics
def paired_block(rows_by, cond, window, metric_keys, family):
    """Paired stats full-ablated for one condition/window family."""
    out = []
    for k in metric_keys:
        full, abl = [], []
        for s in SEEDS:
            r_f = rows_by[(cond, "full", s)]
            r_a = rows_by[(cond, "ablated", s)]
            kf = f"{window}.{k}" if window else k
            if kf not in r_f:
                break
            vf, va = r_f[kf], r_a[kf]
            if isinstance(vf, float) and math.isnan(vf):
                break
            if isinstance(va, float) and math.isnan(va):
                break
            full.append(vf)
            abl.append(va)
        else:
            diff = [a - b for a, b in zip(full, abl)]
            m_d = mean(diff)
            sd = math.sqrt(sum((x - m_d) ** 2 for x in diff) / (len(diff) - 1)) \
                if len(diff) > 1 else 0.0
            t = m_d / (sd / math.sqrt(len(diff))) if sd > 0 else float("inf")
            p_t = pa3.paired_t_pvalue(diff)
            p_w = pa3.wilcoxon_exact_p(diff)
            lo, hi = pa3.bootstrap_ci(diff)
            dz = m_d / sd if sd > 0 else float("inf")
            out.append({
                "family": family, "condition": cond, "window": window or "-",
                "metric": k,
                "mean_full": mean(full), "mean_ablated": mean(abl),
                "diff": m_d, "ci_lo": lo, "ci_hi": hi,
                "t": t, "p_t": p_t, "p_wilcoxon": p_w,
                "dz": dz, "wins_full": sum(1 for x in diff if x > 0),
                "_raw": True,
            })
    # Holm within family
    adj = pa3.holm_adjust([r["p_t"] for r in out])
    for r, a in zip(out, adj):
        r["p_holm"] = a
    return out


def main():
    os.makedirs(CSV, exist_ok=True)
    rows = []
    rows_by = {}
    for cond in CONDS:
        for arm in ARMS:
            for seed in SEEDS:
                r = analyze_run(cond, arm, seed)
                rows.append(r)
                rows_by[(cond, arm, seed)] = r
                print(f"  analyzed {r['tag']}", file=sys.stderr)

    # per-run window metrics CSV (long)
    keys = sorted({k for r in rows for k in r
                   if k not in ("condition", "arm", "seed", "tag")})
    with open(os.path.join(CSV, "per_run_window_metrics.csv"), "w",
              newline="") as f:
        w = csv.DictWriter(f, fieldnames=["condition", "arm", "seed", "tag"] + keys)
        w.writeheader()
        for r in rows:
            w.writerow(r)

    # paired stats: key windows + run-level, per condition
    stats = []
    for cond in CONDS:
        for win in KEY_WINDOWS[cond]:
            stats += paired_block(rows_by, cond, win, WINDOW_METRICS,
                                  f"{cond}:{win}")
        stats += paired_block(rows_by, cond, None, RUN_METRICS, f"{cond}:run")
    # Holm per (condition, window/run) family already applied per block;
    # additionally Holm across run-level families per condition is the
    # block itself (RUN_METRICS family) — done.

    fields = ["family", "condition", "window", "metric", "mean_full",
              "mean_ablated", "diff", "ci_lo", "ci_hi", "t", "p_t",
              "p_wilcoxon", "p_holm", "dz", "wins_full"]
    with open(os.path.join(CSV, "paired_stats.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields)
        w.writeheader()
        for r in stats:
            w.writerow({k: r[k] for k in fields})

    # difference-in-differences (whole-run metrics vs e0 control)
    did_rows = []
    did_metrics = ["need_share_run", "explore_share_run", "final_pop",
                   "mean_lifespan_dead", "first_feed_after", "births",
                   "deaths_total"]
    for cond in [c for c in CONDS if c != "e0"]:
        for k in did_metrics:
            diffs = []
            ok = True
            for s in SEEDS:
                def arm_diff(c):
                    vf = rows_by[(c, "full", s)][k]
                    va = rows_by[(c, "ablated", s)][k]
                    if (isinstance(vf, float) and math.isnan(vf)) or \
                       (isinstance(va, float) and math.isnan(va)):
                        return None
                    return vf - va
                d_c, d_0 = arm_diff(cond), arm_diff("e0")
                if d_c is None or d_0 is None:
                    ok = False
                    break
                diffs.append(d_c - d_0)
            if not ok or not diffs:
                continue
            m_d = mean(diffs)
            sd = math.sqrt(sum((x - m_d) ** 2 for x in diffs) / 9)
            p_t = pa3.paired_t_pvalue(diffs)
            p_w = pa3.wilcoxon_exact_p(diffs)
            lo, hi = pa3.bootstrap_ci(diffs)
            did_rows.append({
                "condition": cond, "metric": k,
                "armdiff_e0": mean([rows_by[("e0", "full", s)][k] -
                                     rows_by[("e0", "ablated", s)][k]
                                     for s in SEEDS]),
                "armdiff_cond": mean([rows_by[(cond, "full", s)][k] -
                                      rows_by[(cond, "ablated", s)][k]
                                      for s in SEEDS]),
                "did": m_d, "ci_lo": lo, "ci_hi": hi,
                "p_t": p_t, "p_wilcoxon": p_w,
                "dz": m_d / sd if sd else float("inf"),
                "wins": sum(1 for x in diffs if x > 0),
            })
    adj = pa3.holm_adjust([r["p_t"] for r in did_rows])
    for r, a in zip(did_rows, adj):
        r["p_holm"] = a
    dfields = ["condition", "metric", "armdiff_e0", "armdiff_cond", "did",
               "ci_lo", "ci_hi", "p_t", "p_wilcoxon", "p_holm", "dz", "wins"]
    with open(os.path.join(CSV, "did_whole_run.csv"), "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=dfields)
        w.writeheader()
        for r in did_rows:
            w.writerow({k: r[k] for k in dfields})

    # markdown
    def md_table(title, sel):
        print(f"\n### {title}")
        print("| family | metric | full | ablated | diff (95% CI) | p_t | "
              "p_wilcoxon | Holm | dz | wins |")
        print("|---|---|---|---|---|---|---|---|---|---|")
        for r in stats:
            if not sel(r):
                continue
            print(f"| {r['family']} | {r['metric']} | "
                  f"{r['mean_full']:.4g} | {r['mean_ablated']:.4g} | "
                  f"{r['diff']:.4g} [{r['ci_lo']:.4g},{r['ci_hi']:.4g}] | "
                  f"{r['p_t']:.4g} | {r['p_wilcoxon']:.4g} | "
                  f"{r['p_holm']:.4g} | {r['dz']:.3g} | {r['wins_full']}/10 |")

    md_table("Run-level paired stats (per condition)", lambda r: True)
    md_table("Key-window paired stats (significant or primary)",
             lambda r: r["window"] != "-" and
             (r["p_holm"] < 0.10 or r["metric"] in
              ("feed_rate", "need_share", "reward", "death_rate")))

    print("\n### Difference-in-differences (arm effect vs e0 control)")
    print("| condition | metric | arm-diff e0 | arm-diff cond | DiD "
          "(95% CI) | p_t | Holm | wins |")
    print("|---|---|---|---|---|---|---|---|")
    for r in did_rows:
        print(f"| {r['condition']} | {r['metric']} | {r['armdiff_e0']:.4g} | "
              f"{r['armdiff_cond']:.4g} | {r['did']:.4g} "
              f"[{r['ci_lo']:.4g},{r['ci_hi']:.4g}] | {r['p_t']:.4g} | "
              f"{r['p_holm']:.4g} | {r['wins']}/10 |")

    print(f"\nCSVs written to {CSV}", file=sys.stderr)


if __name__ == "__main__":
    main()
