//! Integration tests: full-pipeline lifecycle, determinism, learning,
//! reproduction, and persistence — the properties docs/EXPERIMENTS.md relies on.

use aether_core::config::SimConfig;
use aether_core::persist::Persist;
use aether_core::world::World;

fn test_config(seed: u64) -> SimConfig {
    let mut cfg = SimConfig::default();
    cfg.seed = seed;
    cfg.initial_population = 30;
    cfg.width = 900.0;
    cfg.height = 600.0;
    cfg
}

/// A long run must produce a living ecosystem: births, deaths, surviving
/// population, genetic diversity, generations, and learning activity.
#[test]
fn end_to_end_lifecycle() {
    let cfg = test_config(2026);
    let mut w = World::new(cfg);
    w.spawn_initial();
    assert_eq!(w.organisms.len(), 30);

    for _ in 0..12_000 {
        w.step();
    }

    assert_eq!(w.tick, 12_000);
    assert!(
        w.stats.total_births > 0,
        "expected reproducing population, got {} births",
        w.stats.total_births
    );
    assert!(w.stats.total_deaths > 0, "expected some mortality");
    assert!(
        !w.organisms.is_empty(),
        "population must not go extinct under default config"
    );

    let s = w.stats.latest().expect("stats present");
    assert!(s.diversity > 0.01, "genetic diversity collapsed: {}", s.diversity);
    assert!(
        s.max_generation >= 1,
        "expected at least one born generation"
    );

    // Learning must actually run: at least one organism performed updates.
    let learners: usize = w
        .organisms
        .iter()
        .filter(|o| o.learner.updates > 0)
        .count();
    assert!(learners > 0, "no organism ran a REINFORCE update");

    // Events recorded for the UI/history.
    assert!(w.events.total > 50);
    let births = w.events.since(0).iter().filter(|e| e.kind == aether_core::events::EventKind::Birth).count();
    assert!(births > 0);
}

/// Two worlds with identical config+seed must evolve bit-identically —
/// the reproducibility guarantee experiments depend on.
#[test]
fn reproducible_runs() {
    let cfg = test_config(777);
    let mut a = World::new(cfg.clone());
    let mut b = World::new(cfg);
    a.spawn_initial();
    b.spawn_initial();

    for _ in 0..4_000 {
        a.step();
        b.step();
    }

    assert_eq!(a.organisms.len(), b.organisms.len());
    for (x, y) in a.organisms.iter().zip(b.organisms.iter()) {
        assert_eq!(x.id, y.id);
        assert_eq!(x.name, y.name);
        assert_eq!(x.x.to_bits(), y.x.to_bits());
        assert_eq!(x.y.to_bits(), y.y.to_bits());
        assert_eq!(x.heading.to_bits(), y.heading.to_bits());
        assert_eq!(x.vitals, y.vitals);
        assert_eq!(x.genome, y.genome);
        assert_eq!(x.brain, y.brain, "learned weights must be deterministic");
        assert_eq!(x.learner.cumulative_reward.to_bits(), y.learner.cumulative_reward.to_bits());
    }
    assert_eq!(a.events.total, b.events.total);
    assert_eq!(a.stats.history.len(), b.stats.history.len());
    for (x, y) in a.stats.history.iter().zip(b.stats.history.iter()) {
        assert_eq!(x, y, "stats history must match at tick {}", x.tick);
    }
}

/// Different seeds must produce different trajectories (sanity: the seed
/// actually propagates through the whole pipeline).
#[test]
fn seeds_diverge() {
    let mut a = World::new(test_config(1));
    let mut b = World::new(test_config(2));
    a.spawn_initial();
    b.spawn_initial();
    for _ in 0..500 {
        a.step();
        b.step();
    }
    let ax: Vec<f32> = a.organisms.iter().map(|o| o.x).collect();
    let bx: Vec<f32> = b.organisms.iter().map(|o| o.x).collect();
    assert_ne!(ax, bx, "different seeds must diverge");
}

/// Learning at scale: the REINFORCE pipeline must actually run inside long
/// simulations — transitions buffer, returns flow into baselines, and policy
/// weights move. (Whether performance improves is an empirical question the
/// experiment suite measures, not something this test guarantees.)
#[test]
fn learning_runs_at_scale() {
    let cfg = test_config(4242);
    let mut w = World::new(cfg);
    w.spawn_initial();

    for _ in 0..6_000 {
        w.step();
    }
    assert!(!w.organisms.is_empty());

    let updates: u64 = w.organisms.iter().map(|o| o.learner.updates).sum();
    assert!(updates > 50, "expected REINFORCE updates in a 6k run, got {updates}");

    // Baselines must have moved off zero → discounted returns flowed through.
    let baselined = w
        .organisms
        .iter()
        .filter(|o| o.learner.baseline.abs() > 1e-9)
        .count();
    assert!(baselined > 0, "no learner received returns");

    // Decisions recorded and rewards accumulated on every organism.
    for o in &w.organisms {
        assert!(o.learner.steps > 0, "{} never decided", o.name);
        assert!(o.learner.cumulative_reward.is_finite());
    }

    // The action histogram must be spread across the action space (policies
    // are exploring, not stuck on a single output).
    let counts = &w.stats.action_counts;
    let active = counts.iter().filter(|&&c| c > 0).count();
    assert!(active >= 6, "action space too collapsed: {counts:?}");

    // A longer run must keep learning going (updates accumulate with age).
    for _ in 0..6_000 {
        w.step();
    }
    let updates2: u64 = w.organisms.iter().map(|o| o.learner.updates).sum();
    assert!(
        updates2 > updates,
        "learning stalled: {updates} → {updates2}"
    );
}

/// Persist → reopen → read back: snapshots, events, organisms survive.
#[test]
fn persistence_roundtrip_across_runs() {
    let path = std::env::temp_dir().join(format!("aether_it_{}.db", std::process::id()));
    let path = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);

    let cfg = test_config(31337);
    {
        let mut p = Persist::open(&path, &cfg, 25).unwrap();
        let mut w = World::new(cfg.clone());
        w.spawn_initial();
        for _ in 0..1_500 {
            w.step();
            if w.tick % 25 == 0 {
                p.sync_snapshot(w.stats.latest().unwrap()).unwrap();
            }
        }
        p.sync_events(&mut w.events).unwrap();
        p.finalize(&mut w).unwrap();
        let summary = p.read_summary().unwrap();
        assert!(summary.get("snapshots").unwrap().as_f64().unwrap() >= 50.0);
    }

    let db = aether_core::persist::Db::open(&path).unwrap();
    let mut stmt = db
        .prepare(
            "SELECT COUNT(*), MIN(population), MAX(population), MAX(diversity)
             FROM snapshots WHERE run_id = 1",
        )
        .unwrap();
    assert!(stmt.next_row().unwrap());
    let (n, min_pop, max_pop, max_div) = (
        stmt.col_i64(0),
        stmt.col_i64(1),
        stmt.col_i64(2),
        stmt.col_f64(3),
    );
    assert!(n >= 50);
    assert!(min_pop >= 1, "population should stay positive in snapshots");
    assert!(max_pop >= 25);
    assert!(max_div > 0.0);

    let mut stmt = db
        .prepare("SELECT COUNT(*) FROM events WHERE run_id = 1 AND kind = 'birth'")
        .unwrap();
    assert!(stmt.next_row().unwrap());
    // Either births happened or (rarely) none did — but events table must work.
    let _births = stmt.col_i64(0);

    let mut stmt = db
        .prepare("SELECT status, seed, config_json FROM runs WHERE id = 1")
        .unwrap();
    assert!(stmt.next_row().unwrap());
    assert_eq!(stmt.col_str(0), "completed");
    assert_eq!(stmt.col_i64(1), 31337);
    let cfg_json = stmt.col_str(2);
    assert!(cfg_json.contains("initial_population"));

    let _ = std::fs::remove_file(&path);
}

/// B1 regression: with a tiny event ring (8) and infrequent syncs (every
/// 50 ticks), the signal-flooded event stream must still persist EXACTLY
/// `world.events.total` rows — ring overflow may evict from the live ring
/// but never from the database.
#[test]
fn no_event_loss_under_overflow() {
    let path = format!(
        "{}/aether_b1_overflow_{}.db",
        std::env::temp_dir().display(),
        std::process::id()
    );
    let _ = std::fs::remove_file(&path);

    let mut cfg = SimConfig::default();
    cfg.event_history = 8; // ring smaller than a single tick's events
    cfg.initial_population = 20;
    let total: u64;
    {
        let mut p = Persist::open(&path, &cfg, 50).unwrap();
        let mut w = World::new(cfg.clone());
        w.spawn_initial();
        for i in 0..600u64 {
            w.step();
            if i % 50 == 0 {
                p.sync_events(&mut w.events).unwrap();
            }
        }
        p.sync_events(&mut w.events).unwrap();
        total = w.events.total;
        assert!(w.events.ring.len() <= 8, "ring bound respected");
        assert_eq!(
            w.events.overflow_drops, 0,
            "persisted run must never hit the hard safety cap"
        );
        p.finalize(&mut w).unwrap();
    }

    let db = aether_core::persist::Db::open(&path).unwrap();
    let mut stmt = db.prepare("SELECT COUNT(*) FROM events").unwrap();
    assert!(stmt.next_row().unwrap());
    assert_eq!(
        stmt.col_i64(0) as u64,
        total,
        "B1 regression: persisted event rows must equal the independent \
         EventLog.total counter even under ring overflow"
    );
    let _ = std::fs::remove_file(&path);
}
