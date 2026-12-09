//! Discrete action space and per-tick action effects.
//!
//! Actions are *chosen* by the policy (brain.rs); their consequences are
//! applied by `world::World::apply_action`. There are no scripted behavior
//! sequences anywhere — this module only defines physics/effects.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Forward,
    TurnLeft,
    TurnRight,
    Gather,
    Drink,
    Rest,
    Approach,
    Flee,
    Signal,
    Idle,
}

pub const ALL: [Action; 10] = [
    Action::Forward,
    Action::TurnLeft,
    Action::TurnRight,
    Action::Gather,
    Action::Drink,
    Action::Rest,
    Action::Approach,
    Action::Flee,
    Action::Signal,
    Action::Idle,
];

impl Action {
    pub fn idx(&self) -> usize {
        match self {
            Action::Forward => 0,
            Action::TurnLeft => 1,
            Action::TurnRight => 2,
            Action::Gather => 3,
            Action::Drink => 4,
            Action::Rest => 5,
            Action::Approach => 6,
            Action::Flee => 7,
            Action::Signal => 8,
            Action::Idle => 9,
        }
    }

    pub fn from_idx(i: usize) -> Action {
        ALL[i.min(ALL.len() - 1)]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Action::Forward => "forward",
            Action::TurnLeft => "turn_left",
            Action::TurnRight => "turn_right",
            Action::Gather => "gather",
            Action::Drink => "drink",
            Action::Rest => "rest",
            Action::Approach => "approach",
            Action::Flee => "flee",
            Action::Signal => "signal",
            Action::Idle => "idle",
        }
    }
}

/// Base energy cost of performing an action (before metabolism scaling).
pub fn action_energy_cost(a: Action, body_size: f32) -> f32 {
    let base = match a {
        Action::Forward => 0.05,
        Action::TurnLeft | Action::TurnRight => 0.02,
        Action::Gather | Action::Drink => 0.05,
        Action::Rest => -0.06, // resting recovers energy
        Action::Approach => 0.06,
        Action::Flee => 0.10,
        Action::Signal => 0.06,
        Action::Idle => 0.015,
    };
    base * (0.8 + body_size * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idx_roundtrip() {
        for (i, a) in ALL.iter().enumerate() {
            assert_eq!(a.idx(), i);
            assert_eq!(Action::from_idx(i), *a);
        }
        assert_eq!(Action::from_idx(99), Action::Idle);
    }

    #[test]
    fn costs_sane() {
        for a in ALL {
            let c = action_energy_cost(a, 1.0);
            assert!(c.is_finite());
            if a == Action::Rest {
                assert!(c < 0.0);
            } else {
                assert!(c > 0.0);
            }
        }
    }
}
