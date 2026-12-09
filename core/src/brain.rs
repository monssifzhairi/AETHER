//! Tiny multilayer perceptron policy (std-only).
//!
//! Architecture: `INPUT → HIDDEN (tanh) → OUTPUT (logits)`.
//! Sampling uses softmax(logits / T). Learning backpropagates the
//! REINFORCE gradient `advantage · ∇ log π(a|s)` through the same graph.
//! Brains are per-organism and **never inherited**.

use crate::json::Value;
use crate::rng::Rng;

pub const N_IN: usize = 26;
pub const N_HIDDEN: usize = 16;
pub const N_OUT: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Brain {
    /// W1: [N_HIDDEN × N_IN]
    w1: Vec<f32>,
    b1: Vec<f32>,
    /// W2: [N_OUT × N_HIDDEN]
    w2: Vec<f32>,
    b2: Vec<f32>,
}

impl Brain {
    /// Deterministic random init derived from `rng` (caller passes a stream
    /// tagged with the organism id — not inherited from parents).
    pub fn random_init(rng: &mut Rng) -> Brain {
        let s1 = (1.0f32 / N_IN as f32).sqrt();
        let s2 = (1.0f32 / N_HIDDEN as f32).sqrt();
        let w1: Vec<f32> = (0..N_HIDDEN * N_IN)
            .map(|_| rng.gauss_f32(0.0, s1))
            .collect();
        let b1: Vec<f32> = (0..N_HIDDEN).map(|_| 0.0).collect();
        let w2: Vec<f32> = (0..N_OUT * N_HIDDEN)
            .map(|_| rng.gauss_f32(0.0, s2))
            .collect();
        let b2: Vec<f32> = (0..N_OUT).map(|_| 0.0).collect();
        Brain { w1, b1, w2, b2 }
    }

    /// Forward pass returning raw logits.
    pub fn logits(&self, input: &[f32]) -> Vec<f32> {
        debug_assert_eq!(input.len(), N_IN);
        let hidden = self.hidden(input);
        self.output(&hidden)
    }

    fn hidden(&self, input: &[f32]) -> Vec<f32> {
        let mut h = vec![0.0f32; N_HIDDEN];
        for (j, hb) in h.iter_mut().enumerate() {
            let row = &self.w1[j * N_IN..(j + 1) * N_IN];
            let mut acc = self.b1[j];
            for k in 0..N_IN {
                acc += row[k] * input[k];
            }
            *hb = acc.tanh();
        }
        h
    }

    fn output(&self, hidden: &[f32]) -> Vec<f32> {
        let mut o = vec![0.0f32; N_OUT];
        for (j, ob) in o.iter_mut().enumerate() {
            let row = &self.w2[j * N_HIDDEN..(j + 1) * N_HIDDEN];
            let mut acc = self.b2[j];
            for k in 0..N_HIDDEN {
                acc += row[k] * hidden[k];
            }
            *ob = acc;
        }
        o
    }

    /// Softmax over logits with temperature `t > 0`.
    pub fn probs(logits: &[f32], temperature: f32) -> Vec<f32> {
        let t = temperature.max(0.05);
        let scaled: Vec<f32> = logits.iter().map(|l| l / t).collect();
        let max = scaled.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let exps: Vec<f32> = scaled.iter().map(|l| (l - max).exp()).collect();
        let sum: f32 = exps.iter().sum::<f32>().max(1e-9);
        exps.iter().map(|e| e / sum).collect()
    }

    /// Sample an action index from the softmax distribution.
    pub fn sample(&self, logits: &[f32], temperature: f32, rng: &mut Rng) -> usize {
        let probs = Self::probs(logits, temperature);
        let r = rng.next_f32();
        let mut acc = 0.0f32;
        for (i, p) in probs.iter().enumerate() {
            acc += p;
            if r <= acc {
                return i;
            }
        }
        probs.len() - 1
    }

    /// One REINFORCE step: ascent on `advantage · log π(action | input)`.
    /// `temperature` must match the sampling temperature.
    pub fn reinforce(
        &mut self,
        input: &[f32],
        action: usize,
        advantage: f32,
        temperature: f32,
        lr: f32,
    ) {
        if advantage == 0.0 {
            return;
        }
        let t = temperature.max(0.05);
        let logits = self.logits(input);
        let probs = Self::probs(&logits, t);
        let hidden = self.hidden(input);

        // dL/dlogit_j = adv * (δ_aj - p_j) / t   (ascent on adv * log π)
        let mut dlogit = vec![0.0f32; N_OUT];
        for (j, d) in dlogit.iter_mut().enumerate() {
            let target = if j == action { 1.0 } else { 0.0 };
            *d = advantage * (target - probs[j]) / t;
        }

        // W2 / b2
        for j in 0..N_OUT {
            let row = &mut self.w2[j * N_HIDDEN..(j + 1) * N_HIDDEN];
            for k in 0..N_HIDDEN {
                row[k] += lr * dlogit[j] * hidden[k];
            }
            self.b2[j] += lr * dlogit[j];
        }

        // backprop into hidden
        let mut dhidden = vec![0.0f32; N_HIDDEN];
        for h in 0..N_HIDDEN {
            let mut acc = 0.0f32;
            for j in 0..N_OUT {
                acc += dlogit[j] * self.w2[j * N_HIDDEN + h];
            }
            dhidden[h] = acc * (1.0 - hidden[h] * hidden[h]);
        }

        // W1 / b1
        for h in 0..N_HIDDEN {
            let row = &mut self.w1[h * N_IN..(h + 1) * N_IN];
            for i in 0..N_IN {
                row[i] += lr * dhidden[h] * input[i];
            }
            self.b1[h] += lr * dhidden[h];
        }

        // stability clamp
        for w in self.w1.iter_mut().chain(self.w2.iter_mut()) {
            *w = w.clamp(-6.0, 6.0);
        }
    }

    /// Parameter count (for inspect messages).
    pub fn param_count(&self) -> usize {
        self.w1.len() + self.b1.len() + self.w2.len() + self.b2.len()
    }

    /// Frobenius-ish magnitude (learning-health monitoring).
    pub fn norm(&self) -> f32 {
        let s: f32 = self
            .w1
            .iter()
            .chain(self.w2.iter())
            .map(|w| w * w)
            .sum();
        s.sqrt()
    }

    pub fn to_json(&self) -> Value {
        let mut o = Value::obj();
        o.push("params", Value::num(self.param_count() as f64));
        o.push("norm", Value::num(self.norm() as f64));
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_deterministic() {
        let mut rng = Rng::new(11);
        let b = Brain::random_init(&mut rng);
        let input: Vec<f32> = (0..N_IN).map(|i| i as f32 / N_IN as f32).collect();
        let a = b.logits(&input);
        let c = b.logits(&input);
        assert_eq!(a, c);
        assert_eq!(a.len(), N_OUT);
    }

    #[test]
    fn probs_sum_to_one() {
        let logits = vec![0.3f32, -1.2, 2.5, 0.0, 0.7, -0.4, 1.1, 0.2, -2.0, 0.9];
        let p = Brain::probs(&logits, 1.0);
        let sum: f32 = p.iter().sum();
        assert!((sum - 1.0).abs() < 1e-5);
        assert!(p.iter().all(|x| *x >= 0.0));
    }

    #[test]
    fn reinforce_moves_toward_action() {
        let mut rng = Rng::new(12);
        let mut b = Brain::random_init(&mut rng);
        let input: Vec<f32> = vec![0.5; N_IN];
        let target = 3usize;
        let before = b.logits(&input);
        let p_before = Brain::probs(&before, 1.0)[target];
        for _ in 0..200 {
            b.reinforce(&input, target, 1.0, 1.0, 0.05);
        }
        let after = b.logits(&input);
        let p_after = Brain::probs(&after, 1.0)[target];
        assert!(
            p_after > p_before + 0.05,
            "p_before={p_before} p_after={p_after}"
        );
    }

    #[test]
    fn negative_advantage_decreases_prob() {
        let mut rng = Rng::new(13);
        let mut b = Brain::random_init(&mut rng);
        let input: Vec<f32> = vec![0.2; N_IN];
        let target = 5usize;
        let p_before = Brain::probs(&b.logits(&input), 1.0)[target];
        for _ in 0..200 {
            b.reinforce(&input, target, -1.0, 1.0, 0.05);
        }
        let p_after = Brain::probs(&b.logits(&input), 1.0)[target];
        assert!(p_after < p_before - 0.05);
    }

    #[test]
    fn stable_under_many_updates() {
        let mut rng = Rng::new(14);
        let mut b = Brain::random_init(&mut rng);
        let input: Vec<f32> = vec![1.0; N_IN];
        for i in 0..5000 {
            b.reinforce(&input, i % N_OUT, 10.0, 0.5, 0.1);
        }
        assert!(b.w1.iter().all(|w| w.is_finite() && w.abs() <= 6.0));
        assert!(b.norm().is_finite());
    }
}
