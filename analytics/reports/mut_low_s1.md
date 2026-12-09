# AETHER run report — run 1

- **DB**: `/home/user/AETHER/data/experiments/mut_low_s1.db`
- **Seed**: 1
- **Status**: completed (end tick 25000)
- **Started**: 2026-12-09 15:58:20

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
| mutation_scale | 0.1 |
| learning_rate | 0.004 |
| maturity_age_ticks | 1200 |
| day_length_ticks | 3600 |

## Population trajectory

| metric | value |
|---|---|
| start population | 50 |
| final population | 62 |
| peak population | 65 |
| births (cum) | 281 |
| deaths (cum) | 269 |
| mean age (final) | 3388 ticks |
| mean generation (final) | 10.50 |
| max generation (final) | 17 |
| diversity (final) | 0.2578 |
| diversity peak | 0.3205 |

## Need-state phases (mean over windows)

window = 1000 ticks

| phase | hunger | thirst | energy | health | reward |
|---|---|---|---|---|---|
| early (1000-3000) | 31.4 | 38.3 | 45.9 | 87.2 | -1.376 |
| mid (4000-7000) | 30.2 | 33.1 | 41.9 | 83.5 | -0.600 |
| late (8000-11000) | 32.3 | 34.6 | 39.9 | 80.6 | -0.341 |

## Events

| kind | count |
|---|---|
| signal | 28422 |
| discovery | 1415 |
| birth | 110 |
| mate | 60 |
| death | 51 |
| attack | 1 |

## Final population — top 10 by cumulative reward

| name | gen | age | reward | updates |
|---|---|---|---|---|
| Ramir | 2 | 16559 | 21.23 | 1034 |
| Irsun | 8 | 11290 | 10.26 | 705 |
| Racor | 3 | 12198 | 8.52 | 762 |
| Aevex aesun | 4 | 7473 | 7.57 | 467 |
| Nelith | 4 | 9275 | 7.20 | 579 |
| Vengael irsun | 10 | 7967 | 5.27 | 497 |
| Shathen | 14 | 3973 | 4.78 | 248 |
| Eldra | 7 | 12520 | 3.09 | 782 |
| Irros | 12 | 2307 | 2.59 | 144 |
| Tazer radel | 11 | 6471 | 1.92 | 404 |

Generation histogram: gen 2: 2, gen 3: 2, gen 4: 3, gen 5: 3, gen 6: 3, gen 7: 3, gen 8: 4, gen 9: 1, gen 10: 3, gen 11: 7, gen 12: 7, gen 13: 9, gen 14: 5, gen 15: 5, gen 16: 4, gen 17: 1

**Outcome:** sustained.

