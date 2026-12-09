//! Experiment configuration: defaults + JSON overrides.
//!
//! The full config is serialized into the `runs` table so every experiment is
//! reproducible from `(seed, config)`.

use crate::json::{self, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct SimConfig {
    // world
    pub width: f32,
    pub height: f32,
    pub seed: u64,
    pub initial_population: usize,
    pub food_nodes: usize,
    pub water_nodes: usize,
    pub food_amount: f32,
    pub water_amount: f32,
    pub food_regrowth: f32,     // fraction of max per 1000 ticks
    pub water_regrowth: f32,
    pub resource_radius: f32,
    pub day_length_ticks: u64,  // full day+night cycle
    pub night_fraction: f32,    // 0..1 of cycle that is night

    // metabolism / lifecycle (rates are per tick at speed 1)
    pub hunger_rate: f32,
    pub thirst_rate: f32,
    pub fatigue_rate: f32,
    pub baseline_energy_cost: f32,
    pub starvation_health_loss: f32,
    pub health_regen: f32,
    pub max_age_ticks: u64,

    // reproduction
    pub maturity_age_ticks: u64,
    pub offspring_cost: f32,
    pub courtship_range: f32,
    pub courtship_base_prob: f64,

    // learning
    pub learning_rate: f64,
    pub discount_gamma: f64,
    pub baseline_beta: f64,
    pub learning_interval: usize,

    // evolution knobs
    pub mutation_scale: f64,        // global multiplier on genome mutation
    pub gene_init: Vec<(String, f64)>, // force initial gene values (experiments)

    // experiment toggles (default off: behavior-preserving)
    // When true, spatial-cache and episodic memory writes are inert for
    // every organism (social tags remain active). Used only by the
    // Phase-3 memory ablation experiment; see docs/MEMORY_ABLATION_REPORT.md.
    pub memory_ablated: bool,

    // environmental perturbations (Phase 4; default: none — behavior-
    // preserving). All schedules are tick-exact and use deterministic
    // hash placement (no sim-RNG draws), so both experimental arms
    // receive identical environments. See docs/ENVIRONMENTAL_
    // GENERALIZATION_REPORT.md.
    /// 0 = off; else tick at which every resource node relocates.
    pub relocate_at: u64,
    /// 0 = off; else tick from which a deterministic FRACTION of resource
    /// nodes are held at amount 0 (regrowth and corpse nutrients are
    /// overridden for those nodes until restore/end). Node selection is
    /// hash(seed, id) so both arms deplete identical nodes. 1.0 = every
    /// node (complete blackout — pilot showed extinction in <2000 ticks);
    /// default 0.75 = severe but survivable scarcity.
    pub deplete_at: u64,
    /// Fraction of nodes held empty while depleted, in (0, 1].
    pub deplete_fraction: f32,
    /// 0 = off; else tick at which all resource amounts restore to max.
    pub restore_at: u64,
    /// "default" (rejection-sampled scatter) or "clustered" (3 clusters).
    pub resource_layout: String,
    /// 0 = off; else push cumulative goal/action count marks every N ticks
    /// (telemetry for windowed phase analysis).
    pub goal_mark_interval: u64,

    // space / physics
    pub spatial_cell: f32,
    pub separation_strength: f32,
    pub organism_radius: f32,

    // server
    pub port: u16,
    pub send_hz: f64,
    pub base_ticks_per_second: f64,
    pub event_history: usize,
}

impl Default for SimConfig {
    fn default() -> Self {
        SimConfig {
            width: 1000.0,
            height: 650.0,
            seed: 42,
            initial_population: 50,
            food_nodes: 26,
            water_nodes: 12,
            food_amount: 220.0,
            water_amount: 300.0,
            food_regrowth: 0.7,
            water_regrowth: 1.2,
            resource_radius: 16.0,
            day_length_ticks: 3600,
            night_fraction: 0.35,

            hunger_rate: 0.042,
            thirst_rate: 0.052,
            fatigue_rate: 0.028,
            baseline_energy_cost: 0.032,
            starvation_health_loss: 0.25,
            health_regen: 0.02,
            max_age_ticks: 60 * 60 * 6, // ~6 sim-hours at 60 tps-ish scale

            maturity_age_ticks: 60 * 20,
            offspring_cost: 45.0,
            courtship_range: 36.0,
            courtship_base_prob: 0.04,

            learning_rate: 0.004,
            discount_gamma: 0.97,
            baseline_beta: 0.05,
            learning_interval: 16,

            mutation_scale: 1.0,
            gene_init: Vec::new(),
            memory_ablated: false,
            relocate_at: 0,
            deplete_at: 0,
            deplete_fraction: 0.75,
            restore_at: 0,
            resource_layout: "default".to_string(),
            goal_mark_interval: 0,

            spatial_cell: 32.0,
            separation_strength: 0.6,
            organism_radius: 7.0,

            port: 9100,
            send_hz: 10.0,
            base_ticks_per_second: 30.0,
            event_history: 600,
        }
    }
}

impl SimConfig {
    /// Merge a JSON object over the defaults. Unknown keys are rejected so
    /// typos in experiment configs fail loudly.
    pub fn from_json(v: &Value) -> Result<SimConfig, String> {
        let mut cfg = SimConfig::default();
        let obj = v
            .as_obj()
            .ok_or_else(|| "config must be a JSON object".to_string())?;
        for (k, val) in obj {
            match k.as_str() {
                "width" => cfg.width = num(val, k)?,
                "height" => cfg.height = num(val, k)?,
                "seed" => cfg.seed = int(val, k)? as u64,
                "initial_population" => cfg.initial_population = int(val, k)? as usize,
                "food_nodes" => cfg.food_nodes = int(val, k)? as usize,
                "water_nodes" => cfg.water_nodes = int(val, k)? as usize,
                "food_amount" => cfg.food_amount = num(val, k)?,
                "water_amount" => cfg.water_amount = num(val, k)?,
                "food_regrowth" => cfg.food_regrowth = num(val, k)?,
                "water_regrowth" => cfg.water_regrowth = num(val, k)?,
                "resource_radius" => cfg.resource_radius = num(val, k)?,
                "day_length_ticks" => cfg.day_length_ticks = int(val, k)? as u64,
                "night_fraction" => cfg.night_fraction = num(val, k)?,
                "hunger_rate" => cfg.hunger_rate = num(val, k)?,
                "thirst_rate" => cfg.thirst_rate = num(val, k)?,
                "fatigue_rate" => cfg.fatigue_rate = num(val, k)?,
                "baseline_energy_cost" => cfg.baseline_energy_cost = num(val, k)?,
                "starvation_health_loss" => cfg.starvation_health_loss = num(val, k)?,
                "health_regen" => cfg.health_regen = num(val, k)?,
                "max_age_ticks" => cfg.max_age_ticks = int(val, k)? as u64,
                "maturity_age_ticks" => cfg.maturity_age_ticks = int(val, k)? as u64,
                "offspring_cost" => cfg.offspring_cost = num(val, k)?,
                "courtship_range" => cfg.courtship_range = num(val, k)?,
                "courtship_base_prob" => cfg.courtship_base_prob = num64(val, k)?,
                "learning_rate" => cfg.learning_rate = num64(val, k)?,
                "discount_gamma" => cfg.discount_gamma = num64(val, k)?,
                "baseline_beta" => cfg.baseline_beta = num64(val, k)?,
                "learning_interval" => cfg.learning_interval = int(val, k)? as usize,
                "mutation_scale" => cfg.mutation_scale = num64(val, k)?,
                "gene_init" => {
                    let arr = val
                        .as_arr()
                        .ok_or_else(|| "gene_init must be an array".to_string())?;
                    cfg.gene_init.clear();
                    for item in arr {
                        let pair = item
                            .as_arr()
                            .and_then(|p| Some((p.first()?, p.get(1)?)))
                            .ok_or_else(|| "gene_init entries must be [name, value]".to_string())?;
                        let name = pair
                            .0
                            .as_str()
                            .ok_or("gene_init name must be a string")?
                            .to_string();
                        let value = pair.1.as_f64().ok_or("gene_init value must be a number")?;
                        cfg.gene_init.push((name, value));
                    }
                }
                "spatial_cell" => cfg.spatial_cell = num(val, k)?,
                "separation_strength" => cfg.separation_strength = num(val, k)?,
                "organism_radius" => cfg.organism_radius = num(val, k)?,
                "port" => cfg.port = int(val, k)? as u16,
                "send_hz" => cfg.send_hz = num64(val, k)?,
                "base_ticks_per_second" => cfg.base_ticks_per_second = num64(val, k)?,
                "event_history" => cfg.event_history = int(val, k)? as usize,
                "memory_ablated" => cfg.memory_ablated = bln(val, k)?,
                "relocate_at" => cfg.relocate_at = int(val, k)? as u64,
                "deplete_at" => cfg.deplete_at = int(val, k)? as u64,
                "deplete_fraction" => {
                    let f = num(val, k)?;
                    if !(0.0..=1.0).contains(&f) {
                        return Err("deplete_fraction must be in [0,1]".into());
                    }
                    cfg.deplete_fraction = f;
                }
                "restore_at" => cfg.restore_at = int(val, k)? as u64,
                "resource_layout" => {
                    let s = val
                        .as_str()
                        .ok_or_else(|| "config key 'resource_layout' must be a string".to_string())?;
                    if s != "default" && s != "clustered" {
                        return Err(format!(
                            "resource_layout must be \"default\" or \"clustered\", got '{s}'"
                        ));
                    }
                    cfg.resource_layout = s.to_string();
                }
                "goal_mark_interval" => cfg.goal_mark_interval = int(val, k)? as u64,
                other => return Err(format!("unknown config key '{other}'")),
            }
        }
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.width < 100.0 || self.height < 100.0 {
            return Err("world too small".into());
        }
        if self.initial_population < 2 {
            return Err("initial_population must be >= 2".into());
        }
        if self.night_fraction < 0.0 || self.night_fraction >= 1.0 {
            return Err("night_fraction must be in [0,1)".into());
        }
        if self.day_length_ticks < 60 {
            return Err("day_length_ticks too small".into());
        }
        if !(0.0..=1.0).contains(&self.food_regrowth) {
            return Err("food_regrowth must be in [0,1]".into());
        }
        if self.learning_interval == 0 {
            return Err("learning_interval must be >= 1".into());
        }
        if self.restore_at > 0 && self.deplete_at == 0 {
            return Err("restore_at requires deplete_at".into());
        }
        if self.deplete_at > 0 && (self.deplete_fraction <= 0.0 || self.deplete_fraction > 1.0) {
            return Err("deplete_fraction must be in (0,1]".into());
        }
        if self.restore_at > 0 && self.restore_at <= self.deplete_at {
            return Err("restore_at must be > deplete_at".into());
        }
        Ok(())
    }

    pub fn load_file(path: &str) -> Result<SimConfig, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read config '{path}': {e}"))?;
        let v = json::parse(&text)?;
        Self::from_json(&v)
    }

    pub fn to_json(&self) -> Value {
        let mut v = Value::obj();
        v.push("width", Value::num(self.width as f64));
        v.push("height", Value::num(self.height as f64));
        v.push("seed", Value::num(self.seed as f64));
        v.push("initial_population", Value::num(self.initial_population as f64));
        v.push("food_nodes", Value::num(self.food_nodes as f64));
        v.push("water_nodes", Value::num(self.water_nodes as f64));
        v.push("food_amount", Value::num(self.food_amount as f64));
        v.push("water_amount", Value::num(self.water_amount as f64));
        v.push("food_regrowth", Value::num(self.food_regrowth as f64));
        v.push("water_regrowth", Value::num(self.water_regrowth as f64));
        v.push("resource_radius", Value::num(self.resource_radius as f64));
        v.push("day_length_ticks", Value::num(self.day_length_ticks as f64));
        v.push("night_fraction", Value::num(self.night_fraction as f64));
        v.push("hunger_rate", Value::num(self.hunger_rate as f64));
        v.push("thirst_rate", Value::num(self.thirst_rate as f64));
        v.push("fatigue_rate", Value::num(self.fatigue_rate as f64));
        v.push("baseline_energy_cost", Value::num(self.baseline_energy_cost as f64));
        v.push("starvation_health_loss", Value::num(self.starvation_health_loss as f64));
        v.push("health_regen", Value::num(self.health_regen as f64));
        v.push("max_age_ticks", Value::num(self.max_age_ticks as f64));
        v.push("maturity_age_ticks", Value::num(self.maturity_age_ticks as f64));
        v.push("offspring_cost", Value::num(self.offspring_cost as f64));
        v.push("courtship_range", Value::num(self.courtship_range as f64));
        v.push("courtship_base_prob", Value::num(self.courtship_base_prob));
        v.push("learning_rate", Value::num(self.learning_rate));
        v.push("discount_gamma", Value::num(self.discount_gamma));
        v.push("baseline_beta", Value::num(self.baseline_beta));
        v.push("learning_interval", Value::num(self.learning_interval as f64));
        v.push("mutation_scale", Value::num(self.mutation_scale));
        let mut gi = Vec::new();
        for (name, val) in &self.gene_init {
            gi.push(Value::Arr(vec![Value::str(name.clone()), Value::num(*val)]));
        }
        v.push("gene_init", Value::Arr(gi));
        v.push("spatial_cell", Value::num(self.spatial_cell as f64));
        v.push("separation_strength", Value::num(self.separation_strength as f64));
        v.push("organism_radius", Value::num(self.organism_radius as f64));
        v.push("port", Value::num(self.port as f64));
        v.push("send_hz", Value::num(self.send_hz));
        v.push("base_ticks_per_second", Value::num(self.base_ticks_per_second));
        v.push("event_history", Value::num(self.event_history as f64));
        v.push("memory_ablated", Value::Bool(self.memory_ablated));
        v.push("relocate_at", Value::num(self.relocate_at as f64));
        v.push("deplete_at", Value::num(self.deplete_at as f64));
        v.push("deplete_fraction", Value::num(self.deplete_fraction as f64));
        v.push("restore_at", Value::num(self.restore_at as f64));
        v.push("resource_layout", Value::str(&self.resource_layout));
        v.push("goal_mark_interval", Value::num(self.goal_mark_interval as f64));
        v
    }
}

fn bln(v: &Value, key: &str) -> Result<bool, String> {
    v.as_bool()
        .ok_or_else(|| format!("config key '{key}' must be a boolean"))
}

fn num(v: &Value, key: &str) -> Result<f32, String> {
    v.as_f64()
        .map(|n| n as f32)
        .ok_or_else(|| format!("config key '{key}' must be a number"))
}

fn num64(v: &Value, key: &str) -> Result<f64, String> {
    v.as_f64()
        .ok_or_else(|| format!("config key '{key}' must be a number"))
}

fn int(v: &Value, key: &str) -> Result<i64, String> {
    v.as_i64()
        .ok_or_else(|| format!("config key '{key}' must be an integer"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        SimConfig::default().validate().unwrap();
    }

    #[test]
    fn json_merge_roundtrip() {
        let mut cfg = SimConfig::default();
        cfg.seed = 7;
        cfg.food_regrowth = 0.3;
        let j = cfg.to_json();
        let back = SimConfig::from_json(&j).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn override_partial() {
        let v = json::parse(r#"{"seed": 99, "food_regrowth": 0.1}"#).unwrap();
        let cfg = SimConfig::from_json(&v).unwrap();
        assert_eq!(cfg.seed, 99);
        assert!((cfg.food_regrowth - 0.1).abs() < 1e-6);
        assert_eq!(cfg.initial_population, SimConfig::default().initial_population);
    }

    #[test]
    fn unknown_key_rejected() {
        let v = json::parse(r#"{"nope": 1}"#).unwrap();
        assert!(SimConfig::from_json(&v).is_err());
    }

    #[test]
    fn gene_init_parsed() {
        let v = json::parse(r#"{"gene_init": [["plasticity", 0.9]]}"#).unwrap();
        let cfg = SimConfig::from_json(&v).unwrap();
        assert_eq!(cfg.gene_init, vec![("plasticity".to_string(), 0.9)]);
    }
}

#[cfg(test)]
mod ablation_flag_tests {
    use super::*;

    #[test]
    fn default_is_memory_enabled() {
        assert!(!SimConfig::default().memory_ablated);
    }

    #[test]
    fn from_json_toggles_and_defaults() {
        // Absent key -> default (false): existing configs keep working.
        let v = json::parse(r#"{"seed": 7}"#).unwrap();
        assert!(!SimConfig::from_json(&v).unwrap().memory_ablated);
        // Explicit ablation.
        let v = json::parse(r#"{"memory_ablated": true}"#).unwrap();
        let c = SimConfig::from_json(&v).unwrap();
        assert!(c.memory_ablated);
        // Round-trip through to_json.
        let c2 = SimConfig::from_json(&c.to_json()).unwrap();
        assert!(c2.memory_ablated);
        // Wrong type is a hard error (no silent coercion).
        let v = json::parse(r#"{"memory_ablated": "yes"}"#).unwrap();
        assert!(SimConfig::from_json(&v).is_err());
    }
}

#[cfg(test)]
mod perturbation_config_tests {
    use super::*;

    #[test]
    fn perturbations_default_off() {
        let d = SimConfig::default();
        assert_eq!(d.relocate_at, 0);
        assert_eq!(d.deplete_at, 0);
        assert_eq!(d.restore_at, 0);
        assert_eq!(d.resource_layout, "default");
        assert_eq!(d.goal_mark_interval, 0);
        // Absent keys parse to defaults: existing configs keep working.
        let v = json::parse(r#"{"seed": 3}"#).unwrap();
        let c = SimConfig::from_json(&v).unwrap();
        assert_eq!(c.relocate_at, 0);
        assert_eq!(c.resource_layout, "default");
    }

    #[test]
    fn perturbation_json_roundtrip_and_validation() {
        let v = json::parse(
            r#"{"relocate_at": 6000, "deplete_at": 100, "restore_at": 500,
                 "resource_layout": "clustered", "goal_mark_interval": 500}"#,
        )
        .unwrap();
        let c = SimConfig::from_json(&v).unwrap();
        assert_eq!(c.relocate_at, 6000);
        assert_eq!(c.deplete_at, 100);
        assert_eq!(c.restore_at, 500);
        assert_eq!(c.resource_layout, "clustered");
        assert_eq!(c.goal_mark_interval, 500);
        let c2 = SimConfig::from_json(&c.to_json()).unwrap();
        assert_eq!(c2.relocate_at, 6000);
        assert_eq!(c2.resource_layout, "clustered");

        // Invalid layout is a hard error.
        let v = json::parse(r#"{"resource_layout": "striped"}"#).unwrap();
        assert!(SimConfig::from_json(&v).is_err());
        // restore without deplete is rejected.
        let v = json::parse(r#"{"restore_at": 500}"#).unwrap();
        assert!(SimConfig::from_json(&v).is_err());
        // restore before deplete is rejected.
        let v = json::parse(r#"{"deplete_at": 500, "restore_at": 100}"#).unwrap();
        assert!(SimConfig::from_json(&v).is_err());
        // fraction roundtrip + range check
        let v = json::parse(r#"{"deplete_at": 100, "deplete_fraction": 1.0}"#).unwrap();
        let c = SimConfig::from_json(&v).unwrap();
        assert_eq!(c.deplete_fraction, 1.0);
        assert_eq!(SimConfig::default().deplete_fraction, 0.75);
        let v = json::parse(r#"{"deplete_at": 100, "deplete_fraction": 1.5}"#).unwrap();
        assert!(SimConfig::from_json(&v).is_err());
    }
}
