//! Courtship, birth, and inheritance.
//!
//! Sexual reproduction: two mature adults within contact distance, both able
//! to pay the energy investment, with probability gated by sociability and
//! social memory. The child genome = crossover + mutation; policy weights are
//! freshly initialized (learning is never inherited).

use crate::config::SimConfig;
use crate::events::{EventKind, EventLog};
use crate::genes::Genome;
use crate::memory::Episode;
use crate::memory::MemKind;
use crate::organism::Organism;
use crate::rng::Rng;
use crate::world::SpatialHash;

/// Run one courtship pass. Returns parent index pairs `(a, b)` that produced
/// a child this tick (indices into `organisms`, valid after births are pushed).
pub fn courtship_pass(
    cfg: &SimConfig,
    tick: u64,
    organisms: &mut Vec<Organism>,
    spatial: &SpatialHash,
    events: &mut EventLog,
    rng: &mut Rng,
    next_id: &mut u64,
) -> Vec<(usize, usize)> {
    let mut parent_pairs: Vec<(usize, usize)> = Vec::new();
    // 1. Collect candidate pairs (read-only).
    let mut pairs: Vec<(u64, u64)> = Vec::new();
    for org in organisms.iter() {
        if !org.mature(cfg, tick) {
            continue;
        }
        if org.vitals.energy < cfg.offspring_cost {
            continue;
        }
        for id in spatial.query_radius(org.x, org.y, cfg.courtship_range) {
            if id <= org.id {
                continue;
            }
            let Some(other) = organisms.iter().find(|o| o.id == id) else {
                continue;
            };
            if !other.mature(cfg, tick) || other.vitals.energy < cfg.offspring_cost {
                continue;
            }
            pairs.push((org.id, id));
        }
    }

    // 2. Roll courtship and create children.
    let mut births: Vec<(usize, usize, f32, f32, Organism)> = Vec::new();
    for (a_id, b_id) in pairs {
        let (Some(ai), Some(bi)) = (
            organisms.iter().position(|o| o.id == a_id),
            organisms.iter().position(|o| o.id == b_id),
        ) else {
            continue;
        };
        if ai == bi {
            continue;
        }
        let (a, b) = (&organisms[ai], &organisms[bi]);

        let mutual_hostility = a
            .memory
            .tag_value(b.id)
            .min(b.memory.tag_value(a.id));
        let soc = (a.genome.sociability() + b.genome.sociability()) * 0.5;
        let p = cfg.courtship_base_prob
            * (0.35 + 0.65 * soc as f64)
            * (1.0 - (mutual_hostility.max(0.0) as f64))
            * (1.0 + 0.5 * (a.genome.curiosity() + b.genome.curiosity()) as f64 * 0.5);
        if !rng.chance(p) {
            continue;
        }

        let inv_a = a.genome.offspring_investment();
        let inv_b = b.genome.offspring_investment();
        let cost_a = cfg.offspring_cost * (0.5 + 0.5 * inv_a);
        let cost_b = cfg.offspring_cost * (0.5 + 0.5 * inv_b);
        if a.vitals.energy - cost_a < 15.0 || b.vitals.energy - cost_b < 15.0 {
            continue;
        }

        let mut child_genome = Genome::crossover(rng, &a.genome, &b.genome);
        child_genome.mutate(rng, cfg.mutation_scale);

        let cx = ((a.x + b.x) * 0.5 + rng.range_f32(-10.0, 10.0))
            .clamp(20.0, cfg.width - 20.0);
        let cy = ((a.y + b.y) * 0.5 + rng.range_f32(-10.0, 10.0))
            .clamp(20.0, cfg.height - 20.0);

        let id = *next_id;
        *next_id += 1;
        let generation = a.generation.max(b.generation) + 1;
        let mut child = Organism::new(id, cx, cy, tick, generation, [a.id, b.id], child_genome, rng);
        child.memory.ablated = cfg.memory_ablated;
        births.push((ai, bi, cost_a, cost_b, child));
    }

    // 3. Apply births.
    let mut born = 0usize;
    for (ai, bi, cost_a, cost_b, mut child) in births {
        // Pay parents.
        organisms[ai].vitals.energy = (organisms[ai].vitals.energy - cost_a).max(5.0);
        organisms[bi].vitals.energy = (organisms[bi].vitals.energy - cost_b).max(5.0);
        organisms[ai].vitals.fatigue = (organisms[ai].vitals.fatigue + 8.0).min(100.0);
        organisms[bi].vitals.fatigue = (organisms[bi].vitals.fatigue + 8.0).min(100.0);

        let (parent_a, parent_b) = (organisms[ai].id, organisms[bi].id);
        let (ax, ay) = (organisms[ai].x, organisms[ai].y);
        let (bx, by) = (organisms[bi].x, organisms[bi].y);

        // Kin recognition: both directions get friendly tags + memory.
        child.memory.tag(parent_a, 0.7, tick);
        child.memory.tag(parent_b, 0.7, tick);
        child.memory.remember(Episode {
            tick,
            kind: MemKind::Offspring,
            salience: 1.0,
            x: ax,
            y: ay,
            target: parent_a,
            value: 1.0,
        });
        organisms[ai].memory.tag(child.id, 0.6, tick);
        organisms[bi].memory.tag(child.id, 0.6, tick);
        organisms[ai].memory.remember(Episode {
            tick,
            kind: MemKind::Offspring,
            salience: 1.0,
            x: child.x,
            y: child.y,
            target: child.id,
            value: 1.0,
        });
        organisms[bi].memory.remember(Episode {
            tick,
            kind: MemKind::Offspring,
            salience: 1.0,
            x: child.x,
            y: child.y,
            target: child.id,
            value: 1.0,
        });
        // Parents remember the mating itself.
        organisms[ai].memory.remember(Episode {
            tick,
            kind: MemKind::Mated,
            salience: 0.9,
            x: (ax + bx) * 0.5,
            y: (ay + by) * 0.5,
            target: parent_b,
            value: 1.0,
        });

        events.push(
            tick,
            EventKind::Mate,
            parent_a,
            Some(parent_b),
            (ax + bx) * 0.5,
            (ay + by) * 0.5,
            format!("{} × {} mate", organisms[ai].name, organisms[bi].name),
        );
        let name = child.name.clone();
        events.push(
            tick,
            EventKind::Birth,
            child.id,
            Some(parent_a),
            child.x,
            child.y,
            format!("{name} born (gen {})", child.generation),
        );
        organisms.push(child);
        parent_pairs.push((ai, bi));
        born += 1;
    }
    let _ = born;
    parent_pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;

    #[test]
    fn forced_courtship_produces_child() {
        let mut cfg = SimConfig::default();
        cfg.courtship_base_prob = 1.0; // certain success when eligible
        cfg.offspring_cost = 10.0;
        let mut world = World::new(cfg.clone());
        world.spawn_initial();

        // Construct two mature, well-fed adults next to each other.
        let mut a = world.organisms[0].clone();
        let mut b = world.organisms[1].clone();
        a.x = 500.0;
        a.y = 400.0;
        b.x = 510.0;
        b.y = 400.0;
        a.vitals.energy = 90.0;
        b.vitals.energy = 90.0;
        world.organisms.clear();
        world.organisms.push(a);
        world.organisms.push(b);
        world.spatial.rebuild(&world.organisms);

        let mut next_id = world.next_id;
        // Retry a bounded number of times: courtship is probabilistic.
        let mut pairs = Vec::new();
        for _ in 0..200 {
            pairs = courtship_pass(
                &cfg,
                cfg.maturity_age_ticks * 3,
                &mut world.organisms,
                &world.spatial,
                &mut world.events,
                &mut world.rng,
                &mut next_id,
            );
            if !pairs.is_empty() {
                break;
            }
        }
        assert_eq!(pairs.len(), 1);
        assert_eq!(world.organisms.len(), 3);
        let child = &world.organisms[2];
        assert_eq!(child.generation, 1);
        assert_eq!(child.parents, [world.organisms[0].id, world.organisms[1].id]);
        // Parents paid energy.
        assert!(world.organisms[0].vitals.energy < 90.0);
        // Child has a fresh brain but inherited genome traits from the pool.
        assert!(child.learner.steps == 0);
        assert!(world.events.total >= 2); // mate + birth
    }

    #[test]
    fn immature_pairs_never_breed() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg.clone());
        world.spawn_initial();
        let mut next_id = world.next_id;
        // tick = 0: nobody is mature
        let pairs = courtship_pass(
            &cfg,
            0,
            &mut world.organisms,
            &world.spatial,
            &mut world.events,
            &mut world.rng,
            &mut next_id,
        );
        assert_eq!(pairs.len(), 0);
    }
}
