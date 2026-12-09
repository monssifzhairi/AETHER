//! Goal selection (need × personality utility) and policy decision.
//!
//! Stage 3 and 4 of the cognitive pipeline (docs/COGNITION.md). No scripted
//! behaviors: the goal is computed from utilities every tick, and the action
//! comes from the learned policy with exploration noise.

use crate::action::Action;
use crate::brain::N_IN;
use crate::memory::MemKind;
use crate::organism::Organism;
use crate::perception::Observation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Eat,
    Drink,
    Rest,
    Explore,
    Approach,
    Flee,
    Court,
    Idle,
}

pub const ALL_GOALS: [Goal; 8] = [
    Goal::Eat,
    Goal::Drink,
    Goal::Rest,
    Goal::Explore,
    Goal::Approach,
    Goal::Flee,
    Goal::Court,
    Goal::Idle,
];

impl Goal {
    pub fn idx(&self) -> usize {
        match self {
            Goal::Eat => 0,
            Goal::Drink => 1,
            Goal::Rest => 2,
            Goal::Explore => 3,
            Goal::Approach => 4,
            Goal::Flee => 5,
            Goal::Court => 6,
            Goal::Idle => 7,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Goal::Eat => "eat",
            Goal::Drink => "drink",
            Goal::Rest => "rest",
            Goal::Explore => "explore",
            Goal::Approach => "approach",
            Goal::Flee => "flee",
            Goal::Court => "court",
            Goal::Idle => "idle",
        }
    }
}

/// Utility over candidate goals. Personality genes and memory weight every
/// term; need pressures dominate when extreme.
pub fn goal_utilities(org: &Organism, obs: &Observation, mature: bool, tick: u64) -> [f32; 8] {
    let g = &org.genome;
    let v = &org.vitals;
    let hunger = v.hunger / 100.0;
    let thirst = v.thirst / 100.0;
    let fatigue = v.fatigue / 100.0;
    let energy = v.energy / 100.0;

    let sees_food = obs.res.iter().any(|r| r.kind == crate::world::ResKind::Food);
    let sees_water = obs.res.iter().any(|r| r.kind == crate::world::ResKind::Water);
    let food_fresh = org.memory.spatial.food_freshness(tick);
    let water_fresh = org.memory.spatial.water_freshness(tick);
    let hostility = org.memory.hostility();
    let nearest_tag = obs.nearest_org().map(|c| c.tag).unwrap_or(0.0);
    let nearest_energy = obs.nearest_org().map(|c| c.energy_frac).unwrap_or(0.5);

    let mut u = [0.0f32; 8];

    // Eat / Drink — pressure × proximity knowledge
    u[0] = hunger * 1.5 + if sees_food { 0.7 } else { 0.0 } + food_fresh * 0.45;
    u[1] = thirst * 1.6 + if sees_water { 0.7 } else { 0.0 } + water_fresh * 0.45;

    // Rest — fatigue, safer when cautious and unthreatened
    u[2] = fatigue * (1.0 + g.caution() * 0.5) * (0.7 + energy * 0.6)
        - hostility * 0.3;

    // Explore — surplus energy × curiosity, boosted when memories are stale
    let surplus = 1.0 - hunger.max(thirst).max(fatigue);
    u[3] = surplus
        * (0.25 + g.curiosity() * 1.1)
        * (0.55 + 0.45 * (1.0 - food_fresh.max(water_fresh)));

    // Approach — sociability gated by safety and friendly context.
    // B6 investigation: this utility is structurally reachable (see
    // b6_approach_characterization tests) but intentionally subordinate
    // to need pressures — population-wide counts show 6..238 selections
    // per 25k-tick run, which is why forager-biased probe samples of
    // ~335k decisions can easily observe zero. No formula change: the
    // audit's "unreachable" claim was a measurement artifact.
    u[4] = g.sociability()
        * (0.35 + org.memory.friendly_count() as f32 * 0.12)
        * (0.4 + energy)
        * if nearest_tag < -0.2 { 0.25 } else { 1.0 };

    // Flee — hostility, danger, weak energy (but bold organisms hold ground)
    u[5] = hostility.max(0.0) * 1.6
        + (if nearest_tag < -0.35 { 0.9 } else { 0.0 })
        + g.caution() * (1.0 - energy) * 0.5
        - g.aggression() * 0.4;

    // Court — mature, energy surplus, sociability
    u[6] = if mature {
        let surplus_energy = (energy - 0.45).max(0.0);
        g.sociability() * surplus_energy * 1.6 * (0.5 + nearest_energy * 0.5)
    } else {
        0.0
    };

    // Idle — fallback, slightly preferred by low-persistence organisms when fed
    u[7] = 0.12 + (1.0 - g.persistence()) * 0.10 * surplus;

    // Goal stickiness: persistence reinforces the incumbent goal.
    let stick = g.persistence() * 0.35;
    u[org.goal.idx()] += stick;

    // Courtship only if a mate is actually perceptible.
    if u[6] > 0.0 && obs.nearest_org().map(|c| c.dist > 140.0).unwrap_or(true) {
        u[6] *= 0.25;
    }

    u
}

pub fn select_goal(org: &Organism, obs: &Observation, mature: bool, tick: u64) -> Goal {
    let u = goal_utilities(org, obs, mature, tick);
    let mut best = 0usize;
    for (i, v) in u.iter().enumerate() {
        if *v > u[best] {
            best = i;
        }
    }
    ALL_GOALS[best]
}

/// Feature vector consumed by the brain (length `brain::N_IN`).
pub fn features(org: &Organism, obs: &Observation, goal: Goal, tick: u64) -> [f32; N_IN] {
    let g = &org.genome;
    let v = &org.vitals;
    let mut f = [0.0f32; N_IN];
    f[0] = v.hunger / 100.0;
    f[1] = v.thirst / 100.0;
    f[2] = v.fatigue / 100.0;
    f[3] = v.energy / 100.0;
    f[4] = v.health / 100.0;
    f[5] = g.curiosity();
    f[6] = g.aggression();
    f[7] = g.sociability();
    f[8] = g.caution();
    f[9] = g.persistence();
    f[10 + goal.idx()] = 1.0;
    f[18] = obs.light;
    f[19] = obs.nearest_org_dist_norm();
    f[20] = obs.nearest_res_dist_norm();
    f[21] = org.memory.spatial.food_freshness(tick);
    f[22] = org.memory.spatial.water_freshness(tick);
    f[23] = org.memory.hostility();
    f[24] = org.memory.salience_mean();
    f[25] = 1.0; // bias
    f
}

/// Choose an action: ε-greedy over softmax(logits / T).
/// Stores the decision context in the learner for the subsequent reward step.
pub fn decide(
    org: &mut Organism,
    obs: &Observation,
    goal: Goal,
    mature: bool,
    tick: u64,
) -> Action {
    let input = features(org, obs, goal, tick);
    let logits = org.brain.logits(&input);

    let eps = 0.04 + org.genome.exploration() * 0.06;
    let action = if org.rng.chance(eps as f64) {
        crate::action::ALL[org.rng.below(crate::action::ALL.len())]
    } else {
        let temp = org.temperature();
        Action::from_idx(org.brain.sample(&logits, temp, &mut org.rng))
    };

    // Choose a steering target consistent with the goal.
    org.target_org = match goal {
        Goal::Approach => obs
            .orgs
            .iter()
            .filter(|c| c.tag > -0.2)
            .min_by(|a, b| a.dist.partial_cmp(&b.dist).unwrap_or(std::cmp::Ordering::Equal))
            .map(|c| c.id),
        Goal::Flee => obs
            .orgs
            .iter()
            .min_by(|a, b| a.tag.partial_cmp(&b.tag).unwrap_or(std::cmp::Ordering::Equal))
            .map(|c| c.id),
        Goal::Court => obs
            .orgs
            .iter()
            .filter(|c| c.tag > -0.4)
            .min_by(|a, b| a.dist.partial_cmp(&b.dist).unwrap_or(std::cmp::Ordering::Equal))
            .map(|c| c.id),
        _ => None,
    };

    org.learner.begin_decision(&input, action.idx(), org.temperature());
    org.goal = goal;
    org.last_action = action;
    let _ = mature;
    action
}

/// Commit perception into memory (called right after observe()).
pub fn remember_observations(org: &mut Organism, obs: &Observation, tick: u64) {
    use crate::memory::Episode;
    for cue in obs.res.iter() {
        let (kind, remembered) = match cue.kind {
            crate::world::ResKind::Food => (
                MemKind::FoundFood,
                org.memory.spatial.food.map(|(x, y, _)| (x, y)),
            ),
            crate::world::ResKind::Water => (
                MemKind::FoundWater,
                org.memory.spatial.water.map(|(x, y, _)| (x, y)),
            ),
        };
        let ang = org.heading + cue.bearing;
        let world_x = org.x + ang.cos() * cue.dist;
        let world_y = org.y + ang.sin() * cue.dist;
        let already_known = remembered
            .map(|(x, y)| {
                let dx = x - world_x;
                let dy = y - world_y;
                dx * dx + dy * dy < 80.0 * 80.0
            })
            .unwrap_or(false);
        if !already_known && cue.amount_frac > 0.05 {
            org.memory.remember(Episode {
                tick,
                kind,
                salience: 0.7 + cue.amount_frac * 0.3,
                x: world_x,
                y: world_y,
                target: 0,
                value: cue.amount_frac,
            });
        }
    }
    if let Some(cue) = obs.nearest_org() {
        let ang = org.heading + cue.bearing;
        org.memory.remember(Episode {
            tick,
            kind: MemKind::SawOrganism,
            salience: 0.25,
            x: org.x + ang.cos() * cue.dist,
            y: org.y + ang.sin() * cue.dist,
            target: cue.id,
            value: cue.tag,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SimConfig;
    use crate::genes::Genome;
    use crate::rng::Rng;
    use crate::world::World;

    #[test]
    fn starvation_selects_eat_or_drink() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let mut org = world.organisms[0].clone();
        org.vitals.hunger = 95.0;
        org.vitals.thirst = 10.0;
        org.vitals.fatigue = 5.0;
        let obs = Observation::default();
        let goal = select_goal(&org, &obs, false, 0);
        assert_eq!(goal, Goal::Eat, "extreme hunger should select eating");
    }

    #[test]
    fn fatigue_selects_rest() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let mut org = world.organisms[0].clone();
        org.vitals.hunger = 10.0;
        org.vitals.thirst = 10.0;
        org.vitals.fatigue = 95.0;
        let obs = Observation::default();
        assert_eq!(select_goal(&org, &obs, false, 0), Goal::Rest);
    }

    #[test]
    fn features_have_expected_shape() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let org = &world.organisms[0];
        let obs = Observation::default();
        let f = features(org, &obs, Goal::Explore, 100);
        assert_eq!(f.len(), N_IN);
        assert_eq!(f[10 + Goal::Explore.idx()], 1.0);
        assert_eq!(f[25], 1.0);
        assert!(f.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn decide_produces_valid_action_and_pending() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let mut org = world.organisms[0].clone();
        let obs = Observation::default();
        let action = decide(&mut org, &obs, Goal::Explore, false, 10);
        assert!(crate::action::ALL.contains(&action));
        assert!(org.learner.has_pending());
        assert_eq!(org.goal, Goal::Explore);
    }

    #[test]
    fn utilities_are_finite_and_personality_matters() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let mut shy = world.organisms[0].clone();
        shy.genome.set_by_name("sociability", 0.0);
        let mut bold = world.organisms[0].clone();
        bold.genome.set_by_name("sociability", 1.0);
        let obs = Observation::default();
        let us = goal_utilities(&shy, &obs, true, 0);
        let ub = goal_utilities(&bold, &obs, true, 0);
        assert!(us.iter().all(|x| x.is_finite()));
        assert!(
            ub[Goal::Approach.idx()] > us[Goal::Approach.idx()],
            "sociability must raise approach utility"
        );
        let _ = Genome::random(&mut Rng::new(1));
    }
}

#[cfg(test)]
mod b6_approach_characterization {
    //! B6 characterization: Goal::Approach IS structurally reachable.
    //! The audit observed 0/335,656 probe samples; population-wide
    //! goal_counts show 6..238 selections per 25k-tick run, so the probe
    //! (biased toward recent foragers) simply missed them. These tests
    //! pin the reachable regime: extreme sociability, calm needs,
    //! friendly company, minimized competitors.

    use super::*;
    use crate::config::SimConfig;
    use crate::perception::{Observation, OrgCue};
    use crate::world::World;

    fn calm_org() -> Organism {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let mut org = world.organisms[0].clone();
        org.genome.set_by_name("sociability", 1.0);
        org.genome.set_by_name("curiosity", 0.0);
        org.genome.set_by_name("persistence", 0.0);
        org.vitals.hunger = 8.0;
        org.vitals.thirst = 8.0;
        org.vitals.fatigue = 8.0;
        org.vitals.energy = 90.0;
        org.goal = Goal::Idle;
        org
    }

    fn cue(tag: f32) -> OrgCue {
        OrgCue {
            id: 42,
            idx: 1,
            dist: 40.0,
            bearing: 0.3,
            energy_frac: 0.8,
            tag,
            apparent_size: 1.0,
        }
    }

    #[test]
    fn approach_is_selectable_when_calm_with_company() {
        let org = calm_org();
        let mut obs = Observation::default();
        obs.orgs.push(cue(0.5));
        assert_eq!(
            select_goal(&org, &obs, false, 500),
            Goal::Approach,
            "B6 characterization: Approach must be selectable in its regime"
        );
    }

    #[test]
    fn crisis_needs_override_approach() {
        let mut org = calm_org();
        let mut obs = Observation::default();
        obs.orgs.push(cue(0.5));
        org.vitals.hunger = 95.0;
        assert_eq!(select_goal(&org, &obs, false, 500), Goal::Eat);
        org.vitals.hunger = 8.0;
        org.vitals.thirst = 95.0;
        assert_eq!(select_goal(&org, &obs, false, 500), Goal::Drink);
    }

    #[test]
    fn hostile_company_suppresses_approach() {
        let org = calm_org();
        let mut obs = Observation::default();
        obs.orgs.push(cue(-0.6));
        assert_ne!(select_goal(&org, &obs, false, 500), Goal::Approach);
    }

    #[test]
    fn approach_utilities_finite_and_sociability_scaled() {
        let mut shy = calm_org();
        shy.genome.set_by_name("sociability", 0.0);
        let bold = calm_org();
        let mut obs = Observation::default();
        obs.orgs.push(cue(0.5));
        let us = goal_utilities(&shy, &obs, false, 500);
        let ub = goal_utilities(&bold, &obs, false, 500);
        assert!(us.iter().all(|x| x.is_finite()));
        assert!(ub.iter().all(|x| x.is_finite()));
        assert!(ub[Goal::Approach.idx()] > us[Goal::Approach.idx()]);
    }

    #[test]
    fn approach_never_wins_under_crisis_utilities() {
        // A hungry organism must never select Approach regardless of
        // sociability — need pressures dominate by construction.
        let mut org = calm_org();
        org.vitals.hunger = 99.0;
        for tag in [0.9f32, 0.0, -0.5] {
            let mut obs = Observation::default();
            obs.orgs.push(cue(tag));
            assert_ne!(select_goal(&org, &obs, false, 500), Goal::Approach);
        }
    }
}
