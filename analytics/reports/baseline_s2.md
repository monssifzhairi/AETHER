# AETHER run report — run 1

- **DB**: `/home/user/AETHER/data/experiments/baseline_s2.db`
- **Seed**: 2
- **Status**: completed (end tick 25000)
- **Started**: 2026-12-09 15:56:21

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
| mutation_scale | 1 |
| learning_rate | 0.004 |
| maturity_age_ticks | 1200 |
| day_length_ticks | 3600 |

## Population trajectory

| metric | value |
|---|---|
| start population | 50 |
| final population | 72 |
| peak population | 72 |
| births (cum) | 311 |
| deaths (cum) | 289 |
| mean age (final) | 4306 ticks |
| mean generation (final) | 10.06 |
| max generation (final) | 15 |
| diversity (final) | 0.2586 |
| diversity peak | 0.3257 |

## Need-state phases (mean over windows)

window = 1000 ticks

| phase | hunger | thirst | energy | health | reward |
|---|---|---|---|---|---|
| early (1000-3000) | 28.2 | 38.3 | 48.2 | 89.1 | -1.255 |
| mid (4000-7000) | 29.5 | 38.1 | 45.5 | 80.2 | -0.747 |
| late (8000-11000) | 28.4 | 33.3 | 41.1 | 77.3 | -0.698 |

## Events

| kind | count |
|---|---|
| signal | 28580 |
| discovery | 1221 |
| birth | 116 |
| mate | 66 |
| death | 62 |
| attack | 10 |

## Final population — top 10 by cumulative reward

| name | gen | age | reward | updates |
|---|---|---|---|---|
| Onwen zawen | 2 | 21043 | 24.69 | 1315 |
| Aelith | 4 | 18565 | 15.86 | 1160 |
| Orzer | 6 | 13535 | 10.43 | 845 |
| Venris | 6 | 13581 | 10.37 | 848 |
| Kagael | 8 | 9986 | 8.67 | 624 |
| Tazer | 5 | 15613 | 5.41 | 975 |
| Elthy | 5 | 14119 | 4.54 | 882 |
| Talith soldel | 9 | 4586 | 3.75 | 286 |
| Lumir zavex | 12 | 5096 | 3.70 | 318 |
| Tagael orsun | 10 | 10004 | 3.49 | 625 |

Generation histogram: gen 2: 1, gen 4: 1, gen 5: 4, gen 6: 2, gen 7: 2, gen 8: 4, gen 9: 10, gen 10: 12, gen 11: 15, gen 12: 11, gen 13: 8, gen 14: 1, gen 15: 1

**Outcome:** sustained.

