//! Deterministic PRNG: xoshiro256++ seeded through SplitMix64.
//!
//! Every random draw in the simulation goes through this type, so a run is a
//! pure function of `(config, seed)`. `fork()` derives independent child
//! streams (used per-subsystem / per-organism) without perturbing the parent.

#[derive(Clone, Debug)]
pub struct Rng {
    s: [u64; 4],
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut sm = seed;
        let mut s = [0u64; 4];
        for slot in s.iter_mut() {
            *slot = splitmix64(&mut sm);
        }
        if s.iter().all(|&x| x == 0) {
            s[0] = 0x9E3779B97F4A7C15;
        }
        Rng { s }
    }

    /// Derive an independent child stream (does not advance the parent).
    pub fn fork(&self) -> Rng {
        let mut sm = self.s[0] ^ self.s[3].rotate_left(17);
        let mut s = [0u64; 4];
        for slot in s.iter_mut() {
            *slot = splitmix64(&mut sm);
        }
        Rng { s }
    }

    /// Derive a child stream deterministically tagged with `tag` (e.g. organism id).
    pub fn fork_tagged(&self, tag: u64) -> Rng {
        let mut sm = self.s[0]
            ^ self.s[1].wrapping_mul(0x2545F4914F6CDD1D)
            ^ tag.wrapping_mul(0x9E3779B97F4A7C15);
        let mut s = [0u64; 4];
        for slot in s.iter_mut() {
            *slot = splitmix64(&mut sm);
        }
        if s.iter().all(|&x| x == 0) {
            s[0] = tag | 1;
        }
        Rng { s }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[0]
            .wrapping_add(self.s[3])
            .rotate_left(23)
            .wrapping_add(self.s[0]);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// Uniform in [0, 1).
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        // 53 high-quality bits
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        self.next_f64() as f32
    }

    /// Uniform in [lo, hi).
    pub fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        lo + self.next_f64() * (hi - lo)
    }

    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.next_f32() * (hi - lo)
    }

    /// Uniform integer in [0, n). n must be > 0.
    pub fn below(&mut self, n: usize) -> usize {
        debug_assert!(n > 0);
        (self.next_u64() % n as u64) as usize
    }

    /// Uniform integer in [lo, hi] (inclusive).
    pub fn range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        let span = (hi - lo + 1) as u64;
        lo + (self.next_u64() % span) as i32
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.next_f64() < p
    }

    /// Standard normal via Box–Muller (one draw, discards the pair mate).
    pub fn gauss(&mut self, mean: f64, std: f64) -> f64 {
        let u1 = self.next_f64().max(f64::EPSILON);
        let u2 = self.next_f64();
        let r = (-2.0 * u1.ln()).sqrt();
        let theta = 2.0 * std::f64::consts::PI * u2;
        mean + std * r * theta.cos()
    }

    pub fn gauss_f32(&mut self, mean: f32, std: f32) -> f32 {
        self.gauss(mean as f64, std as f64) as f32
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn different_seeds_differ() {
        let mut a = Rng::new(1);
        let mut b = Rng::new(2);
        assert_ne!(a.next_u64(), b.next_u64());
    }

    #[test]
    fn uniform_bounds() {
        let mut r = Rng::new(7);
        for _ in 0..10_000 {
            let x = r.next_f64();
            assert!((0.0..1.0).contains(&x));
            let i = r.below(10);
            assert!(i < 10);
        }
    }

    #[test]
    fn gauss_moments() {
        let mut r = Rng::new(9);
        let n = 20_000;
        let mut sum = 0.0;
        let mut sum2 = 0.0;
        for _ in 0..n {
            let x = r.gauss(0.0, 1.0);
            sum += x;
            sum2 += x * x;
        }
        let mean = sum / n as f64;
        let var = sum2 / n as f64 - mean * mean;
        assert!(mean.abs() < 0.05, "mean {mean}");
        assert!((0.9..1.1).contains(&var), "var {var}");
    }

    #[test]
    fn fork_is_stable_and_independent() {
        let base = Rng::new(5);
        let f1 = base.fork_tagged(100);
        let f2 = base.fork_tagged(100);
        let f3 = base.fork_tagged(101);
        let mut x = f1;
        let mut y = f2;
        let mut z = f3;
        assert_eq!(x.next_u64(), y.next_u64());
        assert_ne!(x.next_u64(), z.next_u64());
    }
}

/// Pure splitmix64 finalizer (by value). Used by experimental environment
/// perturbations (Phase 4) so both experimental arms receive byte-identical
/// layouts from the same seed WITHOUT consuming the simulation RNG stream.
pub fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E3779B97F4A7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

/// Deterministic value in [0, 1) from (seed, tag, index).
pub fn det_unit(seed: u64, tag: u64, i: u64) -> f32 {
    let h = mix64(seed ^ mix64(tag.wrapping_mul(0x9E3779B97F4A7C15) ^ i));
    ((h >> 40) as f32) / ((1u64 << 24) as f32)
}

#[cfg(test)]
mod det_tests {
    use super::*;

    #[test]
    fn det_unit_is_deterministic_and_bounded() {
        for i in 0..64 {
            let a = det_unit(42, 1, i);
            assert_eq!(a, det_unit(42, 1, i));
            assert!((0.0..1.0).contains(&a));
        }
        assert_ne!(det_unit(42, 1, 5), det_unit(43, 1, 5));
        assert_ne!(det_unit(42, 1, 5), det_unit(42, 2, 5));
    }
}
