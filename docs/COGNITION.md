# AETHER — Cognitive Architecture

Each organism runs the pipeline below every decision tick. No behavior scripts
exist anywhere in the code base; actions are chosen by the policy from
sensory input, memory, and current need state.

## Pipeline stages

### 1. Perception (`core/src/perception.rs`)
- **Vision**: cone of `vision_angle` radians, `vision_range` units (genes),
  modulated by ambient light (night narrows effective range).
- **Fields returned**: nearby organisms (relative bearing, distance, apparent
  size/energy), visible resource nodes (type, freshness), ambient cues
  (light level, own position confidence).
- Occlusion-free (open terrain); perception cost scales with number of
  candidates found through the spatial hash.

### 2. Memory (`core/src/memory.rs`)
- **Episodic**: fixed-capacity ring of `(tick, kind, salience, data)` entries
  with exponential decay; salience spikes on resource discovery, attacks,
  mating, offspring.
- **Spatial**: cache of last-seen resource locations with freshness that decays
  over time (drives foraging bias — "return to remembered bush").
- **Social**: per-neighbor tags (`antagonist`, `mate`, `offspring`) with
  sign/value that decays; feeds goal utilities (approach/flee).

### 3. Goal selection (`core/src/demand.rs` — utility layer inside decision)
Candidate goals and their base utility:

| Goal | Utility driver |
|---|---|
| Eat | hunger pressure × remembered food proximity |
| Drink | thirst pressure × remembered water proximity |
| Rest | fatigue pressure × safety (no nearby threats) |
| Explore | (1 − need pressure) × curiosity gene × novelty memory |
| Approach | sociability × social tag value |
| Flee | threat tag × aggression inverse |
| Court | energy surplus × sociability × mate proximity |
| Idle | fallback |

Personality genes (novelty, aggression, sociability, caution, persistence)
weight every term. The argmax goal shapes the candidate action set; a small
persistent-gene bonus rewards goal stickiness.

### 4. Decision (`core/src/brain.rs`, `core/src/decision.rs`)
- Feature vector (26 dims): normalized needs, personality, goal one-hot,
  light level, memory freshness summaries, nearest-neighbor cues, bias.
- **MLP** 26→16→10 (tanh), weights per organism, random-init from the
  organism's brain RNG (derived from id — deterministic, not inherited).
- Output = utilities for `{forward, turn_left, turn_right, gather, drink,
  rest, approach, flee, signal, idle}`; softmax sampling with
  genome-encoded temperature (exploration) + ε-greedy floor.

### 5. Action execution (`core/src/world.rs::apply_action`)
Discrete actions resolve against world physics: position integration,
spatial-hash separation impulses, resource gather/drink on contact, rest
state reducing fatigue drain, and **goal-parameterized motor primitives**:
`forward`/`approach` steer toward the target implied by the active goal
(visible resource → remembered resource location → social target), while
`flee` steers away from threats and `signal` broadcasts a patterned cue to
all listeners in hearing radius. Which goal is active, whether to move at
all, and which primitive to use are all chosen by the utility layer and
policy — the primitives themselves are reflexes, not behaviors. Every
action costs energy scaled by body size and metabolism genes.

### 6. Feedback & learning (`core/src/learning.rs`)
- **Reward** each step:
  `r = w_food·Δsatisfied_food + w_water·Δsatisfied_water + w_rest·Δrest
       − collision_cost − wasted_action_cost + offspring_bonus − harm_penalty`
  with need-satisfaction measured as reduction of the corresponding pressure.
- **Update**: REINFORCE(θ) with per-organism baseline
  `b ← β·b + (1−β)·G` (discounted return), advantage `A = G − b`,
  gradient of `log π(a|s)` backpropagated through the MLP, scaled by the
  genome's `plasticity` gene. Applied every `k=16` steps from a transition
  buffer; weights clamped for stability.
- **Separation from genetics**: policy weights live in `Organism.brain`, are
  initialized fresh at birth, and are dropped at death. Inheritance carries
  only `Genome`. Learning rate/exploration *priors* are genes (evolvable
  plasticity), but learned weights are not.

## Measurement
Per-organism cumulative reward, baseline, action entropy, and goal occupancy
are tracked and exportable (`inspect` command + `organisms` table), enabling
learning-curve analysis in `analytics/`.
