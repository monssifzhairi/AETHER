# AETHER — Genetics & Evolution

## Genome (`core/src/genes.rs`)

A genome is a fixed set of **named scalar genes** (each normalized to `[0,1]`
internally, mapped to physical ranges on use) plus a neutral **noise vector**
(`[f32; 16]`) that exists to measure drift and provide crossover material.

| Gene group | Genes | Effect |
|---|---|---|
| Metabolism | `metabolism`, `starvation_tolerance` | energy drain efficiency, health loss under hunger |
| Sensors | `vision_range`, `vision_angle`, `memory_capacity` | perception reach/width, episodic slots |
| Locomotion | `base_speed`, `body_size` | movement, collision radius, energy cost |
| Needs rates | `hunger_rate`, `thirst_rate`, `fatigue_rate` | homeostatic pressure slopes |
| Morphology | `limb_proportion`, `pigmentation`, `build` | humanoid rendering + body cost |
| Personality | `curiosity`, `aggression`, `sociability`, `caution`, `persistence` | goal utilities, courtship/flee gating |
| Reproduction | `offspring_investment`, `maturity_age` | birth energy cost, age at maturity |
| Learning priors | `plasticity`, `exploration` | REINFORCE step size, softmax temperature |
| Mutation | `mutation_rate` | how strongly this genome mutates in offspring |

## Variation operators
- **Mutation** (`genes::mutate`): for each gene, with probability
  `mutation_rate·0.35` apply `g += N(0, 1) · range_scale`, clamp to `[0,1]`.
  With small probability `0.05·mutation_rate` a larger "creep" of `±0.15` is
  applied. Noise vector entries perturbed with probability 0.25.
- **Crossover** (`genes::crossover`): uniform blend — each gene drawn from
  parent A or parent B with p=0.5; a 10% chance blends `(a+b)/2` instead.

## Inheritance & lifecycle
1. Two mature adults (age ≥ `maturity_age·MATURE_AGE_MAX`) with energy above
   `OFFSPRING_COST` within contact distance attempt courtship; probability
   gated by `sociability` and social memory (prior antagonism lowers it).
2. Success → child genome = crossover + mutation; energy paid by both parents
   proportional to `offspring_investment`.
3. Child spawns at parental midpoint, generation depth `max(p1,p2)+1`,
   fresh brain weights, parents' social memory tags partially transferred
   (kin recognition).
4. Death (starvation, trauma, old age) → event, corpse nutrients returned to
   nearest resource node (closed-ish nutrient cycle).

## Population statistics & diversity (`core/src/stats.rs`)
- `population`, `births`, `deaths`, `mean_age`, `mean_generation`
- `diversity`: mean normalized L1 distance between sampled genome pairs
  (≤ 256 pairs/tick) — 0 = clone, 1 = maximally distinct
- `gene_variance`: per-gene variance across population (detects selection
  sweeps / drift)
- `mean_traits`: means of key phenotype genes (speed, vision, plasticity …)
- Generation timeline: births per generation, deepest lineage alive

Evolution is **observed, not guaranteed**: selection arises only from differential
survival/reproduction under resource limits. `docs/EXPERIMENTS.md` defines how
to measure whether intelligence, cooperation, or language-like signals emerge.
