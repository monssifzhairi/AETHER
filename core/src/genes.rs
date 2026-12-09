//! Genome: named scalar genes in [0,1] + neutral noise vector.
//!
//! Physical mappings live on the gene accessors (e.g. `vision_range()`).
//! Mutation and crossover operate only on genomes; policy weights are never
//! part of a genome (see docs/EVOLUTION.md).

use crate::json::Value;
use crate::rng::Rng;

/// Number of named genes.
pub const GENE_COUNT: usize = 24;
/// Neutral noise length (drift measurement + crossover material).
pub const NOISE_COUNT: usize = 16;

pub const GENE_NAMES: [&str; GENE_COUNT] = [
    "metabolism",
    "starvation_tolerance",
    "vision_range",
    "vision_angle",
    "memory_capacity",
    "base_speed",
    "body_size",
    "hunger_rate",
    "thirst_rate",
    "fatigue_rate",
    "limb_proportion",
    "pigmentation",
    "build",
    "curiosity",
    "aggression",
    "sociability",
    "caution",
    "persistence",
    "offspring_investment",
    "maturity_age",
    "plasticity",
    "exploration",
    "mutation_rate",
    "signal_strength",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Genome {
    /// Named genes, aligned with `GENE_NAMES`.
    pub g: [f32; GENE_COUNT],
    pub noise: [f32; NOISE_COUNT],
}

pub fn gene_index(name: &str) -> Option<usize> {
    GENE_NAMES.iter().position(|&n| n == name)
}

impl Genome {
    pub fn random(rng: &mut Rng) -> Genome {
        let mut g = [0.5f32; GENE_COUNT];
        for slot in g.iter_mut() {
            *slot = rng.range_f32(0.2, 0.8);
        }
        let mut noise = [0.0f32; NOISE_COUNT];
        for slot in noise.iter_mut() {
            *slot = rng.range_f32(-1.0, 1.0);
        }
        Genome { g, noise }
    }

    #[inline]
    pub fn get(&self, idx: usize) -> f32 {
        self.g[idx]
    }

    pub fn set_by_name(&mut self, name: &str, v: f64) -> bool {
        if let Some(i) = gene_index(name) {
            self.g[i] = (v as f32).clamp(0.0, 1.0);
            true
        } else {
            false
        }
    }

    pub fn by_name(&self, name: &str) -> Option<f32> {
        gene_index(name).map(|i| self.g[i])
    }

    // ---------------------------------------------------- physical maps ----

    pub fn metabolism(&self) -> f32 {
        0.6 + self.g[0] * 0.8 // energy efficiency multiplier (higher = cheaper)
    }
    pub fn starvation_tolerance(&self) -> f32 {
        self.g[1]
    }
    pub fn vision_range(&self) -> f32 {
        70.0 + self.g[2] * 150.0
    }
    pub fn vision_angle(&self) -> f32 {
        0.9 + self.g[3] * 2.6 // radians (full-ish cone at high value)
    }
    pub fn memory_capacity(&self) -> usize {
        (8.0 + self.g[4] * 40.0) as usize
    }
    pub fn base_speed(&self) -> f32 {
        0.7 + self.g[5] * 1.9
    }
    pub fn body_size(&self) -> f32 {
        0.75 + self.g[6] * 0.7
    }
    pub fn hunger_rate_mul(&self) -> f32 {
        0.6 + self.g[7] * 0.9
    }
    pub fn thirst_rate_mul(&self) -> f32 {
        0.6 + self.g[8] * 0.9
    }
    pub fn fatigue_rate_mul(&self) -> f32 {
        0.6 + self.g[9] * 0.9
    }
    pub fn limb_proportion(&self) -> f32 {
        0.8 + self.g[10] * 0.5
    }
    pub fn pigmentation(&self) -> f32 {
        self.g[11]
    }
    pub fn build(&self) -> f32 {
        self.g[12]
    }
    pub fn curiosity(&self) -> f32 {
        self.g[13]
    }
    pub fn aggression(&self) -> f32 {
        self.g[14]
    }
    pub fn sociability(&self) -> f32 {
        self.g[15]
    }
    pub fn caution(&self) -> f32 {
        self.g[16]
    }
    pub fn persistence(&self) -> f32 {
        self.g[17]
    }
    pub fn offspring_investment(&self) -> f32 {
        self.g[18]
    }
    pub fn maturity_age_frac(&self) -> f32 {
        0.5 + self.g[19] * 1.0 // fraction of maturity base
    }
    pub fn plasticity(&self) -> f32 {
        0.05 + self.g[20] * 0.95
    }
    pub fn exploration(&self) -> f32 {
        self.g[21]
    }
    pub fn mutation_rate(&self) -> f32 {
        self.g[22]
    }
    pub fn signal_strength(&self) -> f32 {
        self.g[23]
    }

    // -------------------------------------------------------- operators ----

    /// Gaussian mutation scaled by the genome's mutation rate and a global scale.
    pub fn mutate(&mut self, rng: &mut Rng, mutation_scale: f64) {
        let rate = self.mutation_rate() as f64 * mutation_scale;
        for (i, gene) in self.g.iter_mut().enumerate() {
            let local = match i {
                // morphology genes mutate a bit more freely (visual diversity)
                10 | 11 | 12 => 1.4,
                _ => 1.0,
            };
            if rng.chance(rate * 0.35) {
                let step = rng.gauss(0.0, 0.12 * local);
                *gene = (*gene as f64 + step).clamp(0.0, 1.0) as f32;
            }
            if rng.chance(rate * 0.05) {
                // occasional large creep
                let step = if rng.chance(0.5) { 0.15 } else { -0.15 };
                *gene = (*gene as f64 + step).clamp(0.0, 1.0) as f32;
            }
        }
        for n in self.noise.iter_mut() {
            if rng.chance(rate * 0.25) {
                *n = (*n + rng.gauss_f32(0.0, 0.3)).clamp(-1.0, 1.0);
            }
        }
    }

    /// Uniform blend crossover: per-gene pick from A or B (10% blend).
    pub fn crossover(rng: &mut Rng, a: &Genome, b: &Genome) -> Genome {
        let mut out = a.clone();
        for i in 0..GENE_COUNT {
            out.g[i] = if rng.chance(0.10) {
                (a.g[i] + b.g[i]) * 0.5
            } else if rng.chance(0.5) {
                a.g[i]
            } else {
                b.g[i]
            };
        }
        for i in 0..NOISE_COUNT {
            out.noise[i] = if rng.chance(0.5) {
                a.noise[i]
            } else {
                b.noise[i]
            };
        }
        out
    }

    /// Mean normalized L1 distance in [0,1]: 0 = identical, 1 = maximally distinct.
    pub fn distance(a: &Genome, b: &Genome) -> f32 {
        let mut acc = 0.0f32;
        for i in 0..GENE_COUNT {
            acc += (a.g[i] - b.g[i]).abs();
        }
        for i in 0..NOISE_COUNT {
            acc += (a.noise[i] - b.noise[i]).abs() * 0.5;
        }
        acc / (GENE_COUNT as f32 + NOISE_COUNT as f32 * 0.5)
    }

    pub fn to_json(&self) -> Value {
        let mut genes = Vec::with_capacity(GENE_COUNT);
        for v in self.g.iter() {
            genes.push(Value::num(*v as f64));
        }
        let mut noise = Vec::with_capacity(NOISE_COUNT);
        for v in self.noise.iter() {
            noise.push(Value::num(*v as f64));
        }
        let mut o = Value::obj();
        o.push("genes", Value::Arr(genes));
        o.push("noise", Value::Arr(noise));
        o
    }

    pub fn from_json(v: &Value) -> Result<Genome, String> {
        let genes_v = v.get("genes").and_then(|x| x.as_arr()).ok_or("missing genes")?;
        if genes_v.len() != GENE_COUNT {
            return Err(format!("expected {GENE_COUNT} genes, got {}", genes_v.len()));
        }
        let mut g = [0.5f32; GENE_COUNT];
        for (i, item) in genes_v.iter().enumerate() {
            g[i] = item.as_f64().ok_or("gene must be number")? as f32;
        }
        let mut noise = [0.0f32; NOISE_COUNT];
        if let Some(nv) = v.get("noise").and_then(|x| x.as_arr()) {
            for (i, item) in nv.iter().enumerate().take(NOISE_COUNT) {
                noise[i] = item.as_f64().ok_or("noise must be number")? as f32;
            }
        }
        Ok(Genome { g, noise })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_in_range() {
        let mut rng = Rng::new(1);
        for _ in 0..100 {
            let g = Genome::random(&mut rng);
            for v in g.g.iter() {
                assert!((0.0..=1.0).contains(v));
            }
            assert!(g.vision_range() >= 70.0 && g.vision_range() <= 220.0);
        }
    }

    #[test]
    fn mutation_changes_and_clamps() {
        let mut rng = Rng::new(2);
        let mut g = Genome::random(&mut rng);
        let before = g.clone();
        g.mutate(&mut rng, 5.0); // amplified so changes are near-certain
        assert_ne!(g.g, before.g);
        for v in g.g.iter() {
            assert!((0.0..=1.0).contains(v));
        }
    }

    #[test]
    fn crossover_inherits() {
        let mut rng = Rng::new(3);
        let a = Genome::random(&mut rng);
        let b = Genome::random(&mut rng);
        let mut any_a = false;
        let mut any_b = false;
        for _ in 0..10 {
            let c = Genome::crossover(&mut rng, &a, &b);
            for i in 0..GENE_COUNT {
                if c.g[i] == a.g[i] {
                    any_a = true;
                }
                if c.g[i] == b.g[i] {
                    any_b = true;
                }
            }
        }
        assert!(any_a && any_b);
        assert!(Genome::distance(&a, &a) < 1e-6);
        assert!(Genome::distance(&a, &b) > 0.0);
    }

    #[test]
    fn json_roundtrip() {
        let mut rng = Rng::new(4);
        let g = Genome::random(&mut rng);
        let back = Genome::from_json(&g.to_json()).unwrap();
        assert_eq!(g, back);
    }

    #[test]
    fn gene_lookup() {
        let mut rng = Rng::new(5);
        let mut g = Genome::random(&mut rng);
        assert!(g.set_by_name("plasticity", 0.9));
        assert!((g.plasticity() - (0.05 + 0.9 * 0.95)).abs() < 1e-5);
        assert!(!g.set_by_name("bogus", 0.5));
    }
}
