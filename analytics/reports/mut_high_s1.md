# AETHER run report — run 1

- **DB**: `/home/user/AETHER/data/experiments/mut_high_s1.db`
- **Seed**: 1
- **Status**: completed (end tick 25000)
- **Started**: 2026-12-09 15:59:02

## Configuration (key values)

| key | value |
|---|---|
| initial_population | 50 |
| food_nodes | 26 |
| water_nodes | 12 |
| food_regrowth | 0.7 |
| water_regrowth | 1.2 |
| hunger_rate | 0.042 |
| thirst_rate | 0.052 |
| mutation_scale | 5 |
| learning_rate | 0.004 |
| maturity_age_ticks | 1200 |
| day_length_ticks | 3600 |

## Population trajectory

| metric | value |
|---|---|
| start population | 50 |
| final population | 65 |
| peak population | 72 |
| births (cum) | 282 |
| deaths (cum) | 267 |
| mean age (final) | 4257 ticks |
| mean generation (final) | 9.98 |
| max generation (final) | 15 |
| diversity (final) | 0.3121 |
| diversity peak | 0.3549 |

## Need-state phases (mean over windows)

window = 1000 ticks

| phase | hunger | thirst | energy | health | reward |
|---|---|---|---|---|---|
| early (1000-3000) | 32.5 | 38.9 | 45.1 | 86.4 | -1.571 |
| mid (4000-7000) | 28.3 | 34.2 | 40.5 | 82.8 | -0.720 |
| late (8000-11000) | 27.7 | 32.6 | 41.8 | 85.6 | -0.105 |

## Events

| kind | count |
|---|---|
| signal | 28507 |
| discovery | 1285 |
| birth | 124 |
| mate | 74 |
| death | 61 |
| attack | 8 |

## Final population — top 10 by cumulative reward

| name | gen | age | reward | updates |
|---|---|---|---|---|
| Ondel | 5 | 17620 | 24.97 | 1101 |
| Onmir | 2 | 19594 | 18.61 | 1224 |
| Kathen nosun | 5 | 8732 | 10.08 | 545 |
| Micor | 4 | 15565 | 9.36 | 972 |
| Nozer | 6 | 14558 | 5.78 | 909 |
| Nothen | 9 | 3654 | 3.89 | 228 |
| Aevex nomon | 11 | 4461 | 3.65 | 278 |
| Tamir ludra | 5 | 12922 | 3.24 | 807 |
| Tasun | 2 | 12888 | 2.94 | 805 |
| Venmir | 14 | 3834 | 2.15 | 239 |

Generation histogram: gen 2: 3, gen 4: 2, gen 5: 5, gen 6: 3, gen 7: 1, gen 8: 3, gen 9: 3, gen 10: 11, gen 11: 10, gen 12: 10, gen 13: 5, gen 14: 6, gen 15: 3

**Outcome:** sustained.

