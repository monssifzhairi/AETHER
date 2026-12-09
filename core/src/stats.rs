//! Population statistics: aggregates, genetic diversity, generation tracking.

use crate::genes::{Genome, GENE_COUNT};
use crate::json::Value;
use crate::organism::Organism;
use crate::rng::Rng;

#[derive(Clone, Debug, PartialEq)]
pub struct TickStats {
    pub tick: u64,
    pub population: u32,
    pub births: u64,
    pub deaths: u64,
    pub mean_age: f64,
    pub mean_generation: f64,
    pub max_generation: u32,
    pub diversity: f64,
    pub mean_energy: f64,
    pub mean_hunger: f64,
    pub mean_thirst: f64,
    pub mean_fatigue: f64,
    pub mean_health: f64,
    pub mean_reward: f64,
    pub light: f64,
}

impl TickStats {
    pub fn to_json(&self) -> Value {
        let mut o = Value::obj();
        o.push("tick", Value::num(self.tick as f64));
        o.push("population", Value::num(self.population as f64));
        o.push("births", Value::num(self.births as f64));
        o.push("deaths", Value::num(self.deaths as f64));
        o.push("mean_age", Value::num(self.mean_age));
        o.push("mean_generation", Value::num(self.mean_generation));
        o.push("max_generation", Value::num(self.max_generation as f64));
        o.push("diversity", Value::num(self.diversity));
        o.push("mean_energy", Value::num(self.mean_energy));
        o.push("mean_hunger", Value::num(self.mean_hunger));
        o.push("mean_thirst", Value::num(self.mean_thirst));
        o.push("mean_fatigue", Value::num(self.mean_fatigue));
        o.push("mean_health", Value::num(self.mean_health));
        o.push("mean_reward", Value::num(self.mean_reward));
        o.push("light", Value::num(self.light));
        o
    }
}

#[derive(Clone, Debug)]
pub struct StatsTracker {
    pub history: Vec<TickStats>,
    pub total_births: u64,
    pub total_deaths: u64,
    /// Per-gene variance across the current population (selection/drift signal).
    pub gene_variance: Vec<f64>,
    /// Cumulative action histogram (behavioral mix for experiments).
    pub action_counts: [u64; 10],
    /// Cumulative goal histogram.
    pub goal_counts: [u64; 8],
    /// Telemetry marks: cumulative counts at perturbation boundaries and
    /// every `goal_mark_interval` ticks (Phase-4 windowed analysis).
    /// Pure telemetry — never read by simulation logic.
    pub goal_marks: Vec<CountsMark>,
    pairs_sampled_per_tick: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CountsMark {
    pub tick: u64,
    pub goals: [u64; 8],
    pub actions: [u64; 10],
}

impl StatsTracker {
    pub fn new() -> StatsTracker {
        StatsTracker {
            history: Vec::new(),
            total_births: 0,
            total_deaths: 0,
            gene_variance: vec![0.0; GENE_COUNT],
            action_counts: [0; 10],
            goal_counts: [0; 8],
            goal_marks: Vec::new(),
            pairs_sampled_per_tick: 256,
        }
    }

    /// Record cumulative goal/action counts at this tick (telemetry only).
    pub fn push_mark(&mut self, tick: u64) {
        let goals = self.goal_counts;
        let actions = self.action_counts;
        self.goal_marks.push(CountsMark {
            tick,
            goals,
            actions,
        });
    }

    /// Mean normalized pairwise genome distance in [0,1].
    pub fn diversity(organisms: &[Organism], rng: &mut Rng, samples: usize) -> f64 {
        let n = organisms.len();
        if n < 2 {
            return 0.0;
        }
        let max_pairs = n * (n - 1) / 2;
        let k = samples.min(max_pairs);
        let mut acc = 0.0f64;
        for _ in 0..k {
            let i = rng.below(n);
            let mut j = rng.below(n - 1);
            if j >= i {
                j += 1;
            }
            acc += Genome::distance(&organisms[i].genome, &organisms[j].genome) as f64;
        }
        acc / k as f64
    }

    fn gene_vars(organisms: &[Organism]) -> Vec<f64> {
        let n = organisms.len();
        let mut vars = vec![0.0; GENE_COUNT];
        if n < 2 {
            return vars;
        }
        let mut means = vec![0.0f64; GENE_COUNT];
        for o in organisms {
            for (g, m) in o.genome.g.iter().zip(means.iter_mut()) {
                *m += *g as f64;
            }
        }
        for m in means.iter_mut() {
            *m /= n as f64;
        }
        for o in organisms {
            for (gi, g) in o.genome.g.iter().enumerate() {
                let d = *g as f64 - means[gi];
                vars[gi] += d * d;
            }
        }
        for v in vars.iter_mut() {
            *v /= n as f64;
        }
        vars
    }

    /// Compute this tick's stats and append to history.
    pub fn compute(
        &mut self,
        organisms: &[Organism],
        tick: u64,
        light: f32,
        rng: &mut Rng,
    ) -> TickStats {
        let n = organisms.len();
        let (mean_age, mean_gen, max_gen, mean_energy, mean_hunger, mean_thirst, mean_fatigue,
            mean_health, mean_reward) = if n == 0 {
            (0.0, 0.0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        } else {
            let mut acc = [0.0f64; 8];
            let mut maxg = 0u32;
            for o in organisms {
                acc[0] += o.birth_tick as f64; // placeholder, age computed below
                acc[1] += o.generation as f64;
                acc[2] += o.vitals.energy as f64;
                acc[3] += o.vitals.hunger as f64;
                acc[4] += o.vitals.thirst as f64;
                acc[5] += o.vitals.fatigue as f64;
                acc[6] += o.vitals.health as f64;
                acc[7] += o.learner.cumulative_reward;
                maxg = maxg.max(o.generation);
            }
            // age needs tick; recompute properly:
            let mean_birth = acc[0] / n as f64;
            let mean_age = tick as f64 - mean_birth;
            (
                mean_age,
                acc[1] / n as f64,
                maxg,
                acc[2] / n as f64,
                acc[3] / n as f64,
                acc[4] / n as f64,
                acc[5] / n as f64,
                acc[6] / n as f64,
                acc[7] / n as f64,
            )
        };

        let diversity = Self::diversity(organisms, rng, self.pairs_sampled_per_tick);
        self.gene_variance = Self::gene_vars(organisms);

        let stats = TickStats {
            tick,
            population: n as u32,
            births: self.total_births,
            deaths: self.total_deaths,
            mean_age,
            mean_generation: mean_gen,
            max_generation: max_gen,
            diversity,
            mean_energy,
            mean_hunger,
            mean_thirst,
            mean_fatigue,
            mean_health,
            mean_reward,
            light: light as f64,
        };
        self.history.push(stats.clone());
        stats
    }

    pub fn latest(&self) -> Option<&TickStats> {
        self.history.last()
    }

    /// Compact history for the timeline (evenly sampled down to `max_points`).
    pub fn timeline_json(&self, max_points: usize) -> Value {
        let h = &self.history;
        if h.is_empty() {
            return Value::Arr(vec![]);
        }
        let step = (h.len() / max_points.max(1)).max(1);
        let mut out = Vec::new();
        for s in h.iter().step_by(step) {
            let mut o = Value::obj();
            o.push("tick", Value::num(s.tick as f64));
            o.push("population", Value::num(s.population as f64));
            o.push("births", Value::num(s.births as f64));
            o.push("deaths", Value::num(s.deaths as f64));
            o.push("diversity", Value::num(s.diversity));
            o.push("mean_energy", Value::num(s.mean_energy));
            o.push("mean_reward", Value::num(s.mean_reward));
            o.push("mean_generation", Value::num(s.mean_generation));
            o.push("max_generation", Value::num(s.max_generation as f64));
            out.push(o);
        }
        // Always include the final point.
        if let Some(last) = h.last() {
            if out
                .last()
                .and_then(|v| v.get("tick"))
                .and_then(|t| t.as_f64())
                != Some(last.tick as f64)
            {
                let mut o = Value::obj();
                o.push("tick", Value::num(last.tick as f64));
                o.push("population", Value::num(last.population as f64));
                o.push("births", Value::num(last.births as f64));
                o.push("deaths", Value::num(last.deaths as f64));
                o.push("diversity", Value::num(last.diversity));
                o.push("mean_energy", Value::num(last.mean_energy));
                o.push("mean_reward", Value::num(last.mean_reward));
                o.push("mean_generation", Value::num(last.mean_generation));
                o.push("max_generation", Value::num(last.max_generation as f64));
                out.push(o);
            }
        }
        Value::Arr(out)
    }
}

impl Default for StatsTracker {
    fn default() -> Self {
        StatsTracker::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SimConfig;
    use crate::world::World;

    #[test]
    fn empty_population_stats() {
        let mut t = StatsTracker::new();
        let mut rng = Rng::new(1);
        let s = t.compute(&[], 10, 1.0, &mut rng);
        assert_eq!(s.population, 0);
        assert_eq!(s.diversity, 0.0);
    }

    #[test]
    fn stats_on_spawned_population() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let mut t = StatsTracker::new();
        let s = t.compute(&world.organisms, 1, 1.0, &mut world.rng);
        assert_eq!(s.population as usize, world.organisms.len());
        assert!(s.mean_energy > 0.0);
        assert!(s.diversity > 0.0, "random genomes should be diverse");
        assert_eq!(t.history.len(), 1);
    }

    #[test]
    fn identical_genomes_zero_diversity() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let g = world.organisms[0].genome.clone();
        for o in world.organisms.iter_mut() {
            o.genome = g.clone();
        }
        let mut rng = Rng::new(3);
        let d = StatsTracker::diversity(&world.organisms, &mut rng, 128);
        assert!(d < 1e-6, "clones must have zero diversity, got {d}");
    }

    #[test]
    fn timeline_downsamples() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        let mut t = StatsTracker::new();
        for tick in 0..500u64 {
            t.compute(&world.organisms, tick, 1.0, &mut world.rng);
        }
        let tl = t.timeline_json(50);
        let arr = tl.as_arr().unwrap();
        assert!(arr.len() <= 52);
        assert!(arr.len() >= 50);
    }
}
