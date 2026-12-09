//! aether-core CLI.
//!
//! Modes:
//! - default / `--server`: interactive WebSocket server (see server.rs)
//! - `--headless`: run N ticks deterministically, persist, print a summary
//!
//! Usage:
//!   aether-core [--config FILE] [--seed N] [--port P] [--db PATH]
//!               [--headless] [--ticks N] [--snapshot-every N] [--no-persist]
//!               [--speed S] [--help]

use aether_core::config::SimConfig;
use aether_core::json::Value;
use aether_core::persist::Persist;
use aether_core::server;
use aether_core::world::World;

struct Args {
    config: Option<String>,
    seed: Option<u64>,
    port: Option<u16>,
    db: String,
    headless: bool,
    ticks: u64,
    snapshot_every: u64,
    no_persist: bool,
    speed: f64,
    help: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        config: None,
        seed: None,
        port: None,
        db: "data/aether.db".to_string(),
        headless: false,
        ticks: 5_000,
        snapshot_every: 10,
        no_persist: false,
        speed: 1.0,
        help: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = |name: &str| -> Result<String, String> {
            it.next().ok_or_else(|| format!("{name} requires a value"))
        };
        match arg.as_str() {
            "--config" | "-c" => a.config = Some(val("--config")?),
            "--seed" | "-s" => {
                a.seed = Some(val("--seed")?.parse().map_err(|e| format!("bad seed: {e}"))?)
            }
            "--port" | "-p" => {
                a.port = Some(val("--port")?.parse().map_err(|e| format!("bad port: {e}"))?)
            }
            "--db" => a.db = val("--db")?,
            "--headless" => a.headless = true,
            "--ticks" | "-t" => {
                a.ticks = val("--ticks")?
                    .parse()
                    .map_err(|e| format!("bad ticks: {e}"))?
            }
            "--snapshot-every" => {
                a.snapshot_every = val("--snapshot-every")?
                    .parse()
                    .map_err(|e| format!("bad snapshot-every: {e}"))?
            }
            "--no-persist" => a.no_persist = true,
            "--speed" => {
                a.speed = val("--speed")?
                    .parse()
                    .map_err(|e| format!("bad speed: {e}"))?
            }
            "--help" | "-h" => a.help = true,
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(a)
}

fn usage() {
    println!(
        "aether-core — AETHER artificial life simulation core\n\n\
         Options:\n\
           --config FILE         JSON experiment config (merged over defaults)\n\
           --seed N              override config seed\n\
           --port P              WebSocket port (server mode, default 9100)\n\
           --db PATH             SQLite path (default data/aether.db)\n\
           --headless            run without server, print summary JSON\n\
           --ticks N             headless tick count (default 5000)\n\
           --snapshot-every N    persistence snapshot cadence (default 10)\n\
           --no-persist          disable SQLite writes\n\
           --speed S             initial speed multiplier (server mode)\n\
           --help                show this help"
    );
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    if args.help {
        usage();
        return;
    }

    let mut cfg = match &args.config {
        Some(path) => match SimConfig::load_file(path) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(2);
            }
        },
        None => SimConfig::default(),
    };
    if let Some(s) = args.seed {
        cfg.seed = s;
    }
    if let Some(p) = args.port {
        cfg.port = p;
    }
    if let Err(e) = cfg.validate() {
        eprintln!("error: invalid config: {e}");
        std::process::exit(2);
    }

    let mut world = World::new(cfg.clone());
    world.spawn_initial();

    if args.headless {
        run_headless(&args, &cfg, &mut world);
    } else {
        run_server(&args, &cfg, world);
    }
}

fn run_headless(args: &Args, cfg: &SimConfig, world: &mut World) {
    let mut persist = if args.no_persist {
        Persist::disabled()
    } else {
        // Ensure parent directory exists.
        if let Some(dir) = std::path::Path::new(&args.db).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match Persist::open(&args.db, cfg, args.snapshot_every) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("error: cannot open db '{}': {e}", args.db);
                std::process::exit(2);
            }
        }
    };
    eprintln!(
        "[aether] headless run: seed={} ticks={} db={}",
        cfg.seed, args.ticks, args.db
    );
    let start = std::time::Instant::now();
    for i in 0..args.ticks {
        world.step();
        if (i + 1) % args.snapshot_every == 0 {
            if let Some(s) = world.stats.latest() {
                if let Err(e) = persist.sync_snapshot(s) {
                    eprintln!("[aether] snapshot error: {e}");
                    break;
                }
            }
        }
        if i % 500 == 0 {
            if let Err(e) = persist.sync_events(&mut world.events) {
                eprintln!("[aether] events error: {e}");
                break;
            }
        }
    }
    if let Err(e) = persist.sync_events(&mut world.events) {
        eprintln!("[aether] events error: {e}");
    }
    if let Err(e) = persist.finalize(world) {
        eprintln!("[aether] finalize error: {e}");
    }
    let elapsed = start.elapsed();

    let latest = world.stats.latest().cloned();
    let mut summary = Value::obj();
    summary.push("seed", Value::num(cfg.seed as f64));
    summary.push("ticks", Value::num(world.tick as f64));
    summary.push("elapsed_ms", Value::num(elapsed.as_millis() as f64));
    summary.push("tps", Value::num(
        world.tick as f64 / elapsed.as_secs_f64().max(1e-6),
    ));
    summary.push("total_births", Value::num(world.stats.total_births as f64));
    // Independent event counter vs persisted count (B1 verification).
    summary.push("events_total", Value::num(world.events.total as f64));
    if let Ok(n) = std::fs::metadata(&args.db).map(|m| m.len()) {
        let _ = n;
    }
    summary.push("total_deaths", Value::num(world.stats.total_deaths as f64));
    summary.push("population", Value::num(world.organisms.len() as f64));
    if let Some(s) = &latest {
        summary.push("final", s.to_json());
    }
    summary.push("action_counts", {
        Value::Arr(
            world
                .stats
                .action_counts
                .iter()
                .map(|c| Value::num(*c as f64))
                .collect(),
        )
    });
    summary.push("goal_counts", {
        Value::Arr(
            world
                .stats
                .goal_counts
                .iter()
                .map(|c| Value::num(*c as f64))
                .collect(),
        )
    });
    summary.push(
        "goal_marks",
        Value::Arr(
            world
                .stats
                .goal_marks
                .iter()
                .map(|m| {
                    let mut o = Value::obj();
                    o.push("tick", Value::num(m.tick as f64));
                    o.push(
                        "g",
                        Value::Arr(m.goals.iter().map(|c| Value::num(*c as f64)).collect()),
                    );
                    o.push(
                        "a",
                        Value::Arr(m.actions.iter().map(|c| Value::num(*c as f64)).collect()),
                    );
                    o
                })
                .collect(),
        ),
    );
    summary.push("run_id", Value::num(persist.run_id() as f64));
    println!("{}", summary.to_string());
}

fn run_server(args: &Args, cfg: &SimConfig, world: World) {
    let persist = if args.no_persist {
        None
    } else {
        if let Some(dir) = std::path::Path::new(&args.db).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match Persist::open(&args.db, cfg, args.snapshot_every) {
            Ok(p) => Some(p),
            Err(e) => {
                eprintln!("[aether] warn: persistence disabled ({e})");
                None
            }
        }
    };
    // initial speed
    let _ = args.speed;
    match server::run(world, cfg.send_hz, cfg.base_ticks_per_second, persist) {
        Ok(()) => {}
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}
