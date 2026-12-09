#!/usr/bin/env python3
"""AETHER intelligence audit — analysis over persisted runs.

Read-only over SQLite run databases and the WebSocket probe log; writes CSVs
to data/audit/csv/ and prints a digest. Python stdlib only. Does not modify
simulation code or run databases.
"""
import csv
import glob
import json
import math
import os
import re
import sqlite3
import statistics
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
AUDIT = os.path.join(ROOT, "data", "audit")
EXP = os.path.join(ROOT, "data", "experiments")
CSVDIR = os.path.join(AUDIT, "csv")
os.makedirs(CSVDIR, exist_ok=True)

GENE_NAMES = [
    "metabolism", "starvation_tolerance", "vision_range", "vision_angle",
    "memory_capacity", "base_speed", "body_size", "hunger_rate", "thirst_rate",
    "fatigue_rate", "limb_proportion", "pigmentation", "build", "curiosity",
    "aggression", "sociability", "caution", "persistence",
    "offspring_investment", "maturity_age", "plasticity", "exploration",
    "mutation_rate", "signal_strength",
]
LATE_FRAC = 0.75          # late phase = last 25% of ticks
DISC_BIN = 50.0           # px, spatial bin for resource-cluster counting


# ------------------------------------------------------------------ loading
def load_run(path):
    db = sqlite3.connect(path)
    db.row_factory = sqlite3.Row
    runs = db.execute("select * from runs").fetchall()
    if not runs:
        db.close()
        return None
    r = runs[0]
    snaps = [dict(x) for x in db.execute(
        "select * from snapshots where run_id=? order by tick", (r["id"],))]
    events = [dict(x) for x in db.execute(
        "select tick,kind,subject,target,x,y,text from events "
        "where run_id=? order by seq", (r["id"],))]
    orgs = [dict(x) for x in db.execute(
        "select * from organisms where run_id=?", (r["id"],))]
    db.close()
    cfg = json.loads(r["config_json"])
    return dict(seed=r["seed"], end_tick=r["end_tick"] or 0, status=r["status"],
                cfg=cfg, snaps=snaps, events=events, orgs=orgs, path=path)


def phase_mean(snaps, lo, hi, field):
    vals = [s[field] for s in snaps if lo <= s["tick"] < hi and s[field] is not None]
    return statistics.mean(vals) if vals else None


def late_mean(snaps, field, end):
    lo = end * LATE_FRAC
    vals = [s[field] for s in snaps if s["tick"] >= lo and s[field] is not None]
    return statistics.mean(vals) if vals else None


def parse_events(run):
    """Extract structured facts from event texts."""
    facts = dict(food=[], water=[], births=[], deaths=[], mates=0, attacks=0,
                 signals=0)
    for e in run["events"]:
        t = e["text"] or ""
        k = e["kind"]
        if k == "discovery":
            if "discovers a food source" in t:
                facts["food"].append(e)
            elif "discovers a water source" in t:
                facts["water"].append(e)
        elif k == "birth":
            m = re.search(r"born \(gen (\d+)\)", t)
            if m:
                facts["births"].append(dict(tick=e["tick"], child=e["subject"],
                                            parent=e["target"], gen=int(m.group(1))))
            elif "enters the world" in t:
                facts["births"].append(dict(tick=e["tick"], child=e["subject"],
                                            parent=None, gen=0))
        elif k == "death":
            m = re.search(r"died \((\w+)\)", t)
            cause = m.group(1) if m else "?"
            facts["deaths"].append(dict(tick=e["tick"], id=e["subject"], cause=cause))
        elif k == "mate":
            facts["mates"] += 1
        elif k == "attack":
            facts["attacks"] += 1
        elif k == "signal":
            facts["signals"] += 1
    return facts


def run_summary(label, arm, run):
    snaps, end = run["snaps"], run["end_tick"]
    f = parse_events(run)
    pops = [s["population"] for s in snaps if s["population"] is not None]
    disc_subjects = {e["subject"] for e in f["food"]} | {e["subject"] for e in f["water"]}
    food_bins = {(round(e["x"] / DISC_BIN), round(e["y"] / DISC_BIN))
                 for e in f["food"]}
    water_bins = {(round(e["x"] / DISC_BIN), round(e["y"] / DISC_BIN))
                  for e in f["water"]}
    causes = {}
    for d in f["deaths"]:
        causes[d["cause"]] = causes.get(d["cause"], 0) + 1
    surv = run["orgs"]
    reward_rate = [o["cum_reward"] / max(o["age"], 1) for o in surv if o["age"]]
    updates_rate = [o["updates"] / max(o["age"], 1) for o in surv if o["age"]]
    # event-kind behavioral entropy
    kinds = {}
    for e in run["events"]:
        kinds[e["kind"]] = kinds.get(e["kind"], 0) + 1
    tot = sum(kinds.values()) or 1
    entropy = -sum((c / tot) * math.log2(c / tot) for c in kinds.values())
    rewards = [o["cum_reward"] for o in surv]
    cv = (statistics.pstdev(rewards) / abs(statistics.mean(rewards))
          if len(rewards) > 1 and statistics.mean(rewards) != 0 else None)
    # COMPLETE demographic counters come from snapshots (synced every
    # snapshot_every ticks). Event rows are subject to the EventLog-cap
    # eviction bug (B1) in headless mode — see loss metrics below.
    true_births = snaps[-1]["births"] if snaps else 0   # courtship births (founders excluded)
    true_deaths = snaps[-1]["deaths"] if snaps else 0
    obs_births = len(f["births"])                       # includes 50 founders
    obs_deaths = len(f["deaths"])
    init_pop = run["cfg"].get("initial_population", 50)
    loss_b = 1.0 - (obs_births - init_pop) / max(true_births, 1)
    loss_d = 1.0 - obs_deaths / max(true_deaths, 1)
    n_signal = sum(1 for e in run["events"] if e["kind"] == "signal")
    return dict(
        run=label, arm=arm, seed=run["seed"], end_tick=end, status=run["status"],
        final_pop=pops[-1] if pops else 0, peak_pop=max(pops) if pops else 0,
        births=true_births, deaths=true_deaths,
        event_loss_birth_pct=round(100 * max(loss_b, 0), 1),
        event_loss_death_pct=round(100 * max(loss_d, 0), 1),
        signals_per_tick=round(n_signal / max(end, 1), 3),
        death_starvation=causes.get("starvation", 0),
        death_trauma=causes.get("trauma", 0),
        death_old_age=causes.get("old_age", 0),
        max_gen_final=(snaps[-1]["max_generation"] if snaps else 0),
        mean_gen_final=(snaps[-1]["mean_generation"] if snaps else None),
        diversity_final=(snaps[-1]["diversity"] if snaps else None),
        first_food_tick=(min((e["tick"] for e in f["food"]), default=None)),
        first_water_tick=(min((e["tick"] for e in f["water"]), default=None)),
        n_food_disc=len(f["food"]), n_water_disc=len(f["water"]),
        unique_discovers=len(disc_subjects),
        food_disc_bins=len(food_bins), water_disc_bins=len(water_bins),
        mean_reward_late=late_mean(snaps, "mean_reward", end),
        mean_energy_late=late_mean(snaps, "mean_energy", end),
        mean_hunger_late=late_mean(snaps, "mean_hunger", end),
        mean_thirst_late=late_mean(snaps, "mean_thirst", end),
        mean_health_late=late_mean(snaps, "mean_health", end),
        survivor_reward_rate=(statistics.mean(reward_rate) if reward_rate else None),
        survivor_updates_rate=(statistics.mean(updates_rate) if updates_rate else None),
        survivor_cum_reward_mean=(statistics.mean(rewards) if rewards else None),
        survivor_cum_reward_cv=cv,
        event_kind_entropy=entropy,
        mates=f["mates"], attacks=f["attacks"], signals=f["signals"],
        n_survivors=len(surv),
    )


def write_csv(path, rows, fieldnames=None):
    if not rows:
        return
    fieldnames = fieldnames or list(rows[0].keys())
    with open(path, "w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=fieldnames)
        w.writeheader()
        w.writerows(rows)
    print(f"  wrote {path} ({len(rows)} rows)")


# --------------------------------------------------------------- run registry
def find_seed_db(s):
    for p in (f"{ROOT}/data/seed_{s}.db", f"{ROOT}/data/seed{s}.db"):
        if os.path.exists(p):
            return p
    g = glob.glob(f"{ROOT}/data/**/seed*{s}*.db", recursive=True)
    return g[0] if g else None


REGISTRY = []  # (label, arm, path)
for s in (1, 2, 3):
    REGISTRY.append((f"ctrl_s{s}", "ctrl", f"{EXP}/baseline_s{s}.db"))
    REGISTRY.append((f"lr0_s{s}", "lr0", f"{AUDIT}/lr0_s{s}.db"))
    REGISTRY.append((f"mem_min_s{s}", "mem_min", f"{AUDIT}/mem_min_s{s}.db"))
    REGISTRY.append((f"mem_max_s{s}", "mem_max", f"{AUDIT}/mem_max_s{s}.db"))
for s in (1, 2):
    REGISTRY.append((f"food_poor_s{s}", "food_poor", f"{AUDIT}/food_poor_s{s}.db"))
    REGISTRY.append((f"water_poor_s{s}", "water_poor", f"{AUDIT}/water_poor_s{s}.db"))
REGISTRY.append(("scarcity_s1", "scarcity", f"{EXP}/scarcity_s1.db"))
REGISTRY.append(("perturb_s1", "perturb", f"{AUDIT}/perturb_s1.db"))
REGISTRY.append(("probe_s1", "probe", f"{AUDIT}/probe_s1.db"))
REGISTRY.append(("gold_s1", "gold", f"{AUDIT}/gold_s1.db"))
for s in (7, 1234, 99999):
    p = find_seed_db(s)
    if p:
        REGISTRY.append((f"seed{s}", "seed_extra", p))

print("== loading runs ==")
RUNS = {}
for label, arm, path in REGISTRY:
    if not os.path.exists(path):
        print(f"  MISSING {label}: {path}")
        continue
    run = load_run(path)
    if run is None:
        print(f"  no runs table {label}")
        continue
    RUNS[label] = (arm, run)
    print(f"  loaded {label} ({arm}) end={run['end_tick']} snaps={len(run['snaps'])} "
          f"events={len(run['events'])} orgs={len(run['orgs'])}")

# ---------------------------------------------------------- 1. runs summary
print("\n== runs_summary ==")
summary_rows = []
for label, (arm, run) in RUNS.items():
    summary_rows.append(run_summary(label, arm, run))
write_csv(f"{CSVDIR}/runs_summary.csv", summary_rows)

# ------------------------------------------- 2. paired arm comparisons (Q2/Q3/Q4)
print("\n== paired comparisons ==")
KEY_METRICS = [
    "final_pop", "peak_pop", "births", "deaths", "death_starvation",
    "first_food_tick", "first_water_tick", "n_food_disc", "n_water_disc",
    "unique_discovers", "food_disc_bins", "mean_reward_late",
    "mean_energy_late", "mean_hunger_late", "diversity_final", "max_gen_final",
    "survivor_reward_rate", "survivor_updates_rate", "event_kind_entropy",
]
by_label = {r["run"]: r for r in summary_rows}
paired_rows = []
for arm in ("lr0", "mem_min", "mem_max", "food_poor", "water_poor", "scarcity"):
    seeds = [1, 2, 3] if arm in ("lr0", "mem_min", "mem_max") else [1]
    for m in KEY_METRICS:
        ctrl_v, arm_v, deltas = [], [], []
        for s in seeds:
            c, a = by_label.get(f"ctrl_s{s}"), by_label.get(f"{arm}_s{s}")
            if not c or not a or c.get(m) is None or a.get(m) is None:
                continue
            cv, av = float(c[m]), float(a[m])
            ctrl_v.append(cv); arm_v.append(av); deltas.append(av - cv)
        if not deltas:
            continue
        paired_rows.append(dict(
            arm=arm, metric=m, n=len(deltas),
            ctrl_mean=round(statistics.mean(ctrl_v), 4),
            arm_mean=round(statistics.mean(arm_v), 4),
            mean_delta=round(statistics.mean(deltas), 4),
            sd_delta=(round(statistics.pstdev(deltas), 4)
                      if len(deltas) > 1 else ""),
            pct_change=(round(100 * statistics.mean(deltas) /
                              abs(statistics.mean(ctrl_v)), 1)
                        if statistics.mean(ctrl_v) != 0 else ""),
            per_seed_deltas=";".join(f"{d:.3f}" for d in deltas),
        ))
write_csv(f"{CSVDIR}/paired_comparisons.csv", paired_rows)

# ------------------------------------------------------- 3. discovery table
print("\n== discovery ==")
disc_rows = []
for label, (arm, run) in sorted(RUNS.items()):
    f = parse_events(run)
    if not f["food"] and not f["water"]:
        continue
    bins = {(round(e["x"] / DISC_BIN), round(e["y"] / DISC_BIN))
            for e in f["food"]} | {(round(e["x"] / DISC_BIN), round(e["y"] / DISC_BIN))
                                   for e in f["water"]}
    disc_rows.append(dict(
        run=label, arm=arm, seed=run["seed"], end_tick=run["end_tick"],
        first_food_tick=min((e["tick"] for e in f["food"]), default=""),
        first_water_tick=min((e["tick"] for e in f["water"]), default=""),
        n_food=len(f["food"]), n_water=len(f["water"]),
        unique_discovers=len({e["subject"] for e in f["food"]} |
                             {e["subject"] for e in f["water"]}),
        resource_bins=len(bins),
        food_bin_share_of_world=round(len(bins) / ((1000 / DISC_BIN) * (650 / DISC_BIN)), 3),
    ))
write_csv(f"{CSVDIR}/discovery.csv", disc_rows)

# ------------------------------------------------------ 4. generation cohorts
print("\n== generations ==")
COHORTS = [("g0_founders", 0, 0), ("g1_3", 1, 3), ("g4_7", 4, 7), ("g8_plus", 8, 999)]
gen_rows = []
inherit_rows = []
for label, (arm, run) in sorted(RUNS.items()):
    if arm in ("probe", "perturb") and label != "perturb_s1":
        pass
    f = parse_events(run)
    id2gen = {}
    for b in f["births"]:
        id2gen[b["child"]] = b["gen"]
    # inheritance checks:
    #  (a) child gen strictly > parent_a gen (delta >= 1 always holds under
    #      generation = max(a,b)+1)
    #  (b) exact max+1 rule reconstructed by pairing Mate events with Birth
    #      events on the same tick whose midpoint is within 150px
    deltas = []
    for b in f["births"]:
        if b["parent"] is None:
            continue
        pg, cg = id2gen.get(b["parent"]), id2gen.get(b["child"])
        if pg is None or cg is None:
            continue
        deltas.append(cg - pg)
    checked = len(deltas)
    mismatches = sum(1 for d in deltas if d < 1)
    # mate-pair exact rule
    mate_pairs = [(e["tick"], e["x"], e["y"]) for e in run["events"]
                  if e["kind"] == "mate"]
    exact_checked = exact_bad = 0
    birth_tick = {b["child"]: b["tick"] for b in f["births"]}
    birth_xy = {e["subject"]: (e["x"], e["y"]) for e in run["events"]
                if e["kind"] == "birth"}
    mate_ev = [e for e in run["events"] if e["kind"] == "mate"]
    for b in f["births"]:
        if b["parent"] is None:
            continue
        cg = id2gen.get(b["child"])
        if cg is None:
            continue
        bx, by = birth_xy.get(b["child"], (None, None))
        if bx is None:
            continue
        for m in mate_ev:
            if m["tick"] != b["tick"]:
                continue
            if math.hypot(m["x"] - bx, m["y"] - by) > 150:
                continue
            pa, pb = id2gen.get(m["subject"]), id2gen.get(m["target"])
            if pa is None or pb is None:
                continue
            exact_checked += 1
            if cg != max(pa, pb) + 1:
                exact_bad += 1
            break
    # genome bounds + brain absence
    gmin, gmax = 1.0, 0.0
    brain_keys = set()
    for o in run["orgs"]:
        gj = json.loads(o["genome_json"])
        brain_keys |= set(gj.keys())
        for v in gj.get("genes", []):
            gmin, gmax = min(gmin, v), max(gmax, v)
    upd_rates = [o["updates"] / max(o["age"], 1) for o in run["orgs"] if o["age"] and o["age"] > 100]
    inherit_rows.append(dict(
        run=label, birth_gen_checked=checked, gen_mismatches=mismatches,
        mate_pair_checked=exact_checked, mate_pair_violations=exact_bad,
        min_delta_vs_parent_a=(min(deltas) if deltas else ""),
        max_delta_vs_parent_a=(max(deltas) if deltas else ""),
        genome_min=round(gmin, 5), genome_max=round(gmax, 5),
        genome_json_keys=",".join(sorted(brain_keys)),
        mean_updates_per_tick=(round(statistics.mean(upd_rates), 5)
                               if upd_rates else ""),
        expected_updates_per_tick=round(1 / 16, 5),
        survivors=len(run["orgs"]),
    ))
    # lifespans & causes & discoveries per cohort
    death_by_id = {d["id"]: d for d in f["deaths"]}
    disc_by_id = {}
    for e in f["food"] + f["water"]:
        disc_by_id[e["subject"]] = disc_by_id.get(e["subject"], 0) + 1
    surv_by_gen = {}
    for o in run["orgs"]:
        surv_by_gen.setdefault(o["generation"], []).append(o)
    for cname, lo, hi in COHORTS:
        members = {i: g for i, g in id2gen.items() if lo <= g <= hi}
        if not members:
            continue
        lifespans, causes, discs = [], {}, 0
        for i, g in members.items():
            d = death_by_id.get(i)
            if d:
                life = d["tick"] - (f["births"][0]["tick"] if False else 0)
            discs += disc_by_id.get(i, 0)
        # lifespans from death age text is unreliable for trauma; use tick diff
        birth_tick = {b["child"]: b["tick"] for b in f["births"]}
        for i in members:
            d = death_by_id.get(i)
            if d and i in birth_tick:
                lifespans.append(d["tick"] - birth_tick[i])
                causes[d["cause"]] = causes.get(d["cause"], 0) + 1
        surv = [o for o in run["orgs"] if lo <= o["generation"] <= hi]
        rr = [o["cum_reward"] / max(o["age"], 1) for o in surv if o["age"]]
        ur = [o["updates"] / max(o["age"], 1) for o in surv if o["age"]]
        n = len(members)

        def gene_mean(gi):
            vals = []
            for o in surv:
                gj = json.loads(o["genome_json"])
                if "genes" in gj and len(gj["genes"]) > gi:
                    vals.append(gj["genes"][gi])
            return round(statistics.mean(vals), 4) if vals else ""

        n = len(members)
        gen_rows.append(dict(
            run=label, arm=arm, cohort=cname, born=n,
            died=len([1 for i in members if i in death_by_id]),
            median_lifespan=(int(statistics.median(lifespans)) if lifespans else ""),
            starvation_share=(round(causes.get("starvation", 0) / len(lifespans), 3)
                              if lifespans else ""),
            discoveries_per_born=round(discs / n, 3),
            survivors=len(surv),
            survivor_reward_rate=(round(statistics.mean(rr), 5) if rr else ""),
            survivor_updates_rate=(round(statistics.mean(ur), 5) if ur else ""),
            gene_metabolism=gene_mean(0),
            gene_memory_capacity=gene_mean(4),
            gene_curiosity=gene_mean(13),
            gene_aggression=gene_mean(14),
            gene_plasticity=gene_mean(20),
            gene_exploration=gene_mean(21),
        ))
write_csv(f"{CSVDIR}/generations.csv", gen_rows)
write_csv(f"{CSVDIR}/inheritance_checks.csv", inherit_rows)

# ------------------------------------------- 5. perturbation phases (Q4 dyn)
print("\n== perturbation phases ==")
phase_rows = []
WINDOWS = [("A_control", 0, 12000), ("B_stress", 12000, 18000), ("C_recovery", 18000, 25001)]
for label in ("perturb_s1", "ctrl_s1", "ctrl_s2", "ctrl_s3"):
    if label not in RUNS:
        continue
    arm, run = RUNS[label]
    snaps = run["snaps"]

    def cum_at(tick, field, default=0):
        prev = default
        for s in snaps:
            if s["tick"] <= tick and s[field] is not None:
                prev = s[field]
            elif s["tick"] > tick:
                break
        return prev

    for pname, lo, hi in WINDOWS:
        births = cum_at(hi - 1, "births") - cum_at(lo - 1, "births")
        deaths = cum_at(hi - 1, "deaths") - cum_at(lo - 1, "deaths")
        pops = [s["population"] for s in run["snaps"] if lo <= s["tick"] < hi]
        phase_rows.append(dict(
            run=label, phase=pname, pop_start=(pops[0] if pops else ""),
            pop_end=(pops[-1] if pops else ""),
            births=births, deaths=deaths,
            mean_hunger=(round(phase_mean(run["snaps"], lo, hi, "mean_hunger"), 3)
                         if phase_mean(run["snaps"], lo, hi, "mean_hunger") is not None else ""),
            mean_energy=(round(phase_mean(run["snaps"], lo, hi, "mean_energy"), 3)
                         if phase_mean(run["snaps"], lo, hi, "mean_energy") is not None else ""),
            mean_reward=(round(phase_mean(run["snaps"], lo, hi, "mean_reward"), 4)
                         if phase_mean(run["snaps"], lo, hi, "mean_reward") is not None else ""),
            mean_health=(round(phase_mean(run["snaps"], lo, hi, "mean_health"), 3)
                         if phase_mean(run["snaps"], lo, hi, "mean_health") is not None else ""),
        ))
write_csv(f"{CSVDIR}/phases_perturb.csv", phase_rows)

# --------------------------------------------- 6. memory probe analysis (Q2)
print("\n== memory probe ==")
probe_path = f"{AUDIT}/memory_probe.json"
probe_summary = []
if os.path.exists(probe_path):
    with open(probe_path) as fh:
        raw = json.load(fh)
    disc = raw["discoveries"]
    samples = raw["subjectSamples"]
    # index samples by subject
    by_sub = {}
    for s in samples:
        by_sub.setdefault(s["id"], []).append(s)
    for lst in by_sub.values():
        lst.sort(key=lambda x: x["tick"])
    # one food + one water discovery per subject (first) for independence
    first = {}
    for d in sorted(disc, key=lambda x: x["tick"]):
        key = (d["subject"], d["kind"])
        if key not in first:
            first[key] = d
    rows = []
    for (sid, kind), d in first.items():
        fresh_key = "food_fresh" if kind == "food" else "water_fresh"
        win = [s for s in by_sub.get(sid, []) if d["tick"] < s["tick"] <= d["tick"] + 3000]
        if len(win) < 3:
            continue
        d0 = math.hypot(win[0]["x"] - d["x"], win[0]["y"] - d["y"])
        dists = [(s["tick"], math.hypot(s["x"] - d["x"], s["y"] - d["y"]))
                 for s in win]
        later = [(t, dd) for t, dd in dists if t - d["tick"] >= 200]
        if not later:
            continue
        min_d = min(dd for _, dd in later)
        returned = min_d <= 45.0
        # leave-then-return: went >80px away at some point, then came back
        # within 45px at a LATER sample
        left_at = None
        for t, dd in dists:
            if dd > 80:
                left_at = t
                break
        leave_return = 0
        if left_at is not None:
            leave_return = int(any(t > left_at and dd <= 45 for t, dd in dists))
        max_d = max(dd for _, dd in dists)
        # while away from the remembered point with fresh memory: approach rate
        away_fresh = [s for s in win
                      if math.hypot(s["x"] - d["x"], s["y"] - d["y"]) > 60
                      and s[fresh_key] > 0.3]
        away_approach = (round(sum(1 for s in away_fresh
                                   if s["last_action"] == "approach")
                               / len(away_fresh), 3)
                         if away_fresh else "")
        # direction test: while away with FRESH relevant memory, does the
        # organism move CLOSER to the remembered point at the next sample?
        # pseudo-null: same test conditioned on the OTHER resource's freshness
        # (irrelevant memory) — chance level ~0.5 for random movement.
        other_key = "water_fresh" if fresh_key == "food_fresh" else "food_fresh"
        win_sorted = sorted(win, key=lambda x: x["tick"])

        def closer_rate(cond):
            tot = closer = 0
            for a, b in zip(win_sorted, win_sorted[1:]):
                if not cond(a):
                    continue
                da = math.hypot(a["x"] - d["x"], a["y"] - d["y"])
                db = math.hypot(b["x"] - d["x"], b["y"] - d["y"])
                if da <= 60:
                    continue  # must be away
                tot += 1
                closer += db < da
            return round(closer / tot, 3) if tot else ""

        dir_fresh = closer_rate(lambda a: a[fresh_key] > 0.3)
        dir_null = closer_rate(lambda a: a[other_key] > 0.3)
        fresh_first = win[0][fresh_key]
        fresh_mid = statistics.mean(s[fresh_key] for s in win)
        approach_fresh = [s for s in win if s[fresh_key] > 0.3]
        approach_stale = [s for s in win if s[fresh_key] < 0.05]
        rows.append(dict(
            subject=sid, kind=kind, disc_tick=d["tick"],
            fresh_at_first_sample=round(fresh_first, 3),
            fresh_mean_window=round(fresh_mid, 3),
            dist_at_first=round(d0, 1),
            min_dist_after_200=round(min_d, 1),
            returned_within_45=int(returned),
            max_dist_window=round(max_d, 1),
            left_over_80=int(left_at is not None),
            leave_then_return=leave_return,
            approach_rate_away_fresh=away_approach,
            n_away_fresh=len(away_fresh),
            p_closer_when_away_fresh=dir_fresh,
            p_closer_when_away_otherfresh=dir_null,
            n_fresh_samples=len(approach_fresh),
            approach_rate_fresh=(round(sum(1 for s in approach_fresh
                                           if s["last_action"] == "approach")
                                       / len(approach_fresh), 3)
                                 if approach_fresh else ""),
            approach_rate_stale=(round(sum(1 for s in approach_stale
                                           if s["last_action"] == "approach")
                                       / len(approach_stale), 3)
                                 if approach_stale else ""),
            eat_goal_rate_fresh=(round(sum(1 for s in approach_fresh
                                           if s["goal"] == "eat" or s["goal"] == "drink")
                                       / len(approach_fresh), 3)
                                 if approach_fresh else ""),
        ))
    write_csv(f"{CSVDIR}/memory_probe_subjects.csv", rows)
    n = len(rows)
    if n:
        agg = dict(
            subjects_analyzed=n,
            discoveries_total=len(disc),
            mean_fresh_at_first=round(statistics.mean(
                r["fresh_at_first_sample"] for r in rows), 3),
            mean_fresh_window=round(statistics.mean(
                r["fresh_mean_window"] for r in rows), 3),
            return_rate=round(statistics.mean(
                r["returned_within_45"] for r in rows), 3),
            mean_min_dist_after_200=round(statistics.mean(
                r["min_dist_after_200"] for r in rows), 1),
            mean_dist_at_first=round(statistics.mean(
                r["dist_at_first"] for r in rows), 1),
        )
        fresh_rates = [float(r["approach_rate_fresh"]) for r in rows
                       if r["approach_rate_fresh"] != ""]
        stale_rates = [float(r["approach_rate_stale"]) for r in rows
                       if r["approach_rate_stale"] != ""]
        agg["approach_rate_fresh_mean"] = (round(statistics.mean(fresh_rates), 3)
                                           if fresh_rates else "")
        agg["approach_rate_stale_mean"] = (round(statistics.mean(stale_rates), 3)
                                           if stale_rates else "")
        agg["approach_rate_fresh_n"] = len(fresh_rates)
        away_rates = [float(r["approach_rate_away_fresh"]) for r in rows
                      if r["approach_rate_away_fresh"] != ""]
        agg["approach_rate_away_fresh_mean"] = (
            round(statistics.mean(away_rates), 3) if away_rates else "")
        agg["n_away_fresh_samples"] = sum(r["n_away_fresh"] for r in rows)
        agg["left_over_80_rate"] = round(statistics.mean(
            r["left_over_80"] for r in rows), 3)
        agg["leave_then_return_rate"] = round(statistics.mean(
            r["leave_then_return"] for r in rows), 3)
        agg["return_rate_of_leavers"] = (
            round(statistics.mean(r["leave_then_return"] for r in rows
                                  if r["left_over_80"]) , 3)
            if any(r["left_over_80"] for r in rows) else "")
        agg["mean_max_dist_window"] = round(statistics.mean(
            r["max_dist_window"] for r in rows), 1)
        cf = [float(r["p_closer_when_away_fresh"]) for r in rows
              if r["p_closer_when_away_fresh"] != ""]
        cn = [float(r["p_closer_when_away_otherfresh"]) for r in rows
              if r["p_closer_when_away_otherfresh"] != ""]
        agg["p_closer_away_relevant_memory"] = (
            round(statistics.mean(cf), 3) if cf else "")
        agg["p_closer_away_irrelevant_memory"] = (
            round(statistics.mean(cn), 3) if cn else "")
        agg["n_closer_tests"] = len(cf)
        probe_summary.append(agg)
        write_csv(f"{CSVDIR}/memory_probe_summary.csv", probe_summary)
else:
    print("  probe json missing")

# ------------------------------------------------------- digest for the doc
def fmt(v, nd=3):
    if v is None or v == "":
        return "—"
    if isinstance(v, float):
        return f"{v:.{nd}g}"
    return str(v)


print("\n================ DIGEST ================")
print("\n[Q1 discovery — persisted lower bounds; gold run = loss-free truth]")
for r in summary_rows:
    if r["arm"] == "gold":
        print(f"  GOLD(first-ticks truth): first_food={r['first_food_tick']} "
              f"first_water={r['first_water_tick']} food={r['n_food_disc']} "
              f"water={r['n_water_disc']} loss_b={r['event_loss_birth_pct']}% "
              f"loss_d={r['event_loss_death_pct']}%")
for r in sorted(disc_rows, key=lambda x: (x["arm"], x["run"])):
    print(f"  {r['run']:14s} first_food={fmt(r['first_food_tick'],6)} "
          f"first_water={fmt(r['first_water_tick'],6)} food={r['n_food']} "
          f"water={r['n_water']} discoverers={r['unique_discovers']} "
          f"bins={r['resource_bins']}")

print("\n[Q3 learning lr0 vs ctrl — per-seed deltas]")
for r in paired_rows:
    if r["arm"] == "lr0" and r["metric"] in (
            "final_pop", "births", "deaths", "mean_reward_late",
            "mean_energy_late", "first_food_tick", "n_food_disc",
            "survivor_reward_rate", "diversity_final"):
        print(f"  {r['metric']:22s} ctrl={fmt(r['ctrl_mean'])} "
              f"lr0={fmt(r['arm_mean'])} Δ={fmt(r['mean_delta'])} "
              f"(sd {fmt(r['sd_delta'])}) seeds Δ: {r['per_seed_deltas']}")

print("\n[Q2 memory arms — mem_min(8) vs mem_max(48) vs ctrl]")
for r in paired_rows:
    if r["arm"] in ("mem_min", "mem_max") and r["metric"] in (
            "final_pop", "births", "deaths", "mean_reward_late",
            "mean_energy_late", "first_food_tick", "n_food_disc",
            "survivor_reward_rate"):
        print(f"  {r['arm']:8s} {r['metric']:20s} ctrl={fmt(r['ctrl_mean'])} "
              f"arm={fmt(r['arm_mean'])} Δ={fmt(r['mean_delta'])} "
              f"seeds Δ: {r['per_seed_deltas']}")

print("\n[Q4 static resource arms]")
for r in paired_rows:
    if r["arm"] in ("food_poor", "water_poor", "scarcity") and r["metric"] in (
            "final_pop", "peak_pop", "births", "deaths", "death_starvation",
            "mean_hunger_late", "mean_reward_late", "first_food_tick"):
        print(f"  {r['arm']:11s} {r['metric']:20s} ctrl={fmt(r['ctrl_mean'])} "
              f"arm={fmt(r['arm_mean'])} Δ={fmt(r['mean_delta'])}")

print("\n[Q4 dynamic perturbation — phases]")
for r in phase_rows:
    print(f"  {r['run']:10s} {r['phase']:12s} pop {fmt(r['pop_start'],4)}→"
          f"{fmt(r['pop_end'],4)} births={r['births']} deaths={r['deaths']} "
          f"hunger={fmt(r['mean_hunger'])} energy={fmt(r['mean_energy'])} "
          f"reward={fmt(r['mean_reward'],4)} health={fmt(r['mean_health'])}")

print("\n[Q2 memory probe]")
for a in probe_summary:
    for k, v in a.items():
        print(f"  {k:28s} {v}")

print("\n[event-loss audit (B1) + signal flood]")
for r in summary_rows:
    print(f"  {r['run']:14s} loss_births={r['event_loss_birth_pct']:5.1f}% "
          f"loss_deaths={r['event_loss_death_pct']:5.1f}% "
          f"signals/tick={r['signals_per_tick']}")

print("\n[Q5 inheritance checks]")
for r in inherit_rows:
    if r["run"].startswith(("ctrl", "lr0_s1", "mem_min_s1")):
        print(f"  {r['run']:12s} gen_checked={r['birth_gen_checked']} "
              f"mismatches={r['gen_mismatches']} genes[{r['genome_min']},"
              f"{r['genome_max']}] keys={r['genome_json_keys']} "
              f"upd/tick={r['mean_updates_per_tick']}/{r['expected_updates_per_tick']}")

print("\n[Q5 mate-pair exact max+1 rule]")
for r in inherit_rows:
    if r["run"].startswith(("ctrl", "gold", "perturb")):
        print(f"  {r['run']:12s} mate_pairs_checked={r.get('mate_pair_checked')} "
              f"violations={r.get('mate_pair_violations')} "
              f"delta_vs_parent_a=[{r.get('min_delta_vs_parent_a')},"
              f"{r.get('max_delta_vs_parent_a')}]")

print("\n[Q6 survivor gene means by cohort — selection response, ctrl runs]")
for r in gen_rows:
    if r["run"].startswith("ctrl") and r["survivors"]:
        print(f"  {r['run']:9s} {r['cohort']:12s} surv={r['survivors']:3d} "
              f"metab={r['gene_metabolism']} memcap={r['gene_memory_capacity']} "
              f"curio={r['gene_curiosity']} aggr={r['gene_aggression']} "
              f"plast={r['gene_plasticity']} explor={r['gene_exploration']}")

print("\n[Q6 generation cohorts — ctrl runs]")
for r in gen_rows:
    if r["run"].startswith("ctrl"):
        print(f"  {r['run']:9s} {r['cohort']:12s} born={r['born']:4d} died={r['died']:4d} "
              f"med_life={fmt(r['median_lifespan'],6)} starv%={fmt(r['starvation_share'])} "
              f"disc/born={r['discoveries_per_born']} surv={r['survivors']} "
              f"reward_rate={fmt(r['survivor_reward_rate'])} "
              f"upd_rate={fmt(r['survivor_updates_rate'])}")

print("\n[seed divergence — extra seeds discovery/survival]")
for r in summary_rows:
    if r["arm"] == "seed_extra":
        print(f"  {r['run']:10s} final_pop={r['final_pop']} births={r['births']} "
              f"first_food={fmt(r['first_food_tick'],6)} "
              f"first_water={fmt(r['first_water_tick'],6)} "
              f"max_gen={r['max_gen_final']} div={fmt(r['diversity_final'])}")

print("\nAll CSVs in data/audit/csv/")
