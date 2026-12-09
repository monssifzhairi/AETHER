# AETHER — Architecture

AETHER is a 2D artificial-life simulator populated by autonomous humanoid organisms.
Behavior is **not scripted**: it emerges from the interaction of homeostatic needs,
perception, memory, personality, a learned neural policy, and the environment.

## 1. System overview

```
┌────────────────────────────────────────────────────────────────────────┐
│                              web/  (TypeScript, React, Next.js)        │
│  WorldCanvas · Inspector · Analytics · Timeline · Controls · Events    │
└───────────────▲───────────────────────────────▲────────────────────────┘
                │ WebSocket (JSON protocol)     │ HTTP (Next dev server
                │ /ws  same-origin              │  custom server pipes
                │                               │  upgrade → core)
┌───────────────┴───────────────────────────────┴────────────────────────┐
│                         core/  (Rust, std-only)                        │
│                                                                        │
│  server.rs ── ws.rs (RFC6455) ── protocol ── control commands          │
│      │                                                                 │
│      ▼  simulation thread                                              │
│  world.rs ── tick() ──┬─ resources.rs   (growth, day/night, events)    │
│                       ├─ organism.rs    (metabolism, lifecycle)        │
│                       ├─ perception.rs  (FOV senses → observation)     │
│                       ├─ memory.rs      (episodic/spatial/social)      │
│                       ├─ decision.rs    (goal utility → policy → act)  │
│                       ├─ learning.rs    (REINFORCE updates)            │
│                       ├─ reproduction.rs (courtship, birth, genome)    │
│                       ├─ stats.rs       (population, diversity, gens)  │
│                       └─ events.rs      (ring buffer of world events)  │
│  genes.rs (genome)   brain.rs (MLP)   rng.rs (deterministic PRNG)      │
│  persist.rs (SQLite FFI)   json.rs   config.rs                         │
└────────────────────────────────────────────────────────────────────────┘
                │
                ▼
        SQLite file (runs, snapshots, events, final populations)
                │
                ▼
        analytics/ (Python stdlib reports)
```

## 2. Repository layout

| Path | Responsibility |
|---|---|
| `docs/` | Architecture, cognition, evolution, experiments documentation |
| `core/` | Rust simulation engine, WebSocket server, persistence (Cargo package `aether-core`) |
| `web/` | Next.js frontend (TypeScript, React) |
| `analytics/` | Python research scripts reading SQLite runs |
| `scripts/` | Dev runner, experiment matrix runner, env setup |

## 3. Simulation engine

### 3.1 Determinism
- All randomness flows through a seeded `xoshiro256++` PRNG (`rng.rs`), seeded via
  SplitMix64 from a `u64` seed. Child streams are derived per subsystem so that
  adding a subsystem does not perturb unrelated draws.
- The world is a pure function of `(config, seed, tick)`; integration tests assert
  that two runs with the same seed produce identical statistics hashes.

### 3.2 Tick pipeline (fixed order, every tick)
1. `resources.step` — regrowth, day/night phase, weather events.
2. For each organism (stable id order): `metabolism` — drain needs, age, health.
3. `perception` — build observation (FOV cone, range from genome, day light).
4. `decision` — goal selection (utility over needs) → policy forward pass → action.
5. `action` — execute movement/gather/drink/rest/social actions, resolve collisions
   through a spatial hash (soft separation + world bounds).
6. `learning` — record transition, compute reward from need deltas + social outcomes,
   run REINFORCE update every `k` steps.
7. `reproduction` — energy-qualified pairs within contact distance reproduce.
8. `deaths` — removal, event logging, nutrient feedback into world.
9. `stats` — population aggregates, diversity, generation depth.

### 3.3 Space & collision
Continuous `f32` coordinates in `[0,width) × [0,height)`. A uniform spatial hash
(cell ≈ 16 units) serves neighbor queries (perception, mating, separation) and
collision separation impulses. Resource nodes are point sources with a radius;
organisms cannot leave map bounds.

### 3.4 Homeostasis (needs)
`energy, hunger, thirst, fatigue, health` are continuous values in `[0,max]`.
Drain rates derive from activity × genome metabolism genes; hunger/thirst rise
toward max (bad), energy falls when hunger/thirst starve the organism; rest
reduces fatigue; health decays under starvation and regenerates when fed/watered.
Death at `energy ≤ 0` (starvation), `health ≤ 0` (trauma/starvation), or old age.

## 4. Cognition (modular pipeline)

```
World ──▶ Perception ──▶ Memory ──▶ Goal selection ──▶ Decision ──▶ Action
              ▲            ▲            ▲               │            │
              │            │            │               ▼            │
              └────────────┴────────────┴──── Feedback / Learning ◀──┘
```

1. **Perception** (`perception.rs`): FOV cone + range (genome), light-modulated;
   returns nearby organisms (relative bearing, species-agnostic cues: size,
   motion, apparent energy), resource sightings, and ambient cues (light,
   own vitals).
2. **Memory** (`memory.rs`): episodic ring buffer with exponential decay
   (event type, salience, tick), spatial cache of resource locations with
   freshness, social tags (who attacked / who mated / who is near).
3. **Goal selection** (`decision.rs`): utility over candidate goals
   (`Eat, Drink, Rest, Explore, Approach, Flee, Court, Idle`) computed from
   need pressures × personality weights × remembered context. The selected
   goal frames the action candidates passed to the policy.
4. **Decision** (`brain.rs`): a small MLP (24→16→9, tanh) maps the
   observation+goal features to action utilities; softmax sampling with
   genome-encoded exploration temperature.
5. **Action execution** (`action.rs`): discrete action space with continuous
   parameters (turn, thrust, gather…). Effects are applied to organism and
   world; costs are paid in energy.
6. **Feedback & learning** (`learning.rs`): reward = weighted need deltas
   (food/water/rest gained, collision/attack penalties, offspring bonus).
   REINFORCE with a per-organism baseline updates policy weights online.
   **Policy weights are never inherited** — every genome starts a fresh brain,
   keeping individual learning strictly separate from genetic inheritance.

Interfaces are trait-based (`PerceptionModel`, `Policy`, `Learner`) so
alternative models can be swapped in experiments.

## 5. Genetics & evolution

- **Genome** (`genes.rs`): named scalar genes (metabolism, sensor ranges,
  locomotion, needs rates, body morphology, personality priors, plasticity,
  mutation rate, …) plus a fixed noise vector used as neutral drift material.
- **Mutation**: per-gene Gaussian perturbation, magnitude scaled by gene range
  and the genome's `mutation_rate` gene; occasional large jumps (creep).
- **Reproduction**: sexual, when two adults share contact distance, both above
  energy investment threshold, and personality/sociability gate courtship.
  Offspring genome = per-gene blend (crossover) + mutation; parents pay energy;
  generation depth = max(parent depth)+1. Learning weights are re-initialized.
- **Statistics** (`stats.rs`): population, births/deaths, mean needs, age structure,
  generation depth, **genetic diversity** = mean normalized pairwise genome
  distance over sampled pairs + per-gene variance, trait distributions.
- No claim of emergent intelligence/cooperation/language — `docs/EXPERIMENTS.md`
  defines measurable experiments to investigate those possibilities.

## 6. Communication protocol (WebSocket, JSON)

Server messages → client:
`hello`, `state` (tick, running, speed, stats, organism render+life data),
`events` (incremental), `inspect` (full organism detail incl. memory/brain meta),
`error`.

Client messages → server:
`pause`, `resume`, `speed {x}`, `step {n}`, `reset {seed?}`, `inspect {id}`,
`set_config {…partial}`, `request_events`.

`state` is broadcast at a configurable rate (default 10 Hz) independent of the
simulation tick rate; deltas keep payloads small.

## 7. Persistence (SQLite)

| Table | Contents |
|---|---|
| `runs` | run id, seed, config JSON, start/end tick, outcome |
| `snapshots` | periodic per-tick stats rows (tick, population, births, diversity, …) |
| `events` | event log (tick, type, subject, payload JSON) |
| `organisms` | final population / sampled organisms (genome JSON, depth, age) |

Access goes through a minimal, safe wrapper over the system `libsqlite3`
(`persist.rs`, FFI declarations, no third-party crates).

## 8. Engineering constraints & boundaries

- **Rust core is std-only** (sandbox has no crates.io access): WebSocket framing,
  SHA-1/base64 handshake, JSON, and SQLite bindings are implemented in-repo.
  This keeps the core dependency-free and reproducible.
- Frontend never talks to SQLite directly; the only boundary is the WS protocol.
- Python analytics only *reads* the SQLite file; never writes simulation state.
- All module boundaries documented in-module (crate-level docs) and here.
