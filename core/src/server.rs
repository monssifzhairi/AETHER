//! Server orchestration: simulation loop, WebSocket connections, commands,
//! persistence sync. One main thread runs the simulation; each connection
//! gets a reader thread (socket → commands) and a writer thread (broadcast
//! channel → socket).

use crate::config::SimConfig;
use crate::events::EventLog;
use crate::json::{self, Value};
use crate::persist::Persist;
use crate::protocol;
use crate::world::World;
use crate::ws::{self, Frame};
use std::io::{BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

static QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: i32) {
    QUIT.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }
    unsafe {
        signal(2, on_signal); // SIGINT
        signal(15, on_signal); // SIGTERM
    }
}

pub enum Command {
    Pause,
    Resume,
    Speed(f64),
    Step(u64),
    Reset(Option<u64>),
    Inspect(u64, Option<Sender<String>>),
    Timeline(usize, Option<Sender<String>>),
    SetConfig(Value, Option<Sender<String>>),
    RequestEvents(u64, Option<Sender<String>>),
    Quit,
}

type Hub = Arc<Mutex<Vec<(u64, Sender<String>)>>>;

struct ConnIds {
    next: Arc<Mutex<u64>>,
}

/// Run the interactive server. Blocks until quit/SIGINT.
pub fn run(
    mut world: World,
    send_hz: f64,
    base_tps: f64,
    mut persist: Option<Persist>,
) -> Result<(), String> {
    let port = world.cfg.port;
    install_signal_handlers();

    let listener = TcpListener::bind(("0.0.0.0", port))
        .map_err(|e| format!("cannot bind 0.0.0.0:{port}: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking: {e}"))?;
    eprintln!(
        "[aether] core listening on ws://0.0.0.0:{port}/ws (sqlite {}, seed {})",
        crate::persist::libversion(),
        world.cfg.seed
    );

    let hub: Hub = Arc::new(Mutex::new(Vec::new()));
    let ids = ConnIds {
        next: Arc::new(Mutex::new(1)),
    };
    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();

    // stdin "quit" support (interactive runs)
    {
        let tx = cmd_tx.clone();
        thread::spawn(move || {
            use std::io::BufRead;
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                match line {
                    Ok(l) if l.trim().eq_ignore_ascii_case("quit") => {
                        let _ = tx.send(Command::Quit);
                        break;
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        });
    }

    // accept loop
    {
        let hub = hub.clone();
        let cmd_tx = cmd_tx.clone();
        let ids_next = ids.next.clone();
        thread::spawn(move || loop {
            if QUIT.load(Ordering::SeqCst) {
                break;
            }
            match listener.accept() {
                Ok((stream, addr)) => {
                    let hub = hub.clone();
                    let cmd_tx = cmd_tx.clone();
                    let ids_next = ids_next.clone();
                    thread::spawn(move || {
                        if let Err(e) = handle_connection(stream, hub, cmd_tx, ids_next) {
                            eprintln!("[aether] connection {addr} ended: {e}");
                        }
                    });
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    eprintln!("[aether] accept error: {e}");
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }

    eprintln!("[aether] simulation running (base {base_tps} tps, send {send_hz} Hz)");

    let mut running = true;
    let mut speed = 1.0f64;
    let mut acc = 0.0f64;
    let mut last = Instant::now();
    let mut last_send = Instant::now();
    let mut last_event_sync = Instant::now();
    let send_every = Duration::from_secs_f64((1.0 / send_hz.max(0.1)).max(0.01));
    let mut events_seq = 0u64;
    let mut snapshot_counter = 0u64;
    let snapshot_every = persist.as_ref().map(|p| p.snapshot_every).unwrap_or(u64::MAX);
    let mut greeted: std::collections::HashSet<u64> = std::collections::HashSet::new();

    let result = 'main: loop {
        if QUIT.load(Ordering::SeqCst) {
            break 'main Ok(());
        }

        // greet newly connected clients
        greet_new(&hub, &world, &mut greeted);

        // 1. commands (drain)
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                Command::Quit => break 'main Ok(()),
                Command::Pause => running = false,
                Command::Resume => running = true,
                Command::Speed(s) => speed = s.clamp(0.0, 120.0),
                Command::Step(n) => {
                    for _ in 0..n.min(10_000) {
                        world.step();
                        snapshot_counter += 1;
                        if let Some(p) = persist.as_mut() {
                            if snapshot_counter % snapshot_every == 0 {
                                if let Some(s) = world.stats.latest() {
                                    let _ = p.sync_snapshot(s);
                                }
                            }
                        }
                    }
                    broadcast(&hub, &protocol::state(&world, running, speed));
                    broadcast(&hub, &flush_events(&world.events, &mut events_seq));
                }
                Command::Reset(seed) => {
                    world.reset(seed);
                    events_seq = 0;
                    snapshot_counter = 0;
                    broadcast(&hub, &protocol::hello(&world));
                    broadcast(&hub, &protocol::state(&world, running, speed));
                }
                Command::Inspect(id, responder) => {
                    let msg = match protocol::inspect(&world, id) {
                        Ok(m) => m,
                        Err(e) => protocol::error_msg(&e),
                    };
                    send_to(responder, &msg);
                }
                Command::Timeline(points, responder) => {
                    let msg = protocol::timeline(&world, points);
                    send_to(responder, &msg);
                }
                Command::RequestEvents(since, responder) => {
                    let msg = protocol::events_msg(&world.events, since);
                    send_to(responder, &msg);
                }
                Command::SetConfig(value, responder) => {
                    let reply = apply_config(&mut world, &value);
                    send_to(responder, &reply);
                    broadcast(&hub, &protocol::config_msg(&world));
                }
            }
        }

        // 2. step the simulation with an accumulator (fractional speeds)
        let now = Instant::now();
        let dt = (now - last).as_secs_f64().min(0.25);
        last = now;
        if running && speed > 0.0 {
            acc += dt * base_tps * speed;
            let n = (acc as usize).min(400);
            acc -= n as f64;
            for _ in 0..n {
                world.step();
                snapshot_counter += 1;
                if let Some(p) = persist.as_mut() {
                    if snapshot_counter % snapshot_every == 0 {
                        if let Some(s) = world.stats.latest() {
                            let _ = p.sync_snapshot(s);
                        }
                    }
                }
            }
        } else {
            acc = 0.0;
        }

        // 3. periodic event persistence
        if last_event_sync.elapsed() >= Duration::from_millis(500) {
            last_event_sync = Instant::now();
            if let Some(p) = persist.as_mut() {
                let _ = p.sync_events(&world.events);
            }
        }

        // 4. broadcast at send_hz
        if last_send.elapsed() >= send_every {
            last_send = Instant::now();
            broadcast(&hub, &protocol::state(&world, running, speed));
            let ev = flush_events(&world.events, &mut events_seq);
            broadcast(&hub, &ev);
        }

        thread::sleep(Duration::from_millis(2));
    };

    // shutdown
    if let Some(p) = persist.as_mut() {
        if let Err(e) = p.finalize(&world) {
            eprintln!("[aether] persist finalize error: {e}");
        } else {
            eprintln!("[aether] run persisted (run_id={})", p.run_id());
        }
    }
    broadcast(&hub, &protocol::shutdown_msg());
    eprintln!("[aether] shut down at tick {}", world.tick);
    result
}

fn send_to(responder: Option<Sender<String>>, msg: &str) {
    if let Some(tx) = responder {
        let _ = tx.send(msg.to_string());
    }
}

fn flush_events(log: &EventLog, seq: &mut u64) -> String {
    let msg = protocol::events_msg(log, *seq);
    *seq = log.latest_seq();
    msg
}

fn broadcast(hub: &Hub, msg: &str) {
    if let Ok(mut clients) = hub.lock() {
        clients.retain(|(_, tx)| tx.send(msg.to_string()).is_ok());
    }
}

/// Merge a partial config into the live world config (validated).
fn apply_config(world: &mut World, overlay: &Value) -> String {
    let base = world.cfg.to_json();
    let merged = merge(&base, overlay);
    match SimConfig::from_json(&merged) {
        Ok(cfg) => {
            world.cfg = cfg;
            protocol::config_msg(world)
        }
        Err(e) => protocol::error_msg(&e),
    }
}

fn merge(base: &Value, overlay: &Value) -> Value {
    match (base, overlay) {
        (Value::Obj(b), Value::Obj(o)) => {
            let mut out = b.clone();
            for (k, v) in o {
                if let Some(slot) = out.iter_mut().find(|(ek, _)| ek == k) {
                    slot.1 = v.clone();
                } else {
                    out.push((k.clone(), v.clone()));
                }
            }
            Value::Obj(out)
        }
        _ => overlay.clone(),
    }
}

// ---------------------------------------------------------- connection -----

fn handle_connection(
    stream: TcpStream,
    hub: Hub,
    cmd_tx: Sender<Command>,
    next_id: Arc<Mutex<u64>>,
) -> Result<(), String> {
    stream
        .set_nodelay(true)
        .map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);

    let req = ws::read_request(&mut reader)?;

    if req.method == "GET" && (req.path == "/health" || req.path == "/") {
        let body = r#"{"service":"aether-core","status":"ok"}"#;
        ws::write_http_response(&mut writer, "200 OK", body, "application/json");
        return Ok(());
    }

    if !req.is_websocket_upgrade() {
        ws::write_http_response(
            &mut writer,
            "404 Not Found",
            r#"{"error":"expected websocket upgrade on /ws"}"#,
            "application/json",
        );
        return Ok(());
    }
    ws::handshake(&mut writer, &req)?;

    // register for broadcasts
    let conn_id = {
        let mut n = next_id.lock().map_err(|e| e.to_string())?;
        let id = *n;
        *n += 1;
        id
    };
    let (tx, rx) = mpsc::channel::<String>();
    hub.lock()
        .map_err(|e| e.to_string())?
        .push((conn_id, tx.clone()));

    // writer thread: broadcast channel → socket
    let mut writer_clone = writer.try_clone().map_err(|e| e.to_string())?;
    let writer_thread = thread::spawn(move || {
        for msg in rx {
            if ws::write_text(&mut writer_clone, &msg).is_err() {
                break;
            }
        }
        let _ = writer_clone.flush();
    });

    // (the main loop greets new connections with `hello` — it owns the World)

    // reader loop: socket → commands
    let result = loop {
        match ws::read_frame(&mut reader) {
            Ok(Frame::Text(text)) => match parse_command(&text, &tx) {
                Ok(cmd) => {
                    if cmd_tx.send(cmd).is_err() {
                        break Err("server stopping".into());
                    }
                }
                Err(e) => {
                    let _ = tx.send(protocol::error_msg(&e));
                }
            },
            Ok(Frame::Ping(payload)) => {
                if ws::write_frame(&mut writer, 0xA, &payload).is_err() {
                    break Err("write pong failed".into());
                }
            }
            Ok(Frame::Pong(_)) => {}
            Ok(Frame::Close(_)) => break Ok(()),
            Ok(Frame::Binary(_)) => {
                let _ = tx.send(protocol::error_msg("binary frames unsupported"));
            }
            Err(e) => break Err(e),
        }
    };

    // unregister
    if let Ok(mut clients) = hub.lock() {
        clients.retain(|(id, _)| *id != conn_id);
    }
    drop(tx);
    let _ = writer_thread.join();
    result
}

fn parse_command(text: &str, tx: &Sender<String>) -> Result<Command, String> {
    let v = json::parse(text)?;
    let t = v.get("t").and_then(|x| x.as_str()).unwrap_or("");
    let responder = Some(tx.clone());
    match t {
        "pause" => Ok(Command::Pause),
        "resume" => Ok(Command::Resume),
        "speed" => {
            let s = v
                .get("speed")
                .and_then(|x| x.as_f64())
                .ok_or("speed command needs 'speed' number")?;
            Ok(Command::Speed(s))
        }
        "step" => {
            let n = v.get("n").and_then(|x| x.as_i64()).unwrap_or(1);
            Ok(Command::Step(n as u64))
        }
        "reset" => Ok(Command::Reset(v.get("seed").and_then(|x| x.as_i64()).map(|s| s as u64))),
        "inspect" => {
            let id = v
                .get("id")
                .and_then(|x| x.as_i64())
                .ok_or("inspect needs 'id'")?;
            Ok(Command::Inspect(id as u64, responder))
        }
        "timeline" => {
            let points = v.get("points").and_then(|x| x.as_i64()).unwrap_or(200) as usize;
            Ok(Command::Timeline(points, responder))
        }
        "set_config" => {
            let cfg = v
                .get("config")
                .cloned()
                .ok_or("set_config needs 'config' object")?;
            Ok(Command::SetConfig(cfg, responder))
        }
        "events" => {
            let since = v.get("since").and_then(|x| x.as_i64()).unwrap_or(0) as u64;
            Ok(Command::RequestEvents(since, responder))
        }
        "quit" => Ok(Command::Quit),
        other => Err(format!("unknown command '{other}'")),
    }
}

/// Send `hello` (world dimensions + config) to connections we have not
/// greeted yet, and forget connections that have gone away.
fn greet_new(hub: &Hub, world: &World, greeted: &mut std::collections::HashSet<u64>) {
    if let Ok(clients) = hub.lock() {
        let mut alive = std::collections::HashSet::new();
        for (id, tx) in clients.iter() {
            alive.insert(*id);
            if !greeted.contains(id) {
                let _ = tx.send(protocol::hello(world));
                greeted.insert(*id);
            }
        }
        greeted.retain(|id| alive.contains(id));
    }
}
