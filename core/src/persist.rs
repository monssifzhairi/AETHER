//! SQLite persistence through a minimal FFI layer over the system
//! `libsqlite3.so.0` (linked by build.rs). No third-party crates.
//!
//! Tables: `runs`, `snapshots`, `events`, `organisms` (see docs/ARCHITECTURE.md).

use crate::config::SimConfig;
use crate::events::{Event, EventLog};
use crate::json::Value;
use crate::stats::TickStats;
use crate::world::World;
use std::ffi::{CStr, CString};

#[repr(C)]
pub struct Sqlite3 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct SqliteStmt {
    _private: [u8; 0],
}

const SQLITE_OK: i32 = 0;
const SQLITE_ROW: i32 = 100;
const SQLITE_DONE: i32 = 101;
const SQLITE_OPEN_READWRITE: i32 = 0x0000_0002;
const SQLITE_OPEN_CREATE: i32 = 0x0000_0004;
const SQLITE_OPEN_URI: i32 = 0x0000_0040;
/// sqlite3_destructor_t: copy the string (SQLITE_TRANSIENT).
const SQLITE_TRANSIENT: isize = -1;

extern "C" {
    fn sqlite3_open_v2(
        filename: *const i8,
        pp_db: *mut *mut Sqlite3,
        flags: i32,
        z_vfs: *const i8,
    ) -> i32;
    fn sqlite3_close(db: *mut Sqlite3) -> i32;
    fn sqlite3_exec(
        db: *mut Sqlite3,
        sql: *const i8,
        cb: *const u8,
        arg: *mut u8,
        errmsg: *mut *mut i8,
    ) -> i32;
    fn sqlite3_prepare_v2(
        db: *mut Sqlite3,
        sql: *const i8,
        n_byte: i32,
        pp_stmt: *mut *mut SqliteStmt,
        pz_tail: *mut *const i8,
    ) -> i32;
    fn sqlite3_step(stmt: *mut SqliteStmt) -> i32;
    fn sqlite3_reset(stmt: *mut SqliteStmt) -> i32;
    fn sqlite3_finalize(stmt: *mut SqliteStmt) -> i32;
    fn sqlite3_bind_int64(stmt: *mut SqliteStmt, idx: i32, val: i64) -> i32;
    fn sqlite3_bind_double(stmt: *mut SqliteStmt, idx: i32, val: f64) -> i32;
    fn sqlite3_bind_text(
        stmt: *mut SqliteStmt,
        idx: i32,
        val: *const i8,
        n_byte: i32,
        destructor: isize,
    ) -> i32;
    fn sqlite3_column_int64(stmt: *mut SqliteStmt, col: i32) -> i64;
    fn sqlite3_column_double(stmt: *mut SqliteStmt, col: i32) -> f64;
    fn sqlite3_column_text(stmt: *mut SqliteStmt, col: i32) -> *const u8;
    fn sqlite3_errmsg(db: *mut Sqlite3) -> *const i8;
    fn sqlite3_libversion() -> *const i8;
}

pub fn libversion() -> String {
    unsafe {
        CStr::from_ptr(sqlite3_libversion())
            .to_string_lossy()
            .into_owned()
    }
}

pub struct Db {
    ptr: *mut Sqlite3,
}

// The simulation and persistence run on a single thread; Db is moved, not shared.
unsafe impl Send for Db {}

impl Db {
    pub fn open(path: &str) -> Result<Db, String> {
        let cpath = CString::new(path).map_err(|e| e.to_string())?;
        let mut ptr: *mut Sqlite3 = std::ptr::null_mut();
        let flags = SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_URI;
        let rc = unsafe {
            sqlite3_open_v2(cpath.as_ptr(), &mut ptr, flags, std::ptr::null())
        };
        if rc != SQLITE_OK {
            let msg = if ptr.is_null() {
                format!("sqlite3_open failed rc={rc}")
            } else {
                let m = unsafe { CStr::from_ptr(sqlite3_errmsg(ptr)) }
                    .to_string_lossy()
                    .into_owned();
                unsafe { sqlite3_close(ptr) };
                m
            };
            return Err(msg);
        }
        Ok(Db { ptr })
    }

    pub fn exec(&self, sql: &str) -> Result<(), String> {
        let csql = CString::new(sql).map_err(|e| e.to_string())?;
        let rc = unsafe {
            sqlite3_exec(
                self.ptr,
                csql.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if rc != SQLITE_OK {
            return Err(self.errmsg());
        }
        Ok(())
    }

    pub fn errmsg(&self) -> String {
        unsafe { CStr::from_ptr(sqlite3_errmsg(self.ptr)) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn prepare<'a>(&'a self, sql: &str) -> Result<Stmt<'a>, String> {
        let csql = CString::new(sql).map_err(|e| e.to_string())?;
        let mut stmt: *mut SqliteStmt = std::ptr::null_mut();
        let rc = unsafe {
            sqlite3_prepare_v2(
                self.ptr,
                csql.as_ptr(),
                -1,
                &mut stmt,
                std::ptr::null_mut(),
            )
        };
        if rc != SQLITE_OK || stmt.is_null() {
            return Err(self.errmsg());
        }
        Ok(Stmt {
            ptr: stmt,
            db: self,
        })
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { sqlite3_close(self.ptr) };
        }
    }
}

pub struct Stmt<'a> {
    ptr: *mut SqliteStmt,
    db: &'a Db,
}

impl<'a> Stmt<'a> {
    pub fn bind_i64(&mut self, idx: i32, v: i64) -> Result<(), String> {
        let rc = unsafe { sqlite3_bind_int64(self.ptr, idx, v) };
        self.check(rc)
    }

    pub fn bind_f64(&mut self, idx: i32, v: f64) -> Result<(), String> {
        let rc = unsafe { sqlite3_bind_double(self.ptr, idx, v) };
        self.check(rc)
    }

    pub fn bind_str(&mut self, idx: i32, v: &str) -> Result<(), String> {
        let rc = unsafe {
            sqlite3_bind_text(
                self.ptr,
                idx,
                v.as_ptr() as *const i8,
                v.len() as i32,
                SQLITE_TRANSIENT,
            )
        };
        self.check(rc)
    }

    pub fn bind_opt_i64(&mut self, idx: i32, v: Option<i64>) -> Result<(), String> {
        match v {
            Some(x) => self.bind_i64(idx, x),
            None => {
                // NULL bind: bind_text with NULL pointer
                let rc = unsafe {
                    sqlite3_bind_text(self.ptr, idx, std::ptr::null(), 0, SQLITE_TRANSIENT)
                };
                self.check(rc)
            }
        }
    }

    fn check(&self, rc: i32) -> Result<(), String> {
        if rc == SQLITE_OK {
            Ok(())
        } else {
            Err(self.db.errmsg())
        }
    }

    /// Reset after a completed step loop so the statement can be reused
    /// (binding without reset is SQLITE_MISUSE).
    pub fn reset(&mut self) -> Result<(), String> {
        let rc = unsafe { sqlite3_reset(self.ptr) };
        self.check(rc)
    }

    /// Advance one row; returns true when a row is available.
    pub fn next_row(&mut self) -> Result<bool, String> {
        let rc = unsafe { sqlite3_step(self.ptr) };
        match rc {
            SQLITE_ROW => Ok(true),
            SQLITE_DONE => Ok(false),
            _ => Err(self.db.errmsg()),
        }
    }

    pub fn col_i64(&self, col: i32) -> i64 {
        unsafe { sqlite3_column_int64(self.ptr, col) }
    }

    pub fn col_f64(&self, col: i32) -> f64 {
        unsafe { sqlite3_column_double(self.ptr, col) }
    }

    pub fn col_str(&self, col: i32) -> String {
        unsafe {
            let p = sqlite3_column_text(self.ptr, col);
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p as *const i8).to_string_lossy().into_owned()
            }
        }
    }
}

impl<'a> Drop for Stmt<'a> {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.ptr) };
    }
}

// ------------------------------------------------------------ high level ----

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS runs (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  seed        INTEGER NOT NULL,
  started_at  TEXT DEFAULT (datetime('now')),
  config_json TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'running',
  end_tick    INTEGER
);
CREATE TABLE IF NOT EXISTS snapshots (
  run_id           INTEGER NOT NULL,
  tick             INTEGER NOT NULL,
  population       INTEGER,
  births           INTEGER,
  deaths           INTEGER,
  mean_age         REAL,
  mean_generation  REAL,
  max_generation   INTEGER,
  diversity        REAL,
  mean_energy      REAL,
  mean_hunger      REAL,
  mean_thirst      REAL,
  mean_fatigue     REAL,
  mean_health      REAL,
  mean_reward      REAL,
  light            REAL,
  PRIMARY KEY (run_id, tick)
);
CREATE TABLE IF NOT EXISTS events (
  run_id  INTEGER NOT NULL,
  seq     INTEGER NOT NULL,
  tick    INTEGER,
  kind    TEXT,
  subject INTEGER,
  target  INTEGER,
  x       REAL,
  y       REAL,
  text    TEXT,
  PRIMARY KEY (run_id, seq)
);
CREATE TABLE IF NOT EXISTS organisms (
  run_id      INTEGER NOT NULL,
  id          INTEGER NOT NULL,
  name        TEXT,
  generation  INTEGER,
  birth_tick  INTEGER,
  age         INTEGER,
  alive       INTEGER,
  death_cause TEXT,
  genome_json TEXT,
  cum_reward  REAL,
  updates     INTEGER,
  PRIMARY KEY (run_id, id)
);
"#;

pub struct Persist {
    db: Db,
    run_id: i64,
    last_event_seq: u64,
    last_snapshot_tick: u64,
    pub snapshot_every: u64,
    enabled: bool,
}

impl Persist {
    /// Open (creating if needed) a database and register a new run.
    pub fn open(path: &str, cfg: &SimConfig, snapshot_every: u64) -> Result<Persist, String> {
        let db = Db::open(path)?;
        db.exec(SCHEMA)?;
        let cfg_json = cfg.to_json().to_string();
        let run_id = {
            let mut stmt = db.prepare(
                "INSERT INTO runs (seed, config_json, status) VALUES (?, ?, 'running')",
            )?;
            stmt.bind_i64(1, cfg.seed as i64)?;
            stmt.bind_str(2, &cfg_json)?;
            stmt.next_row()?;
            let mut stmt = db.prepare("SELECT last_insert_rowid()")?;
            if stmt.next_row()? {
                stmt.col_i64(0)
            } else {
                1
            }
        };
        Ok(Persist {
            db,
            run_id,
            last_event_seq: 0,
            last_snapshot_tick: 0,
            snapshot_every: snapshot_every.max(1),
            enabled: true,
        })
    }

    /// Persistence disabled (server run with --no-persist).
    pub fn disabled() -> Persist {
        // Open a throwaway in-memory DB so methods are no-ops without branches.
        let db = Db::open(":memory:").expect("in-memory sqlite");
        db.exec(SCHEMA).ok();
        Persist {
            db,
            run_id: 0,
            last_event_seq: 0,
            last_snapshot_tick: 0,
            snapshot_every: u64::MAX,
            enabled: false,
        }
    }

    pub fn run_id(&self) -> i64 {
        self.run_id
    }

    /// Insert all events newer than the last persisted sequence.
    ///
    /// B1 fix: drains BOTH the overflow buffer (events evicted from the live
    /// ring before a sync) and the ring itself, so no event is ever lost to
    /// ring-buffer overflow or a delayed sync. Removal from the overflow
    /// buffer happens only after a successful database write; `INSERT OR
    /// IGNORE` deduplicates retries.
    pub fn sync_events(&mut self, log: &mut EventLog) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        let since = self.last_event_seq;
        let mut fresh: Vec<Event> = log.pending_events_since(since);
        fresh.extend(log.since(since).into_iter().cloned());
        if fresh.is_empty() {
            return Ok(());
        }
        let mut stmt = self.db.prepare(
            "INSERT OR IGNORE INTO events (run_id, seq, tick, kind, subject, target, x, y, text)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )?;
        for e in &fresh {
            stmt.reset()?;
            stmt.bind_i64(1, self.run_id)?;
            stmt.bind_i64(2, e.seq as i64)?;
            stmt.bind_i64(3, e.tick as i64)?;
            stmt.bind_str(4, e.kind.as_str())?;
            stmt.bind_i64(5, e.subject as i64)?;
            stmt.bind_opt_i64(6, e.target.map(|t| t as i64))?;
            stmt.bind_f64(7, e.x as f64)?;
            stmt.bind_f64(8, e.y as f64)?;
            stmt.bind_str(9, &e.text)?;
            stmt.next_row()?;
        }
        // Advance only after the whole batch succeeded, then release the
        // overflow buffer entries this batch covered.
        if let Some(max) = fresh.iter().map(|e| e.seq).max() {
            self.last_event_seq = self.last_event_seq.max(max);
        }
        log.confirm_persisted(self.last_event_seq);
        Ok(())
    }

    /// Snapshot the current tick stats (respecting `snapshot_every`).
    pub fn sync_snapshot(&mut self, stats: &TickStats) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        if stats.tick < self.last_snapshot_tick + self.snapshot_every
            && stats.tick != 1
        {
            return Ok(());
        }
        let mut stmt = self.db.prepare(
            "INSERT OR REPLACE INTO snapshots
             (run_id, tick, population, births, deaths, mean_age, mean_generation,
              max_generation, diversity, mean_energy, mean_hunger, mean_thirst,
              mean_fatigue, mean_health, mean_reward, light)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        )?;
        stmt.bind_i64(1, self.run_id)?;
        stmt.bind_i64(2, stats.tick as i64)?;
        stmt.bind_i64(3, stats.population as i64)?;
        stmt.bind_i64(4, stats.births as i64)?;
        stmt.bind_i64(5, stats.deaths as i64)?;
        stmt.bind_f64(6, stats.mean_age)?;
        stmt.bind_f64(7, stats.mean_generation)?;
        stmt.bind_i64(8, stats.max_generation as i64)?;
        stmt.bind_f64(9, stats.diversity)?;
        stmt.bind_f64(10, stats.mean_energy)?;
        stmt.bind_f64(11, stats.mean_hunger)?;
        stmt.bind_f64(12, stats.mean_thirst)?;
        stmt.bind_f64(13, stats.mean_fatigue)?;
        stmt.bind_f64(14, stats.mean_health)?;
        stmt.bind_f64(15, stats.mean_reward)?;
        stmt.bind_f64(16, stats.light)?;
        stmt.next_row()?;
        self.last_snapshot_tick = stats.tick;
        Ok(())
    }

    /// Finalize the run: current population + status.
    pub fn finalize(&mut self, world: &mut World) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        self.sync_events(&mut world.events)?;
        if let Some(s) = world.stats.latest() {
            self.sync_snapshot_force(s)?;
        }
        // Replace THIS run's organism rows with its final population.
        // B5 fix: scope the delete to run_id so finalizing one run can
        // never delete or modify another run's rows.
        {
            let mut stmt = self
                .db
                .prepare("DELETE FROM organisms WHERE run_id = ?")?;
            stmt.bind_i64(1, self.run_id)?;
            stmt.next_row()?;
        }
        let mut stmt = self.db.prepare(
            "INSERT INTO organisms
             (run_id, id, name, generation, birth_tick, age, alive, death_cause,
              genome_json, cum_reward, updates)
             VALUES (?,?,?,?,?,?,?,?,?,?,?)",
        )?;
        for o in &world.organisms {
            stmt.reset()?;
            stmt.bind_i64(1, self.run_id)?;
            stmt.bind_i64(2, o.id as i64)?;
            stmt.bind_str(3, &o.name)?;
            stmt.bind_i64(4, o.generation as i64)?;
            stmt.bind_i64(5, o.birth_tick as i64)?;
            stmt.bind_i64(6, o.age(world.tick) as i64)?;
            stmt.bind_i64(7, 1)?;
            stmt.bind_opt_i64(8, None)?;
            stmt.bind_str(9, &o.genome.to_json().to_string())?;
            stmt.bind_f64(10, o.learner.cumulative_reward)?;
            stmt.bind_i64(11, o.learner.updates as i64)?;
            stmt.next_row()?;
        }
        let mut stmt = self
            .db
            .prepare("UPDATE runs SET status='completed', end_tick=? WHERE id=?")?;
        stmt.bind_i64(1, world.tick as i64)?;
        stmt.bind_i64(2, self.run_id)?;
        stmt.next_row()?;
        Ok(())
    }

    fn sync_snapshot_force(&mut self, stats: &TickStats) -> Result<(), String> {
        let every = self.snapshot_every;
        self.snapshot_every = 1;
        let r = self.sync_snapshot(stats);
        self.snapshot_every = every;
        r
    }

    /// Read back a small summary (used by tests / CLI).
    pub fn read_summary(&self) -> Result<Value, String> {
        let mut out = Value::obj();
        let mut stmt = self.db.prepare(
            "SELECT (SELECT COUNT(*) FROM snapshots WHERE run_id=?),
                    (SELECT COUNT(*) FROM events WHERE run_id=?),
                    (SELECT COUNT(*) FROM organisms WHERE run_id=?)",
        )?;
        stmt.bind_i64(1, self.run_id)?;
        stmt.bind_i64(2, self.run_id)?;
        stmt.bind_i64(3, self.run_id)?;
        if stmt.next_row()? {
            out.push("snapshots", Value::num(stmt.col_i64(0) as f64));
            out.push("events", Value::num(stmt.col_i64(1) as f64));
            out.push("organisms", Value::num(stmt.col_i64(2) as f64));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn tmp_path(name: &str) -> String {
        let dir = std::env::temp_dir();
        format!(
            "{}/aether_test_{}_{}.db",
            dir.display(),
            name,
            std::process::id()
        )
    }

    #[test]
    fn libversion_available() {
        let v = libversion();
        assert!(v.starts_with('3'), "got {v}");
    }

    #[test]
    fn full_roundtrip() {
        let path = tmp_path("roundtrip");
        let _ = std::fs::remove_file(&path);
        let cfg = SimConfig::default();
        {
            let mut p = Persist::open(&path, &cfg, 5).unwrap();
            let mut world = World::new(cfg.clone());
            world.spawn_initial();
            for _ in 0..30 {
                world.step();
                p.sync_snapshot(world.stats.latest().unwrap()).unwrap();
                p.sync_events(&mut world.events).unwrap();
            }
            p.finalize(&mut world).unwrap();
            let summary = p.read_summary().unwrap();
            assert!(summary.get("snapshots").unwrap().as_f64().unwrap() >= 5.0);
            assert!(summary.get("events").unwrap().as_f64().unwrap() > 10.0);
            assert_eq!(
                summary.get("organisms").unwrap().as_f64().unwrap() as usize,
                world.organisms.len()
            );
        }
        // Reopen and read rows back.
        let db = Db::open(&path).unwrap();
        let mut stmt = db
            .prepare("SELECT status, seed, end_tick FROM runs WHERE id=1")
            .unwrap();
        assert!(stmt.next_row().unwrap());
        assert_eq!(stmt.col_str(0), "completed");
        assert_eq!(stmt.col_i64(1), cfg.seed as i64);
        assert!(stmt.col_i64(2) >= 30);
        let _ = std::fs::remove_file(&path);
        let _ = Rng::new(0);
    }

    #[test]
    fn disabled_persist_is_noop() {
        let mut p = Persist::disabled();
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        world.step();
        p.sync_snapshot(world.stats.latest().unwrap()).unwrap();
        p.sync_events(&mut world.events).unwrap();
        p.finalize(&mut world).unwrap();
    }
}

#[cfg(test)]
mod b5_scope_tests {
    use super::*;

    fn tmp(name: &str) -> String {
        let dir = std::env::temp_dir();
        format!("{}/aether_b5_{name}_{}.db", dir.display(), std::process::id())
    }

    #[test]
    fn finalize_only_touches_own_run() {
        let path = tmp("scope");
        let _ = std::fs::remove_file(&path);

        // Run 1: default population.
        let cfg1 = SimConfig::default();
        {
            let mut p = Persist::open(&path, &cfg1, 100).unwrap();
            assert_eq!(p.run_id(), 1);
            let mut w = World::new(cfg1.clone());
            w.spawn_initial();
            p.finalize(&mut w).unwrap();
        }
        // Run 2: same database, different population (7 organisms).
        let cfg2 = {
            let mut c = SimConfig::default();
            c.seed = 999;
            c.initial_population = 7;
            c
        };
        {
            let mut p = Persist::open(&path, &cfg2, 100).unwrap();
            assert_eq!(p.run_id(), 2);
            let mut w = World::new(cfg2.clone());
            w.spawn_initial();
            p.finalize(&mut w).unwrap();
        }

        // Regression: run 1's rows must survive run 2's finalize.
        let db = Db::open(&path).unwrap();
        let mut stmt = db
            .prepare("SELECT COUNT(*) FROM organisms WHERE run_id = 1")
            .unwrap();
        assert!(stmt.next_row().unwrap());
        assert_eq!(
            stmt.col_i64(0),
            SimConfig::default().initial_population as i64,
            "B5 regression: run 1 organisms deleted by run 2 finalize"
        );
        let mut stmt = db
            .prepare("SELECT COUNT(*) FROM organisms WHERE run_id = 2")
            .unwrap();
        assert!(stmt.next_row().unwrap());
        assert_eq!(stmt.col_i64(0), 7, "run 2 wrote its own population");
        let _ = std::fs::remove_file(&path);
    }
}
