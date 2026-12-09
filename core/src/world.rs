//! 2D world: resources, spatial hash, and the fixed-order tick pipeline.
//!
//! Tick order (deterministic):
//! light → resource regrowth → per-organism (metabolism → perception →
//! memory → goal → decision → action) → remove dead → rebuild spatial →
//! separation/collisions (+ aggression) → rewards/learning → courtship →
//! stats.

use crate::action::{action_energy_cost, Action};
use crate::config::SimConfig;
use crate::decision;
use crate::events::{EventKind, EventLog};
use crate::genes::Genome;
use crate::memory::{Episode, MemKind};
use crate::organism::{DeathCause, Organism};
use crate::perception::{observe, Observation};
use crate::reproduction::courtship_pass;
use crate::rng::Rng;
use crate::stats::StatsTracker;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResKind {
    Food,
    Water,
}

impl ResKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResKind::Food => "food",
            ResKind::Water => "water",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Resource {
    pub id: u64,
    pub kind: ResKind,
    pub x: f32,
    pub y: f32,
    pub amount: f32,
    pub max_amount: f32,
}

/// Uniform grid hash over organism ids for neighbor queries.
#[derive(Clone, Debug)]
pub struct SpatialHash {
    pub cell: f32,
    cells: HashMap<(i32, i32), Vec<u64>>,
}

impl SpatialHash {
    pub fn new(cell: f32) -> SpatialHash {
        SpatialHash {
            cell: cell.max(1.0),
            cells: HashMap::new(),
        }
    }

    #[inline]
    pub fn cell_of(&self, x: f32, y: f32) -> (i32, i32) {
        ((x / self.cell).floor() as i32, (y / self.cell).floor() as i32)
    }

    pub fn clear(&mut self) {
        self.cells.clear();
    }

    pub fn insert(&mut self, id: u64, x: f32, y: f32) {
        let key = self.cell_of(x, y);
        self.cells.entry(key).or_default().push(id);
    }

    pub fn rebuild(&mut self, organisms: &[Organism]) {
        self.clear();
        for o in organisms {
            self.insert(o.id, o.x, o.y);
        }
    }

    /// Ids within `r` of (x, y) (cell-accurate, deduplicated).
    pub fn query_radius(&self, x: f32, y: f32, r: f32) -> Vec<u64> {
        let min = self.cell_of(x - r, y - r);
        let max = self.cell_of(x + r, y + r);
        let mut out = Vec::new();
        for cx in min.0..=max.0 {
            for cy in min.1..=max.1 {
                if let Some(ids) = self.cells.get(&(cx, cy)) {
                    out.extend_from_slice(ids);
                }
            }
        }
        out
    }
}

/// Needs snapshot taken before metabolism (for reward computation).
#[derive(Clone, Copy, Debug, Default)]
struct NeedsSnap {
    food: f32,
    water: f32,
    rest: f32,
    energy: f32,
    health: f32,
}

/// Effects of one organism's turn (used for reward + events).
#[derive(Clone, Copy, Debug, Default)]
struct TurnFx {
    ate: f32,
    drank: f32,
    moved: f32,
    damage_dealt: f32,
    damage_taken: f32,
    offspring: bool,
}

pub struct World {
    pub cfg: SimConfig,
    pub tick: u64,
    pub rng: Rng,
    pub organisms: Vec<Organism>,
    pub next_id: u64,
    pub resources: Vec<Resource>,
    next_res_id: u64,
    pub spatial: SpatialHash,
    pub events: EventLog,
    pub stats: StatsTracker,
    pub light: f32,
}

impl World {
    pub fn new(cfg: SimConfig) -> World {
        let rng = Rng::new(cfg.seed);
        let spatial = SpatialHash::new(cfg.spatial_cell);
        let events = EventLog::new(cfg.event_history);
        World {
            cfg,
            tick: 0,
            rng,
            organisms: Vec::new(),
            next_id: 1,
            resources: Vec::new(),
            next_res_id: 1,
            spatial,
            events,
            stats: StatsTracker::new(),
            light: 1.0,
        }
    }

    /// Populate the world with resources and the initial population.
    pub fn spawn_initial(&mut self) {
        // --- resources (rejection sampling with min spacing; "clustered"
        // layout concentrates nodes around 3 centers per resource kind) ---
        let clustered = self.cfg.resource_layout == "clustered";
        let mut food_centers: Vec<(f32, f32)> = Vec::new();
        let mut water_centers: Vec<(f32, f32)> = Vec::new();
        if clustered {
            for _ in 0..3 {
                food_centers.push((
                    self.rng.range_f32(120.0, self.cfg.width - 120.0),
                    self.rng.range_f32(120.0, self.cfg.height - 120.0),
                ));
            }
            for _ in 0..3 {
                water_centers.push((
                    self.rng.range_f32(120.0, self.cfg.width - 120.0),
                    self.rng.range_f32(120.0, self.cfg.height - 120.0),
                ));
            }
        }
        let mut placed: Vec<(f32, f32)> = Vec::new();
        for i in 0..self.cfg.food_nodes {
            let pos = if clustered {
                self.sample_near(&mut placed, 70.0, food_centers[i % 3], 150.0)
            } else {
                self.sample_position(&mut placed, 90.0)
            };
            if let Some((x, y)) = pos {
                let amount = self.cfg.food_amount * self.rng.range_f32(0.7, 1.0);
                self.resources.push(Resource {
                    id: self.next_res_id,
                    kind: ResKind::Food,
                    x,
                    y,
                    amount,
                    max_amount: self.cfg.food_amount,
                });
                self.next_res_id += 1;
            }
        }
        placed.clear();
        for i in 0..self.cfg.water_nodes {
            let pos = if clustered {
                self.sample_near(&mut placed, 80.0, water_centers[i % 3], 130.0)
            } else {
                self.sample_position(&mut placed, 110.0)
            };
            if let Some((x, y)) = pos {
                let amount = self.cfg.water_amount * self.rng.range_f32(0.7, 1.0);
                self.resources.push(Resource {
                    id: self.next_res_id,
                    kind: ResKind::Water,
                    x,
                    y,
                    amount,
                    max_amount: self.cfg.water_amount,
                });
                self.next_res_id += 1;
            }
        }

        // --- initial population ---
        let mut placed_orgs: Vec<(f32, f32)> = Vec::new();
        for _ in 0..self.cfg.initial_population {
            let Some((x, y)) = self.sample_position(&mut placed_orgs, 40.0) else {
                break;
            };
            let mut genome = Genome::random(&mut self.rng);
            for (name, val) in self.cfg.gene_init.clone() {
                if !genome.set_by_name(&name, val) {
                    // Unknown gene in experiment config: fail loudly.
                    panic!("gene_init contains unknown gene '{name}'");
                }
            }
            let id = self.next_id;
            self.next_id += 1;
            let mut org = Organism::new(id, x, y, 0, 0, [0, 0], genome, &self.rng);
            org.memory.ablated = self.cfg.memory_ablated;
            self.events.push(
                0,
                EventKind::Birth,
                id,
                None,
                x,
                y,
                format!("{} enters the world", org.name),
            );
            self.organisms.push(org);
        }

        self.spatial.rebuild(&self.organisms);
        self.events.push(
            0,
            EventKind::Discovery,
            0,
            None,
            self.cfg.width * 0.5,
            self.cfg.height * 0.5,
            format!(
                "world initialized: {} organisms, {} resources, seed {}",
                self.organisms.len(),
                self.resources.len(),
                self.cfg.seed
            ),
        );
    }

    fn sample_position(&mut self, placed: &mut Vec<(f32, f32)>, min_dist: f32) -> Option<(f32, f32)> {
        let margin = 40.0;
        for _ in 0..120 {
            let x = self.rng.range_f32(margin, self.cfg.width - margin);
            let y = self.rng.range_f32(margin, self.cfg.height - margin);
            let ok = placed.iter().all(|&(px, py)| {
                let dx = px - x;
                let dy = py - y;
                (dx * dx + dy * dy).sqrt() >= min_dist
            });
            if ok {
                placed.push((x, y));
                return Some((x, y));
            }
        }
        None
    }

    /// Relocate every resource node to a deterministic position derived
    /// from (seed, resource id). Same seed => both arms see the identical
    /// new layout; the sim RNG stream is untouched.
    fn apply_relocation(&mut self) {
        let (seed, w, h) = (self.cfg.seed, self.cfg.width, self.cfg.height);
        let margin = 40.0f32;
        for r in self.resources.iter_mut() {
            r.x = margin + crate::rng::det_unit(seed, 0x9E1, r.id) * (w - 2.0 * margin);
            r.y = margin + crate::rng::det_unit(seed, 0x9E2, r.id) * (h - 2.0 * margin);
        }
    }

    /// Rejection-sample a position near a cluster center (clustered layout).
    fn sample_near(
        &mut self,
        placed: &mut Vec<(f32, f32)>,
        min_dist: f32,
        center: (f32, f32),
        radius: f32,
    ) -> Option<(f32, f32)> {
        let margin = 40.0;
        for _ in 0..200 {
            let ang = self.rng.range_f32(0.0, std::f32::consts::TAU);
            let rr = self.rng.range_f32(0.0, radius);
            let x = (center.0 + rr * ang.cos()).clamp(margin, self.cfg.width - margin);
            let y = (center.1 + rr * ang.sin()).clamp(margin, self.cfg.height - margin);
            let ok = placed.iter().all(|&(px, py)| {
                let dx = px - x;
                let dy = py - y;
                (dx * dx + dy * dy).sqrt() >= min_dist
            });
            if ok {
                placed.push((x, y));
                return Some((x, y));
            }
        }
        None
    }

    pub fn compute_light(tick: u64, cfg: &SimConfig) -> f32 {
        let len = cfg.day_length_ticks.max(1) as f32;
        let p = (tick as f32 % len) / len;
        let night_start = 1.0 - cfg.night_fraction;
        if p < night_start {
            let d = p / night_start; // 0..1 through the day
            let edge = 0.10;
            if d < edge {
                0.30 + 0.70 * (d / edge)
            } else if d > 1.0 - edge {
                0.30 + 0.70 * ((1.0 - d) / edge)
            } else {
                1.0
            }
        } else {
            0.25
        }
    }

    pub fn find_organism(&self, id: u64) -> Option<&Organism> {
        self.organisms.iter().find(|o| o.id == id)
    }

    /// Advance the simulation by one tick.
    pub fn step(&mut self) {
        self.tick += 1;
        let tick = self.tick;

        // Phase-4 experimental perturbations (all default-off; schedules are
        // tick-exact and hash-deterministic, consuming no sim-RNG, so both
        // experimental arms receive byte-identical environments).
        if self.cfg.relocate_at != 0 && tick == self.cfg.relocate_at {
            self.apply_relocation();
            self.stats.push_mark(tick);
        }
        if self.cfg.deplete_at != 0 && tick == self.cfg.deplete_at {
            self.stats.push_mark(tick);
        }
        if self.cfg.goal_mark_interval > 0 && tick % self.cfg.goal_mark_interval == 0 {
            self.stats.push_mark(tick);
        }

        self.light = Self::compute_light(tick, &self.cfg);

        // 1. resource regrowth
        {
            let cfg = &self.cfg;
            for r in self.resources.iter_mut() {
                let rate = match r.kind {
                    ResKind::Food => cfg.food_regrowth,
                    ResKind::Water => cfg.water_regrowth,
                };
                let gain = r.max_amount * rate / 1000.0;
                r.amount = (r.amount + gain).min(r.max_amount);
            }
        }

        // Scarcity enforcement: while depleted (before restore), hold the
        // configured FRACTION of nodes (hash-selected per id — identical
        // for both arms) at exactly 0: regrowth and corpse nutrients are
        // overridden for those nodes before organisms act. Restore fills
        // every node to max.
        if self.cfg.deplete_at != 0
            && tick >= self.cfg.deplete_at
            && (self.cfg.restore_at == 0 || tick < self.cfg.restore_at)
        {
            let (seed, frac) = (self.cfg.seed, self.cfg.deplete_fraction);
            for r in self.resources.iter_mut() {
                if crate::rng::det_unit(seed, 0xDE71, r.id) < frac {
                    r.amount = 0.0;
                }
            }
        }
        if self.cfg.restore_at != 0 && tick == self.cfg.restore_at {
            for r in self.resources.iter_mut() {
                r.amount = r.max_amount;
            }
            self.stats.push_mark(tick);
        }

        // Destructure to borrow world fields independently.
        let World {
            cfg,
            rng,
            organisms,
            resources,
            spatial,
            events,
            stats,
            light,
            next_id,
            ..
        } = self;
        let light = *light;

        // 2. per-organism pass: metabolism → perceive → decide → act
        let n = organisms.len();
        let mut snaps: Vec<NeedsSnap> = Vec::with_capacity(n);
        let mut fxs: Vec<TurnFx> = vec![TurnFx::default(); n];
        let mut dead: Vec<usize> = Vec::new();

        for i in 0..n {
            let org = &mut organisms[i];
            org.damage_cooldown = org.damage_cooldown.saturating_sub(1);
            org.memory.decay(tick);

            snaps.push(NeedsSnap {
                food: org.vitals.food_satisfaction(),
                water: org.vitals.water_satisfaction(),
                rest: org.vitals.rest_satisfaction(),
                energy: org.vitals.energy,
                health: org.vitals.health,
            });

            let activity = if org.resting {
                0.55
            } else if org.moving {
                1.35
            } else {
                1.0
            };
            if let Some(cause) = org.metabolize(cfg, tick, activity) {
                org.death_cause = Some(cause);
                dead.push(i);
                continue;
            }

            let obs = observe(&organisms[i], organisms, resources, spatial, light);
            let mature = organisms[i].mature(cfg, tick);
            // B3 fix: emit the maturity event exactly once per organism.
            if mature && !organisms[i].maturity_announced {
                organisms[i].maturity_announced = true;
                let name = organisms[i].name.clone();
                let gen = organisms[i].generation;
                let (mid, mx, my) = (
                    organisms[i].id,
                    organisms[i].x,
                    organisms[i].y,
                );
                events.push(
                    tick,
                    EventKind::Maturity,
                    mid,
                    None,
                    mx,
                    my,
                    format!("{name} reaches maturity (gen {gen})"),
                );
            }
            decision::remember_observations(&mut organisms[i], &obs, tick);
            let goal = decision::select_goal(&organisms[i], &obs, mature, tick);
            let action = decision::decide(&mut organisms[i], &obs, goal, mature, tick);

            stats.action_counts[action.idx()] += 1;
            stats.goal_counts[goal.idx()] += 1;

            fxs[i] = apply_action(action, i, organisms, resources, spatial, events, cfg, rng, tick, &obs);
        }

        // 3. remove the dead (reverse order keeps indices valid)
        dead.sort_unstable();
        dead.dedup();
        for &i in dead.iter().rev() {
            let org = &organisms[i];
            let cause = org
                .death_cause
                .unwrap_or(DeathCause::OldAge);
            let name = org.name.clone();
            let (x, y) = (org.x, org.y);
            let age = org.age(tick);
            events.push(
                tick,
                EventKind::Death,
                org.id,
                None,
                x,
                y,
                format!("{name} died ({}) at age {age} ticks", cause.as_str()),
            );
            stats.total_deaths += 1;
            // Nutrient feedback: corpses feed the nearest food node.
            let (cx, cy) = (x, y);
            if let Some(r) = resources
                .iter_mut()
                .filter(|r| r.kind == ResKind::Food)
                .min_by(|a, b| {
                    let da = (a.x - cx).powi(2) + (a.y - cy).powi(2);
                    let db = (b.x - cx).powi(2) + (b.y - cy).powi(2);
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
            {
                let dist2 = (r.x - cx).powi(2) + (r.y - cy).powi(2);
                if dist2 < 260.0 * 260.0 {
                    r.amount = (r.amount + 35.0).min(r.max_amount);
                }
            }
            organisms.remove(i);
            snaps.remove(i);
            fxs.remove(i);
        }

        // 4. rebuild spatial hash at current positions
        spatial.rebuild(organisms);

        // 5. separation + collision damage (aggression)
        let n2 = organisms.len();
        if n2 > 1 {
            let mut impulses: Vec<(f32, f32)> = vec![(0.0, 0.0); n2];
            let mut attacks: Vec<(usize, usize, f32)> = Vec::new(); // victim, attacker, dmg
            for i in 0..n2 {
                let a = &organisms[i];
                let neighbors = spatial.query_radius(a.x, a.y, 70.0);
                for id in neighbors {
                    if id <= a.id {
                        continue;
                    }
                    let Some(j) = organisms.iter().position(|o| o.id == id) else {
                        continue;
                    };
                    let b = &organisms[j];
                    let dx = b.x - a.x;
                    let dy = b.y - a.y;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let min_d = a.body.radius + b.body.radius;
                    if dist >= min_d || dist < 1e-4 {
                        continue;
                    }
                    let overlap = min_d - dist;
                    let nx = dx / dist;
                    let ny = dy / dist;
                    let push = overlap * cfg.separation_strength;
                    impulses[i].0 -= nx * push * 0.5;
                    impulses[i].1 -= ny * push * 0.5;
                    impulses[j].0 += nx * push * 0.5;
                    impulses[j].1 += ny * push * 0.5;

                    if overlap > min_d * 0.45 {
                        let aggr_a = a.genome.aggression();
                        let aggr_b = b.genome.aggression();
                        if aggr_a > 0.6 && b.damage_cooldown == 0 {
                            attacks.push((j, i, 1.5 + aggr_a * 3.0));
                        } else if aggr_b > 0.6 && a.damage_cooldown == 0 {
                            attacks.push((i, j, 1.5 + aggr_b * 3.0));
                        }
                    }
                }
            }
            for (i, (px, py)) in impulses.into_iter().enumerate() {
                let o = &mut organisms[i];
                o.x = (o.x + px).clamp(o.body.radius, cfg.width - o.body.radius);
                o.y = (o.y + py).clamp(o.body.radius, cfg.height - o.body.radius);
            }
            let mut trauma_dead: Vec<usize> = Vec::new();
            for (vi, ai, dmg) in attacks {
                if vi >= organisms.len() || ai >= organisms.len() {
                    continue;
                }
                let attacker_id = organisms[ai].id;
                let attacker_name = organisms[ai].name.clone();
                let (vx, vy) = (organisms[vi].x, organisms[vi].y);
                let victim = &mut organisms[vi];
                if victim.damage_cooldown > 0 {
                    continue;
                }
                victim.damage_cooldown = 90;
                fxs[vi].damage_taken += dmg;
                fxs[ai].damage_dealt += dmg;
                victim.memory.tag(attacker_id, -0.55, tick);
                victim.memory.remember(Episode {
                    tick,
                    kind: MemKind::Attacked,
                    salience: 0.95,
                    x: vx,
                    y: vy,
                    target: attacker_id,
                    value: -dmg,
                });
                let died = victim.injure(dmg);
                if died {
                    trauma_dead.push(vi);
                } else {
                    events.push(
                        tick,
                        EventKind::Attack,
                        attacker_id,
                        Some(victim.id),
                        vx,
                        vy,
                        format!("{attacker_name} injures {}", victim.name),
                    );
                }
            }
            trauma_dead.sort_unstable();
            trauma_dead.dedup();
            for &i in trauma_dead.iter().rev() {
                let org = &organisms[i];
                let name = org.name.clone();
                let (x, y) = (org.x, org.y);
                events.push(
                    tick,
                    EventKind::Death,
                    org.id,
                    None,
                    x,
                    y,
                    format!("{name} died (trauma)"),
                );
                stats.total_deaths += 1;
                organisms.remove(i);
                snaps.remove(i);
                fxs.remove(i);
            }
        }

        // 6. courtship → births (before rewards so parents receive the
        //    offspring bonus on this tick)
        let parent_pairs = courtship_pass(cfg, tick, organisms, spatial, events, rng, next_id);
        for (ai, bi) in &parent_pairs {
            if *ai < fxs.len() {
                fxs[*ai].offspring = true;
            }
            if *bi < fxs.len() {
                fxs[*bi].offspring = true;
            }
        }
        if !parent_pairs.is_empty() {
            stats.total_births += parent_pairs.len() as u64;
            spatial.rebuild(organisms);
        }

        // 7. rewards + learning for surviving actors
        // (snapshots/fxs cover pre-courtship organisms; newborns appended by
        // courtship have no pending decision yet and are skipped here)
        for i in 0..snaps.len().min(organisms.len()) {
            let org = &mut organisms[i];
            let prev = snaps[i];
            let fx = fxs[i];
            let v = &org.vitals;
            let mut r = 1.5 * (v.food_satisfaction() - prev.food)
                + 1.5 * (v.water_satisfaction() - prev.water)
                + 1.0 * (v.rest_satisfaction() - prev.rest)
                + 0.05 * (v.energy - prev.energy)
                + 0.02 * (v.health - prev.health)
                - 0.30 * fx.damage_dealt
                - 0.35 * fx.damage_taken;
            if fx.offspring {
                r += 1.2;
            }
            r = r.clamp(-2.0, 2.0);
            org.learner.finish_step(r);
            let plasticity = org.genome.plasticity();
            org.learner.maybe_update(&mut org.brain, cfg, plasticity);
        }

        // 8. statistics
        stats.compute(organisms, tick, light, rng);
    }

    /// Reset the world with a (possibly new) seed; keeps the same config.
    pub fn reset(&mut self, seed: Option<u64>) {
        let mut cfg = self.cfg.clone();
        if let Some(s) = seed {
            cfg.seed = s;
        }
        *self = World::new(cfg);
        self.spawn_initial();
    }
}

// ------------------------------------------------------- action effects ----

fn wrap_angle(a: f32) -> f32 {
    let mut x = a;
    while x > std::f32::consts::PI {
        x -= std::f32::consts::TAU;
    }
    while x < -std::f32::consts::PI {
        x += std::f32::consts::TAU;
    }
    x
}

fn steer_toward(heading: f32, target: f32, max_turn: f32) -> f32 {
    let diff = wrap_angle(target - heading);
    heading + diff.clamp(-max_turn, max_turn)
}

/// Resolve the world-space steering target implied by the active goal:
/// Eat → visible else remembered food, Drink → water, Court/Approach →
/// organism, otherwise none (straight-line primitives).
fn goal_target(
    goal: crate::decision::Goal,
    org_idx: usize,
    organisms: &[Organism],
    obs: &Observation,
    tick: u64,
) -> Option<(f32, f32)> {
    use crate::decision::Goal;
    use crate::world::ResKind;
    let org = &organisms[org_idx];
    let kind = match goal {
        Goal::Eat => ResKind::Food,
        Goal::Drink => ResKind::Water,
        Goal::Court | Goal::Approach => {
            return org.target_org.and_then(|tid| {
                organisms
                    .iter()
                    .find(|o| o.id == tid)
                    .map(|o| (o.x, o.y))
            })
        }
        _ => return None,
    };
    // 1. visible resource cue (exact world position from relative bearing)
    for cue in obs.res.iter() {
        if cue.kind == kind {
            let ang = org.heading + cue.bearing;
            return Some((org.x + ang.cos() * cue.dist, org.y + ang.sin() * cue.dist));
        }
    }
    // 2. remembered location with sufficient freshness
    let (mem, fresh) = match kind {
        ResKind::Food => (
            org.memory.spatial.food,
            org.memory.spatial.food_freshness(tick),
        ),
        ResKind::Water => (
            org.memory.spatial.water,
            org.memory.spatial.water_freshness(tick),
        ),
    };
    if fresh > 0.15 {
        if let Some((x, y, _)) = mem {
            return Some((x, y));
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn apply_action(
    action: Action,
    org_idx: usize,
    organisms: &mut Vec<Organism>,
    resources: &mut Vec<Resource>,
    spatial: &SpatialHash,
    events: &mut EventLog,
    cfg: &SimConfig,
    rng: &mut Rng,
    tick: u64,
    obs: &Observation,
) -> TurnFx {
    let mut fx = TurnFx::default();
    let width = cfg.width;
    let height = cfg.height;

    // Reset per-tick movement flags.
    {
        let org = &mut organisms[org_idx];
        org.moving = false;
        org.resting = false;
    }

    match action {
        Action::Forward => {
            // Goal-directed locomotion: the active goal parameterizes the
            // motor primitive (steer toward foraging/social targets). Which
            // goal is active and whether to move at all remain learned.
            let target = goal_target(organisms[org_idx].goal, org_idx, organisms, obs, tick);
            let org = &mut organisms[org_idx];
            if let Some((tx, ty)) = target {
                let want = (ty - org.y).atan2(tx - org.x);
                org.heading = steer_toward(org.heading, want, 0.22);
            }
            let speed = org.genome.base_speed() * (1.0 - 0.35 * (org.vitals.fatigue / 100.0));
            org.moving = true;
            org.x += org.heading.cos() * speed;
            org.y += org.heading.sin() * speed;
            org.gait += speed * 0.7;
            fx.moved = speed;
        }
        Action::TurnLeft => {
            let org = &mut organisms[org_idx];
            org.heading = wrap_angle(org.heading - 0.5);
        }
        Action::TurnRight => {
            let org = &mut organisms[org_idx];
            org.heading = wrap_angle(org.heading + 0.5);
        }
        Action::Approach => {
            let target = goal_target(organisms[org_idx].goal, org_idx, organisms, obs, tick)
                .or_else(|| {
                    organisms[org_idx].target_org.and_then(|tid| {
                        organisms
                            .iter()
                            .find(|o| o.id == tid)
                            .map(|o| (o.x, o.y))
                    })
                });
            let org = &mut organisms[org_idx];
            let speed =
                org.genome.base_speed() * (1.0 - 0.35 * (org.vitals.fatigue / 100.0)) * 0.9;
            if let Some((tx, ty)) = target {
                let want = (ty - org.y).atan2(tx - org.x);
                org.heading = steer_toward(org.heading, want, 0.35);
            } else {
                org.heading = wrap_angle(org.heading + 0.05); // gentle wander
            }
            org.moving = true;
            org.x += org.heading.cos() * speed;
            org.y += org.heading.sin() * speed;
            org.gait += speed * 0.7;
            fx.moved = speed;
        }
        Action::Flee => {
            let target = organisms[org_idx].target_org.and_then(|tid| {
                organisms
                    .iter()
                    .find(|o| o.id == tid)
                    .map(|o| (o.x, o.y))
            });
            let org = &mut organisms[org_idx];
            let speed = org.genome.base_speed() * 1.15;
            if let Some((tx, ty)) = target {
                let want = (org.y - ty).atan2(org.x - tx);
                org.heading = steer_toward(org.heading, want, 0.45);
            }
            org.moving = true;
            org.x += org.heading.cos() * speed;
            org.y += org.heading.sin() * speed;
            org.gait += speed * 0.8;
            fx.moved = speed;
        }
        Action::Gather => {
            // nearest reachable food node
            let reach = organisms[org_idx].body.radius + cfg.resource_radius + 6.0;
            let (ox, oy) = (organisms[org_idx].x, organisms[org_idx].y);
            let mut best: Option<(usize, f32)> = None;
            for (j, r) in resources.iter().enumerate() {
                if r.kind != ResKind::Food || r.amount <= 0.5 {
                    continue;
                }
                let dx = r.x - ox;
                let dy = r.y - oy;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= reach {
                    match best {
                        Some((_, bd)) if bd <= d => {}
                        _ => best = Some((j, d)),
                    }
                }
            }
            if let Some((j, _)) = best {
                let take = 20.0f32.min(resources[j].amount);
                resources[j].amount -= take;
                let rx = resources[j].x;
                let ry = resources[j].y;
                let org = &mut organisms[org_idx];
                org.vitals.hunger = (org.vitals.hunger - take * 0.85).max(0.0);
                org.vitals.energy = (org.vitals.energy + take * 1.0).min(100.0);
                fx.ate = take;
                {
                    let name = org.name.clone();
                    events.push(
                        tick,
                        EventKind::Consume,
                        org.id,
                        None,
                        rx,
                        ry,
                        format!("{name} ate food (take={take:.1})"),
                    );
                }
                // discovery if this location is far from remembered food
                let known = org.memory.spatial.food;
                let far = known
                    .map(|(mx, my, _)| (mx - rx).powi(2) + (my - ry).powi(2) > 140.0 * 140.0)
                    .unwrap_or(true);
                if far {
                    let name = org.name.clone();
                    events.push(
                        tick,
                        EventKind::Discovery,
                        org.id,
                        None,
                        rx,
                        ry,
                        format!("{name} discovers a food source"),
                    );
                    org.memory.remember(Episode {
                        tick,
                        kind: MemKind::FoundFood,
                        salience: 1.0,
                        x: rx,
                        y: ry,
                        target: 0,
                        value: resources[j].amount / resources[j].max_amount,
                    });
                } else {
                    org.memory.remember(Episode {
                        tick,
                        kind: MemKind::FoundFood,
                        salience: 0.75,
                        x: rx,
                        y: ry,
                        target: 0,
                        value: 0.8,
                    });
                }
                org.memory.remember(Episode {
                    tick,
                    kind: MemKind::Ate,
                    salience: 0.55 + (take / 20.0) * 0.35,
                    x: rx,
                    y: ry,
                    target: 0,
                    value: take,
                });
            }
        }
        Action::Drink => {
            let reach = organisms[org_idx].body.radius + cfg.resource_radius + 6.0;
            let (ox, oy) = (organisms[org_idx].x, organisms[org_idx].y);
            let mut best: Option<(usize, f32)> = None;
            for (j, r) in resources.iter().enumerate() {
                if r.kind != ResKind::Water || r.amount <= 0.5 {
                    continue;
                }
                let dx = r.x - ox;
                let dy = r.y - oy;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= reach {
                    match best {
                        Some((_, bd)) if bd <= d => {}
                        _ => best = Some((j, d)),
                    }
                }
            }
            if let Some((j, _)) = best {
                let take = 22.0f32.min(resources[j].amount);
                resources[j].amount -= take;
                let rx = resources[j].x;
                let ry = resources[j].y;
                let org = &mut organisms[org_idx];
                org.vitals.thirst = (org.vitals.thirst - take * 0.85).max(0.0);
                org.vitals.energy = (org.vitals.energy + take * 0.3).min(100.0);
                fx.drank = take;
                {
                    let name = org.name.clone();
                    events.push(
                        tick,
                        EventKind::Consume,
                        org.id,
                        None,
                        rx,
                        ry,
                        format!("{name} drank water (take={take:.1})"),
                    );
                }
                let known = org.memory.spatial.water;
                let far = known
                    .map(|(mx, my, _)| (mx - rx).powi(2) + (my - ry).powi(2) > 140.0 * 140.0)
                    .unwrap_or(true);
                if far {
                    let name = org.name.clone();
                    events.push(
                        tick,
                        EventKind::Discovery,
                        org.id,
                        None,
                        rx,
                        ry,
                        format!("{name} discovers a water source"),
                    );
                }
                org.memory.remember(Episode {
                    tick,
                    kind: MemKind::FoundWater,
                    salience: if far { 1.0 } else { 0.75 },
                    x: rx,
                    y: ry,
                    target: 0,
                    value: take,
                });
                org.memory.remember(Episode {
                    tick,
                    kind: MemKind::Drank,
                    salience: 0.55 + (take / 22.0) * 0.35,
                    x: rx,
                    y: ry,
                    target: 0,
                    value: take,
                });
            }
        }
        Action::Rest => {
            let org = &mut organisms[org_idx];
            org.resting = true;
        }
        Action::Signal => {
            let (sid, sx, sy, pattern, hearing, sname, last_evt) = {
                let org = &organisms[org_idx];
                (
                    org.id,
                    org.x,
                    org.y,
                    org.signal_pattern,
                    110.0 + org.genome.signal_strength() * 170.0,
                    org.name.clone(),
                    org.last_signal_event,
                )
            };
            let listeners: Vec<u64> = spatial
                .query_radius(sx, sy, hearing)
                .into_iter()
                .filter(|&id| id != sid)
                .collect();
            // B8 fix: telemetry only. The action itself is unchanged
            // (cost is charged below, listener memories always update);
            // a signal becomes a *world event* only when somebody can
            // actually hear it and the subject hasn't logged one within
            // the last 60 ticks. This stops event-log flooding (~5/tick)
            // without touching behavior or learning.
            let cooldown_ok = last_evt
                .map(|t| tick.saturating_sub(t) >= 60)
                .unwrap_or(true);
            if !listeners.is_empty() && cooldown_ok {
                events.push(
                    tick,
                    EventKind::Signal,
                    sid,
                    None,
                    sx,
                    sy,
                    format!("{sname} signals ({pattern:.2})"),
                );
                organisms[org_idx].last_signal_event = Some(tick);
            }
            for id in listeners {
                if let Some(li) = organisms.iter().position(|o| o.id == id) {
                    let listener = &mut organisms[li];
                    listener.memory.remember(Episode {
                        tick,
                        kind: MemKind::Signal,
                        salience: 0.55,
                        x: sx,
                        y: sy,
                        target: sid,
                        value: pattern,
                    });
                }
            }
        }
        Action::Idle => {}
    }

    // Bounds + energy cost.
    {
        let org = &mut organisms[org_idx];
        org.x = org.x.clamp(org.body.radius, width - org.body.radius);
        org.y = org.y.clamp(org.body.radius, height - org.body.radius);
        let scale = 1.0 / org.genome.metabolism();
        let move_mult = 1.0f32; // baseline activity factor already scales cost
        let cost = action_energy_cost(action, org.genome.body_size()) * scale * move_mult;
        org.vitals.energy = (org.vitals.energy - cost).max(0.0);
    }

    // Offspring flag (set by courtship later; reward pass runs before courtship,
    // so the bonus lands on the tick after birth — parents still get it via the
    // Mated/Offspring memories and energy cost, while the newborn's own learner
    // starts clean).
    let _ = rng;
    fx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::ALL as ALL_ACTIONS;

    #[test]
    fn light_cycle() {
        let cfg = SimConfig::default();
        let day_ticks = (cfg.day_length_ticks as f32 * (1.0 - cfg.night_fraction)) as u64;
        let mid_day = light_at(&cfg, day_ticks / 2);
        let mid_night = light_at(&cfg, day_ticks + (cfg.day_length_ticks - day_ticks) / 2);
        assert!(mid_day > 0.9);
        assert!(mid_night < 0.3);
    }

    fn light_at(cfg: &SimConfig, tick: u64) -> f32 {
        World::compute_light(tick, cfg)
    }

    #[test]
    fn spawn_places_everything() {
        let cfg = SimConfig::default();
        let mut w = World::new(cfg.clone());
        w.spawn_initial();
        assert_eq!(w.organisms.len(), cfg.initial_population);
        assert_eq!(
            w.resources.len(),
            cfg.food_nodes + cfg.water_nodes
        );
        assert!(w.events.total >= cfg.initial_population as u64);
        // positions inside bounds
        for o in &w.organisms {
            assert!(o.x >= 0.0 && o.x <= cfg.width);
            assert!(o.y >= 0.0 && o.y <= cfg.height);
        }
    }

    #[test]
    fn step_advances_and_keeps_population_sane() {
        let cfg = SimConfig::default();
        let mut w = World::new(cfg);
        w.spawn_initial();
        for _ in 0..300 {
            w.step();
        }
        assert_eq!(w.tick, 300);
        assert!(w.organisms.len() >= 1, "population should not instantly collapse");
        assert!(w.stats.history.len() == 300);
        // resources should have been consumed/regrown (amounts within bounds)
        for r in &w.resources {
            assert!(r.amount >= 0.0 && r.amount <= r.max_amount + 1e-3);
        }
    }

    #[test]
    fn spatial_hash_query() {
        let cfg = SimConfig::default();
        let mut w = World::new(cfg);
        w.spawn_initial();
        w.spatial.rebuild(&w.organisms);
        let o = &w.organisms[0];
        let ids = w.spatial.query_radius(o.x, o.y, 5000.0);
        assert!(ids.len() >= w.organisms.len()); // everything within huge radius
        let ids2 = w.spatial.query_radius(-1000.0, -1000.0, 10.0);
        assert!(ids2.is_empty());
    }

    #[test]
    fn deterministic_steps() {
        let mut cfg = SimConfig::default();
        cfg.initial_population = 15;
        cfg.seed = 12345;
        let mut a = World::new(cfg.clone());
        a.spawn_initial();
        let mut b = World::new(cfg);
        b.spawn_initial();
        for _ in 0..200 {
            a.step();
            b.step();
        }
        assert_eq!(a.organisms.len(), b.organisms.len());
        for (x, y) in a.organisms.iter().zip(b.organisms.iter()) {
            assert_eq!(x.id, y.id);
            assert_eq!(x.x.to_bits(), y.x.to_bits());
            assert_eq!(x.y.to_bits(), y.y.to_bits());
            assert_eq!(x.vitals, y.vitals);
        }
        assert_eq!(a.events.total, b.events.total);
    }

    #[test]
    fn all_actions_applicable() {
        let cfg = SimConfig::default();
        let mut w = World::new(cfg);
        w.spawn_initial();
        w.spatial.rebuild(&w.organisms);
        for (i, action) in ALL_ACTIONS.iter().enumerate() {
            let obs = Observation::default();
            let fx = apply_action(
                *action,
                i % w.organisms.len(),
                &mut w.organisms,
                &mut w.resources,
                &w.spatial,
                &mut w.events,
                &w.cfg,
                &mut w.rng,
                w.tick,
                &obs,
            );
            let _ = fx;
        }
        // still inside bounds
        for o in &w.organisms {
            assert!(o.x >= 0.0 && o.x <= w.cfg.width);
            assert!(o.y >= 0.0 && o.y <= w.cfg.height);
        }
    }
}

#[cfg(test)]
mod b3_b8_tests {
    use super::*;
    use crate::config::SimConfig;
    use crate::perception::Observation;

    fn signal_events(w: &World) -> usize {
        w.events
            .ring
            .iter()
            .filter(|e| e.kind == EventKind::Signal)
            .count()
    }

    fn maturity_events(w: &World) -> Vec<u64> {
        w.events
            .ring
            .iter()
            .filter(|e| e.kind == EventKind::Maturity)
            .map(|e| e.subject)
            .collect()
    }

    /// B3 regression: maturity events fire exactly once per organism.
    #[test]
    fn maturity_event_fires_once_per_organism() {
        let mut cfg = SimConfig::default();
        cfg.maturity_age_ticks = 10; // crossing at age 5..15 ticks
        cfg.courtship_base_prob = 0.0; // no newborns during the window
        cfg.event_history = 5000; // keep every event in the ring
        let mut world = World::new(cfg);
        world.spawn_initial();
        let n = world.organisms.len();

        for _ in 0..40 {
            world.step();
        }
        let mats = maturity_events(&world);
        assert_eq!(mats.len(), n, "one maturity event per founder");
        let mut uniq = mats.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), n, "no duplicate maturity events");
        assert!(
            world.events.ring.iter().filter(|e| e.kind == EventKind::Maturity)
                .all(|e| e.text.contains("reaches maturity"))
        );

        // Stepping much later must not re-announce.
        for _ in 0..60 {
            world.step();
        }
        assert_eq!(maturity_events(&world).len(), n, "no re-emission");
    }

    /// B8 regression: a signal with no listener, or logged within the
    /// 60-tick telemetry cooldown, produces NO event — while listener
    /// memory effects and the action itself remain unchanged.
    #[test]
    fn signal_event_needs_audience_and_respects_cooldown() {
        let mut cfg = SimConfig::default();
        cfg.event_history = 5000;
        let mut world = World::new(cfg);
        world.spawn_initial();

        // Keep a single organism at a known position.
        let mut a = world.organisms[0].clone();
        a.x = 500.0;
        a.y = 400.0;
        world.organisms.clear();
        world.organisms.push(a);
        world.spatial.rebuild(&world.organisms);
        let base = signal_events(&world);

        let mut rng = Rng::new(7);
        let obs = Observation::default();

        // Solo: action executes (cost charged) but no event fires.
        apply_action(
            Action::Signal, 0, &mut world.organisms, &mut world.resources,
            &world.spatial, &mut world.events, &world.cfg, &mut rng, 100, &obs,
        );
        assert_eq!(signal_events(&world), base, "no audience -> no event");
        assert!(world.organisms[0].last_signal_event.is_none());

        // Add a listener within hearing range.
        let mut b = world.organisms[0].clone();
        b.id = 999;
        b.x = 520.0;
        b.y = 400.0;
        b.memory.n_signals_received = 0;
        world.organisms.push(b);
        world.spatial.rebuild(&world.organisms);

        apply_action(
            Action::Signal, 0, &mut world.organisms, &mut world.resources,
            &world.spatial, &mut world.events, &world.cfg, &mut rng, 100, &obs,
        );
        assert_eq!(signal_events(&world), base + 1, "audience logs event");
        assert_eq!(world.organisms[0].last_signal_event, Some(100));
        assert_eq!(world.organisms[1].memory.n_signals_received, 1);

        // Same tick again: telemetry suppressed, listener still receives.
        apply_action(
            Action::Signal, 0, &mut world.organisms, &mut world.resources,
            &world.spatial, &mut world.events, &world.cfg, &mut rng, 100, &obs,
        );
        assert_eq!(
            signal_events(&world),
            base + 1,
            "cooldown suppresses duplicate telemetry"
        );
        assert_eq!(
            world.organisms[1].memory.n_signals_received,
            2,
            "listener effects are NOT gated by the telemetry cooldown"
        );

        // After the cooldown window the event fires again.
        apply_action(
            Action::Signal, 0, &mut world.organisms, &mut world.resources,
            &world.spatial, &mut world.events, &world.cfg, &mut rng, 160, &obs,
        );
        assert_eq!(signal_events(&world), base + 2, "cooldown expired");
    }
}

#[cfg(test)]
mod memory_ablation_tests {
    use super::*;
    use crate::config::SimConfig;

    fn same_vitals(a: &Organism, b: &Organism) -> bool {
        let (x, y) = (&a.vitals, &b.vitals);
        x.hunger == y.hunger
            && x.thirst == y.thirst
            && x.fatigue == y.fatigue
            && x.energy == y.energy
            && x.health == y.health
    }

    /// Requirement: identical initial genomes, states, environment,
    /// resource positions and RNG stream — the flag itself must not
    /// perturb anything at t=0.
    #[test]
    fn ablation_preserves_initial_state_exactly() {
        let mut ca = SimConfig::default();
        ca.seed = 77;
        let mut cb = ca.clone();
        cb.memory_ablated = true;

        let mut wa = World::new(ca);
        wa.spawn_initial();
        let mut wb = World::new(cb);
        wb.spawn_initial();

        assert_eq!(wa.resources.len(), wb.resources.len());
        for (ra, rb) in wa.resources.iter().zip(wb.resources.iter()) {
            assert_eq!(ra.id, rb.id);
            assert_eq!(ra.kind, rb.kind);
            assert_eq!(ra.x, rb.x);
            assert_eq!(ra.y, rb.y);
            assert_eq!(ra.amount, rb.amount);
            assert_eq!(ra.max_amount, rb.max_amount);
        }
        assert_eq!(wa.organisms.len(), wb.organisms.len());
        for (oa, ob) in wa.organisms.iter().zip(wb.organisms.iter()) {
            assert_eq!(oa.id, ob.id);
            assert_eq!(oa.name, ob.name);
            assert_eq!(oa.x, ob.x);
            assert_eq!(oa.y, ob.y);
            assert_eq!(oa.heading, ob.heading);
            assert_eq!(oa.generation, ob.generation);
            assert_eq!(format!("{:?}", oa.genome), format!("{:?}", ob.genome));
            assert!(same_vitals(oa, ob));
            assert!(!oa.memory.ablated);
            assert!(ob.memory.ablated);
        }
        // RNG streams identical (no draws consumed by the flag).
        let mut ra = wa.rng.clone();
        let mut rb = wb.rng.clone();
        for _ in 0..16 {
            assert_eq!(ra.next_u64(), rb.next_u64());
        }
        // Same seed -> identical event streams so far.
        let ea: Vec<_> = wa
            .events
            .ring
            .iter()
            .map(|e| (e.tick, e.kind.as_str(), e.subject, e.x, e.y))
            .collect();
        let eb: Vec<_> = wb
            .events
            .ring
            .iter()
            .map(|e| (e.tick, e.kind.as_str(), e.subject, e.x, e.y))
            .collect();
        assert_eq!(ea, eb);
    }

    /// Manipulation check: in an ablated run NO organism ever accumulates
    /// spatial or episodic memory, while a control run with the same seed
    /// does — proving the flag actually gates the memory path end-to-end.
    #[test]
    fn ablated_world_memory_stays_empty_control_populates() {
        let mut cfg = SimConfig::default();
        cfg.seed = 7;
        cfg.courtship_base_prob = 0.0; // keep populations fixed for the check
        let mut ablated = cfg.clone();
        ablated.memory_ablated = true;

        let mut wa = World::new(cfg);
        wa.spawn_initial();
        let mut wb = World::new(ablated);
        wb.spawn_initial();

        for _ in 0..300 {
            wa.step();
            wb.step();
        }
        for org in wb.organisms.iter() {
            assert!(org.memory.episodes.is_empty(), "ablated: no episodes");
            assert!(org.memory.spatial.food.is_none(), "ablated: no food cache");
            assert!(org.memory.spatial.water.is_none(), "ablated: no water cache");
            assert_eq!(org.memory.n_food_found, 0);
        }
        let control_uses_memory = wa.organisms.iter().any(|o| {
            !o.memory.episodes.is_empty()
                || o.memory.spatial.food.is_some()
                || o.memory.spatial.water.is_some()
                || o.memory.n_food_found > 0
        });
        assert!(
            control_uses_memory,
            "control run must populate memory within 300 ticks"
        );
    }

    /// Consume telemetry: successful Eat/Drink emits a Consume event at
    /// the resource position with the take amount (arm-independent
    /// ground truth for rediscovery/return/intake metrics).
    #[test]
    fn consume_events_carry_position_and_amount() {
        let mut cfg = SimConfig::default();
        cfg.seed = 3;
        let mut world = World::new(cfg);
        world.spawn_initial();
        let j = world
            .resources
            .iter()
            .position(|r| r.kind == ResKind::Food && r.amount > 25.0)
            .unwrap();
        let (rx, ry) = (world.resources[j].x, world.resources[j].y);
        let mut a = world.organisms[0].clone();
        a.x = rx;
        a.y = ry;
        a.vitals.hunger = 90.0;
        world.organisms.clear();
        world.organisms.push(a);
        world.spatial.rebuild(&world.organisms);

        let mut rng = Rng::new(11);
        let obs = crate::perception::Observation::default();
        let base = world
            .events
            .ring
            .iter()
            .filter(|e| e.kind == EventKind::Consume)
            .count();
        apply_action(
            Action::Gather,
            0,
            &mut world.organisms,
            &mut world.resources,
            &world.spatial,
            &mut world.events,
            &world.cfg,
            &mut rng,
            50,
            &obs,
        );
        let cons: Vec<_> = world
            .events
            .ring
            .iter()
            .filter(|e| e.kind == EventKind::Consume)
            .collect();
        assert_eq!(cons.len(), base + 1, "one consume event per successful eat");
        let e = cons.last().unwrap();
        assert_eq!(e.subject, world.organisms[0].id);
        assert_eq!(e.x, rx);
        assert_eq!(e.y, ry);
        assert!(e.text.contains("ate food (take="), "text: {}", e.text);
    }
}

#[cfg(test)]
mod env_perturbation_tests {
    use super::*;
    use crate::config::SimConfig;

    fn positions(w: &World) -> Vec<(f32, f32)> {
        w.resources.iter().map(|r| (r.x, r.y)).collect()
    }
    fn amounts(w: &World) -> Vec<f32> {
        w.resources.iter().map(|r| r.amount).collect()
    }

    /// Relocation: applies exactly once, moves every node, and both
    /// experimental arms (memory on/off) receive identical new positions.
    #[test]
    fn relocation_is_deterministic_and_arm_identical() {
        let mut ca = SimConfig::default();
        ca.seed = 77;
        ca.relocate_at = 5;
        let mut cb = ca.clone();
        cb.memory_ablated = true;

        let mut wa = World::new(ca);
        wa.spawn_initial();
        let mut wb = World::new(cb);
        wb.spawn_initial();
        assert_eq!(positions(&wa), positions(&wb), "identical spawn");

        for _ in 0..5 {
            wa.step();
            wb.step();
        }
        let after_a = positions(&wa);
        let after_b = positions(&wb);
        assert_eq!(after_a, after_b, "both arms relocate identically");
        // every node moved: recompute spawn positions by respawning a twin
        let mut wc = World::new({
            let mut c = SimConfig::default();
            c.seed = 77;
            c.relocate_at = 5;
            c
        });
        wc.spawn_initial();
        let spawn_pos = positions(&wc);
        for (a, b) in after_a.iter().zip(spawn_pos.iter()) {
            assert_ne!(a, b, "every node must move");
        }
        // single application: no further movement
        for _ in 0..5 {
            wa.step();
        }
        assert_eq!(positions(&wa), after_a, "relocation applies exactly once");
    }

    /// Depletion holds the configured FRACTION of nodes at exactly 0
    /// (regrowth and corpse nutrients overridden) until restore fills
    /// every node to max. Default fraction 0.75 is partial; 1.0 = blackout.
    #[test]
    fn depletion_holds_fraction_zero_until_restore() {
        let mut cfg = SimConfig::default();
        cfg.seed = 21;
        cfg.deplete_at = 5;
        cfg.restore_at = 12;
        cfg.initial_population = 0; // environment-only: no organisms consume
        let mut w = World::new(cfg);
        w.spawn_initial();
        for _ in 0..4 {
            w.step();
        }
        assert!(amounts(&w).iter().all(|&a| a > 0.0), "resources exist pre-depletion");
        let n = w.resources.len();
        w.step(); // tick 5: depleted (partial by default)
        let zeros = amounts(&w).iter().filter(|&&a| a == 0.0).count();
        assert!(zeros > 0, "some nodes depleted");
        assert!(zeros < n, "some nodes survive (default fraction 0.75)");
        for _ in 0..6 {
            w.step(); // ticks 6..11: regrowth must not leak on depleted nodes
        }
        let zeros2 = amounts(&w).iter().filter(|&&a| a == 0.0).count();
        assert_eq!(zeros2, zeros, "depleted set held at zero (regrowth suppressed)");
        w.step(); // tick 12: restore
        for (r, a) in w.resources.iter().zip(amounts(&w)) {
            assert_eq!(a, r.max_amount, "all nodes restored to max");
        }
        w.step();
        assert!(amounts(&w).iter().all(|&a| a > 0.0), "stays restored");
    }

    /// Complete blackout (deplete_fraction = 1.0): every node zero — the
    /// configuration used by the Phase-4 E2 blackout runs.
    #[test]
    fn blackout_fraction_one_zeroes_everything() {
        let mut cfg = SimConfig::default();
        cfg.seed = 21;
        cfg.deplete_at = 5;
        cfg.deplete_fraction = 1.0;
        cfg.initial_population = 0;
        let mut w = World::new(cfg);
        w.spawn_initial();
        for _ in 0..5 {
            w.step();
        }
        assert!(amounts(&w).iter().all(|&a| a == 0.0), "blackout zeroes all");
        for _ in 0..4 {
            w.step();
        }
        assert!(amounts(&w).iter().all(|&a| a == 0.0), "still zero (no restore)");
    }

    /// Depleted node selection is arm-identical (hash of seed+id).
    #[test]
    fn depleted_node_selection_is_arm_identical() {
        let mut ca = SimConfig::default();
        ca.seed = 33;
        ca.deplete_at = 3;
        let mut cb = ca.clone();
        cb.memory_ablated = true;
        let mut wa = World::new(ca);
        wa.spawn_initial();
        let mut wb = World::new(cb);
        wb.spawn_initial();
        for _ in 0..3 {
            wa.step();
            wb.step();
        }
        let za: Vec<bool> = amounts(&wa).iter().map(|&a| a == 0.0).collect();
        let zb: Vec<bool> = amounts(&wb).iter().map(|&a| a == 0.0).collect();
        assert_eq!(za, zb, "identical depleted set across arms");
        assert!(za.iter().any(|&z| z) && za.iter().any(|&z| !z));
        assert_eq!(wa.resources.len(), wb.resources.len());
        for (ra, rb) in wa.resources.iter().zip(wb.resources.iter()) {
            assert_eq!((ra.x, ra.y), (rb.x, rb.y));
        }
    }

    /// Goal/action marks: periodic interval + one per perturbation; default
    /// (interval 0, no perturbations) records nothing.
    #[test]
    fn goal_marks_recorded_only_when_configured() {
        let mut cfg = SimConfig::default();
        cfg.seed = 5;
        cfg.goal_mark_interval = 3;
        let mut w = World::new(cfg);
        w.spawn_initial();
        for _ in 0..10 {
            w.step();
        }
        let ticks: Vec<u64> = w.stats.goal_marks.iter().map(|m| m.tick).collect();
        assert_eq!(ticks, vec![3, 6, 9], "periodic marks at exact ticks");
        // cumulative and consistent
        let mut prev = [0u64; 8];
        for m in &w.stats.goal_marks {
            for i in 0..8 {
                assert!(m.goals[i] >= prev[i], "marks are cumulative");
            }
            prev = m.goals;
        }
        for i in 0..8 {
            assert!(w.stats.goal_counts[i] >= prev[i]);
        }

        // default config: no marks at all (behavior-preserving)
        let mut w2 = World::new(SimConfig::default());
        w2.spawn_initial();
        for _ in 0..10 {
            w2.step();
        }
        assert!(w2.stats.goal_marks.is_empty());

        // perturbation boundary adds a mark even with interval 0
        let mut cfg3 = SimConfig::default();
        cfg3.deplete_at = 5;
        let mut w3 = World::new(cfg3);
        w3.spawn_initial();
        for _ in 0..8 {
            w3.step();
        }
        assert_eq!(w3.stats.goal_marks.len(), 1);
        assert_eq!(w3.stats.goal_marks[0].tick, 5);
    }

    /// Clustered layout: deterministic across arms, distinct from default.
    #[test]
    fn clustered_layout_is_deterministic_and_distinct() {
        let mut ca = SimConfig::default();
        ca.seed = 99;
        ca.resource_layout = "clustered".to_string();
        let mut cb = ca.clone();
        cb.memory_ablated = true;

        let mut wa = World::new(ca);
        wa.spawn_initial();
        let mut wb = World::new(cb);
        wb.spawn_initial();
        assert_eq!(positions(&wa), positions(&wb), "arms share layout");
        assert_eq!(wa.resources.len(), wb.resources.len());

        let mut wd = World::new({
            let mut c = SimConfig::default();
            c.seed = 99;
            c
        });
        wd.spawn_initial();
        assert_eq!(wd.resources.len(), wa.resources.len(), "same node count");
        assert_ne!(
            positions(&wa),
            positions(&wd),
            "clustered differs from default scatter"
        );
    }
}
