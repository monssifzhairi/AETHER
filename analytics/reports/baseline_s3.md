# AETHER run report — run 1

- **DB**: `/home/user/AETHER/data/experiments/baseline_s3.db`
- **Seed**: 3
- **Status**: completed (end tick 25000)
- **Started**: 2026-12-09 15:57:06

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
| final population | 56 |
| peak population | 69 |
| births (cum) | 302 |
| deaths (cum) | 296 |
| mean age (final) | 4052 ticks |
| mean generation (final) | 10.14 |
| max generation (final) | 14 |
| diversity (final) | 0.2853 |
| diversity peak | 0.3196 |

## Need-state phases (mean over windows)

window = 1000 ticks

| phase | hunger | thirst | energy | health | reward |
|---|---|---|---|---|---|
| early (1000-3000) | 29.8 | 37.7 | 46.9 | 87.4 | -1.245 |
| mid (4000-7000) | 30.2 | 35.7 | 38.6 | 80.5 | -1.106 |
| late (8000-11000) | 28.9 | 35.5 | 43.0 | 79.7 | 0.156 |

## Events

| kind | count |
|---|---|
| signal | 29106 |
| discovery | 720 |
| birth | 105 |
| death | 62 |
| mate | 55 |
| attack | 5 |

## Final population — top 10 by cumulative reward

| name | gen | age | reward | updates |
|---|---|---|---|---|
| Orsun | 3 | 21170 | 21.64 | 1323 |
| Venlith | 6 | 13278 | 12.44 | 829 |
| Neros | 1 | 15674 | 5.83 | 979 |
| Soldra | 7 | 9879 | 5.02 | 617 |
| Kazer | 5 | 16177 | 3.86 | 1011 |
| Nethen nelith | 7 | 13141 | 3.73 | 821 |
| Orlith | 9 | 2089 | 3.27 | 130 |
| Nothen nethy | 10 | 4790 | 2.46 | 299 |
| Zathen ragael | 7 | 7235 | 2.34 | 452 |
| Mivex | 3 | 6686 | 1.98 | 417 |

Generation histogram: gen 1: 1, gen 2: 2, gen 3: 3, gen 4: 1, gen 5: 1, gen 6: 1, gen 7: 4, gen 8: 1, gen 9: 2, gen 10: 5, gen 11: 6, gen 12: 13, gen 13: 11, gen 14: 5

**Outcome:** sustained.

