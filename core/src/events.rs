//! World event log: bounded ring (live clients) plus an overflow handoff
//! buffer so events evicted from the ring before database synchronization
//! are never lost (fix for audit bug B1). A global sequence number lets
//! clients fetch incremental events (`events since seq`).

use crate::json::Value;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Birth,
    Death,
    Discovery,
    Mate,
    Signal,
    Attack,
    Maturity,
    /// Successful resource consumption with exact position + take amount.
    /// Arm-independent telemetry for the memory-ablation metrics
    /// (rediscovery intervals, returns, intake) — emitted for every
    /// successful Eat/Drink regardless of memory state.
    Consume,
}

impl EventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventKind::Birth => "birth",
            EventKind::Death => "death",
            EventKind::Discovery => "discovery",
            EventKind::Mate => "mate",
            EventKind::Signal => "signal",
            EventKind::Attack => "attack",
            EventKind::Maturity => "maturity",
            EventKind::Consume => "consume",
        }
    }

    pub fn from_str(s: &str) -> Option<EventKind> {
        Some(match s {
            "birth" => EventKind::Birth,
            "death" => EventKind::Death,
            "discovery" => EventKind::Discovery,
            "mate" => EventKind::Mate,
            "signal" => EventKind::Signal,
            "attack" => EventKind::Attack,
            "maturity" => EventKind::Maturity,
            "consume" => EventKind::Consume,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Event {
    pub seq: u64,
    pub tick: u64,
    pub kind: EventKind,
    pub subject: u64,
    pub target: Option<u64>,
    pub x: f32,
    pub y: f32,
    pub text: String,
}

impl Event {
    pub fn to_json(&self) -> Value {
        let mut o = Value::obj();
        o.push("seq", Value::num(self.seq as f64));
        o.push("tick", Value::num(self.tick as f64));
        o.push("kind", Value::str(self.kind.as_str()));
        o.push("subject", Value::num(self.subject as f64));
        if let Some(t) = self.target {
            o.push("target", Value::num(t as f64));
        }
        o.push("x", Value::num(self.x as f64));
        o.push("y", Value::num(self.y as f64));
        o.push("text", Value::str(self.text.clone()));
        o
    }
}

/// Safety valve for the overflow buffer when nothing drains it (runs with
/// persistence disabled). Reaching this cap counts `overflow_drops`; normal
/// persisted runs never approach it because every sync drains the buffer.
pub const PENDING_HARD_CAP: usize = 200_000;

#[derive(Clone, Debug)]
pub struct EventLog {
    /// Ring kept for live WebSocket clients (bounded by `cap`).
    pub ring: VecDeque<Event>,
    /// Events evicted from the ring before persistence drained them.
    /// Ascending by seq; drained by `Persist::sync_events`.
    pub pending: VecDeque<Event>,
    pub cap: usize,
    pub next_seq: u64,
    /// Total events ever recorded (independent counter; may exceed ring length).
    pub total: u64,
    /// Events dropped only by the hard safety cap (never in persisted runs).
    pub overflow_drops: u64,
}

impl EventLog {
    pub fn new(cap: usize) -> EventLog {
        EventLog {
            ring: VecDeque::with_capacity(cap.min(1024)),
            pending: VecDeque::new(),
            cap: cap.max(4),
            next_seq: 1,
            total: 0,
            overflow_drops: 0,
        }
    }

    pub fn push(
        &mut self,
        tick: u64,
        kind: EventKind,
        subject: u64,
        target: Option<u64>,
        x: f32,
        y: f32,
        text: impl Into<String>,
    ) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.total += 1;
        if self.ring.len() >= self.cap {
            // B1 fix: evicted events are handed to `pending` instead of
            // being silently discarded; persistence drains it on sync.
            if let Some(evicted) = self.ring.pop_front() {
                self.pending.push_back(evicted);
                if self.pending.len() > PENDING_HARD_CAP {
                    self.pending.pop_front();
                    self.overflow_drops += 1;
                }
            }
        }
        self.ring.push_back(Event {
            seq,
            tick,
            kind,
            subject,
            target,
            x,
            y,
            text: text.into(),
        });
        seq
    }

    /// Events with `seq > since` (oldest first).
    pub fn since(&self, since: u64) -> Vec<&Event> {
        self.ring.iter().filter(|e| e.seq > since).collect()
    }

    /// Owned copies of pending (overflow) events with seq > `since`, in order.
    /// Does not mutate: persistence confirms removal only after a successful
    /// database write (`confirm_persisted`).
    pub fn pending_events_since(&self, since: u64) -> Vec<Event> {
        self.pending
            .iter()
            .filter(|e| e.seq > since)
            .cloned()
            .collect()
    }

    /// Remove buffered events that are now guaranteed persisted (seq <= upto).
    /// Called only after a successful insert batch.
    pub fn confirm_persisted(&mut self, upto: u64) {
        while let Some(front) = self.pending.front() {
            if front.seq <= upto {
                self.pending.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn last(&self, n: usize) -> Vec<&Event> {
        self.ring.iter().rev().take(n).rev().collect()
    }

    pub fn latest_seq(&self) -> u64 {
        self.next_seq.saturating_sub(1)
    }

    pub fn to_json_list(events: &[&Event]) -> Value {
        Value::Arr(events.iter().map(|e| e.to_json()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seq_monotonic_and_bounded() {
        let mut log = EventLog::new(10);
        for i in 0..25 {
            let seq = log.push(i, EventKind::Birth, i, None, 0.0, 0.0, format!("b{i}"));
            assert_eq!(seq, i + 1);
        }
        assert_eq!(log.ring.len(), 10);
        assert_eq!(log.total, 25);
        assert_eq!(log.latest_seq(), 25);
        let since = log.since(20);
        assert_eq!(since.len(), 5);
        assert_eq!(since[0].seq, 21);
    }

    #[test]
    fn json_contains_fields() {
        let mut log = EventLog::new(4);
        log.push(7, EventKind::Death, 3, Some(4), 1.0, 2.0, "gone");
        let j = log.last(1)[0].to_json();
        assert_eq!(j.get("kind").unwrap().as_str(), Some("death"));
        assert_eq!(j.get("tick").unwrap().as_i64(), Some(7));
        assert_eq!(j.get("target").unwrap().as_i64(), Some(4));
    }
}

#[cfg(test)]
mod b1_overflow_tests {
    use super::*;

    fn ev(log: &mut EventLog, tick: u64) {
        log.push(tick, EventKind::Signal, 1, None, 0.0, 0.0, format!("e{tick}"));
    }

    #[test]
    fn overflow_moves_to_pending_not_lost() {
        let mut log = EventLog::new(4);
        for t in 0..100 {
            ev(&mut log, t);
        }
        assert_eq!(log.total, 100, "independent counter");
        assert!(log.ring.len() <= 4, "ring stays bounded");
        assert_eq!(log.pending.len(), 96, "96 evicted into pending");
        assert_eq!(log.overflow_drops, 0, "nothing dropped under hard cap");
        // Everything is retrievable exactly once, in order.
        let all: Vec<Event> = log
            .pending_events_since(0)
            .into_iter()
            .chain(log.since(0).into_iter().cloned())
            .collect();
        assert_eq!(all.len(), 100);
        for (i, e) in all.iter().enumerate() {
            assert_eq!(e.seq, (i + 1) as u64, "strictly ascending, no gaps");
        }
    }

    #[test]
    fn confirm_persisted_keeps_unpersisted_tail() {
        let mut log = EventLog::new(4);
        for t in 0..10 {
            ev(&mut log, t);
        }
        // First sync persists seq <= 7 (ring had 7..=10, pending 1..=6).
        log.confirm_persisted(7);
        let rest: Vec<u64> = log
            .pending_events_since(7)
            .iter()
            .map(|e| e.seq)
            .chain(log.since(7).iter().map(|e| e.seq))
            .collect();
        assert_eq!(rest, vec![8, 9, 10]);
        assert!(log.pending.iter().all(|e| e.seq > 7));
        // Independent counter unchanged by confirmation.
        assert_eq!(log.total, 10);
    }

    #[test]
    fn hard_cap_counts_drops_loudly() {
        let mut log = EventLog::new(4);
        for t in 0..(PENDING_HARD_CAP as u64 + 50) {
            ev(&mut log, t);
        }
        assert!(log.pending.len() <= PENDING_HARD_CAP);
        assert!(log.overflow_drops > 0, "drops are counted, never silent");
        assert_eq!(
            log.total,
            log.pending.len() as u64 + log.ring.len() as u64 + log.overflow_drops as u64,
            "accounting identity: total = pending + ring + drops"
        );
    }
}
