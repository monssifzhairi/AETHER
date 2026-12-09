//! JSON message construction for the WebSocket protocol (see docs/ARCHITECTURE.md §6).

use crate::events::EventLog;
use crate::json::Value;
use crate::world::World;

pub const VERSION: &str = "0.1.0";

fn f(v: f32) -> Value {
    Value::num(v as f64)
}

pub fn hello(world: &World) -> String {
    let mut o = Value::obj();
    o.push("t", Value::str("hello"));
    o.push("version", Value::str(VERSION));
    o.push("tick0", Value::num(world.tick as f64));
    o.push("width", f(world.cfg.width));
    o.push("height", f(world.cfg.height));
    o.push("config", world.cfg.to_json());
    o.to_string()
}

/// Full render/state snapshot (compact keys to keep frames small).
pub fn state(world: &World, running: bool, speed: f64) -> String {
    let mut o = Value::obj();
    o.push("t", Value::str("state"));
    o.push("tick", Value::num(world.tick as f64));
    o.push("running", Value::Bool(running));
    o.push("speed", Value::num(speed));
    o.push("light", f(world.light));

    if let Some(s) = world.stats.latest() {
        o.push("stats", s.to_json());
    } else {
        o.push("stats", Value::obj());
    }
    o.push("total_births", Value::num(world.stats.total_births as f64));
    o.push("total_deaths", Value::num(world.stats.total_deaths as f64));
    o.push("gene_variance", {
        let arr: Vec<Value> = world
            .stats
            .gene_variance
            .iter()
            .map(|v| Value::num(*v))
            .collect();
        Value::Arr(arr)
    });
    o.push("actions", {
        let arr: Vec<Value> = world
            .stats
            .action_counts
            .iter()
            .map(|c| Value::num(*c as f64))
            .collect();
        Value::Arr(arr)
    });
    o.push("goals", {
        let arr: Vec<Value> = world
            .stats
            .goal_counts
            .iter()
            .map(|c| Value::num(*c as f64))
            .collect();
        Value::Arr(arr)
    });

    let mut orgs = Vec::with_capacity(world.organisms.len());
    for org in &world.organisms {
        let mut m = Value::obj();
        m.push("i", Value::num(org.id as f64));
        m.push("n", Value::str(org.name.clone()));
        m.push("x", f(org.x));
        m.push("y", f(org.y));
        m.push("h", f(org.heading));
        m.push("g", f(org.gait));
        m.push("mv", Value::Bool(org.moving));
        m.push("rs", Value::Bool(org.resting));
        m.push("e", f(org.vitals.energy));
        m.push("hu", f(org.vitals.hunger));
        m.push("th", f(org.vitals.thirst));
        m.push("fa", f(org.vitals.fatigue));
        m.push("he", f(org.vitals.health));
        m.push("go", Value::str(org.goal.as_str()));
        m.push("ag", Value::str(org.last_action.as_str()));
        m.push("ge", Value::num(org.generation as f64));
        m.push("age", Value::num(org.age(world.tick) as f64));
        m.push("pg", f(org.body.pigmentation));
        m.push("sz", f(org.body.height));
        m.push("bd", f(org.body.build));
        m.push("lm", f(org.body.limbs));
        m.push("rw", Value::num(org.learner.cumulative_reward));
        orgs.push(m);
    }
    o.push("orgs", Value::Arr(orgs));

    let mut res = Vec::with_capacity(world.resources.len());
    for r in &world.resources {
        let mut m = Value::obj();
        m.push("i", Value::num(r.id as f64));
        m.push("k", Value::str(r.kind.as_str()));
        m.push("x", f(r.x));
        m.push("y", f(r.y));
        m.push("a", f(r.amount / r.max_amount));
        res.push(m);
    }
    o.push("res", Value::Arr(res));
    o.to_string()
}

pub fn events_msg(log: &EventLog, since: u64) -> String {
    let fresh = log.since(since);
    let mut o = Value::obj();
    o.push("t", Value::str("events"));
    o.push("latest", Value::num(log.latest_seq() as f64));
    o.push("events", EventLog::to_json_list(&fresh));
    o.to_string()
}

pub fn inspect(world: &World, id: u64) -> Result<String, String> {
    let org = world
        .find_organism(id)
        .ok_or_else(|| format!("organism {id} not found"))?;
    let tick = world.tick;
    let mut o = Value::obj();
    o.push("t", Value::str("inspect"));
    o.push("tick", Value::num(tick as f64));

    let mut b = Value::obj();
    b.push("id", Value::num(org.id as f64));
    b.push("name", Value::str(org.name.clone()));
    b.push("x", f(org.x));
    b.push("y", f(org.y));
    b.push("heading", f(org.heading));
    b.push("generation", Value::num(org.generation as f64));
    b.push("parents", {
        Value::Arr(vec![
            Value::num(org.parents[0] as f64),
            Value::num(org.parents[1] as f64),
        ])
    });
    b.push("birth_tick", Value::num(org.birth_tick as f64));
    b.push("age", Value::num(org.age(tick) as f64));
    b.push("goal", Value::str(org.goal.as_str()));
    b.push("last_action", Value::str(org.last_action.as_str()));
    o.push("basic", b);

    let mut v = Value::obj();
    v.push("energy", f(org.vitals.energy));
    v.push("hunger", f(org.vitals.hunger));
    v.push("thirst", f(org.vitals.thirst));
    v.push("fatigue", f(org.vitals.fatigue));
    v.push("health", f(org.vitals.health));
    o.push("vitals", v);

    let mut body = Value::obj();
    body.push("height", f(org.body.height));
    body.push("build", f(org.body.build));
    body.push("limbs", f(org.body.limbs));
    body.push("pigmentation", f(org.body.pigmentation));
    body.push("radius", f(org.body.radius));
    o.push("body", body);

    // Genome with named genes.
    let mut genes = Value::obj();
    for (name, value) in crate::genes::GENE_NAMES.iter().zip(org.genome.g.iter()) {
        genes.push(name, Value::num(*value as f64));
    }
    let mut g = Value::obj();
    g.push("genes", genes);
    g.push("distance_to_parents", {
        // informational: mean distance to each parent genome is unavailable
        // here (parents may be dead); expose noise summary instead.
        let mean_noise: f64 =
            org.genome.noise.iter().map(|n| *n as f64).sum::<f64>() / crate::genes::NOISE_COUNT as f64;
        Value::num(mean_noise)
    });
    o.push("genome", g);

    o.push("memory", org.memory.to_json(tick));
    o.push("learning", org.learner.to_json());
    o.push("brain", org.brain.to_json());
    Ok(o.to_string())
}

pub fn timeline(world: &World, points: usize) -> String {
    let mut o = Value::obj();
    o.push("t", Value::str("timeline"));
    o.push("points", world.stats.timeline_json(points));
    o.push("action_counts", {
        Value::Arr(
            world
                .stats
                .action_counts
                .iter()
                .map(|c| Value::num(*c as f64))
                .collect(),
        )
    });
    o.push("goal_counts", {
        Value::Arr(
            world
                .stats
                .goal_counts
                .iter()
                .map(|c| Value::num(*c as f64))
                .collect(),
        )
    });
    o.to_string()
}

pub fn config_msg(world: &World) -> String {
    let mut o = Value::obj();
    o.push("t", Value::str("config"));
    o.push("config", world.cfg.to_json());
    o.to_string()
}

pub fn error_msg(msg: &str) -> String {
    let mut o = Value::obj();
    o.push("t", Value::str("error"));
    o.push("message", Value::str(msg));
    o.to_string()
}

pub fn ok_msg(what: &str) -> String {
    let mut o = Value::obj();
    o.push("t", Value::str("ok"));
    o.push("what", Value::str(what));
    o.to_string()
}

pub fn shutdown_msg() -> String {
    let mut o = Value::obj();
    o.push("t", Value::str("shutdown"));
    o.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SimConfig;
    use crate::json;

    #[test]
    fn state_is_valid_json_with_orgs() {
        let cfg = SimConfig::default();
        let mut w = World::new(cfg);
        w.spawn_initial();
        w.step();
        let s = state(&w, true, 1.0);
        let v = json::parse(&s).unwrap();
        assert_eq!(v.get("t").unwrap().as_str(), Some("state"));
        assert_eq!(v.get("tick").unwrap().as_i64(), Some(1));
        let orgs = v.get("orgs").unwrap().as_arr().unwrap();
        assert_eq!(orgs.len(), w.organisms.len());
        let res = v.get("res").unwrap().as_arr().unwrap();
        assert_eq!(res.len(), w.resources.len());
    }

    #[test]
    fn inspect_contains_subsystems() {
        let cfg = SimConfig::default();
        let mut w = World::new(cfg);
        w.spawn_initial();
        let id = w.organisms[0].id;
        let s = inspect(&w, id).unwrap();
        let v = json::parse(&s).unwrap();
        for key in ["basic", "vitals", "body", "genome", "memory", "learning", "brain"] {
            assert!(v.get(key).is_some(), "missing {key}");
        }
        assert!(inspect(&w, 999_999).is_err());
    }

    #[test]
    fn hello_and_events_valid() {
        let cfg = SimConfig::default();
        let mut w = World::new(cfg);
        w.spawn_initial();
        let h = json::parse(&hello(&w)).unwrap();
        assert_eq!(h.get("t").unwrap().as_str(), Some("hello"));
        let e = json::parse(&events_msg(&w.events, 0)).unwrap();
        assert!(e.get("events").unwrap().as_arr().unwrap().len() > 0);
        let e2 = json::parse(&events_msg(&w.events, 999_999)).unwrap();
        assert_eq!(e2.get("events").unwrap().as_arr().unwrap().len(), 0);
    }
}
