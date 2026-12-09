//! Online learning: REINFORCE with a per-organism baseline.
//!
//! Individual learning is strictly separate from genetic inheritance:
//! weights live here (inside `Organism.brain`), are initialized fresh at
//! birth and dropped at death. Only `Genome` is inherited.

use crate::brain::Brain;
use crate::config::SimConfig;
use crate::json::Value;

#[derive(Clone, Debug)]
struct Decision {
    input: [f32; crate::brain::N_IN],
    action: usize,
    temperature: f32,
}

#[derive(Clone, Debug)]
struct Transition {
    input: [f32; crate::brain::N_IN],
    action: usize,
    temperature: f32,
    reward: f32,
}

#[derive(Clone, Debug)]
pub struct Learner {
    pending: Option<Decision>,
    buf: Vec<Transition>,
    /// Moving baseline for advantage estimation.
    pub baseline: f64,
    pub cumulative_reward: f64,
    pub updates: u64,
    pub last_mean_return: f64,
    pub steps: u64,
}

impl Learner {
    pub fn new() -> Learner {
        Learner {
            pending: None,
            buf: Vec::new(),
            baseline: 0.0,
            cumulative_reward: 0.0,
            updates: 0,
            last_mean_return: 0.0,
            steps: 0,
        }
    }

    /// Called by `decision::decide` when an action is chosen.
    pub fn begin_decision(&mut self, input: &[f32; crate::brain::N_IN], action: usize, temperature: f32) {
        self.pending = Some(Decision {
            input: *input,
            action,
            temperature,
        });
    }

    /// Whether a decision is awaiting its reward (diagnostics/tests).
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Called after the action's effects and reward are known.
    pub fn finish_step(&mut self, reward: f32) {
        self.steps += 1;
        self.cumulative_reward += reward as f64;
        if let Some(d) = self.pending.take() {
            self.buf.push(Transition {
                input: d.input,
                action: d.action,
                temperature: d.temperature,
                reward,
            });
        }
    }

    /// Run a REINFORCE update once the buffer reaches `learning_interval`.
    /// `plasticity` (gene) scales the effective learning rate.
    pub fn maybe_update(
        &mut self,
        brain: &mut Brain,
        cfg: &SimConfig,
        plasticity: f32,
    ) -> bool {
        if self.buf.len() < cfg.learning_interval {
            return false;
        }
        let gamma = cfg.discount_gamma;
        let n = self.buf.len();
        let mut returns = vec![0.0f64; n];
        let mut g = 0.0f64;
        for i in (0..n).rev() {
            g = self.buf[i].reward as f64 + gamma * g;
            returns[i] = g;
        }
        let mean_g: f64 = returns.iter().sum::<f64>() / n as f64;

        let lr = (cfg.learning_rate * plasticity as f64) as f32;
        for (t, ret) in self.buf.iter().zip(returns.iter()) {
            let advantage = (ret - self.baseline) as f32;
            brain.reinforce(&t.input, t.action, advantage, t.temperature, lr);
        }

        self.baseline += cfg.baseline_beta * (mean_g - self.baseline);
        self.last_mean_return = mean_g;
        self.updates += 1;
        self.buf.clear();
        true
    }

    /// Buffered transitions pending an update (diagnostics).
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    pub fn to_json(&self) -> Value {
        let mut o = Value::obj();
        o.push("baseline", Value::num(self.baseline));
        o.push("cum_reward", Value::num(self.cumulative_reward));
        o.push("updates", Value::num(self.updates as f64));
        o.push("steps", Value::num(self.steps as f64));
        o.push("buffered", Value::num(self.buf.len() as f64));
        o.push("last_mean_return", Value::num(self.last_mean_return));
        o
    }
}

impl Default for Learner {
    fn default() -> Self {
        Learner::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::N_IN;
    use crate::rng::Rng;

    fn cfg() -> SimConfig {
        SimConfig::default()
    }

    #[test]
    fn updates_after_interval() {
        let cfg = cfg();
        let mut learner = Learner::new();
        let mut brain = Brain::random_init(&mut Rng::new(1));
        let input = [0.5f32; N_IN];
        for i in 0..cfg.learning_interval {
            learner.begin_decision(&input, i % 10, 1.0);
            learner.finish_step(0.1);
        }
        assert!(learner.maybe_update(&mut brain, &cfg, 1.0));
        assert_eq!(learner.updates, 1);
        assert_eq!(learner.buffered(), 0);
        assert!(learner.baseline > 0.0);
    }

    #[test]
    fn no_update_below_interval() {
        let cfg = cfg();
        let mut learner = Learner::new();
        let mut brain = Brain::random_init(&mut Rng::new(1));
        learner.begin_decision(&[0.0; N_IN], 0, 1.0);
        learner.finish_step(1.0);
        assert!(!learner.maybe_update(&mut brain, &cfg, 1.0));
    }

    #[test]
    fn learning_changes_weights() {
        let cfg = cfg();
        let mut learner = Learner::new();
        let mut brain = Brain::random_init(&mut Rng::new(2));
        let before = brain.clone();
        let input = [0.7f32; N_IN];
        for _ in 0..cfg.learning_interval {
            learner.begin_decision(&input, 3, 1.0);
            learner.finish_step(1.0); // strongly rewarded action 3
        }
        learner.maybe_update(&mut brain, &cfg, 1.0);
        assert_ne!(brain, before, "REINFORCE must change parameters");
    }

    #[test]
    fn cumulative_reward_tracked() {
        let mut learner = Learner::new();
        learner.begin_decision(&[0.0; N_IN], 1, 1.0);
        learner.finish_step(0.5);
        learner.begin_decision(&[0.0; N_IN], 2, 1.0);
        learner.finish_step(-0.25);
        assert!((learner.cumulative_reward - 0.25).abs() < 1e-9);
        assert_eq!(learner.steps, 2);
    }
}
