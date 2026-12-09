# AETHER — Experiments

AETHER does not guarantee that intelligence, cooperation, language, or
civilization emerges. It provides **measurable experiments** to investigate
these possibilities. All runs are deterministic given `(config, seed)`.

## Experiment matrix

`scripts/run_experiments.sh` executes the headless core over a matrix of
configs × seeds and writes one SQLite DB per run into `data/experiments/`.

| ID | Question | Manipulation | Primary measures |
|---|---|---|---|
| E1 baseline | What does selection do by default? | default config, 10 seeds | population trajectory, diversity, mean traits |
| E2 scarcity | Does scarcity strengthen selection? | food regrowth ×0.3 | death rate, trait means, diversity collapse speed |
| E3 plasticity | Does evolvable plasticity help? | `plasticity` gene init 0.1 vs 0.9 | per-capita reward, survival, action entropy |
| E4 sociability | Does cooperation-adjacent behavior appear? | sociability init 0.9, dense resources | courtship success, approach/assist action share, offspring per capita |
| E5 memory | Does spatial memory improve foraging? | memory capacity gene ×0 vs ×2 | food gathered/tick, wasted movement, energy at death |
| E6 mutation | Mutation–drift balance | `mutation_rate` ×0.1 / ×1 / ×5 | diversity slope, adaptation (mean reward) |

## Measurement definitions
- **Intelligence proxy**: per-capita cumulative reward, food/water intake per
  1k ticks, survival time, goal-switch efficiency (reward per switch).
- **Cooperation proxy**: approach-positive action share, matings enabled by
  proximity (vs random pairing baseline), population persistence above 1 at
  resource levels where solitary foraging fails.
- **Language-like signal proxy**: emission of communicative gestures (action
  `signal`), mutual response rate (receiver changes behavior within k ticks
  of a signal vs shuffled-signal control), signal entropy/diversity.
- **Civilization proxy** (long runs): sustained population > N for > M ticks,
  resource-management behavior (depletion avoidance), generational knowledge
  proxies (stable foraging routes across generations — measured by
  spatial-resource visit correlation).

## Reproducibility
- Fixed seeds; `runs` table stores the exact config JSON.
- `core` integration test `reproducible_runs` asserts identical stats hashes
  for identical seeds across process runs.
- Python scripts in `analytics/` read the DB read-only and emit CSV +
  Markdown reports (`analytics/reports/`).
