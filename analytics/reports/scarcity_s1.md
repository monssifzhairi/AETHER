# AETHER run report — run 1

- **DB**: `/home/user/AETHER/data/experiments/scarcity_s1.db`
- **Seed**: 1
- **Status**: completed (end tick 25000)
- **Started**: 2026-12-09 15:57:48

## Configuration (key values)

| key | value |
|---|---|
| initial_population | 50 |
| food_nodes | 26 |
| water_nodes | 12 |
| food_regrowth | 0.21 |
| water_regrowth | 0.5 |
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
| final population | 17 |
| peak population | 52 |
| births (cum) | 64 |
| deaths (cum) | 97 |
| mean age (final) | 5607 ticks |
| mean generation (final) | 6.76 |
| max generation (final) | 10 |
| diversity (final) | 0.2502 |
| diversity peak | 0.3212 |

## Need-state phases (mean over windows)

window = 1000 ticks

| phase | hunger | thirst | energy | health | reward |
|---|---|---|---|---|---|
| early (1000-3000) | 38.1 | 46.5 | 37.6 | 78.2 | -2.446 |
| mid (4000-7000) | 29.2 | 26.7 | 46.6 | 81.9 | -0.852 |
| late (8000-11000) | 24.5 | 26.1 | 56.1 | 79.6 | 0.368 |

## Events

| kind | count |
|---|---|
| signal | 28109 |
| discovery | 1758 |
| birth | 91 |
| death | 57 |
| mate | 41 |
| attack | 3 |

## Final population — top 10 by cumulative reward

| name | gen | age | reward | updates |
|---|---|---|---|---|
| Eldel | 6 | 8418 | 6.76 | 526 |
| Orzer | 3 | 12792 | 5.23 | 799 |
| Raphan onsun | 6 | 4056 | 2.16 | 253 |
| Zavex | 4 | 4260 | 2.05 | 266 |
| Shasun karos | 7 | 5762 | 1.50 | 360 |
| Luvex | 3 | 20877 | 1.45 | 1304 |
| Rawen | 3 | 9879 | 0.86 | 617 |
| Ellith | 10 | 1673 | 0.31 | 104 |
| Raros ormir | 9 | 1780 | 0.23 | 111 |
| Radel orphan | 5 | 2959 | -0.52 | 184 |

Generation histogram: gen 3: 3, gen 4: 1, gen 5: 1, gen 6: 2, gen 7: 2, gen 8: 3, gen 9: 3, gen 10: 2

**Outcome:** sustained.

