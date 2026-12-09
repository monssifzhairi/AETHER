#!/usr/bin/env python3
"""Compare multiple AETHER runs across one or more SQLite databases.

Usage:
    python3 analytics/compare_runs.py data/experiments/*.db --csv out.csv

Emits a table (CSV if --csv, else Markdown) with one row per run:
seed, config highlights, final population, births, max generation,
diversity, mean reward. Read-only, stdlib only.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import sqlite3
import sys

HIGHLIGHTS = [
    "initial_population",
    "food_regrowth",
    "mutation_scale",
    "learning_rate",
    "gene_init",
]


def load_run(db: str, run_id: int) -> dict:
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    cur = con.cursor()
    row = cur.execute(
        "SELECT seed, config_json, status, end_tick FROM runs WHERE id=?", (run_id,)
    ).fetchone()
    if not row:
        con.close()
        return {}
    seed, config_json, status, end_tick = row
    try:
        cfg = json.loads(config_json)
    except json.JSONDecodeError:
        cfg = {}
    snap = cur.execute(
        "SELECT population, births, deaths, diversity, mean_reward, max_generation "
        "FROM snapshots WHERE run_id=? ORDER BY tick DESC LIMIT 1",
        (run_id,),
    ).fetchone()
    peak = cur.execute(
        "SELECT MAX(population), MAX(diversity) FROM snapshots WHERE run_id=?",
        (run_id,),
    ).fetchone()
    org_n = cur.execute(
        "SELECT COUNT(*) FROM organisms WHERE run_id=?", (run_id,)
    ).fetchone()[0]
    con.close()

    out = {
        "db": os.path.basename(db),
        "run": run_id,
        "seed": seed,
        "status": status,
        "end_tick": end_tick,
        "final_pop": snap[0] if snap else None,
        "births": snap[1] if snap else None,
        "deaths": snap[2] if snap else None,
        "final_diversity": round(snap[3], 4) if snap else None,
        "mean_reward": round(snap[4], 3) if snap else None,
        "max_gen": snap[5] if snap else None,
        "peak_pop": peak[0] if peak else None,
        "peak_diversity": round(peak[1], 4) if peak else None,
        "persisted_orgs": org_n,
    }
    for h in HIGHLIGHTS:
        out[h] = cfg.get(h)
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description="Compare AETHER runs")
    ap.add_argument("dbs", nargs="+", help="SQLite databases")
    ap.add_argument("--csv", help="write CSV to this path")
    args = ap.parse_args()

    rows: list[dict] = []
    for db in args.dbs:
        if not os.path.exists(db):
            print(f"skip missing {db}", file=sys.stderr)
            continue
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        ids = [r[0] for r in con.execute("SELECT id FROM runs ORDER BY id")]
        con.close()
        for rid in ids:
            info = load_run(db, rid)
            if info:
                rows.append(info)

    if not rows:
        print("no runs found", file=sys.stderr)
        return 1

    cols = [
        "db", "run", "seed", "status", "end_tick", "final_pop", "peak_pop",
        "births", "deaths", "max_gen", "final_diversity", "peak_diversity",
        "mean_reward", "food_regrowth", "mutation_scale", "learning_rate",
        "gene_init",
    ]

    if args.csv:
        os.makedirs(os.path.dirname(args.csv) or ".", exist_ok=True)
        with open(args.csv, "w", newline="", encoding="utf-8") as f:
            w = csv.DictWriter(f, fieldnames=cols, extrasaction="ignore")
            w.writeheader()
            for r in rows:
                w.writerow(r)
        print(f"wrote {args.csv} ({len(rows)} runs)")
    else:
        # markdown
        print("| " + " | ".join(cols) + " |")
        print("|" + "|".join("---" for _ in cols) + "|")
        for r in rows:
            print("| " + " | ".join(str(r.get(c, "")) for c in cols) + " |")
    return 0


if __name__ == "__main__":
    sys.exit(main())
