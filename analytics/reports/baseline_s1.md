# AETHER run report — run 1

- **DB**: `/home/user/AETHER/data/experiments/baseline_s1.db`
- **Seed**: 1
- **Status**: completed (end tick 25000)
- **Started**: 2026-12-09 15:55:38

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
| final population | 75 |
| peak population | 78 |
| births (cum) | 323 |
| deaths (cum) | 298 |
| mean age (final) | 3858 ticks |
| mean generation (final) | 10.36 |
| max generation (final) | 15 |
| diversity (final) | 0.2783 |
| diversity peak | 0.3215 |

## Need-state phases (mean over windows)

window = 1000 ticks

| phase | hunger | thirst | energy | health | reward |
|---|---|---|---|---|---|
| early (1000-3000) | 31.5 | 39.5 | 46.9 | 87.5 | -1.340 |
| mid (4000-7000) | 30.7 | 34.0 | 42.4 | 80.6 | -0.676 |
| late (8000-11000) | 31.8 | 35.8 | 43.7 | 80.9 | 0.041 |

## Events

| kind | count |
|---|---|
| signal | 28353 |
| discovery | 1446 |
| birth | 118 |
| death | 68 |
| mate | 68 |
| attack | 6 |

## Final population — top 10 by cumulative reward

| name | gen | age | reward | updates |
|---|---|---|---|---|
| Elthy | 4 | 15551 | 12.21 | 971 |
| Aethy | 7 | 11828 | 11.88 | 739 |
| Shazer mivex | 6 | 8063 | 9.86 | 503 |
| Soldel tadra | 6 | 7694 | 9.60 | 480 |
| Irthen orcor | 8 | 11666 | 9.18 | 729 |
| Tamir venzer | 7 | 11718 | 8.28 | 732 |
| Ravex | 7 | 14397 | 5.57 | 899 |
| Taros onmir | 9 | 6063 | 4.97 | 378 |
| Solmir | 7 | 7409 | 4.86 | 463 |
| Kacor | 5 | 14727 | 4.64 | 920 |

Generation histogram: gen 4: 1, gen 5: 1, gen 6: 3, gen 7: 6, gen 8: 7, gen 9: 10, gen 10: 10, gen 11: 11, gen 12: 9, gen 13: 9, gen 14: 4, gen 15: 4

**Outcome:** sustained.

