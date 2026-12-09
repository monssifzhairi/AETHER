# AETHER — Humanoid Artificial Life Simulator

AETHER is a 2D virtual ecosystem populated by **autonomous humanoid digital
organisms**. Organisms have identities, bodies, homeostatic needs (energy,
hunger, thirst, rest), sensory perception, individual memory, personality
parameters, an independent decision-making system, a genetic genome, online
learning, and reproduction with inheritance.

**No behavior is scripted.** Actions emerge from the interaction of needs,
perception, memory, personality, a learned neural policy, and the
environment. Intelligence, cooperation, language, and civilization are *not*
guaranteed — `docs/EXPERIMENTS.md` defines measurable experiments to
investigate them.

```
┌──────────────────────────────────────────────────────────────────────┐
│ web/  TypeScript · React · Next.js                                   │
│  live 2D world · inspector · analytics · generation timeline ·       │
│  speed controls · pause/resume · event history · experiment config   │
└───────────────▲──────────────────────────────────────────────────────┘
                │ WebSocket (JSON) — same-origin /ws, proxied by the    │
                │ Next custom server to the Rust core                   │
┌───────────────┴──────────────────────────────────────────────────────┐
│ core/  Rust (std-only, zero external crates)                          │
│  deterministic tick engine · spatial hash · FOV perception ·          │
│  episodic/spatial/social memory · utility goal selection ·            │
│  MLP policy (26→16→10) · REINFORCE learning · genome/mutation/        │
│  crossover · courtship & inheritance · population statistics ·        │
│  RFC6455 WebSocket server · SQLite persistence (system libsqlite3)    │
└──────────────────────────────────────────────────────────────────────┘
                │
                ▼  runs/snapshots/events/organisms
        SQLite  ──►  analytics/ (Python stdlib reports)
```

## Repository layout

| Path | What |
|---|---|
| `docs/ARCHITECTURE.md` | System boundaries, tick pipeline, protocol, persistence schema |
| `docs/COGNITION.md` | Perception → memory → goals → decision → action → learning |
| `docs/EVOLUTION.md` | Genome, operators, inheritance, diversity metrics |
| `docs/EXPERIMENTS.md` | Measurable experiments (E1–E6) and their definitions |
| `core/` | Rust simulation engine + WS server + SQLite persistence |
| `web/` | Next.js frontend (TypeScript, React) |
| `analytics/` | Python read-only reports over run databases |
| `scripts/` | dev runner, experiment matrix, env setup, WS e2e test |

## Quick start

Prerequisites: Rust toolchain on `PATH` (this sandbox: `source scripts/env.sh`,
toolchain at `/opt/rust`), Node 22+, Python 3.11+ (stdlib only).

```bash
# 1. run the whole stack (core on :9100, web on :3000)
./scripts/dev.sh

# 2. open http://localhost:3000
```

Headless (deterministic, no server):

```bash
cd core && cargo run --release -- --headless --ticks 30000 --seed 42 --db ../data/demo.db
python3 ../analytics/run_report.py ../data/demo.db
```

Experiments:

```bash
./scripts/run_experiments.sh quick    # 6 runs × 25k ticks + reports
./scripts/run_experiments.sh full     # 18 runs × 60k ticks (E1–E6)
python3 analytics/compare_runs.py data/experiments/*.db
```

Tests:

```bash
source scripts/env.sh
cd core && cargo test --release          # 79 unit + integration tests
# end-to-end protocol test (core must be running on :9101):
core/target/release/aether-core --port 9101 --no-persist &
node scripts/ws_e2e_test.mjs --port 9101
```

## Interface

- **World canvas** — animated humanoids (gait, build, pigmentation, energy
  ring, health bar), food/water resources, day/night tint. Click to select,
  drag to pan, scroll to zoom.
- **Controls** — pause/resume, single/100-step, speed 0.25–16×, reset with
  seed (fully deterministic).
- **Inspector** — vitals, goal & action, genome (24 named genes), memory
  (episodes, spatial freshness, social tags), learning (reward, baseline,
  policy updates, brain norm).
- **Analytics** — population/birth/death timeline, genetic diversity,
  energy & reward curves, generations, goal occupancy, action distribution,
  per-gene variance.
- **Events** — live filtered history (births, deaths, discoveries, matings,
  attacks, signals).
- **Config** — experiment presets (scarcity, mutation, plasticity,
  sociability, learning rate) + raw JSON configuration with validation.

## Design guarantees

- **Determinism** — every run is a pure function of `(config, seed)`;
  `reproducible_runs` proves bit-identical trajectories (positions, vitals,
  genomes, learned weights, stats).
- **Learning ≠ inheritance** — policy weights are created fresh at birth and
  dropped at death; only the genome is inherited.
- **No crates.io dependency** — the Rust core is std-only (sandbox network
  policy): WebSocket framing, SHA-1/base64 handshake, JSON, and the SQLite
  FFI layer are implemented in-repo.
- **Measured, not assumed** — emergence claims are left to the experiment
  suite; reports are generated from persisted runs only.

## Engine facts (from the verification suite)

- ~400–600 ticks/s single-threaded at ~70 organisms (30 tps realtime = >10×
  headroom for the interactive server).
- Populations sustain across seeds with hundreds of births/deaths, generation
  depth >15 within 30k ticks, genetic diversity ≈ 0.25–0.31.
- 79 automated tests (unit + integration) + a 13-check WS end-to-end test.
