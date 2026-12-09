//! Organism: identity, humanoid body, homeostatic needs, lifecycle.
//!
//! Needs are continuous pressures in `[0,100]`:
//! `hunger`/`thirst`/`fatigue` rise with activity (bad when high),
//! `energy` falls under cost (bad when low), `health` falls under
//! starvation/trauma. Death causes: starvation, trauma, old age.

use crate::brain::Brain;
use crate::config::SimConfig;
use crate::genes::Genome;
use crate::learning::Learner;
use crate::memory::Memory;
use crate::rng::Rng;
use crate::decision::Goal;
use crate::action::Action;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vitals {
    pub energy: f32,
    pub hunger: f32,
    pub thirst: f32,
    pub fatigue: f32,
    pub health: f32,
}

impl Vitals {
    pub fn new() -> Vitals {
        Vitals {
            energy: 75.0,
            hunger: 25.0,
            thirst: 25.0,
            fatigue: 10.0,
            health: 100.0,
        }
    }

    /// Satisfaction proxies in [0,1] (higher = better).
    pub fn food_satisfaction(&self) -> f32 {
        1.0 - self.hunger / 100.0
    }
    pub fn water_satisfaction(&self) -> f32 {
        1.0 - self.thirst / 100.0
    }
    pub fn rest_satisfaction(&self) -> f32 {
        1.0 - self.fatigue / 100.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Overall humanoid scale (head-to-toe units).
    pub height: f32,
    /// Width multiplier.
    pub build: f32,
    /// Limb length multiplier.
    pub limbs: f32,
    /// Skin/overall hue parameter in [0,1] (client maps to color).
    pub pigmentation: f32,
    /// Collision radius in world units.
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathCause {
    Starvation,
    Dehydration,
    Trauma,
    OldAge,
}

impl DeathCause {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeathCause::Starvation => "starvation",
            DeathCause::Dehydration => "dehydration",
            DeathCause::Trauma => "trauma",
            DeathCause::OldAge => "old_age",
        }
    }
}

const NAME_A: [&str; 16] = [
    "ae", "ka", "sol", "mi", "ra", "ta", "ven", "no", "lu", "sha", "on", "ir", "el", "za", "or",
    "ne",
];
const NAME_B: [&str; 16] = [
    "then", "ris", "mon", "dra", "lith", "vex", "cor", "mir", "sun", "del", "phan", "ros", "gael",
    "thy", "wen", "zer",
];

pub fn generate_name(rng: &mut Rng) -> String {
    let a = NAME_A[rng.below(NAME_A.len())];
    let b = NAME_B[rng.below(NAME_B.len())];
    let mut name = String::with_capacity(a.len() + b.len() + 1);
    name.push_str(a);
    name.push_str(b);
    if rng.chance(0.35) {
        name.push(' ');
        let c = NAME_A[rng.below(NAME_A.len())];
        let d = NAME_B[rng.below(NAME_B.len())];
        name.push_str(c);
        name.push_str(d);
    }
    // Capitalize
    let mut chars = name.chars();
    if let Some(first) = chars.next() {
        name = first.to_uppercase().collect::<String>() + chars.as_str();
    }
    name
}

#[derive(Clone, Debug)]
pub struct Organism {
    pub id: u64,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub heading: f32,
    pub gait: f32,
    pub moving: bool,
    pub resting: bool,
    pub birth_tick: u64,
    pub generation: u32,
    pub parents: [u64; 2],

    pub genome: Genome,
    pub body: Body,
    pub vitals: Vitals,
    pub brain: Brain,
    pub memory: Memory,
    pub learner: Learner,

    pub goal: Goal,
    pub last_action: Action,
    pub target_org: Option<u64>,
    pub damage_cooldown: u32,
    /// B3: set once the maturity event has been emitted (no duplicates).
    pub maturity_announced: bool,
    /// B8: tick of the last logged signal event (telemetry cooldown).
    pub last_signal_event: Option<u64>,
    pub signal_pattern: f32,
    /// Set when metabolism kills this organism this tick (read by world.step).
    pub death_cause: Option<DeathCause>,

    /// Per-organism randomness (exploration, courtship rolls); derived from id.
    pub rng: Rng,
}

impl Organism {
    pub fn new(
        id: u64,
        x: f32,
        y: f32,
        tick: u64,
        generation: u32,
        parents: [u64; 2],
        genome: Genome,
        world_rng: &Rng,
    ) -> Organism {
        let mut rng = world_rng.fork_tagged(id);
        let name = generate_name(&mut rng);
        let brain_rng_tag = id ^ 0x9E37_79B9;
        let mut brain_rng = world_rng.fork_tagged(brain_rng_tag);
        let brain = Brain::random_init(&mut brain_rng);
        let memory = Memory::new(genome.memory_capacity());
        let learner = Learner::new();
        let heading = rng.range_f32(0.0, std::f32::consts::TAU);
        let signal_pattern = genome.noise[0];
        let body_height = 0.9 + genome.body_size() * 0.5;
        let body_build = 0.8 + genome.build() * 0.6;
        let body_limbs = genome.limb_proportion();
        let body_pig = genome.pigmentation();
        let body_radius = 5.0 + genome.body_size() * 4.0;
        Organism {
            id,
            name,
            x,
            y,
            heading,
            gait: rng.range_f32(0.0, std::f32::consts::TAU),
            moving: false,
            resting: false,
            birth_tick: tick,
            generation,
            parents,
            genome,
            body: Body {
                height: body_height,
                build: body_build,
                limbs: body_limbs,
                pigmentation: body_pig,
                radius: body_radius,
            },
            vitals: Vitals::new(),
            brain,
            memory,
            learner,
            goal: Goal::Idle,
            last_action: Action::Idle,
            target_org: None,
            damage_cooldown: 0,
            maturity_announced: false,
            last_signal_event: None,
            signal_pattern,
            death_cause: None,
            rng,
        }
    }

    #[inline]
    pub fn age(&self, tick: u64) -> u64 {
        tick.saturating_sub(self.birth_tick)
    }

    pub fn mature(&self, cfg: &SimConfig, tick: u64) -> bool {
        self.age(tick) as f32
            >= cfg.maturity_age_ticks as f32 * self.genome.maturity_age_frac()
    }

    /// Homeostasis for one tick. Returns a death cause if the organism dies.
    ///
    /// `activity` = 1.0 baseline, higher while moving, < 1 while resting.
    pub fn metabolize(&mut self, cfg: &SimConfig, tick: u64, activity: f32) -> Option<DeathCause> {
        if self.age(tick) >= cfg.max_age_ticks {
            return Some(DeathCause::OldAge);
        }
        let v = &mut self.vitals;
        let g = &self.genome;

        let hunger_rate =
            cfg.hunger_rate * g.hunger_rate_mul() * activity;
        let thirst_rate =
            cfg.thirst_rate * g.thirst_rate_mul() * activity;
        let fatigue_rate =
            cfg.fatigue_rate * g.fatigue_rate_mul() * if self.moving { 1.6 } else { 1.0 };

        v.hunger = (v.hunger + hunger_rate).min(100.0);
        v.thirst = (v.thirst + thirst_rate).min(100.0);

        if self.resting {
            v.fatigue = (v.fatigue - 0.45).max(0.0);
        } else {
            v.fatigue = (v.fatigue + fatigue_rate).min(100.0);
        }

        let cost = cfg.baseline_energy_cost * activity / g.metabolism();
        v.energy = (v.energy - cost).max(0.0);

        // Secondary pressures: starving drains health.
        let starve_tol = g.starvation_tolerance();
        if v.hunger > 70.0 {
            let sev = (v.hunger - 70.0) / 30.0;
            v.health -= cfg.starvation_health_loss * sev * (1.2 - starve_tol);
        }
        if v.thirst > 70.0 {
            let sev = (v.thirst - 70.0) / 30.0;
            v.health -= cfg.starvation_health_loss * sev * (1.3 - starve_tol * 0.8);
        }
        if v.energy <= 0.0 {
            v.health -= cfg.starvation_health_loss * 0.5;
        }
        // Recovery when well-fed.
        if v.hunger < 30.0 && v.thirst < 30.0 && v.energy > 40.0 && v.health < 100.0 {
            v.health += cfg.health_regen;
        }

        v.energy = v.energy.clamp(0.0, 100.0);
        v.hunger = v.hunger.clamp(0.0, 100.0);
        v.thirst = v.thirst.clamp(0.0, 100.0);
        v.fatigue = v.fatigue.clamp(0.0, 100.0);
        v.health = v.health.clamp(0.0, 100.0);

        if v.health <= 0.0 {
            // B4 fix: classify by the binding lethal pressure. Thirst at or
            // above hunger (both >= 85) is dehydration; otherwise hunger>=85
            // or exhaustion (energy<=0) remains starvation; injury-only
            // health loss remains trauma. Note: energy<=0 with sub-lethal
            // hunger/thirst still reports starvation (known limitation).
            if v.thirst >= 85.0 && v.thirst >= v.hunger {
                return Some(DeathCause::Dehydration);
            }
            if v.hunger >= 85.0 || v.energy <= 0.0 {
                return Some(DeathCause::Starvation);
            }
            return Some(DeathCause::Trauma);
        }
        None
    }

    /// Apply external damage (collisions / aggression). Returns true if it killed.
    pub fn injure(&mut self, amount: f32) -> bool {
        self.vitals.health = (self.vitals.health - amount).max(0.0);
        self.vitals.health <= 0.0
    }

    /// Temperature of exploration: genome exploration + fatigue damping.
    pub fn temperature(&self) -> f32 {
        0.35 + self.genome.exploration() * 1.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::genes::Genome;

    fn make(tick: u64) -> Organism {
        let rng = Rng::new(1);
        let genome = Genome::random(&mut { rng.fork_tagged(9) });
        Organism::new(1, 10.0, 10.0, tick, 0, [0, 0], genome, &rng)
    }

    #[test]
    fn metabolism_drives_needs() {
        let cfg = SimConfig::default();
        let mut o = make(0);
        let h0 = o.vitals.hunger;
        let e0 = o.vitals.energy;
        for _ in 0..100 {
            o.metabolize(&cfg, 1, 1.0);
        }
        assert!(o.vitals.hunger > h0);
        assert!(o.vitals.energy < e0);
    }

    #[test]
    fn starvation_eventually_kills() {
        let cfg = SimConfig::default();
        let mut o = make(0);
        let mut cause = None;
        for t in 1..200_000 {
            cause = o.metabolize(&cfg, t, 1.0);
            if cause.is_some() {
                break;
            }
            // never eat/drink
            o.vitals.hunger = 100.0;
            o.vitals.thirst = 100.0;
        }
        assert!(cause.is_some(), "organism should die without food/water");
    }

    #[test]
    fn old_age_death() {
        let cfg = SimConfig::default();
        let mut o = make(0);
        let cause = o.metabolize(&cfg, cfg.max_age_ticks + 1, 0.5);
        assert_eq!(cause, Some(DeathCause::OldAge));
    }

    #[test]
    fn maturity_gate() {
        let cfg = SimConfig::default();
        let o = make(0);
        assert!(!o.mature(&cfg, 10));
        assert!(o.mature(&cfg, cfg.maturity_age_ticks * 2));
    }

    #[test]
    fn name_generated() {
        let rng = Rng::new(3);
        let genome = Genome::random(&mut { rng.fork_tagged(5) });
        let o = Organism::new(5, 0.0, 0.0, 0, 0, [0, 0], genome, &rng);
        assert!(!o.name.is_empty());
        let first = o.name.chars().next().unwrap();
        assert!(first.is_uppercase());
    }

    #[test]
    fn rest_reduces_fatigue() {
        let cfg = SimConfig::default();
        let mut o = make(0);
        o.vitals.fatigue = 80.0;
        o.resting = true;
        o.moving = false;
        for t in 1..100 {
            o.metabolize(&cfg, t, 0.6);
        }
        assert!(o.vitals.fatigue < 80.0);
    }
}

#[cfg(test)]
mod b4_death_cause_tests {
    use super::*;

    fn org_with(hunger: f32, thirst: f32, energy: f32, health: f32) -> Organism {
        let mut o = Organism::new(
            1,
            10.0,
            10.0,
            0,
            0,
            [0, 0],
            Genome::random(&mut Rng::new(1)),
            &mut Rng::new(2),
        );
        o.vitals.hunger = hunger;
        o.vitals.thirst = thirst;
        o.vitals.energy = energy;
        o.vitals.health = health;
        o
    }

    #[test]
    fn dehydration_is_not_starvation() {
        // Lethal thirst with moderate hunger -> Dehydration (B4 regression).
        let mut o = org_with(50.0, 95.0, 60.0, 0.01);
        let cfg = SimConfig::default();
        assert_eq!(o.metabolize(&cfg, 100, 1.0), Some(DeathCause::Dehydration));
        assert_eq!(DeathCause::Dehydration.as_str(), "dehydration");
    }

    #[test]
    fn starvation_still_classified() {
        let mut o = org_with(95.0, 50.0, 60.0, 0.01);
        let cfg = SimConfig::default();
        assert_eq!(o.metabolize(&cfg, 100, 1.0), Some(DeathCause::Starvation));
    }

    #[test]
    fn thirstier_wins_dual_lethal_needs() {
        // Both >= 85: the higher (more binding) pressure decides.
        let mut o = org_with(90.0, 97.0, 60.0, 0.01);
        let cfg = SimConfig::default();
        assert_eq!(o.metabolize(&cfg, 100, 1.0), Some(DeathCause::Dehydration));

        let mut o = org_with(97.0, 90.0, 60.0, 0.01);
        assert_eq!(o.metabolize(&cfg, 100, 1.0), Some(DeathCause::Starvation));
    }

    #[test]
    fn exhaustion_without_lethal_needs_is_starvation() {
        let mut o = org_with(40.0, 40.0, 0.0, 0.01);
        let cfg = SimConfig::default();
        assert_eq!(o.metabolize(&cfg, 100, 1.0), Some(DeathCause::Starvation));
    }

    #[test]
    fn injury_only_health_loss_is_trauma() {
        // Health already at 0 from external injury; needs are sub-lethal
        // (hunger exactly 70 -> no starvation drain), energy positive.
        let mut o = org_with(70.0, 50.0, 60.0, 0.0);
        let cfg = SimConfig::default();
        assert_eq!(o.metabolize(&cfg, 100, 1.0), Some(DeathCause::Trauma));
    }
}
