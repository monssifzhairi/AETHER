#!/usr/bin/env python3
"""AETHER run report: summarize one SQLite run as Markdown.

Usage:
    python3 analytics/run_report.py data/experiments/scarcity_s1.db \
        [--out analytics/reports/scarcity_s1.md]

Read-only; stdlib only. Reads tables: runs, snapshots, events, organisms
(written by core/src/persist.rs).
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import statistics
import sys
from collections import Counter


def phase_avg(rows, col, lo, hi):
    vals = [r[col] for r in rows if lo <= r[0] <= hi]
    return statistics.mean(vals) if vals else float("nan")


def main() -> int:
    ap = argparse.ArgumentParser(description="AETHER run report")
    ap.add_argument("db", help="path to SQLite run database")
    ap.add_argument("--out", help="write markdown to this path instead of stdout")
    ap.add_argument("--phase", type=int, default=1000, help="phase window size")
    args = ap.parse_args()

    if not os.path.exists(args.db):
        print(f"error: {db_path_missing(args.db)}", file=sys.stderr)
        return 2

    con = sqlite3.connect(f"file:{args.db}?mode=ro", uri=True)
    cur = con.cursor()

    run = cur.execute(
        "SELECT id, seed, started_at, config_json, status, end_tick FROM runs ORDER BY id DESC LIMIT 1"
    ).fetchone()
    if not run:
        print("error: no runs in database", file=sys.stderr)
        return 2
    run_id, seed, started_at, config_json, status, end_tick = run
    try:
        cfg = json.loads(config_json)
    except json.JSONDecodeError:
        cfg = {}

    snaps = cur.execute(
        "SELECT tick, population, births, deaths, mean_age, mean_generation, "
        "max_generation, diversity, mean_energy, mean_hunger, mean_thirst, "
        "mean_fatigue, mean_health, mean_reward, light "
        "FROM snapshots WHERE run_id=? ORDER BY tick",
        (run_id,),
    ).fetchall()

    events = cur.execute(
        "SELECT kind, COUNT(*) FROM events WHERE run_id=? GROUP BY kind", (run_id,)
    ).fetchall()
    event_counts = dict(events)

    orgs = cur.execute(
        "SELECT name, generation, age, cum_reward, updates, genome_json "
        "FROM organisms WHERE run_id=? ORDER BY cum_reward DESC",
        (run_id,),
    ).fetchall()

    L = []
    L.append(f"# AETHER run report — run {run_id}")
    L.append("")
    L.append(f"- **DB**: `{args.db}`")
    L.append(f"- **Seed**: {seed}")
    L.append(f"- **Status**: {status} (end tick {end_tick})")
    L.append(f"- **Started**: {started_at}")
    L.append("")

    if snaps:
        first, last = snaps[0], snaps[-1]
        ticks = [s[0] for s in snaps]
        phase = args.phase
        L.append("## Configuration (key values)")
        L.append("")
        keys = [
            "initial_population",
            "food_nodes",
            "water_nodes",
            "food_regrowth",
            "water_regrowth",
            "hunger_rate",
            "thirst_rate",
            "mutation_scale",
            "learning_rate",
            "maturity_age_ticks",
            "day_length_ticks",
        ]
        L.append("| key | value |")
        L.append("|---|---|")
        for k in keys:
            if k in cfg:
                L.append(f"| {k} | {cfg[k]} |")
        L.append("")

        L.append("## Population trajectory")
        L.append("")
        L.append("| metric | value |")
        L.append("|---|---|")
        L.append(f"| start population | {first[1]} |")
        L.append(f"| final population | {last[1]} |")
        L.append(f"| peak population | {max(s[1] for s in snaps)} |")
        L.append(f"| births (cum) | {last[2]} |")
        L.append(f"| deaths (cum) | {last[3]} |")
        L.append(f"| mean age (final) | {last[4]:.0f} ticks |")
        L.append(f"| mean generation (final) | {last[5]:.2f} |")
        L.append(f"| max generation (final) | {last[6]} |")
        L.append(f"| diversity (final) | {last[7]:.4f} |")
        L.append(f"| diversity peak | {max(s[7] for s in snaps):.4f} |")
        L.append("")

        L.append("## Need-state phases (mean over windows)")
        L.append("")
        L.append(f"window = {phase} ticks")
        L.append("")
        L.append("| phase | hunger | thirst | energy | health | reward |")
        L.append("|---|---|---|---|---|---|")
        phases = [
            ("early", phase, 3 * phase),
            ("mid", 4 * phase, 7 * phase),
            ("late", 8 * phase, 11 * phase),
        ]
        for name, lo, hi in phases:
            if hi > ticks[-1]:
                continue
            L.append(
                f"| {name} ({lo}-{hi}) | "
                f"{phase_avg(snaps, 9, lo, hi):.1f} | "
                f"{phase_avg(snaps, 10, lo, hi):.1f} | "
                f"{phase_avg(snaps, 8, lo, hi):.1f} | "
                f"{phase_avg(snaps, 12, lo, hi):.1f} | "
                f"{phase_avg(snaps, 13, lo, hi):.3f} |"
            )
        L.append("")

    L.append("## Events")
    L.append("")
    if event_counts:
        L.append("| kind | count |")
        L.append("|---|---|")
        for k in sorted(event_counts, key=lambda k: -event_counts[k]):
            L.append(f"| {k} | {event_counts[k]} |")
    else:
        L.append("_no events persisted_")
    L.append("")

    L.append("## Final population — top 10 by cumulative reward")
    L.append("")
    if orgs:
        L.append("| name | gen | age | reward | updates |")
        L.append("|---|---|---|---|---|")
        for name, gen, age, rew, upd, _g in orgs[:10]:
            L.append(f"| {name} | {gen} | {age} | {rew:.2f} | {upd} |")
        gen_hist = Counter(g for _, g, *_ in orgs)
        L.append("")
        L.append("Generation histogram: " + ", ".join(
            f"gen {g}: {n}" for g, n in sorted(gen_hist.items())
        ))
    else:
        L.append("_population extinct or not persisted_")
    L.append("")

    # Survival verdict
    if snaps:
        final_pop = snaps[-1][1]
        births = snaps[-1][2]
        verdict = (
            "sustained" if final_pop > 0 and births > 0 else
            "extinct without reproduction" if final_pop == 0 else
            "no reproduction observed"
        )
        L.append(f"**Outcome:** {verdict}.")
        L.append("")

    text = "\n".join(L) + "\n"
    if args.out:
        os.makedirs(os.path.dirname(args.out) or ".", exist_ok=True)
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(text)
        print(f"wrote {args.out}")
    else:
        print(text)
    con.close()
    return 0


def db_path_missing(p: str) -> str:
    return f"database not found: {p}"


if __name__ == "__main__":
    sys.exit(main())
