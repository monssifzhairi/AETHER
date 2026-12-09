//! Per-organism memory: episodic ring (decay), spatial resource cache,
//! and social tags. Memory influences goal utilities and policy features.
//! Memory dies with the organism (never inherited).

use crate::json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemKind {
    FoundFood,
    FoundWater,
    Ate,
    Drank,
    Rested,
    Attacked,
    Mated,
    Offspring,
    SawOrganism,
    Signal,
}

impl MemKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MemKind::FoundFood => "found_food",
            MemKind::FoundWater => "found_water",
            MemKind::Ate => "ate",
            MemKind::Drank => "drank",
            MemKind::Rested => "rested",
            MemKind::Attacked => "attacked",
            MemKind::Mated => "mated",
            MemKind::Offspring => "offspring",
            MemKind::SawOrganism => "saw_organism",
            MemKind::Signal => "signal",
        }
    }

    pub fn from_str(s: &str) -> Option<MemKind> {
        Some(match s {
            "found_food" => MemKind::FoundFood,
            "found_water" => MemKind::FoundWater,
            "ate" => MemKind::Ate,
            "drank" => MemKind::Drank,
            "rested" => MemKind::Rested,
            "attacked" => MemKind::Attacked,
            "mated" => MemKind::Mated,
            "offspring" => MemKind::Offspring,
            "saw_organism" => MemKind::SawOrganism,
            "signal" => MemKind::Signal,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Episode {
    pub tick: u64,
    pub kind: MemKind,
    pub salience: f32,
    pub x: f32,
    pub y: f32,
    pub target: u64,
    pub value: f32,
}

#[derive(Clone, Debug)]
pub struct SpatialCache {
    pub food: Option<(f32, f32, u64)>, // x, y, tick
    pub water: Option<(f32, f32, u64)>,
}

impl SpatialCache {
    pub fn new() -> Self {
        SpatialCache {
            food: None,
            water: None,
        }
    }

    /// Freshness in [0,1]: decays with age (half-life ~ 900 ticks).
    pub fn food_freshness(&self, now: u64) -> f32 {
        freshness(self.food, now)
    }
    pub fn water_freshness(&self, now: u64) -> f32 {
        freshness(self.water, now)
    }
}

fn freshness(entry: Option<(f32, f32, u64)>, now: u64) -> f32 {
    match entry {
        None => 0.0,
        Some((_, _, tick)) => {
            let age = now.saturating_sub(tick) as f32;
            (-age / 900.0).exp()
        }
    }
}

#[derive(Clone, Debug)]
pub struct SocialTag {
    pub value: f32, // >0 friendly, <0 hostile
    pub last_tick: u64,
}

#[derive(Clone, Debug)]
pub struct Memory {
    /// Phase-3 experimental ablation: when true, all spatial-cache and
    /// episodic writes are inert (the cache/episodes stay at their initial
    /// empty state forever), so no read path can observe remembered data.
    /// Social tags (`tag`/`social`) are NOT ablated — they are a separate
    /// mechanism held constant across experimental arms.
    pub ablated: bool,
    pub episodes: Vec<Episode>,
    pub capacity: usize,
    pub spatial: SpatialCache,
    pub social: HashMap<u64, SocialTag>,
    pub social_cap: usize,
    /// Rolling statistics used as policy features.
    pub n_food_found: u32,
    pub n_attacks_received: u32,
    pub n_signals_received: u32,
}

impl Memory {
    pub fn new(capacity: usize) -> Memory {
        Memory {
            ablated: false,
            episodes: Vec::with_capacity(capacity.min(64)),
            capacity: capacity.max(4),
            spatial: SpatialCache::new(),
            social: HashMap::new(),
            social_cap: 24,
            n_food_found: 0,
            n_attacks_received: 0,
            n_signals_received: 0,
        }
    }

    /// Push an episode; evict the least salient when at capacity.
    /// Single chokepoint for ALL spatial-cache and episodic writes
    /// (spatial.food/water are assigned only in this fn; episodes are
    /// pushed only here). When `ablated`, nothing accumulates: the cache
    /// and episodic ring stay empty, so every downstream read
    /// (freshness, goal features, goal_target memory fallback) returns
    /// its empty-state default by construction.
    pub fn remember(&mut self, ep: Episode) {
        if self.ablated {
            return;
        }
        match ep.kind {
            MemKind::FoundFood => {
                self.spatial.food = Some((ep.x, ep.y, ep.tick));
                self.n_food_found += 1;
            }
            MemKind::FoundWater => self.spatial.water = Some((ep.x, ep.y, ep.tick)),
            MemKind::Attacked => self.n_attacks_received += 1,
            MemKind::Signal => self.n_signals_received += 1,
            _ => {}
        }
        if self.episodes.len() >= self.capacity {
            // Evict the weakest episode (linear scan; capacity is small).
            let mut min_idx = 0;
            let mut min_s = f32::INFINITY;
            for (i, e) in self.episodes.iter().enumerate() {
                if e.salience < min_s {
                    min_s = e.salience;
                    min_idx = i;
                }
            }
            self.episodes.swap_remove(min_idx);
        }
        self.episodes.push(ep);
    }

    /// Per-tick decay of episodic salience and social tags.
    pub fn decay(&mut self, tick: u64) {
        for e in self.episodes.iter_mut() {
            e.salience *= 0.997;
        }
        self.episodes.retain(|e| e.salience > 0.05);
        self.social.retain(|_, t| tick.saturating_sub(t.last_tick) < 2400);
        for t in self.social.values_mut() {
            t.value *= 0.9995;
        }
    }

    pub fn tag(&mut self, who: u64, delta: f32, tick: u64) {
        if self.social.len() >= self.social_cap && !self.social.contains_key(&who) {
            // drop the oldest tag
            if let Some(oldest) = self
                .social
                .iter()
                .min_by_key(|(_, t)| t.last_tick)
                .map(|(k, _)| *k)
            {
                self.social.remove(&oldest);
            }
        }
        let entry = self.social.entry(who).or_insert(SocialTag {
            value: 0.0,
            last_tick: tick,
        });
        entry.value = (entry.value + delta).clamp(-1.0, 1.0);
        entry.last_tick = tick;
    }

    pub fn tag_value(&self, who: u64) -> f32 {
        self.social.get(&who).map(|t| t.value).unwrap_or(0.0)
    }

    /// Mean social hostility in [-1,1] (feature).
    pub fn hostility(&self) -> f32 {
        if self.social.is_empty() {
            return 0.0;
        }
        let neg: f32 = self.social.values().map(|t| t.value.min(0.0)).sum();
        neg / self.social.len() as f32
    }

    /// Count of friendly tags (feature).
    pub fn friendly_count(&self) -> u32 {
        self.social.values().filter(|t| t.value > 0.1).count() as u32
    }

    /// Mean episode salience in [0,1] (feature).
    pub fn salience_mean(&self) -> f32 {
        if self.episodes.is_empty() {
            return 0.0;
        }
        self.episodes.iter().map(|e| e.salience).sum::<f32>() / self.episodes.len() as f32
    }

    pub fn recent_count(&self, kind: MemKind, window: u64, now: u64) -> u32 {
        self.episodes
            .iter()
            .filter(|e| e.kind == kind && now.saturating_sub(e.tick) <= window)
            .count() as u32
    }

    pub fn to_json(&self, now: u64) -> Value {
        let mut o = Value::obj();
        o.push("ablated", Value::Bool(self.ablated));
        o.push("episodes", Value::num(self.episodes.len() as f64));
        o.push("food_fresh", Value::num(self.spatial.food_freshness(now) as f64));
        o.push("water_fresh", Value::num(self.spatial.water_freshness(now) as f64));
        o.push("hostility", Value::num(self.hostility() as f64));
        o.push("friendly", Value::num(self.friendly_count() as f64));
        o.push("food_found", Value::num(self.n_food_found as f64));
        o.push("attacks", Value::num(self.n_attacks_received as f64));
        o.push("signals", Value::num(self.n_signals_received as f64));
        let mut recent = Vec::new();
        for e in self.episodes.iter().rev().take(8) {
            let mut m = Value::obj();
            m.push("tick", Value::num(e.tick as f64));
            m.push("kind", Value::str(e.kind.as_str()));
            m.push("salience", Value::num(e.salience as f64));
            recent.push(m);
        }
        o.push("recent", Value::Arr(recent));
        let mut tags = Vec::new();
        for (who, t) in self.social.iter() {
            let mut m = Value::obj();
            m.push("id", Value::num(*who as f64));
            m.push("value", Value::num(t.value as f64));
            tags.push(m);
        }
        o.push("social", Value::Arr(tags));
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(kind: MemKind, tick: u64, sal: f32) -> Episode {
        Episode {
            tick,
            kind,
            salience: sal,
            x: 1.0,
            y: 2.0,
            target: 0,
            value: 0.0,
        }
    }

    #[test]
    fn capacity_evicts_weakest() {
        let mut m = Memory::new(5);
        for i in 0..8 {
            m.remember(ep(MemKind::SawOrganism, i, i as f32));
        }
        assert_eq!(m.episodes.len(), 5);
        // weakest (salience 0..2) should be gone
        assert!(m.episodes.iter().all(|e| e.salience >= 3.0));
    }

    #[test]
    fn spatial_cache_updated() {
        let mut m = Memory::new(10);
        m.remember(ep(MemKind::FoundFood, 100, 0.9));
        assert_eq!(m.spatial.food.unwrap().2, 100);
        let fresh_old = m.spatial.food_freshness(100);
        let fresh_late = m.spatial.food_freshness(1000);
        assert!(fresh_old > fresh_late);
    }

    #[test]
    fn social_tags_decay_and_cap() {
        let mut m = Memory::new(10);
        for i in 0..40 {
            m.tag(i, 0.5, i as u64);
        }
        assert!(m.social.len() <= m.social_cap);
        m.tag(1, 1.0, 5000);
        assert!(m.tag_value(1) <= 1.0);
    }

    #[test]
    fn decay_prunes() {
        let mut m = Memory::new(10);
        m.remember(ep(MemKind::SawOrganism, 0, 1.0));
        for t in 1..2000 {
            m.decay(t);
        }
        assert!(m.episodes.is_empty());
    }
}

#[cfg(test)]
mod ablation_tests {
    use super::*;

    fn ep(kind: MemKind, tick: u64, sal: f32) -> Episode {
        Episode {
            tick,
            kind,
            salience: sal,
            x: 10.0,
            y: 20.0,
            target: 0,
            value: 0.5,
        }
    }

    #[test]
    fn ablated_remember_accumulates_nothing() {
        let mut m = Memory::new(10);
        assert!(!m.ablated, "default must be memory-enabled");
        m.ablated = true;
        for t in 0..30u64 {
            m.remember(ep(MemKind::FoundFood, t, 1.0));
            m.remember(ep(MemKind::FoundWater, t, 1.0));
            m.remember(ep(MemKind::Ate, t, 0.9));
            m.remember(ep(MemKind::Attacked, t, 0.8));
            m.remember(ep(MemKind::Signal, t, 0.3));
            m.remember(ep(MemKind::SawOrganism, t, 0.25));
        }
        assert!(m.spatial.food.is_none(), "no spatial food entry");
        assert!(m.spatial.water.is_none(), "no spatial water entry");
        assert!(m.episodes.is_empty(), "no episodic entries");
        assert_eq!(m.n_food_found, 0);
        assert_eq!(m.n_attacks_received, 0);
        assert_eq!(m.n_signals_received, 0);
        assert_eq!(m.spatial.food_freshness(1000), 0.0);
        assert_eq!(m.spatial.water_freshness(1000), 0.0);
        assert_eq!(m.salience_mean(), 0.0);
        assert_eq!(m.recent_count(MemKind::Ate, 1000, 1000), 0);
    }

    #[test]
    fn ablated_social_tags_remain_active() {
        // Documented boundary: social tags are NOT part of the spatial /
        // episodic ablation and stay functional in both arms.
        let mut m = Memory::new(10);
        m.ablated = true;
        m.tag(9, 0.5, 100);
        assert!((m.tag_value(9) - 0.5).abs() < 1e-6);
        assert_eq!(m.friendly_count(), 1);
    }

    #[test]
    fn non_ablated_memory_still_accumulates() {
        let mut m = Memory::new(10);
        m.remember(ep(MemKind::FoundFood, 100, 1.0));
        assert!(m.spatial.food.is_some());
        assert!(!m.episodes.is_empty());
        assert_eq!(m.n_food_found, 1);
    }
}
